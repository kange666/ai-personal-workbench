use super::*;
use crate::database::DatabaseState;

const MODULES: &[(&str, &str)] = &[
    ("codex-scan", "Codex 记录扫描"),
    ("git-scan", "Git 项目扫描"),
    ("history-sync", "历史记录同步"),
    ("reports", "定时报告"),
    ("knowledge-sync", "知识整理"),
    ("suggestions", "任务建议"),
    ("notifications", "完成消息同步"),
    ("daily-backup", "每日数据备份"),
    ("weekly-audit", "自动周检"),
    ("tapd-sync", "TAPD 缺陷同步"),
    ("parity", "PC 与 APP 对照"),
    ("videos", "视频流水线"),
];

// 轮转日志可能已不包含低频任务。单独记录最后一次结果，只保存固定模块和脱敏原因。
pub(super) fn save(directory: &Path, status: &BackgroundTaskStatus) -> std::io::Result<()> {
    if !MODULES.iter().any(|(key, _)| *key == status.id) {
        return Ok(());
    }
    let path = directory.join(format!("{}.json", status.id));
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec(status)?)?;
    fs::rename(temp, path)
}

pub(super) fn read(directory: &Path) -> BTreeMap<String, BackgroundTaskStatus> {
    let mut map = BTreeMap::new();
    for &(id, name) in MODULES {
        let path = directory.join(format!("{id}.json"));
        let mut status = if fs::metadata(&path).is_ok_and(|v| v.len() < 8192) {
            fs::read(path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<BackgroundTaskStatus>(&bytes).ok())
                .unwrap_or_default()
        } else {
            BackgroundTaskStatus::default()
        };
        status.id = id.into();
        status.name = name.into();
        status.running = false;
        for field in [
            &mut status.last_success_at,
            &mut status.started_at,
            &mut status.finished_at,
        ] {
            if field
                .as_deref()
                .is_some_and(|s| chrono::DateTime::parse_from_rfc3339(s).is_err())
            {
                *field = None;
            }
        }
        if !status.error_message.is_empty() {
            status.error_message = safe_error(&status.error_message);
        }
        map.insert(id.into(), status);
    }
    map
}

fn from_projects(db: &rusqlite::Connection) -> Result<Vec<BackgroundTaskStatus>, String> {
    let mut statement=db.prepare(
        "SELECT 'api:'||s.id,'接口 · '||COALESCE(NULLIF(s.apifox_project_name,''),NULLIF(s.document_title,''),s.external_project_id),
           s.sync_status,CASE WHEN json_valid(r.summary_json) THEN json_extract(r.summary_json,'$.lastCompleteAt') END,
           s.last_error,CASE WHEN s.sync_status IN ('error','stale') THEN s.updated_at ELSE r.checked_at END
         FROM api_sources s LEFT JOIN api_sync_results r ON r.source_id=s.id
         UNION ALL SELECT 'tapd:'||workspace_id,'TAPD · '||workspace_name,'',last_synced_at,last_error,
           CASE WHEN last_error<>'' THEN updated_at ELSE last_synced_at END
         FROM tapd_projects WHERE enabled=1 ORDER BY 2,1").map_err(|e|e.to_string())?;
    let rows = statement
        .query_map([], |r| {
            let status: String = r.get(2)?;
            let error: String = r.get(4)?;
            let reason = match status.as_str() {
                "partial" => "部分接口未完成核对，请在接口文档中查看详情。".to_owned(),
                "syncing" => String::new(),
                "error" | "stale" => safe_error(&error),
                _ if !error.trim().is_empty() => safe_error(&error),
                _ => String::new(),
            };
            Ok(BackgroundTaskStatus {
                id: r.get(0)?,
                name: r.get(1)?,
                running: status == "syncing",
                last_success_at: r.get(3)?,
                error_message: reason,
                finished_at: r.get(5)?,
                ..Default::default()
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_sync_status(
    state: tauri::State<'_, DatabaseState>,
) -> Result<Vec<BackgroundTaskStatus>, String> {
    let db = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut tasks = list_background_task_status();
        tasks.extend(from_projects(&*db.connect()?)?);
        tasks.sort_by_key(|s| (s.error_message.is_empty(), !s.running));
        Ok(tasks)
    })
    .await
    .map_err(|_| "无法读取同步状态。".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permanent_status_keeps_last_success_and_restores_only_sanitized_categories() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let mut status = BackgroundTaskStatus {
            id: "git-scan".into(),
            name: "忽略名称".into(),
            last_success_at: Some(Utc::now().to_rfc3339()),
            ..Default::default()
        };
        save(&dir, &status).unwrap();
        status.error_message = "timeout including private".into();
        status.running = true;
        save(&dir, &status).unwrap();
        let statuses = read(&dir);
        let saved = &statuses["git-scan"];
        assert_eq!(saved.last_success_at, status.last_success_at);
        assert_eq!(saved.name, "Git 项目扫描");
        assert!(saved.error_message.contains("超时"));
        assert!(!saved.error_message.contains("private") && !saved.running);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn partial_project_sync_never_claims_all_project_success() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let state = DatabaseState::new(dir.join("test.sqlite3")).unwrap();
        let db = state.connect().unwrap();
        db.execute_batch("INSERT INTO api_sources(id,external_project_id,sync_status,last_synced_at,created_at,updated_at)
          VALUES('a','123','partial','new','old','new');
          INSERT INTO api_sync_results VALUES('a',json_object('lastCompleteAt','old'),'new');
          INSERT INTO tapd_projects(workspace_id,workspace_name,last_error,created_at,updated_at)
          VALUES('b','样例','401 private','old','new')").unwrap();
        let tasks = from_projects(&db).unwrap();
        let task = tasks.iter().find(|t| t.id == "api:a").unwrap();
        assert_eq!(task.last_success_at.as_deref(), Some("old"));
        assert_eq!(task.finished_at.as_deref(), Some("new"));
        assert!(task.error_message.contains("部分"));
        let tapd = tasks.iter().find(|t| t.id == "tapd:b").unwrap();
        assert!(!tapd.error_message.contains("private"));
        drop(db);
        let _ = fs::remove_dir_all(dir);
    }
}
