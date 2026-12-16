//! 远端写入、归档和本地整理分别记录，补偿本地失败绝不再次写 TAPD。
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub(super) key: String,
    label: String,
    pub(super) state: String,
    detail: String,
}
impl Step {
    fn new(key: &str, label: &str, state: &str, detail: &str) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            state: state.into(),
            detail: detail.into(),
        }
    }
}

static ACTIVE: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();
pub(super) struct Guard(String);
impl Guard {
    pub(super) fn enter(key: &str) -> Result<Self, String> {
        let mut active = ACTIVE
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| "验收状态不可用。")?;
        if !active.insert(key.to_string()) {
            return Err("此缺陷正在处理中，请稍后刷新。".into());
        }
        Ok(Self(key.into()))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(active) = ACTIVE.get() {
            if let Ok(mut set) = active.lock() {
                set.remove(&self.0);
            }
        }
    }
}

fn record(db: &rusqlite::Connection, id: &str, steps: &[Step]) -> Result<(), String> {
    db.execute("INSERT INTO tapd_review_steps(job_id,status_json,updated_at) VALUES(?1,?2,?3)
        ON CONFLICT(job_id) DO UPDATE SET status_json=excluded.status_json,updated_at=excluded.updated_at",
        params![id,serde_json::to_string(steps).map_err(|e|e.to_string())?,Utc::now().to_rfc3339()]).map_err(|e|e.to_string())?;
    Ok(())
}

pub(super) fn needs_check(job: &TapdCodexJob) -> bool {
    job.review_steps
        .first()
        .is_some_and(|s| s.key == "tapd" && s.state == "unknown")
}

async fn verify(
    client: &Client,
    credential: &TapdCredential,
    item: &TapdWorkItem,
    target: &str,
    url: &str,
) -> Result<bool, String> {
    let response = authenticated_request(client, credential, url.to_string())
        .query(&[("workspace_id", &item.workspace_id), ("id", &item.id)])
        .send()
        .await
        .map_err(|_| "核对 TAPD 失败，本次未重复回写。")?;
    if !response.status().is_success() {
        return Err("无法读取 TAPD 远端状态，请检查项目和读取权限。".into());
    }
    let body = response
        .json::<Value>()
        .await
        .map_err(|_| "未能解析远端状态，未重复回写。")?;
    if body["status"] != 1 {
        return Err("未能取得远端状态，请在 TAPD 核对。".into());
    }
    let value = body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| normalize_item(&item.workspace_id, "bug", v, ""))
        .find(|row| row.item_key == item.item_key && !row.status.is_empty())
        .ok_or("未找到同项目同编号的缺陷，已停止回写。")?;
    Ok(value.status == target || value.status_label == target)
}

pub(super) fn awaiting_check(db: &DatabaseState, item_key: &str) -> Result<bool, String> {
    db.connect()?.query_row("SELECT EXISTS (SELECT 1 FROM tapd_codex_jobs j JOIN tapd_review_steps s ON j.id=s.job_id WHERE j.item_key=?1 AND json_extract(s.status_json,'$[0].state')='unknown')",[item_key],|row|row.get(0)).map_err(|e|e.to_string())
}

pub(super) fn begin_write(
    db: &DatabaseState,
    job: &TapdCodexJob,
    target: &str,
    note: &str,
) -> Result<(), String> {
    let mut db = db.connect()?;
    let connection = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let acquired=connection.execute("INSERT INTO tapd_review_steps(job_id,status_json,updated_at)
            SELECT id,?2,?3 FROM tapd_codex_jobs WHERE id=?1 AND review_status<>'accepted' AND status='completed' AND NOT EXISTS (SELECT 1 FROM tapd_codex_jobs j JOIN tapd_review_steps s ON s.job_id=j.id WHERE j.item_key=?4 AND json_extract(s.status_json,'$[0].state')='unknown')
            ON CONFLICT(job_id) DO UPDATE SET status_json=excluded.status_json,updated_at=excluded.updated_at
            WHERE json_extract(tapd_review_steps.status_json,'$[0].state')='failed'",
            params![job.id,serde_json::json!([Step::new("tapd","回写待核对","unknown",target)]).to_string(),Utc::now().to_rfc3339(),job.item_key])
            .map_err(|e|e.to_string())?;
    if acquired != 1 {
        return Err("此结果正在处理或已经归档，请先刷新。".into());
    }
    // 与状态一起保存当时确认的备注，崩溃或网络中断后仍能恢复这一次人工验收。
    connection
        .execute(
            "UPDATE tapd_codex_jobs SET review_note=?2 WHERE id=?1",
            params![job.id, note.trim()],
        )
        .map_err(|e| e.to_string())?;
    connection.commit().map_err(|e| e.to_string())
}

async fn complete_remote(
    db: &DatabaseState,
    job: &TapdCodexJob,
    item: &TapdWorkItem,
    review: &TapdJobReview,
) -> Result<String, String> {
    let (credential, _) = credentials()?;
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "无法创建 TAPD 请求。")?;
    resolve_with(
        db,
        job,
        item,
        review,
        &client,
        &credential,
        &format!("{TAPD_API_ROOT}/bugs"),
    )
    .await
}

pub(super) async fn resolve_with(
    db: &DatabaseState,
    job: &TapdCodexJob,
    item: &TapdWorkItem,
    review: &TapdJobReview,
    client: &Client,
    credential: &TapdCredential,
    url: &str,
) -> Result<String, String> {
    if item.item_type != "bug" || item.workspace_id != job.workspace_id || item.id != job.item_id {
        return Err("项目或缺陷编号不一致，已停止回写。".into());
    }
    let verify_only = needs_check(job);
    if review.verify_only && !verify_only {
        return Err("远端核对状态已变化，请先刷新。".into());
    }
    if verify_only {
        let previous = &job.review_steps[0].detail;
        if verify(client, credential, item, previous, url).await? {
            return Ok(previous.clone());
        }
        let connection = db.connect()?;
        record(
            &connection,
            &job.id,
            &[Step::new(
                "tapd",
                "远端状态",
                "failed",
                "核对时未达到上次目标状态",
            )],
        )?;
        return Err(
            "远端未达到上次目标状态。本次只读核对，没有再次回写，请核实后再决定是否重新确认。"
                .into(),
        );
    }
    let project = project_by_id(db, &item.workspace_id)?;
    let target = project.completion_status.trim();
    if target.is_empty() {
        return Err("请设置验收后的状态。".into());
    }
    if review
        .expected_status
        .as_deref()
        .is_some_and(|previous| previous != target)
    {
        return Err("目标状态已更改，请刷新后重新确认。".into());
    }
    if item.status == target || item.status_label == target {
        if verify(client, credential, item, target, url).await? {
            return Ok(target.into());
        }
        return Err("本机状态与 TAPD 不一致，请同步缺陷后再核对。没有重复回写。".into());
    }
    // 在请求前持久化未知状态。网络中断、本地事务失败或进程退出，下次均只读核对。
    begin_write(db, job, target, &review.note)?;
    let response = authenticated_post_request(client, credential, url.to_string())
        .form(&[
            ("workspace_id", item.workspace_id.as_str()),
            ("id", item.id.as_str()),
            ("v_status", target),
        ])
        .send()
        .await
        .map_err(|_| "TAPD 回写响应中断，结果待核对。请使用核对按钮，避免重复回写。")?;
    let http = response.status();
    let body = response
        .json::<Value>()
        .await
        .map_err(|_| "未能解析 TAPD 回写响应，请核对远端结果。")?;
    if http.is_success() && body["status"] == 1 {
        return Ok(target.into());
    }
    if http.is_server_error() || body.get("status").is_none() || body["status"] == 1 {
        return Err(format!(
            "TAPD 回写结果不确定（HTTP {}），请核对远端结果。",
            http.as_u16()
        ));
    }
    let info = text(body.get("info")).to_ascii_lowercase();
    let reason = if info.contains("no permission") || http.as_u16() == 403 {
        "未获得 bug#write 权限"
    } else {
        "请核对项目权限及目标状态能否流转"
    };
    let connection = db.connect()?;
    record(
        &connection,
        &job.id,
        &[Step::new("tapd", "远端回写", "failed", reason)],
    )?;
    Err(format!("TAPD 未确认流转到“{target}”，{reason}。尚未归档。"))
}

pub(super) fn archive(
    db: &DatabaseState,
    job: &TapdCodexJob,
    note: &str,
    target: &str,
) -> Result<(), String> {
    let mut connection = db.connect()?;
    let tx = connection.transaction().map_err(|e| e.to_string())?;
    let now = Utc::now().to_rfc3339();
    let note = if needs_check(job) {
        &job.review_note
    } else {
        note
    };
    let changed=tx.execute("UPDATE tapd_codex_jobs SET review_status='accepted',review_note=?1,reviewed_at=?2,updated_at=?2
        WHERE id=?3 AND item_key=?4 AND review_status<>'accepted' AND status='completed'",
        params![note.trim(),now,job.id,job.item_key]).map_err(|e|e.to_string())?;
    if changed != 1 {
        return Err("确认状态已变化，请刷新。".into());
    }
    // synced_at 是项目清单版本，不能改成单条验收时间，否则该条会从可见清单中消失。
    let n=tx.execute("UPDATE tapd_work_items SET status=?1,status_label=?1,modified_at=?2,automation_version=?2
        WHERE item_key=?3 AND workspace_id=?4 AND id=?5 AND item_type='bug'",
        params![target,now,job.item_key,job.workspace_id,job.item_id]).map_err(|e|e.to_string())?;
    if n != 1 {
        return Err("本地缺陷身份发生变化。".into());
    }
    tx.execute(
        "UPDATE notifications SET is_read=1,read_at=?1 WHERE id=?2",
        params![now, format!("tapd-codex:{}", job.id)],
    )
    .map_err(|e| e.to_string())?;
    let mut steps = vec![Step::new("tapd", "已归档", "done", target)];
    for (key, label) in [
        ("codex", "对话整理"),
        ("git", "Git 记录"),
        ("report", "当日日报"),
        ("knowledge", "知识整理"),
        ("inbox", "收件箱"),
    ] {
        steps.push(Step::new(key, label, "pending", ""));
    }
    record(&tx, &job.id, &steps)?;
    tx.commit().map_err(|e| e.to_string())
}

pub(super) fn local_step(
    db: &DatabaseState,
    job: &TapdCodexJob,
    key: &str,
) -> Result<&'static str, String> {
    match key {
        "codex" => {
            let scan = crate::codex::scan_codex_sessions_for_state(db)?;
            if scan.errors > 0 {
                return Err("会话存在导入失败，请检查文件读取权限".into());
            }
        }
        "git" => {
            if crate::git::scan_git_repositories_for_state(db)?.errors > 0 {
                return Err("Git 扫描未完成，请检查项目资产的扫描结果。".into());
            }
        }
        "report" => {
            let day = job
                .reviewed_at
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.with_timezone(&chrono::Local).date_naive())
                .ok_or("验收日期无效")?;
            if !crate::reports::refresh_review_daily(db, day)? {
                return Ok("skipped");
            }
        }
        "knowledge" => {
            crate::knowledge::sync_knowledge_for_state(db)?;
        }
        "inbox" => {
            crate::inbox::sync_inbox_for_state(db)?;
        }
        _ => return Err("未知本地步骤".into()),
    }
    Ok("done")
}

pub(super) fn resume_with(
    db: &DatabaseState,
    id: &str,
    mut run: impl FnMut(&DatabaseState, &TapdCodexJob, &str) -> Result<&'static str, String>,
) -> Result<TapdCodexJob, String> {
    let job = read_job(db, id)?;
    if job.review_status != "accepted" {
        return Err("缺陷尚未完成验收，无法重试整理。".into());
    }
    let mut steps = job.review_steps.clone();
    for i in 0..steps.len() {
        let step = &steps[i];
        if step.key == "tapd" || !matches!(step.state.as_str(), "pending" | "failed") {
            continue;
        }
        // 日报依赖会话和 Git。知识只读会话，不因 Git 扫描或报告失败而停下。
        let blocked = steps[..i].iter().any(|v| {
            v.state == "failed"
                && matches!(
                    (step.key.as_str(), v.key.as_str()),
                    ("report", "codex" | "git") | ("knowledge", "codex")
                )
        });
        let outcome = if blocked {
            Err("等待前置步骤".into())
        } else {
            run(db, &job, &step.key)
        };
        let step = &mut steps[i];
        let (state, detail) = match outcome {
            Ok("skipped") => ("skipped", "日报已锁定，未修改"),
            Ok(_) => ("done", ""),
            Err(_) if blocked => ("pending", "等待前置步骤"),
            Err(_) => (
                "failed",
                match step.key.as_str() {
                    "git" => "请查看项目资产的扫描结果后重试",
                    "codex" => "请检查会话导入状态后重试",
                    "knowledge" => "请检查知识整理状态后重试",
                    "report" => "日报生成未完成，可单独重试",
                    _ => "本地整理未完成，可单独重试",
                },
            ),
        };
        step.state = state.into();
        step.detail = detail.into();
        let conn = db.connect()?;
        record(&conn, id, &steps)?;
    }
    read_job(db, id)
}

async fn run_local(db: DatabaseState, id: String, _guard: Guard) -> Result<TapdCodexJob, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = _guard;
        resume_with(&db, &id, local_step)
    })
    .await
    .map_err(|_| "验收已归档，本地整理中断，可重试整理。".to_string())?
}

#[tauri::command]
pub async fn retry_tapd_review_steps(
    state: tauri::State<'_, DatabaseState>,
    id: String,
) -> Result<TapdCodexJob, String> {
    let db = state.inner().clone();
    let guard = Guard::enter(&read_job(&db, &id)?.item_key)?;
    run_local(db, id, guard).await
}

pub(super) async fn accept(
    db: DatabaseState,
    review: TapdJobReview,
) -> Result<TapdCodexJob, String> {
    let guard = Guard::enter(&read_job(&db, &review.id)?.item_key)?;
    let job = read_job(&db, &review.id)?;
    if job.review_status == "accepted" {
        return Ok(job);
    }
    if job.status != "completed" {
        return Err("只有已完成的 Codex 结果可以确认。".into());
    }
    if !needs_check(&job) {
        validate_acceptance_test_gate(job.test_required, &job.test_summary, review.allow_untested)?;
    }
    let item = read_item(&db, &job.item_key)?;
    let target = complete_remote(&db, &job, &item, &review).await?;
    archive(&db, &job, &review.note, &target)
        .map_err(|_| "TAPD 已确认状态，本地归档未完成。请重新核对，本次结果未丢弃。".to_string())?;
    run_local(db, job.id, guard).await
}
