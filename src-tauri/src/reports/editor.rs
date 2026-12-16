//! 编辑中的本地草稿、正式正文和自动整理的候选稿分开保存。
use super::{DatabaseState, ReportRecord};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub title: String,
    pub content_markdown: String,
    #[serde(default)]
    pub ai_summary: String,
    pub updated_at: String,
}
impl From<&ReportRecord> for Snapshot {
    fn from(value: &ReportRecord) -> Self {
        Self {
            title: value.title.clone(),
            content_markdown: value.content_markdown.clone(),
            ai_summary: value.ai_summary.clone(),
            updated_at: value.updated_at.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorData {
    report: ReportRecord,
    draft: Option<Snapshot>,
    candidate: Option<Snapshot>,
    versions: Vec<Snapshot>,
}

fn select_report(with_markdown: bool, with_summary: bool) -> String {
    let markdown = if with_markdown {
        "r.content_markdown"
    } else {
        "''"
    };
    let summary = if with_summary { "r.ai_summary" } else { "''" };
    format!("SELECT r.id,r.report_type,r.period_start,r.period_end,r.title,{markdown},{summary},
        r.status,r.created_at,r.updated_at,r.project,COALESCE(e.manual,0),e.draft_json IS NOT NULL,e.candidate_json IS NOT NULL
        FROM reports r LEFT JOIN report_edits e ON e.report_id=r.id")
}
fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReportRecord> {
    Ok(ReportRecord {
        id: r.get(0)?,
        report_type: r.get(1)?,
        period_start: r.get(2)?,
        period_end: r.get(3)?,
        title: r.get(4)?,
        content_markdown: r.get(5)?,
        ai_summary: r.get(6)?,
        status: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
        project: r.get(10)?,
        manual: r.get(11)?,
        has_draft: r.get(12)?,
        has_candidate: r.get(13)?,
    })
}
fn err(e: rusqlite::Error) -> String {
    e.to_string()
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ListQuery {
    id: Option<String>,
    dashboard_date: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    project: Option<String>,
    directory: bool,
    metadata_only: bool,
    keyword: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItem {
    #[serde(flatten)]
    report: ReportRecord,
    body_loaded: bool,
    section_projects: Vec<String>,
}

// 列表只回传标题和目录。全文检索仍使用完整正文和摘要，打开一份时再取正文。
pub(super) fn list(db: &Connection, query: ListQuery) -> Result<Vec<ListItem>, String> {
    let keyword = query.keyword.trim().to_lowercase();
    let body_loaded = !query.directory && !query.metadata_only;
    let full = body_loaded || !keyword.is_empty();
    let select = select_report(full || query.directory, full);
    let mut statement=db.prepare(&format!("{select}
        WHERE (?1 IS NULL OR r.id=?1) AND (?2 IS NULL OR r.period_end>=?2) AND (?3 IS NULL OR r.period_start<=?3)
          AND (?4 IS NULL OR r.project='' OR r.project=?4)
          AND (?5 IS NULL OR r.id IN (SELECT id FROM reports ORDER BY period_start DESC,updated_at DESC,id LIMIT 3)
              OR (r.project='' AND r.report_type IN ('daily','weekly') AND r.period_start<=?5 AND r.period_end>=?5))
        ORDER BY r.period_start DESC,r.updated_at DESC,r.id")).map_err(err)?;
    let rows = statement
        .query_map(
            params![
                query.id,
                query.start_date,
                query.end_date,
                query.project,
                query.dashboard_date
            ],
            row,
        )
        .map_err(err)?;
    let mut result = Vec::new();
    for report in rows {
        let mut report = report.map_err(err)?;
        if !keyword.is_empty()
            && ![&report.title, &report.ai_summary, &report.content_markdown]
                .iter()
                .any(|v| v.to_lowercase().contains(&keyword))
        {
            continue;
        }
        let section_projects = if query.directory {
            report
                .content_markdown
                .lines()
                .filter_map(|s| s.trim().strip_prefix("### "))
                .map(|s| s.trim().to_owned())
                .collect()
        } else {
            Vec::new()
        };
        if !body_loaded {
            report.content_markdown = String::new();
            report.ai_summary = String::new();
        }
        result.push(ListItem {
            report,
            body_loaded,
            section_projects,
        });
    }
    Ok(result)
}
pub(super) fn by_period(
    db: &Connection,
    kind: &str,
    start: &str,
    end: &str,
    project: &str,
) -> Result<Option<ReportRecord>, String> {
    let select = select_report(true, true);
    db.query_row(&format!("{select} WHERE r.report_type=?1 AND r.period_start=?2 AND r.period_end=?3 AND r.project=?4"),
        params![kind,start,end,project],row).optional().map_err(err)
}
pub(crate) fn get(db: &Connection, id: &str) -> Result<ReportRecord, String> {
    let select = select_report(true, true);
    db.query_row(&format!("{select} WHERE r.id=?1"), [id], row)
        .optional()
        .map_err(err)?
        .ok_or_else(|| "报告不存在，请刷新列表。".into())
}

fn validate(report: &ReportRecord, revision: &str) -> Result<(), String> {
    if report.status == "locked" {
        return Err("报告已锁定，无法修改。".into());
    }
    if report.updated_at != revision {
        return Err("报告已有新版本，当前修改没有覆盖它。请打开版本对比后合并。".into());
    }
    Ok(())
}

fn stamp(last: &str) -> String {
    let now = Utc::now();
    let value = chrono::DateTime::parse_from_rfc3339(last)
        .map(|dt| dt.with_timezone(&Utc) + chrono::Duration::microseconds(1))
        .unwrap_or(now);
    now.max(value).to_rfc3339()
}

fn save_body(db: &Connection, current: &ReportRecord, snapshot: &Snapshot) -> Result<(), String> {
    let updated = db
        .execute(
            "UPDATE reports SET title=?2,content_markdown=?3,ai_summary=?4,updated_at=?5
        WHERE id=?1 AND updated_at=?6 AND status<>'locked'",
            params![
                current.id,
                snapshot.title.trim(),
                snapshot.content_markdown,
                snapshot.ai_summary,
                stamp(&current.updated_at),
                current.updated_at
            ],
        )
        .map_err(err)?;
    if updated != 1 {
        return Err("报告已改变，请核对后保存。".into());
    }
    Ok(())
}

// 重新生成只处理同一周期和项目。手改、未保存编辑、已有摘要或并发更新时提供候选稿。
pub(super) fn generated(
    db: &mut Connection,
    new: &ReportRecord,
    read_at: Option<&str>,
) -> Result<ReportRecord, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let mut hash = DefaultHasher::new();
    new.title.hash(&mut hash);
    for line in new
        .content_markdown
        .lines()
        .filter(|line| !line.starts_with("- 数据截至"))
    {
        line.hash(&mut hash);
    }
    let fingerprint = format!("{:016x}", hash.finish());
    let existing = by_period(
        &tx,
        &new.report_type,
        &new.period_start,
        &new.period_end,
        &new.project,
    )?;
    let id = if let Some(current) = existing {
        if current.status == "locked" {
            return Err("报告已锁定，跳过重新生成。".into());
        }
        let old: Option<String> = tx
            .query_row(
                "SELECT generated_hash FROM report_edits WHERE report_id=?1",
                [&current.id],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if old.as_deref() == Some(&fingerprint) {
            return Ok(current);
        }
        let snapshot = Snapshot::from(new);
        let changed =
            current.title != new.title || current.content_markdown != new.content_markdown;
        let protected = current.manual
            || current.has_draft
            || !current.ai_summary.is_empty()
            || read_at != Some(&current.updated_at);
        let candidate = if protected && changed {
            Some(serde_json::to_string(&snapshot).map_err(|e| e.to_string())?)
        } else {
            if changed {
                save_body(&tx, &current, &snapshot)?;
            }
            None
        };
        tx.execute("INSERT INTO report_edits(report_id,candidate_json,generated_hash) VALUES(?1,?2,?3)
            ON CONFLICT(report_id) DO UPDATE SET candidate_json=excluded.candidate_json,generated_hash=excluded.generated_hash",
            params![current.id,candidate,fingerprint]).map_err(err)?;
        current.id
    } else {
        tx.execute("INSERT INTO reports(id,report_type,period_start,period_end,title,content_markdown,ai_summary,status,created_at,updated_at,project)
            VALUES(?1,?2,?3,?4,?5,?6,'','draft',?7,?7,?8)",
            params![new.id,new.report_type,new.period_start,new.period_end,new.title,new.content_markdown,new.updated_at,new.project]).map_err(err)?;
        tx.execute(
            "INSERT INTO report_edits(report_id,generated_hash) VALUES(?1,?2)",
            params![new.id, fingerprint],
        )
        .map_err(err)?;
        new.id.clone()
    };
    let saved = get(&tx, &id)?;
    tx.commit().map_err(err)?;
    Ok(saved)
}

pub(super) fn save(
    db: &mut Connection,
    edit: &ReportRecord,
    reviewed: Option<&str>,
) -> Result<ReportRecord, String> {
    if edit.title.trim().is_empty() {
        return Err("请填写报告标题。".into());
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let current = get(&tx, &edit.id)?;
    validate(&current, &edit.updated_at)?;
    if current.report_type != edit.report_type
        || current.period_start != edit.period_start
        || current.period_end != edit.period_end
        || current.project != edit.project
    {
        return Err("编辑对象的项目或周期已变化，请重新打开报告。".into());
    }
    save_body(&tx, &current, &Snapshot::from(edit))?;
    tx.execute("INSERT INTO report_edits(report_id,manual) VALUES(?1,1)
        ON CONFLICT(report_id) DO UPDATE SET manual=1,draft_json=NULL,
        candidate_json=CASE WHEN json_extract(candidate_json,'$.updatedAt')=?2 THEN NULL ELSE candidate_json END",
        params![edit.id,reviewed]).map_err(err)?;
    let saved = get(&tx, &edit.id)?;
    tx.commit().map_err(err)?;
    Ok(saved)
}

pub(crate) fn store_summary(
    db: &mut Connection,
    id: &str,
    read_at: &str,
    text: &str,
) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let current = get(&tx, id)?;
    validate(&current, read_at)?;
    if current.has_draft {
        return Err("报告仍有未保存的草稿，请先处理草稿。".into());
    }
    let mut snapshot = Snapshot::from(&current);
    snapshot.ai_summary = text.to_owned();
    save_body(&tx, &current, &snapshot)?;
    tx.commit().map_err(err)
}

pub(super) fn lock(
    db: &mut Connection,
    id: &str,
    locked: bool,
    expected: Option<&str>,
) -> Result<ReportRecord, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let current = get(&tx, id)?;
    if expected.is_some_and(|value| current.updated_at != value) {
        return Err("报告已更新，请刷新后再切换锁定状态。".into());
    }
    if locked && current.has_draft {
        return Err("请先保存或放弃编辑中的草稿，再锁定报告。".into());
    }
    let status = if locked { "locked" } else { "draft" };
    tx.execute(
        "UPDATE reports SET status=?1,updated_at=?2 WHERE id=?3",
        params![status, stamp(&current.updated_at), id],
    )
    .map_err(err)?;
    let saved = get(&tx, id)?;
    tx.commit().map_err(err)?;
    Ok(saved)
}

fn stash(db: &Connection, id: &str, draft: Option<Snapshot>) -> Result<(), String> {
    let encoded = draft
        .map(|d| serde_json::to_string(&d))
        .transpose()
        .map_err(|e| e.to_string())?;
    let applied=db.execute("INSERT INTO report_edits(report_id,draft_json) SELECT id,?2 FROM reports WHERE id=?1 AND status<>'locked'
        ON CONFLICT(report_id) DO UPDATE SET draft_json=excluded.draft_json",params![id,encoded]).map_err(err)?;
    if applied == 0 {
        return Err("报告已锁定或不存在，无法暂存。".into());
    }
    Ok(())
}
#[tauri::command]
pub fn save_report_draft(
    state: tauri::State<'_, DatabaseState>,
    id: String,
    draft: Option<Snapshot>,
) -> Result<(), String> {
    let db = state.connect()?;
    stash(&db, &id, draft)
}

fn read_workspace(db: &Connection, id: &str) -> Result<EditorData, String> {
    let tx = db.unchecked_transaction().map_err(err)?;
    let report = get(&tx, id)?;
    let (draft, candidate): (Option<String>, Option<String>) = tx
        .query_row(
            "SELECT draft_json,candidate_json FROM report_edits WHERE report_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?
        .unwrap_or_default();
    let decode = |value: Option<String>| {
        value
            .map(|raw| serde_json::from_str::<Snapshot>(&raw))
            .transpose()
            .map_err(|_| "草稿读取失败，原数据已保留。".to_owned())
    };
    let versions = {
        let mut stmt=tx.prepare("SELECT title,content_markdown,ai_summary,updated_at FROM report_versions WHERE report_id=?1 ORDER BY id DESC LIMIT 30").map_err(err)?;
        let rows = stmt
            .query_map([id], |r| {
                Ok(Snapshot {
                    title: r.get(0)?,
                    content_markdown: r.get(1)?,
                    ai_summary: r.get(2)?,
                    updated_at: r.get(3)?,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)?
    };
    Ok(EditorData {
        report,
        draft: decode(draft)?,
        candidate: decode(candidate)?,
        versions,
    })
}
#[tauri::command]
pub fn report_editor_data(
    state: tauri::State<'_, DatabaseState>,
    id: String,
) -> Result<EditorData, String> {
    let db = state.connect()?;
    read_workspace(&db, &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (std::path::PathBuf, DatabaseState, ReportRecord) {
        let dir = std::env::temp_dir().join(format!("report-editor-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = DatabaseState::new(dir.join("test.sqlite")).unwrap();
        let report = crate::reports::generate_for_date(
            &state,
            "daily",
            chrono::NaiveDate::from_ymd_opt(2026, 7, 2).unwrap(),
        )
        .unwrap();
        (dir, state, report)
    }

    #[test]
    fn report_directory_searches_full_text_and_reads_only_requested_bodies() {
        let (dir, state, record) = fixture();
        let db = state.connect().unwrap();
        db.execute("UPDATE reports SET content_markdown='### 示例项目'||char(10)||'内部查询关键字',ai_summary='独立观点'",[]).unwrap();
        let directory = list(
            &db,
            ListQuery {
                directory: true,
                keyword: "查询关键字".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(directory.len(), 1);
        assert_eq!(directory[0].section_projects, ["示例项目"]);
        assert!(!directory[0].body_loaded);
        assert!(
            directory[0].report.content_markdown.is_empty()
                && directory[0].report.ai_summary.is_empty()
        );
        assert!(list(
            &db,
            ListQuery {
                start_date: Some("2026-07-03".into()),
                ..Default::default()
            }
        )
        .unwrap()
        .is_empty());
        let one = list(
            &db,
            ListQuery {
                id: Some(record.id),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(one[0].body_loaded && one[0].report.content_markdown.contains("内部查询"));
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn locked_stale_and_ai_writes_are_rejected_and_versions_survive() {
        let (dir, state, initial) = fixture();
        let mut db = state.connect().unwrap();
        let mut edit = initial.clone();
        edit.content_markdown = "用户修订".into();
        let saved = save(&mut db, &edit, None).unwrap();
        assert!(save(&mut db, &initial, None)
            .unwrap_err()
            .contains("新版本"));
        assert!(store_summary(&mut db, &saved.id, &initial.updated_at, "旧摘要").is_err());
        let locked = lock(&mut db, &saved.id, true, Some(&saved.updated_at)).unwrap();
        assert!(save(&mut db, &saved, None).unwrap_err().contains("锁定"));
        assert!(store_summary(&mut db, &locked.id, &locked.updated_at, "越过锁定").is_err());
        assert!(generated(&mut db, &initial, None).is_err());
        let restored = lock(&mut db, &saved.id, false, Some(&locked.updated_at)).unwrap();
        store_summary(&mut db, &saved.id, &restored.updated_at, "新摘要").unwrap();
        let data = read_workspace(&db, &saved.id).unwrap();
        assert_eq!(data.report.ai_summary, "新摘要");
        assert_eq!(data.versions.len(), 2);
        assert_eq!(data.versions[1].content_markdown, initial.content_markdown);
        assert_eq!(data.versions[0].content_markdown, "用户修订");
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn draft_and_generated_candidate_never_overwrite_each_other() {
        let (dir, state, initial) = fixture();
        let mut db = state.connect().unwrap();
        let mut recovery = Snapshot::from(&initial);
        recovery.title = "临时标题".into();
        stash(&db, &initial.id, Some(recovery)).unwrap();
        let mut candidate = initial.clone();
        candidate.content_markdown = "补充证据".into();
        candidate.updated_at = stamp(&initial.updated_at);
        let unchanged = generated(&mut db, &candidate, Some(&initial.updated_at)).unwrap();
        assert!(unchanged.has_candidate && unchanged.has_draft);
        assert_eq!(unchanged.content_markdown, initial.content_markdown);
        assert!(lock(&mut db, &initial.id, true, None).is_err());
        let data = read_workspace(&db, &initial.id).unwrap();
        assert_eq!(data.draft.unwrap().title, "临时标题");
        let reviewed = data.candidate.unwrap();
        assert_eq!(reviewed.content_markdown, "补充证据");
        let mut edit = data.report;
        edit.title = "决定使用的标题".into();
        edit.content_markdown = "手动合并".into();
        let saved = save(&mut db, &edit, Some(&reviewed.updated_at)).unwrap();
        assert!(!saved.has_candidate && !saved.has_draft && saved.manual);
        let unchanged = generated(&mut db, &candidate, Some(&saved.updated_at)).unwrap();
        assert!(!unchanged.has_candidate);
        store_summary(&mut db, &saved.id, &saved.updated_at, "保留总结").unwrap();
        candidate.content_markdown.push_str("新增内容");
        let protected = generated(&mut db, &candidate, Some(&saved.updated_at)).unwrap();
        assert_eq!(protected.ai_summary, "保留总结");
        assert_eq!(protected.content_markdown, "手动合并");
        assert!(protected.has_candidate);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
