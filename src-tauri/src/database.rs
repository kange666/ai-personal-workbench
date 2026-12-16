use rusqlite::{params, Connection, OptionalExtension, MAIN_DB};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[path = "database_access.rs"]
mod access;
pub use access::DatabaseConnection;
use access::{DatabaseAccess, DatabaseRestoreGuard};

pub const SCHEMA_VERSION: i64 = 52;

const API_ENDPOINTS_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS api_endpoints (
                   id TEXT PRIMARY KEY,
                   source_id TEXT NOT NULL,
                   operation_id TEXT NOT NULL DEFAULT '',
                   method TEXT NOT NULL,
                   path TEXT NOT NULL,
                   title TEXT NOT NULL,
                   description TEXT NOT NULL DEFAULT '',
                   tags_json TEXT NOT NULL DEFAULT '[]',
                   deprecated INTEGER NOT NULL DEFAULT 0,
                   document_json TEXT NOT NULL DEFAULT '{}',
                   document_hash TEXT NOT NULL DEFAULT '',
                   search_text TEXT NOT NULL DEFAULT '',
                   is_favorite INTEGER NOT NULL DEFAULT 0,
                   updated_at TEXT NOT NULL,
                   module_id TEXT NOT NULL DEFAULT '',
                   remote_id TEXT NOT NULL DEFAULT '',
                   FOREIGN KEY(source_id) REFERENCES api_sources(id) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_api_endpoints_source ON api_endpoints(source_id,method,path);
                 CREATE INDEX IF NOT EXISTS idx_api_endpoints_title ON api_endpoints(title);";

// 旧版按方法和路径去重。保留原始本地 ID，首次核对清单时再绑定远端 ID。
fn migrate_module_endpoints(connection: &Connection) -> Result<(), String> {
    let has_column = |name: &str| {
        connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('api_endpoints') WHERE name=?1)",
                [name],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|e| e.to_string())
    };
    if has_column("remote_id")? {
        return Ok(());
    }
    let module = if has_column("module_id")? {
        "module_id"
    } else {
        "''"
    };
    let tx = connection
        .unchecked_transaction()
        .map_err(|e| e.to_string())?;
    tx.execute_batch("ALTER TABLE api_endpoints RENAME TO api_endpoints_before_modules;
        DROP INDEX IF EXISTS idx_api_endpoints_source; DROP INDEX IF EXISTS idx_api_endpoints_title;").map_err(|e|e.to_string())?;
    tx.execute_batch(API_ENDPOINTS_SCHEMA)
        .map_err(|e| e.to_string())?;
    tx.execute_batch(&format!("INSERT INTO api_endpoints(id,source_id,operation_id,method,path,title,description,tags_json,deprecated,document_json,document_hash,search_text,is_favorite,updated_at,module_id)
        SELECT id,source_id,operation_id,method,path,title,description,tags_json,deprecated,document_json,document_hash,search_text,is_favorite,updated_at,{module} FROM api_endpoints_before_modules;
        DROP TABLE api_endpoints_before_modules;")).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

#[derive(Clone)]
pub struct DatabaseState {
    pub path: PathBuf,
    access: Arc<DatabaseAccess>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseHealth {
    pub path: String,
    pub schema_version: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenSummary {
    pub conversation_count: i64,
    pub message_count: i64,
    pub active_days: i64,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub total_tokens: i64,
    pub archived_count: i64,
    pub reset_count: i64,
    pub undated_tokens: i64,
    pub missing_usage: i64,
    pub mismatch_count: i64,
    pub unverified_tokens: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMetric {
    pub id: String,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub project: String,
    pub model: Option<String>,
    pub updated_at: Option<String>,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub total_tokens: i64,
    pub context_used_tokens: i64,
    pub context_window: i64,
    pub archived: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenTrendPoint {
    pub date: String,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub total_tokens: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTokenMetric {
    pub project: String,
    pub conversation_count: i64,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub total_tokens: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelTokenMetric {
    pub model: String,
    pub conversation_count: i64,
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    pub reasoning_output_tokens: i64,
    pub total_tokens: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSearchResult {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub date: Option<String>,
    pub route: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkTask {
    pub id: String,
    pub title: String,
    pub project: String,
    pub scope: String,
    pub status: String,
    pub priority: String,
    pub planned_date: Option<String>,
    pub week_start: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub progress: i64,
    pub note: String,
    pub source: String,
    pub source_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

pub(crate) fn schema_version(connection: &Connection) -> Result<Option<i64>, String> {
    let stored = connection
        .query_row(
            "SELECT value FROM app_meta WHERE key='schema_version'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    stored
        .map(|value| {
            value
                .parse::<i64>()
                .ok()
                .filter(|version| *version >= 0)
                .ok_or_else(|| "数据库结构版本无效，无法安全升级。".to_string())
        })
        .transpose()
}

fn add_column_if_missing(connection: &Connection, migration: &str) -> Result<(), String> {
    // 这里只接收下方静态迁移清单；参数化查询表信息，避免把真正的 ALTER 错误当成重复列。
    let parts = migration.split_whitespace().collect::<Vec<_>>();
    if parts.len() < 7 || parts[..2] != ["ALTER", "TABLE"] || parts[3..5] != ["ADD", "COLUMN"] {
        return Err(format!("不支持的字段迁移：{migration}"));
    }
    let exists = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)",
            params![parts[2], parts[5]],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|error| format!("检查迁移字段失败：{error}"))?;
    if !exists {
        connection
            .execute(migration, [])
            .map_err(|error| format!("数据库字段迁移失败（{}.{}）：{error}", parts[2], parts[5]))?;
    }
    Ok(())
}

// TAPD 多项目下缺陷编号不能单独作为主键；升级时保留原编号并增加项目级复合键。
fn migrate_tapd_composite_keys(connection: &Connection) -> Result<(), String> {
    let has_item_key = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tapd_work_items') WHERE name='item_key')",
            [],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|error| error.to_string())?;
    if !has_item_key {
        let migration = connection.execute_batch(
            "PRAGMA foreign_keys=OFF;
             BEGIN IMMEDIATE;
             CREATE TABLE tapd_work_items_v33 (
               item_key TEXT PRIMARY KEY,
               id TEXT NOT NULL,
               workspace_id TEXT NOT NULL,
               item_type TEXT NOT NULL,
               title TEXT NOT NULL,
               description TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT '',
               status_label TEXT NOT NULL DEFAULT '',
               priority TEXT NOT NULL DEFAULT '',
               owner TEXT NOT NULL DEFAULT '',
               creator TEXT NOT NULL DEFAULT '',
               iteration_id TEXT NOT NULL DEFAULT '',
               begin_date TEXT NOT NULL DEFAULT '',
               due_date TEXT NOT NULL DEFAULT '',
               created_at TEXT NOT NULL DEFAULT '',
               modified_at TEXT NOT NULL DEFAULT '',
               source_url TEXT NOT NULL DEFAULT '',
               synced_at TEXT NOT NULL,
               automation_version TEXT NOT NULL DEFAULT '',
               UNIQUE(workspace_id,id)
             );
             INSERT INTO tapd_work_items_v33(
               item_key,id,workspace_id,item_type,title,description,status,status_label,priority,owner,creator,iteration_id,begin_date,due_date,created_at,modified_at,source_url,synced_at,automation_version
             )
             SELECT workspace_id || ':' || id,id,workspace_id,item_type,title,description,status,status_label,priority,owner,creator,iteration_id,begin_date,due_date,created_at,modified_at,source_url,synced_at,
                    COALESCE(NULLIF(modified_at,''),NULLIF(created_at,''),synced_at)
             FROM tapd_work_items;
             CREATE TABLE tapd_codex_jobs_v33 (
               id TEXT PRIMARY KEY,
               item_key TEXT NOT NULL,
               item_id TEXT NOT NULL,
               workspace_id TEXT NOT NULL,
               repository_path TEXT NOT NULL,
               status TEXT NOT NULL DEFAULT 'running',
               thread_id TEXT,
               output TEXT NOT NULL DEFAULT '',
               error_message TEXT NOT NULL DEFAULT '',
               baseline_head TEXT NOT NULL DEFAULT '',
               baseline_worktree TEXT NOT NULL DEFAULT '',
               result_head TEXT NOT NULL DEFAULT '',
               changed_files TEXT NOT NULL DEFAULT '',
               test_summary TEXT NOT NULL DEFAULT '',
               review_status TEXT NOT NULL DEFAULT 'pending',
               review_note TEXT NOT NULL DEFAULT '',
               reviewed_at TEXT,
               trigger_source TEXT NOT NULL DEFAULT 'manual',
               source_modified_at TEXT NOT NULL DEFAULT '',
               trigger_reason TEXT NOT NULL DEFAULT '',
               execution_mode TEXT NOT NULL DEFAULT 'manual',
               execution_block_reason TEXT NOT NULL DEFAULT '',
               started_at TEXT,
               completed_at TEXT,
               test_required INTEGER NOT NULL DEFAULT 0,
               process_report_path TEXT NOT NULL DEFAULT '',
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL,
               FOREIGN KEY(item_key) REFERENCES tapd_work_items_v33(item_key) ON DELETE CASCADE
             );
             INSERT INTO tapd_codex_jobs_v33(
               id,item_key,item_id,workspace_id,repository_path,status,thread_id,output,error_message,baseline_head,baseline_worktree,result_head,changed_files,test_summary,review_status,review_note,reviewed_at,trigger_source,source_modified_at,trigger_reason,execution_mode,execution_block_reason,started_at,completed_at,test_required,process_report_path,created_at,updated_at
             )
             SELECT j.id,i.workspace_id || ':' || i.id,i.id,i.workspace_id,j.repository_path,j.status,j.thread_id,j.output,j.error_message,j.baseline_head,j.baseline_worktree,j.result_head,j.changed_files,j.test_summary,j.review_status,j.review_note,j.reviewed_at,j.trigger_source,
                     '',
                    CASE WHEN j.trigger_source='auto' THEN '历史自动任务' ELSE '人工发送' END,
                    'manual','',
                    CASE WHEN j.status='queued' THEN NULL ELSE j.created_at END,
                    CASE WHEN j.status IN ('completed','failed') THEN j.updated_at ELSE NULL END,
                    CASE WHEN COALESCE((SELECT test_command FROM repository_assets r WHERE r.path=j.repository_path),'')='' THEN 0 ELSE 1 END,
                    j.process_report_path,j.created_at,j.updated_at
             FROM tapd_codex_jobs j
             JOIN tapd_work_items i ON i.id=j.item_id;
             DROP TABLE tapd_codex_jobs;
             DROP TABLE tapd_work_items;
             ALTER TABLE tapd_work_items_v33 RENAME TO tapd_work_items;
             ALTER TABLE tapd_codex_jobs_v33 RENAME TO tapd_codex_jobs;
             COMMIT;
             PRAGMA foreign_keys=ON;",
        );
        if let Err(error) = migration {
            let _ = connection.execute_batch("ROLLBACK; PRAGMA foreign_keys=ON;");
            return Err(format!("TAPD 多项目数据迁移失败：{error}"));
        }
    }
    connection
        .execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_tapd_items_type_status ON tapd_work_items(item_type,status);
             CREATE INDEX IF NOT EXISTS idx_tapd_items_workspace ON tapd_work_items(workspace_id,modified_at DESC);
             CREATE INDEX IF NOT EXISTS idx_tapd_codex_jobs_item ON tapd_codex_jobs(item_key,created_at DESC);
             CREATE UNIQUE INDEX IF NOT EXISTS idx_tapd_codex_jobs_auto_version
               ON tapd_codex_jobs(item_key,source_modified_at)
               WHERE trigger_source='auto' AND source_modified_at<>'';",
        )
        .map_err(|error| error.to_string())?;
    let foreign_key_errors = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|error| error.to_string())?;
    if foreign_key_errors != 0 {
        return Err(format!(
            "TAPD 数据迁移后发现 {foreign_key_errors} 条关联异常。"
        ));
    }
    Ok(())
}

// V39 允许多个规范项目复用同一个 Apifox 项目；规范项目自身仍然只能关联一次。
fn migrate_api_sources_shared_external_project_id(connection: &Connection) -> Result<(), String> {
    let table_sql = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='api_sources'",
            [],
            |row| row.get::<_, String>(0),
        )
        .unwrap_or_default();
    let normalized_sql = table_sql
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    // V39 仅处理规范项目必填且唯一的旧表。V45 也有 Apifox ID 唯一约束，
    // 但规范项目已经可空，不能再次用旧表结构重建，否则会丢失名称和请求配置。
    if !normalized_sql.contains("external_project_id text not null unique")
        || !normalized_sql.contains("project_profile_id text not null unique")
    {
        return Ok(());
    }

    let migration = connection.execute_batch(
        "PRAGMA foreign_keys=OFF;
         BEGIN IMMEDIATE;
         CREATE TABLE api_sources_v39 (
           id TEXT PRIMARY KEY,
           project_profile_id TEXT NOT NULL UNIQUE,
           provider TEXT NOT NULL DEFAULT 'apifox',
           external_project_id TEXT NOT NULL,
           document_title TEXT NOT NULL DEFAULT '',
           openapi_version TEXT NOT NULL DEFAULT '',
           sync_status TEXT NOT NULL DEFAULT 'never',
           endpoint_count INTEGER NOT NULL DEFAULT 0,
           content_hash TEXT NOT NULL DEFAULT '',
           last_synced_at TEXT,
           last_error TEXT NOT NULL DEFAULT '',
           created_at TEXT NOT NULL,
           updated_at TEXT NOT NULL,
           FOREIGN KEY(project_profile_id) REFERENCES project_profiles(id) ON DELETE CASCADE
         );
         INSERT INTO api_sources_v39(
           id,project_profile_id,provider,external_project_id,document_title,openapi_version,
           sync_status,endpoint_count,content_hash,last_synced_at,last_error,created_at,updated_at
         )
         SELECT id,project_profile_id,provider,external_project_id,document_title,openapi_version,
                sync_status,endpoint_count,content_hash,last_synced_at,last_error,created_at,updated_at
         FROM api_sources;
         DROP TABLE api_sources;
         ALTER TABLE api_sources_v39 RENAME TO api_sources;
         CREATE INDEX idx_api_sources_status ON api_sources(sync_status,updated_at DESC);
         COMMIT;
         PRAGMA foreign_keys=ON;",
    );
    if let Err(error) = migration {
        let _ = connection.execute_batch("ROLLBACK; PRAGMA foreign_keys=ON;");
        return Err(format!("Apifox 项目关联迁移失败：{error}"));
    }
    let foreign_key_errors = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|error| error.to_string())?;
    if foreign_key_errors != 0 {
        return Err(format!(
            "Apifox 项目关联迁移后发现 {foreign_key_errors} 条关联异常。"
        ));
    }
    Ok(())
}

// V45 以 Apifox 项目作为唯一接口源；旧的规范项目关联仅作为可空兼容字段保留。
fn migrate_api_sources_to_apifox_projects(connection: &Connection) -> Result<(), String> {
    let table_sql = connection
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='api_sources'",
            [],
            |row| row.get::<_, String>(0),
        )
        .unwrap_or_default();
    if table_sql.is_empty() {
        return Ok(());
    }
    let normalized_sql = table_sql
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if normalized_sql.contains("external_project_id text not null unique")
        && !normalized_sql.contains("project_profile_id text not null unique")
    {
        return Ok(());
    }

    let migration = connection.execute_batch(
        "PRAGMA foreign_keys=OFF;
         BEGIN IMMEDIATE;
         CREATE TEMP TABLE api_source_merge AS
         SELECT id AS source_id,
                FIRST_VALUE(id) OVER (
                  PARTITION BY external_project_id
                  ORDER BY CASE sync_status WHEN 'ready' THEN 0 WHEN 'stale' THEN 1 ELSE 2 END,
                           COALESCE(last_synced_at,'') DESC,
                           updated_at DESC,
                           id ASC
                ) AS canonical_id
         FROM api_sources;

         DELETE FROM api_endpoints
         WHERE EXISTS (
           SELECT 1
           FROM api_source_merge mapping
           JOIN api_endpoints retained
             ON retained.source_id=mapping.canonical_id
            AND retained.method=api_endpoints.method
            AND retained.path=api_endpoints.path
           WHERE mapping.source_id=api_endpoints.source_id
             AND mapping.source_id<>mapping.canonical_id
         );
         UPDATE api_endpoints
         SET source_id=(SELECT canonical_id FROM api_source_merge WHERE source_id=api_endpoints.source_id)
         WHERE source_id IN (SELECT source_id FROM api_source_merge WHERE source_id<>canonical_id);

         DELETE FROM api_tag_exports
         WHERE EXISTS (
           SELECT 1
           FROM api_source_merge mapping
           JOIN api_tag_exports retained
             ON retained.source_id=mapping.canonical_id
            AND retained.tag_path=api_tag_exports.tag_path
           WHERE mapping.source_id=api_tag_exports.source_id
             AND mapping.source_id<>mapping.canonical_id
         );
         UPDATE api_tag_exports
         SET source_id=(SELECT canonical_id FROM api_source_merge WHERE source_id=api_tag_exports.source_id)
         WHERE source_id IN (SELECT source_id FROM api_source_merge WHERE source_id<>canonical_id);

         CREATE TABLE api_sources_v45 (
           id TEXT PRIMARY KEY,
           project_profile_id TEXT,
           provider TEXT NOT NULL DEFAULT 'apifox',
           external_project_id TEXT NOT NULL UNIQUE,
           apifox_project_name TEXT NOT NULL DEFAULT '',
           document_title TEXT NOT NULL DEFAULT '',
           openapi_version TEXT NOT NULL DEFAULT '',
           sync_status TEXT NOT NULL DEFAULT 'never',
           endpoint_count INTEGER NOT NULL DEFAULT 0,
           content_hash TEXT NOT NULL DEFAULT '',
           openapi_document_json TEXT NOT NULL DEFAULT '{}',
           request_base_url TEXT NOT NULL DEFAULT '',
           request_token_header TEXT NOT NULL DEFAULT 'Authorization',
           code_client TEXT NOT NULL DEFAULT 'request',
           code_function_prefix TEXT NOT NULL DEFAULT '_',
           code_import_path TEXT NOT NULL DEFAULT '',
           code_include_import INTEGER NOT NULL DEFAULT 0,
           code_typescript INTEGER NOT NULL DEFAULT 0,
           last_synced_at TEXT,
           last_error TEXT NOT NULL DEFAULT '',
           created_at TEXT NOT NULL,
           updated_at TEXT NOT NULL,
           FOREIGN KEY(project_profile_id) REFERENCES project_profiles(id) ON DELETE SET NULL
         );
         INSERT INTO api_sources_v45(
           id,project_profile_id,provider,external_project_id,apifox_project_name,document_title,
           openapi_version,sync_status,endpoint_count,content_hash,openapi_document_json,
           request_base_url,request_token_header,code_client,code_function_prefix,code_import_path,
           code_include_import,code_typescript,last_synced_at,last_error,created_at,updated_at
         )
         SELECT source.id,source.project_profile_id,source.provider,source.external_project_id,
                source.apifox_project_name,source.document_title,source.openapi_version,
                source.sync_status,source.endpoint_count,source.content_hash,
                source.openapi_document_json,source.request_base_url,source.request_token_header,
                source.code_client,source.code_function_prefix,source.code_import_path,
                source.code_include_import,source.code_typescript,source.last_synced_at,
                source.last_error,source.created_at,source.updated_at
         FROM api_sources source
         JOIN api_source_merge mapping ON mapping.source_id=source.id
         WHERE mapping.source_id=mapping.canonical_id;
         DROP TABLE api_sources;
         ALTER TABLE api_sources_v45 RENAME TO api_sources;
         CREATE INDEX idx_api_sources_status ON api_sources(sync_status,updated_at DESC);
         UPDATE api_sources
         SET endpoint_count=(SELECT COUNT(*) FROM api_endpoints WHERE source_id=api_sources.id);
         DROP TABLE api_source_merge;
         COMMIT;
         PRAGMA foreign_keys=ON;",
    );
    if let Err(error) = migration {
        let _ = connection.execute_batch("ROLLBACK; PRAGMA foreign_keys=ON;");
        return Err(format!("Apifox 项目主体迁移失败：{error}"));
    }
    let foreign_key_errors = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(|error| error.to_string())?;
    if foreign_key_errors != 0 {
        return Err(format!(
            "Apifox 项目主体迁移后发现 {foreign_key_errors} 条关联异常。"
        ));
    }
    Ok(())
}

impl DatabaseState {
    pub fn new(path: PathBuf) -> Result<Self, String> {
        let state = Self {
            path,
            access: Arc::default(),
        };
        if state
            .stored_schema_version()?
            .is_some_and(|version| version > SCHEMA_VERSION)
        {
            return Err("数据库来自更新版本，请使用相同或更新版本的工作台打开。".into());
        }
        let protection = state.backup_before_migration()?;
        if let Err(error) = state.initialize() {
            // 启动升级也保持失败可回退：部分 DDL 成功后不能留下半升级的旧版本数据库。
            if let Some(backup) = protection {
                let rollback = state.connect().and_then(|mut connection| {
                    connection
                        .restore(MAIN_DB, &backup, None::<fn(rusqlite::backup::Progress)>)
                        .map_err(|cause| cause.to_string())
                });
                if let Err(cause) = rollback {
                    return Err(format!(
                        "数据库升级失败：{error}；自动回退失败：{cause}。保护备份：{}",
                        backup.display()
                    ));
                }
                return Err(format!("数据库升级失败，已回退到升级前数据：{error}"));
            }
            return Err(error);
        }
        Ok(state)
    }

    fn stored_schema_version(&self) -> Result<Option<i64>, String> {
        if !self.path.exists() {
            return Ok(None);
        }
        let metadata = std::fs::metadata(&self.path).map_err(|error| error.to_string())?;
        if metadata.len() == 0 {
            return Ok(None);
        }
        let connection = self.connect()?;
        let has_meta = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='app_meta')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| error.to_string())?;
        if !has_meta {
            return Ok(Some(0));
        }
        Ok(Some(schema_version(&connection)?.unwrap_or(0)))
    }

    fn backup_before_migration(&self) -> Result<Option<PathBuf>, String> {
        let Some(stored_version) = self.stored_schema_version()? else {
            return Ok(None);
        };
        if stored_version >= SCHEMA_VERSION {
            return Ok(None);
        }
        let parent = self
            .path
            .parent()
            .ok_or_else(|| "数据库路径缺少父目录".to_string())?;
        let backup_dir = parent.join("backups");
        std::fs::create_dir_all(&backup_dir).map_err(|error| error.to_string())?;
        let database_name = self
            .path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("workbench");
        let timestamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
        let backup_path = backup_dir.join(format!(
            "{database_name}-before-v{SCHEMA_VERSION}-{timestamp}.sqlite3"
        ));
        let connection = self.connect()?;
        connection
            .backup(MAIN_DB, &backup_path, None)
            .map_err(|error| format!("迁移前备份失败：{error}"))?;
        let backup = Connection::open(&backup_path).map_err(|error| error.to_string())?;
        let integrity = backup
            .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        if integrity != "ok" {
            return Err(format!("迁移前备份完整性检查失败：{integrity}"));
        }
        Ok(Some(backup_path))
    }

    pub fn connect(&self) -> Result<DatabaseConnection, String> {
        let lease = self.access.lease()?;
        let connection = Connection::open(&self.path).map_err(|error| error.to_string())?;
        connection
            .busy_timeout(std::time::Duration::from_secs(15))
            .map_err(|error| error.to_string())?;
        Ok(DatabaseConnection {
            connection,
            _lease: lease,
        })
    }

    pub(crate) fn begin_restore(&self) -> Result<DatabaseRestoreGuard, String> {
        self.access
            .begin_restore(std::time::Duration::from_secs(15))
    }

    fn initialize(&self) -> Result<(), String> {
        let connection = self.connect()?;
        // 多项目配置已经建立后，不能重新添加用户删除的项目或覆盖现有配置。
        let had_tapd_projects: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='tapd_projects')",
                [],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 PRAGMA foreign_keys=ON;
                 CREATE TABLE IF NOT EXISTS app_meta (
                   key TEXT PRIMARY KEY,
                   value TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS tasks (
                   id TEXT PRIMARY KEY,
                   title TEXT NOT NULL,
                   project TEXT NOT NULL,
                   scope TEXT NOT NULL CHECK(scope IN ('day','week','project')),
                   status TEXT NOT NULL,
                   priority TEXT NOT NULL,
                   planned_date TEXT,
                   week_start TEXT,
                   start_date TEXT,
                   end_date TEXT,
                   progress INTEGER NOT NULL DEFAULT 0,
                   note TEXT NOT NULL DEFAULT '',
                   source TEXT NOT NULL DEFAULT 'manual',
                   source_id TEXT,
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   completed_at TEXT
                 );
                 CREATE INDEX IF NOT EXISTS idx_tasks_scope ON tasks(scope);
                 CREATE INDEX IF NOT EXISTS idx_tasks_planned_date ON tasks(planned_date);
                 CREATE INDEX IF NOT EXISTS idx_tasks_week_start ON tasks(week_start);
                 CREATE TABLE IF NOT EXISTS conversations (
                   id TEXT PRIMARY KEY,
                   source_file TEXT NOT NULL,
                   title TEXT,
                   cwd TEXT,
                   project_override TEXT,
                   started_at TEXT,
                   updated_at TEXT,
                   model TEXT,
                   input_tokens INTEGER NOT NULL DEFAULT 0,
                   cached_input_tokens INTEGER NOT NULL DEFAULT 0,
                   output_tokens INTEGER NOT NULL DEFAULT 0,
                   reasoning_output_tokens INTEGER NOT NULL DEFAULT 0,
                   total_tokens INTEGER NOT NULL DEFAULT 0,
                   context_used_tokens INTEGER NOT NULL DEFAULT 0,
                   context_window INTEGER NOT NULL DEFAULT 0,
                   source_size INTEGER NOT NULL DEFAULT 0,
                   source_modified_ns INTEGER NOT NULL DEFAULT 0,
                   archived INTEGER NOT NULL DEFAULT 0,
                   imported_at TEXT NOT NULL
                 );
                 CREATE UNIQUE INDEX IF NOT EXISTS idx_conversations_source ON conversations(source_file);
                 CREATE TABLE IF NOT EXISTS token_events (
                   id INTEGER PRIMARY KEY AUTOINCREMENT,
                   conversation_id TEXT NOT NULL,
                   event_time TEXT,
                   input_tokens INTEGER NOT NULL DEFAULT 0,
                   cached_input_tokens INTEGER NOT NULL DEFAULT 0,
                   output_tokens INTEGER NOT NULL DEFAULT 0,
                   reasoning_output_tokens INTEGER NOT NULL DEFAULT 0,
                   total_tokens INTEGER NOT NULL DEFAULT 0,
                   UNIQUE(conversation_id, event_time, total_tokens),
                   FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE
                 );
                 CREATE TABLE IF NOT EXISTS conversation_messages (
                   id INTEGER PRIMARY KEY AUTOINCREMENT,
                   conversation_id TEXT NOT NULL,
                   source_index INTEGER NOT NULL,
                   event_time TEXT,
                   role TEXT NOT NULL,
                   content TEXT NOT NULL,
                   UNIQUE(conversation_id,source_index),
                   FOREIGN KEY(conversation_id) REFERENCES conversations(id) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_conversation_messages_time ON conversation_messages(event_time);
                 CREATE TABLE IF NOT EXISTS reports (
                   id TEXT PRIMARY KEY,
                   report_type TEXT NOT NULL,
                   period_start TEXT NOT NULL,
                   period_end TEXT NOT NULL,
                   title TEXT NOT NULL,
                   content_markdown TEXT NOT NULL DEFAULT '',
                   ai_summary TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'draft',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS git_repositories (
                   path TEXT PRIMARY KEY,
                   name TEXT NOT NULL,
                   current_branch TEXT,
                   user_name TEXT NOT NULL DEFAULT '',
                   user_email TEXT NOT NULL DEFAULT '',
                   last_scanned_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS git_commits (
                   repository_path TEXT NOT NULL,
                   commit_hash TEXT NOT NULL,
                   committed_at TEXT NOT NULL,
                   subject TEXT NOT NULL,
                   author_name TEXT NOT NULL DEFAULT '',
                   author_email TEXT NOT NULL DEFAULT '',
                   file_count INTEGER NOT NULL DEFAULT 0,
                   additions INTEGER NOT NULL DEFAULT 0,
                   deletions INTEGER NOT NULL DEFAULT 0,
                   PRIMARY KEY(repository_path, commit_hash),
                   FOREIGN KEY(repository_path) REFERENCES git_repositories(path) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_git_commits_time ON git_commits(committed_at);
                 CREATE TABLE IF NOT EXISTS git_worktree_snapshots (
                   id INTEGER PRIMARY KEY AUTOINCREMENT,
                   repository_path TEXT NOT NULL,
                   captured_at TEXT NOT NULL,
                   modified_count INTEGER NOT NULL DEFAULT 0,
                   added_count INTEGER NOT NULL DEFAULT 0,
                   deleted_count INTEGER NOT NULL DEFAULT 0,
                   untracked_count INTEGER NOT NULL DEFAULT 0,
                   additions INTEGER NOT NULL DEFAULT 0,
                   deletions INTEGER NOT NULL DEFAULT 0,
                   FOREIGN KEY(repository_path) REFERENCES git_repositories(path) ON DELETE CASCADE
                 );
                 CREATE TABLE IF NOT EXISTS knowledge_items (
                   id TEXT PRIMARY KEY,
                   kind TEXT NOT NULL,
                   title TEXT NOT NULL,
                   content TEXT NOT NULL,
                   project TEXT,
                   source_type TEXT,
                   source_id TEXT,
                   tags TEXT NOT NULL DEFAULT '',
                   confirmed INTEGER NOT NULL DEFAULT 0,
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS content_ideas (
                   id TEXT PRIMARY KEY,
                   idea_date TEXT NOT NULL,
                   content_type TEXT NOT NULL DEFAULT 'tech',
                   category TEXT NOT NULL,
                   title TEXT NOT NULL,
                   hook TEXT NOT NULL,
                   script TEXT NOT NULL,
                   storyboard TEXT NOT NULL,
                   visual_prompts TEXT NOT NULL,
                   editing_guide TEXT NOT NULL,
                   cover_title TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'candidate',
                   source TEXT NOT NULL DEFAULT 'local',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   UNIQUE(idea_date,title)
                 );
                 CREATE TABLE IF NOT EXISTS test_runs (
                   id TEXT PRIMARY KEY,
                   menu_id TEXT NOT NULL,
                   project TEXT NOT NULL,
                   project_path TEXT NOT NULL DEFAULT '',
                   menu_name TEXT NOT NULL,
                   mode TEXT NOT NULL,
                   status TEXT NOT NULL,
                   started_at TEXT NOT NULL,
                   finished_at TEXT,
                   report_markdown TEXT NOT NULL DEFAULT '',
                   source_report_path TEXT,
                   output_excerpt TEXT NOT NULL DEFAULT '',
                   error_message TEXT NOT NULL DEFAULT '',
                   selected_scenarios TEXT NOT NULL DEFAULT '[]',
                   scenario_results TEXT NOT NULL DEFAULT '[]',
                   artifacts TEXT NOT NULL DEFAULT '[]',
                   total_count INTEGER NOT NULL DEFAULT 0,
                   passed_count INTEGER NOT NULL DEFAULT 0,
                   failed_count INTEGER NOT NULL DEFAULT 0,
                   skipped_count INTEGER NOT NULL DEFAULT 0,
                   duration_ms INTEGER NOT NULL DEFAULT 0,
                   exit_code INTEGER,
                   environment_summary TEXT NOT NULL DEFAULT '',
                   cleanup_status TEXT NOT NULL DEFAULT 'not-applicable'
                 );
                 CREATE TABLE IF NOT EXISTS work_sessions (
                   id TEXT PRIMARY KEY,
                   date TEXT NOT NULL,
                   start_time TEXT NOT NULL,
                   end_time TEXT NOT NULL,
                   duration_minutes INTEGER NOT NULL,
                   project TEXT NOT NULL,
                   work_type TEXT NOT NULL,
                   source TEXT NOT NULL CHECK(source IN ('estimated','manual')),
                   note TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS repository_assets (
                   path TEXT PRIMARY KEY,
                   name TEXT NOT NULL,
                   is_pinned INTEGER NOT NULL DEFAULT 0,
                   is_hidden INTEGER NOT NULL DEFAULT 0,
                   category TEXT NOT NULL DEFAULT '待确认',
                   purpose TEXT NOT NULL DEFAULT '',
                   technology_stack TEXT NOT NULL DEFAULT '',
                   main_modules TEXT NOT NULL DEFAULT '',
                   install_command TEXT NOT NULL DEFAULT '',
                   start_command TEXT NOT NULL DEFAULT '',
                   test_command TEXT NOT NULL DEFAULT '',
                   build_command TEXT NOT NULL DEFAULT '',
                   command_source TEXT NOT NULL DEFAULT '',
                   remote_url TEXT NOT NULL DEFAULT '',
                   default_branch TEXT NOT NULL DEFAULT '',
                   has_uncommitted_changes INTEGER NOT NULL DEFAULT 0,
                   changed_file_count INTEGER NOT NULL DEFAULT 0,
                   ahead_count INTEGER NOT NULL DEFAULT 0,
                   behind_count INTEGER NOT NULL DEFAULT 0,
                   inference_status TEXT NOT NULL DEFAULT 'pending',
                   manually_confirmed INTEGER NOT NULL DEFAULT 0,
                   last_scanned_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_repository_assets_category ON repository_assets(category);
                 CREATE TABLE IF NOT EXISTS repository_health_snapshots (
                   id TEXT PRIMARY KEY,
                   repository_path TEXT NOT NULL,
                   health_level TEXT NOT NULL,
                   has_uncommitted_changes INTEGER NOT NULL DEFAULT 0,
                   summary TEXT NOT NULL DEFAULT '',
                   failure_reason TEXT NOT NULL DEFAULT '',
                   verified_at TEXT NOT NULL,
                   FOREIGN KEY(repository_path) REFERENCES repository_assets(path) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_repository_health_path_time ON repository_health_snapshots(repository_path,verified_at);
                 CREATE TABLE IF NOT EXISTS repository_runtime_runs (
                   id TEXT PRIMARY KEY,
                   repository_path TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'starting',
                   command TEXT NOT NULL DEFAULT '',
                   process_id INTEGER NOT NULL DEFAULT 0,
                   local_url TEXT NOT NULL DEFAULT '',
                   log_path TEXT NOT NULL DEFAULT '',
                   log_excerpt TEXT NOT NULL DEFAULT '',
                   error_message TEXT NOT NULL DEFAULT '',
                   started_at TEXT NOT NULL,
                   finished_at TEXT,
                   exit_code INTEGER,
                   FOREIGN KEY(repository_path) REFERENCES repository_assets(path) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_repository_runtime_path_time ON repository_runtime_runs(repository_path,started_at DESC);
                 CREATE TABLE IF NOT EXISTS commit_plans (
                   id TEXT PRIMARY KEY,
                   repository_path TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'draft',
                   risk_level TEXT NOT NULL DEFAULT 'unverified',
                   summary TEXT NOT NULL DEFAULT '',
                   grouping_mode TEXT NOT NULL DEFAULT 'single',
                   generator TEXT NOT NULL DEFAULT 'rules',
                   model TEXT NOT NULL DEFAULT '',
                   generation_warning TEXT NOT NULL DEFAULT '',
                   excluded_files_json TEXT NOT NULL DEFAULT '[]',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS commit_groups (
                   id TEXT PRIMARY KEY,
                   plan_id TEXT NOT NULL,
                   group_order INTEGER NOT NULL DEFAULT 0,
                   title TEXT NOT NULL,
                   commit_message TEXT NOT NULL,
                   files_json TEXT NOT NULL DEFAULT '[]',
                   risk_notes TEXT NOT NULL DEFAULT '',
                   verification_notes TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'suggested',
                   commit_hash TEXT,
                   confirmed_at TEXT,
                   committed_at TEXT,
                   FOREIGN KEY(plan_id) REFERENCES commit_plans(id) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_commit_groups_plan ON commit_groups(plan_id,group_order);
                 CREATE TABLE IF NOT EXISTS feature_parities (
                   id TEXT PRIMARY KEY,
                   domain TEXT NOT NULL,
                   feature_name TEXT NOT NULL,
                   pc_page TEXT NOT NULL DEFAULT '',
                   app_page TEXT NOT NULL DEFAULT '',
                   parity_status TEXT NOT NULL DEFAULT 'pending',
                   evidence_json TEXT NOT NULL DEFAULT '[]',
                   intentional_difference INTEGER NOT NULL DEFAULT 0,
                   manually_confirmed INTEGER NOT NULL DEFAULT 0,
                   updated_at TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_feature_parities_domain ON feature_parities(domain,parity_status);
                 CREATE TABLE IF NOT EXISTS api_contracts (
                   id TEXT PRIMARY KEY,
                   feature_id TEXT,
                   platform TEXT NOT NULL,
                   method TEXT NOT NULL,
                   url TEXT NOT NULL,
                   parameters_json TEXT NOT NULL DEFAULT '{}',
                   response_fields_json TEXT NOT NULL DEFAULT '[]',
                   source_file TEXT NOT NULL DEFAULT '',
                   verification_level TEXT NOT NULL DEFAULT 'static',
                   updated_at TEXT NOT NULL,
                   FOREIGN KEY(feature_id) REFERENCES feature_parities(id) ON DELETE SET NULL
                 );
                 CREATE TABLE IF NOT EXISTS regression_cases (
                   id TEXT PRIMARY KEY,
                   feature_id TEXT,
                   platform TEXT NOT NULL,
                   verification_type TEXT NOT NULL,
                   case_name TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'unverified',
                   result_summary TEXT NOT NULL DEFAULT '',
                   source_path TEXT NOT NULL DEFAULT '',
                   verified_at TEXT,
                   FOREIGN KEY(feature_id) REFERENCES feature_parities(id) ON DELETE SET NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_regression_cases_feature ON regression_cases(feature_id,platform);
                 CREATE TABLE IF NOT EXISTS video_jobs (
                   id TEXT PRIMARY KEY,
                   title TEXT NOT NULL,
                   video_type TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'draft',
                   current_stage TEXT NOT NULL DEFAULT 'selection',
                   project_root TEXT NOT NULL DEFAULT '',
                   failure_reason TEXT NOT NULL DEFAULT '',
                   manually_confirmed_type INTEGER NOT NULL DEFAULT 0,
                   content_idea_id TEXT,
                   skill_name TEXT NOT NULL DEFAULT '',
                   codex_thread_id TEXT,
                   codex_output TEXT NOT NULL DEFAULT '',
                   cli_log_path TEXT NOT NULL DEFAULT '',
                   progress_percent INTEGER NOT NULL DEFAULT 0,
                   progress_message TEXT NOT NULL DEFAULT '',
                   last_progress_at TEXT,
                   started_at TEXT,
                   completed_at TEXT,
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS video_deliverables (
                   id TEXT PRIMARY KEY,
                   video_job_id TEXT NOT NULL,
                   kind TEXT NOT NULL,
                   path TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'missing',
                   quality_summary TEXT NOT NULL DEFAULT '',
                   checked_at TEXT,
                   FOREIGN KEY(video_job_id) REFERENCES video_jobs(id) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_video_deliverables_job ON video_deliverables(video_job_id,kind);
                 CREATE TABLE IF NOT EXISTS video_publish_records (
                   id TEXT PRIMARY KEY,
                   video_job_id TEXT NOT NULL,
                   platform TEXT NOT NULL DEFAULT '抖音',
                   status TEXT NOT NULL DEFAULT 'ready',
                   publish_url TEXT NOT NULL DEFAULT '',
                   published_at TEXT,
                   views INTEGER NOT NULL DEFAULT 0,
                   likes INTEGER NOT NULL DEFAULT 0,
                   comments INTEGER NOT NULL DEFAULT 0,
                   favorites INTEGER NOT NULL DEFAULT 0,
                   notes TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   FOREIGN KEY(video_job_id) REFERENCES video_jobs(id) ON DELETE CASCADE,
                   UNIQUE(video_job_id,platform)
                 );
                 CREATE INDEX IF NOT EXISTS idx_video_publish_records_status ON video_publish_records(status,updated_at DESC);
                 CREATE TABLE IF NOT EXISTS toolchain_installations (
                   id TEXT PRIMARY KEY,
                   tool_name TEXT NOT NULL,
                   version TEXT NOT NULL DEFAULT '',
                   executable_path TEXT NOT NULL DEFAULT '',
                   source TEXT NOT NULL DEFAULT '',
                   path_priority INTEGER,
                   scanned_at TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_toolchain_installations_name ON toolchain_installations(tool_name);
                 CREATE TABLE IF NOT EXISTS toolchain_conflicts (
                   id TEXT PRIMARY KEY,
                   tool_name TEXT NOT NULL,
                   conflict_type TEXT NOT NULL,
                   summary TEXT NOT NULL,
                   recommended_action TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'unconfirmed',
                   detected_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS weekly_audits (
                   id TEXT PRIMARY KEY,
                   week_start TEXT NOT NULL UNIQUE,
                   status TEXT NOT NULL DEFAULT 'pending',
                   scheduled_at TEXT NOT NULL,
                   started_at TEXT,
                   finished_at TEXT,
                   summary TEXT NOT NULL DEFAULT '',
                   catch_up_run INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE TABLE IF NOT EXISTS audit_checks (
                   id TEXT PRIMARY KEY,
                   audit_id TEXT NOT NULL,
                   check_type TEXT NOT NULL,
                   target TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'unverified',
                   summary TEXT NOT NULL DEFAULT '',
                   details_json TEXT NOT NULL DEFAULT '{}',
                   checked_at TEXT,
                   FOREIGN KEY(audit_id) REFERENCES weekly_audits(id) ON DELETE CASCADE
                 );
                 CREATE TABLE IF NOT EXISTS notifications (
                   id TEXT PRIMARY KEY,
                   kind TEXT NOT NULL,
                   title TEXT NOT NULL,
                   body TEXT NOT NULL DEFAULT '',
                   output TEXT NOT NULL DEFAULT '',
                   source_id TEXT,
                   route TEXT NOT NULL DEFAULT '/',
                   is_read INTEGER NOT NULL DEFAULT 0,
                   review_status TEXT NOT NULL DEFAULT 'pending',
                   review_note TEXT NOT NULL DEFAULT '',
                   reviewed_at TEXT,
                   created_at TEXT NOT NULL,
                   read_at TEXT
                 );
                 CREATE INDEX IF NOT EXISTS idx_notifications_unread ON notifications(is_read,created_at);
                 CREATE TABLE IF NOT EXISTS jenkins_favorite_jobs (
                   jenkins_base_url TEXT NOT NULL,
                   job_full_name TEXT NOT NULL,
                   created_at TEXT NOT NULL,
                   PRIMARY KEY(jenkins_base_url,job_full_name)
                 );
                 CREATE TABLE IF NOT EXISTS jenkins_job_aliases (
                   jenkins_base_url TEXT NOT NULL,
                   job_full_name TEXT NOT NULL,
                   display_name TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   PRIMARY KEY(jenkins_base_url,job_full_name)
                 );
                 CREATE TABLE IF NOT EXISTS jenkins_publish_records (
                   id TEXT PRIMARY KEY,
                   jenkins_base_url TEXT NOT NULL,
                   job_name TEXT NOT NULL,
                   job_full_name TEXT NOT NULL,
                   job_url TEXT NOT NULL,
                   branch_parameter TEXT NOT NULL,
                   branch TEXT NOT NULL,
                   queue_id INTEGER,
                   queue_url TEXT NOT NULL DEFAULT '',
                   build_number INTEGER,
                   build_url TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'queued',
                   sync_state TEXT NOT NULL DEFAULT 'synced',
                   queue_reason TEXT NOT NULL DEFAULT '',
                   current_stage TEXT NOT NULL DEFAULT '',
                   progress_percent INTEGER,
                   stages_json TEXT NOT NULL DEFAULT '[]',
                   changes_json TEXT NOT NULL DEFAULT '[]',
                   image_version TEXT NOT NULL DEFAULT '',
                   started_at TEXT NOT NULL,
                   build_started_at TEXT,
                   finished_at TEXT,
                   updated_at TEXT NOT NULL,
                   result TEXT NOT NULL DEFAULT '',
                   error_message TEXT NOT NULL DEFAULT '',
                   notification_sent INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE INDEX IF NOT EXISTS idx_jenkins_publish_time ON jenkins_publish_records(started_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_jenkins_publish_active ON jenkins_publish_records(status,updated_at DESC);
                 CREATE TABLE IF NOT EXISTS project_profiles (
                   id TEXT PRIMARY KEY,
                   display_name TEXT NOT NULL,
                   repository_path TEXT NOT NULL DEFAULT '',
                   tapd_workspace_id TEXT NOT NULL DEFAULT '',
                   aliases_json TEXT NOT NULL DEFAULT '[]',
                   category TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE UNIQUE INDEX IF NOT EXISTS idx_project_profiles_repository ON project_profiles(repository_path) WHERE repository_path<>'';
                 CREATE INDEX IF NOT EXISTS idx_project_profiles_name ON project_profiles(display_name);
                 CREATE TABLE IF NOT EXISTS api_sources (
                   id TEXT PRIMARY KEY,
                   project_profile_id TEXT,
                   provider TEXT NOT NULL DEFAULT 'apifox',
                   external_project_id TEXT NOT NULL UNIQUE,
                   apifox_project_name TEXT NOT NULL DEFAULT '',
                   document_title TEXT NOT NULL DEFAULT '',
                   openapi_version TEXT NOT NULL DEFAULT '',
                   sync_status TEXT NOT NULL DEFAULT 'never',
                   endpoint_count INTEGER NOT NULL DEFAULT 0,
                   content_hash TEXT NOT NULL DEFAULT '',
                   openapi_document_json TEXT NOT NULL DEFAULT '{}',
                   request_base_url TEXT NOT NULL DEFAULT '',
                   request_token_header TEXT NOT NULL DEFAULT 'Authorization',
                   code_client TEXT NOT NULL DEFAULT 'request',
                   code_function_prefix TEXT NOT NULL DEFAULT '_',
                   code_import_path TEXT NOT NULL DEFAULT '',
                   code_include_import INTEGER NOT NULL DEFAULT 0,
                   code_typescript INTEGER NOT NULL DEFAULT 0,
                   last_synced_at TEXT,
                   last_error TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   FOREIGN KEY(project_profile_id) REFERENCES project_profiles(id) ON DELETE SET NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_api_sources_status ON api_sources(sync_status,updated_at DESC);
                 CREATE TABLE IF NOT EXISTS api_tag_exports (
                   source_id TEXT NOT NULL,
                   tag_path TEXT NOT NULL,
                   openapi_url TEXT NOT NULL,
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   PRIMARY KEY(source_id,tag_path),
                   FOREIGN KEY(source_id) REFERENCES api_sources(id) ON DELETE CASCADE
                 );
                 CREATE TABLE IF NOT EXISTS work_inbox_items (
                   id TEXT PRIMARY KEY,
                   source_type TEXT NOT NULL,
                   source_id TEXT NOT NULL,
                   project TEXT NOT NULL DEFAULT '未归类项目',
                   title TEXT NOT NULL,
                   summary TEXT NOT NULL DEFAULT '',
                   detail TEXT NOT NULL DEFAULT '',
                   route TEXT NOT NULL DEFAULT '/',
                   priority TEXT NOT NULL DEFAULT 'normal',
                   workflow_status TEXT NOT NULL DEFAULT 'needs_decision',
                   source_status TEXT NOT NULL DEFAULT '',
                   source_revision TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   UNIQUE(source_type,source_id)
                 );
                 CREATE INDEX IF NOT EXISTS idx_work_inbox_status ON work_inbox_items(workflow_status,priority,updated_at);
                 CREATE INDEX IF NOT EXISTS idx_work_inbox_source ON work_inbox_items(source_type,source_id);
                 CREATE TABLE IF NOT EXISTS inbox_task_links (
                   inbox_id TEXT PRIMARY KEY,
                   task_id TEXT NOT NULL,
                   source_revision TEXT NOT NULL DEFAULT '',
                   task_status TEXT NOT NULL,
                   FOREIGN KEY(inbox_id) REFERENCES work_inbox_items(id) ON DELETE CASCADE,
                   FOREIGN KEY(task_id) REFERENCES tasks(id) ON DELETE CASCADE
                 );
                 CREATE TABLE IF NOT EXISTS quick_captures (
                   id TEXT PRIMARY KEY,
                   kind TEXT NOT NULL DEFAULT 'note',
                   content TEXT NOT NULL,
                   source_url TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'inbox',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS knowledge_versions (
                   id TEXT PRIMARY KEY,
                   knowledge_id TEXT NOT NULL,
                   version_number INTEGER NOT NULL,
                   title TEXT NOT NULL,
                   content TEXT NOT NULL,
                   tags TEXT NOT NULL DEFAULT '',
                   change_source TEXT NOT NULL DEFAULT 'manual',
                   created_at TEXT NOT NULL,
                   FOREIGN KEY(knowledge_id) REFERENCES knowledge_items(id) ON DELETE CASCADE,
                   UNIQUE(knowledge_id,version_number)
                 );
                 CREATE INDEX IF NOT EXISTS idx_knowledge_versions_item ON knowledge_versions(knowledge_id,version_number DESC);
                 CREATE TABLE IF NOT EXISTS knowledge_codex_jobs (
                   id TEXT PRIMARY KEY,
                   knowledge_id TEXT NOT NULL,
                   repository_path TEXT NOT NULL,
                   instruction TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'running',
                   thread_id TEXT,
                   output TEXT NOT NULL DEFAULT '',
                   error_message TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   FOREIGN KEY(knowledge_id) REFERENCES knowledge_items(id) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_knowledge_codex_jobs_item ON knowledge_codex_jobs(knowledge_id,created_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_quick_captures_status ON quick_captures(status,created_at);
                 CREATE TABLE IF NOT EXISTS daily_checkins (
                   date TEXT PRIMARY KEY,
                   energy INTEGER,
                   mood TEXT NOT NULL DEFAULT '',
                   exercise_minutes INTEGER NOT NULL DEFAULT 0,
                   note TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS email_deliveries (
                   notification_id TEXT PRIMARY KEY,
                   status TEXT NOT NULL,
                   attempts INTEGER NOT NULL DEFAULT 0,
                   next_attempt_at TEXT,
                   sent_at TEXT,
                   last_error TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   FOREIGN KEY(notification_id) REFERENCES notifications(id) ON DELETE CASCADE
                 );
                 CREATE INDEX IF NOT EXISTS idx_email_deliveries_due ON email_deliveries(status,next_attempt_at);
                  CREATE TABLE IF NOT EXISTS tapd_projects (
                    workspace_id TEXT PRIMARY KEY,
                    workspace_name TEXT NOT NULL,
                    owner TEXT NOT NULL DEFAULT '',
                    enabled INTEGER NOT NULL DEFAULT 1,
                    sort_order INTEGER NOT NULL DEFAULT 0,
                    repository_path TEXT NOT NULL DEFAULT '',
                    auto_enabled INTEGER NOT NULL DEFAULT 0,
                    auto_execute INTEGER NOT NULL DEFAULT 1,
                    trigger_statuses TEXT NOT NULL DEFAULT 'new,reopened',
                    completion_status TEXT NOT NULL DEFAULT '已解决',
                    last_synced_at TEXT,
                    last_error TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                  );
                  CREATE INDEX IF NOT EXISTS idx_tapd_projects_enabled ON tapd_projects(enabled,updated_at DESC);
                  CREATE TABLE IF NOT EXISTS tapd_work_items (
                    item_key TEXT PRIMARY KEY,
                    id TEXT NOT NULL,
                    workspace_id TEXT NOT NULL,
                    item_type TEXT NOT NULL,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    status TEXT NOT NULL DEFAULT '',
                    status_label TEXT NOT NULL DEFAULT '',
                    priority TEXT NOT NULL DEFAULT '',
                    owner TEXT NOT NULL DEFAULT '',
                    creator TEXT NOT NULL DEFAULT '',
                    iteration_id TEXT NOT NULL DEFAULT '',
                    begin_date TEXT NOT NULL DEFAULT '',
                    due_date TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL DEFAULT '',
                    modified_at TEXT NOT NULL DEFAULT '',
                    source_url TEXT NOT NULL DEFAULT '',
                    synced_at TEXT NOT NULL,
                    automation_version TEXT NOT NULL DEFAULT '',
                    UNIQUE(workspace_id,id)
                  );
                  CREATE INDEX IF NOT EXISTS idx_tapd_items_type_status ON tapd_work_items(item_type,status);
                  CREATE TABLE IF NOT EXISTS tapd_codex_jobs (
                    id TEXT PRIMARY KEY,
                    item_key TEXT NOT NULL,
                    item_id TEXT NOT NULL,
                    workspace_id TEXT NOT NULL,
                    repository_path TEXT NOT NULL,
                    status TEXT NOT NULL DEFAULT 'running',
                    thread_id TEXT,
                    output TEXT NOT NULL DEFAULT '',
                    error_message TEXT NOT NULL DEFAULT '',
                    baseline_head TEXT NOT NULL DEFAULT '',
                    baseline_worktree TEXT NOT NULL DEFAULT '',
                    result_head TEXT NOT NULL DEFAULT '',
                    changed_files TEXT NOT NULL DEFAULT '',
                    test_summary TEXT NOT NULL DEFAULT '',
                    review_status TEXT NOT NULL DEFAULT 'pending',
                    review_note TEXT NOT NULL DEFAULT '',
                    reviewed_at TEXT,
                    trigger_source TEXT NOT NULL DEFAULT 'manual',
                    source_modified_at TEXT NOT NULL DEFAULT '',
                    trigger_reason TEXT NOT NULL DEFAULT '',
                    execution_mode TEXT NOT NULL DEFAULT 'manual',
                    execution_block_reason TEXT NOT NULL DEFAULT '',
                    started_at TEXT,
                    completed_at TEXT,
                    test_required INTEGER NOT NULL DEFAULT 0,
                    process_report_path TEXT NOT NULL DEFAULT '',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    FOREIGN KEY(item_key) REFERENCES tapd_work_items(item_key) ON DELETE CASCADE
                  );
                  CREATE INDEX IF NOT EXISTS idx_tapd_codex_jobs_item ON tapd_codex_jobs(item_key,created_at);",
            )
            .map_err(|error| error.to_string())?;
        connection
            .execute_batch(API_ENDPOINTS_SCHEMA)
            .map_err(|e| e.to_string())?;
        migrate_api_sources_shared_external_project_id(&connection)?;
        for migration in [
            "ALTER TABLE tasks ADD COLUMN start_date TEXT",
            "ALTER TABLE tasks ADD COLUMN end_date TEXT",
            "ALTER TABLE tasks ADD COLUMN progress INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE knowledge_items ADD COLUMN tags TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE token_events ADD COLUMN model TEXT",
            "ALTER TABLE reports ADD COLUMN project TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE conversations ADD COLUMN context_used_tokens INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE conversations ADD COLUMN context_window INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE conversations ADD COLUMN source_size INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE conversations ADD COLUMN source_modified_ns INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE conversations ADD COLUMN archived INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE conversations ADD COLUMN project_override TEXT",
            "ALTER TABLE git_repositories ADD COLUMN user_name TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE git_repositories ADD COLUMN user_email TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE git_commits ADD COLUMN author_name TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE git_commits ADD COLUMN author_email TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE tasks ADD COLUMN source_id TEXT",
            "ALTER TABLE content_ideas ADD COLUMN content_type TEXT NOT NULL DEFAULT 'tech'",
            "ALTER TABLE notifications ADD COLUMN output TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE video_jobs ADD COLUMN content_idea_id TEXT",
            "ALTER TABLE video_jobs ADD COLUMN skill_name TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE video_jobs ADD COLUMN codex_thread_id TEXT",
            "ALTER TABLE video_jobs ADD COLUMN codex_output TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE video_jobs ADD COLUMN cli_log_path TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE video_jobs ADD COLUMN started_at TEXT",
            "ALTER TABLE video_jobs ADD COLUMN completed_at TEXT",
            "ALTER TABLE video_jobs ADD COLUMN progress_percent INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE video_jobs ADD COLUMN progress_message TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE video_jobs ADD COLUMN last_progress_at TEXT",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN baseline_head TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN baseline_worktree TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN result_head TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN changed_files TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN test_summary TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN review_status TEXT NOT NULL DEFAULT 'pending'",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN review_note TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN reviewed_at TEXT",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN trigger_source TEXT NOT NULL DEFAULT 'manual'",
            "ALTER TABLE tapd_codex_jobs ADD COLUMN process_report_path TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE notifications ADD COLUMN review_status TEXT NOT NULL DEFAULT 'pending'",
            "ALTER TABLE notifications ADD COLUMN review_note TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE notifications ADD COLUMN reviewed_at TEXT",
            "ALTER TABLE repository_assets ADD COLUMN is_pinned INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE repository_assets ADD COLUMN is_hidden INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE repository_assets ADD COLUMN changed_file_count INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE repository_assets ADD COLUMN ahead_count INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE repository_assets ADD COLUMN behind_count INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE tapd_projects ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE tapd_projects ADD COLUMN completion_status TEXT NOT NULL DEFAULT '已解决'",
            "ALTER TABLE test_runs ADD COLUMN project_path TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE test_runs ADD COLUMN selected_scenarios TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE test_runs ADD COLUMN scenario_results TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE test_runs ADD COLUMN artifacts TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE test_runs ADD COLUMN total_count INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE test_runs ADD COLUMN passed_count INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE test_runs ADD COLUMN failed_count INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE test_runs ADD COLUMN skipped_count INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE test_runs ADD COLUMN duration_ms INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE test_runs ADD COLUMN exit_code INTEGER",
            "ALTER TABLE test_runs ADD COLUMN environment_summary TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE test_runs ADD COLUMN cleanup_status TEXT NOT NULL DEFAULT 'not-applicable'",
            "ALTER TABLE commit_plans ADD COLUMN grouping_mode TEXT NOT NULL DEFAULT 'single'",
            "ALTER TABLE commit_plans ADD COLUMN generator TEXT NOT NULL DEFAULT 'rules'",
            "ALTER TABLE commit_plans ADD COLUMN model TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE commit_plans ADD COLUMN generation_warning TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE commit_plans ADD COLUMN excluded_files_json TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE api_sources ADD COLUMN request_base_url TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE api_sources ADD COLUMN request_token_header TEXT NOT NULL DEFAULT 'Authorization'",
            "ALTER TABLE api_sources ADD COLUMN apifox_project_name TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE api_sources ADD COLUMN openapi_document_json TEXT NOT NULL DEFAULT '{}'",
            "ALTER TABLE api_sources ADD COLUMN code_client TEXT NOT NULL DEFAULT 'request'",
            "ALTER TABLE api_sources ADD COLUMN code_function_prefix TEXT NOT NULL DEFAULT '_'",
            "ALTER TABLE api_sources ADD COLUMN code_import_path TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE api_sources ADD COLUMN code_include_import INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE api_sources ADD COLUMN code_typescript INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE api_endpoints ADD COLUMN is_favorite INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE jenkins_publish_records ADD COLUMN changes_json TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE jenkins_publish_records ADD COLUMN image_version TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE reports ADD COLUMN ai_summary TEXT NOT NULL DEFAULT ''",
        ] {
            add_column_if_missing(&connection, migration)?;
        }
        migrate_api_sources_to_apifox_projects(&connection)?;
        migrate_module_endpoints(&connection)?;
        // 旧缓存可能包含认证信息。仅清理工作台显示副本，保留原仓库配置及迁移前备份。
        if schema_version(&connection)?.unwrap_or_default() < 52 {
            let mut statement=connection.prepare("SELECT path,remote_url FROM repository_assets WHERE remote_url LIKE '%@%' OR instr(remote_url,'?')>0 OR instr(remote_url,'#')>0").map_err(|e|e.to_string())?;
            let rows = statement
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            for (path, remote) in rows {
                let public = crate::git::public_remote(&remote);
                if public != remote {
                    connection
                        .execute(
                            "UPDATE repository_assets SET remote_url=?2 WHERE path=?1",
                            params![path, public],
                        )
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        crate::project_identity::migrate_renamed_project_profiles(&connection)?;
        connection
            .execute(
                "CREATE INDEX IF NOT EXISTS idx_test_runs_project_menu ON test_runs(project_path,menu_id,started_at DESC)",
                [],
            )
            .map_err(|error| error.to_string())?;
        migrate_tapd_composite_keys(&connection)?;
        connection
            .execute_batch(include_str!("workspace_v3.sql"))
            .map_err(|e| e.to_string())?;
        crate::apifox::catalog::index_legacy_fields(&connection)?;
        crate::codex::upgrade_token_usage(&connection)?;
        connection
            .execute(
                "UPDATE tasks SET source='conversation' WHERE source='ai'",
                [],
            )
            .map_err(|error| error.to_string())?;
        connection
            .execute(
                "INSERT INTO app_meta(key,value) VALUES('work_session_gap_minutes','45')
                 ON CONFLICT(key) DO NOTHING",
                [],
            )
            .map_err(|error| error.to_string())?;
        connection
            .execute(
                "INSERT INTO app_meta(key,value) VALUES('codex_notifications_started_at',?1)
                 ON CONFLICT(key) DO NOTHING",
                [chrono::Utc::now().to_rfc3339()],
            )
            .map_err(|error| error.to_string())?;
        for (key, value) in [
            ("codex_email_enabled", "0"),
            ("codex_email_enabled_at", ""),
            ("codex_email_config_status", "unconfigured"),
            ("codex_email_last_error", ""),
            ("tapd_automation_paused", "0"),
        ] {
            connection
                .execute(
                    "INSERT INTO app_meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO NOTHING",
                    [key, value],
                )
                .map_err(|error| error.to_string())?;
        }
        if !had_tapd_projects {
            // 仅迁移确有使用证据的旧版单项目配置；空库不能凭本机凭据自动接入真实项目。
            let now = chrono::Utc::now().to_rfc3339();
            connection.execute(
                "INSERT INTO tapd_projects(workspace_id,workspace_name,owner,enabled,sort_order,repository_path,auto_enabled,auto_execute,trigger_statuses,completion_status,last_synced_at,last_error,created_at,updated_at)
                 SELECT '37583308','安全生产管理',
                   COALESCE(NULLIF((SELECT value FROM app_meta WHERE key='tapd_owner'),''),'刘子世康'),
                   1,0,
                   COALESCE((SELECT value FROM app_meta WHERE key='tapd_auto_fix_repository_path'),''),
                   CASE WHEN LOWER(COALESCE((SELECT value FROM app_meta WHERE key='tapd_auto_fix_enabled'),'')) IN ('true','1','yes','on') THEN 1 ELSE 0 END,
                   1,'new,reopened','已解决',
                   (SELECT value FROM app_meta WHERE key='tapd_last_synced_at'),'',?1,?1
                 WHERE EXISTS(SELECT 1 FROM app_meta WHERE key IN ('tapd_owner','tapd_auto_fix_repository_path','tapd_last_synced_at') AND TRIM(value)<>'')
                    OR EXISTS(SELECT 1 FROM app_meta WHERE key='tapd_auto_fix_enabled' AND LOWER(TRIM(value)) IN ('true','1','yes','on'))
                    OR EXISTS(SELECT 1 FROM tapd_work_items WHERE workspace_id='37583308')
                 ON CONFLICT(workspace_id) DO NOTHING",
                [&now],
            )
            .map_err(|error| error.to_string())?;
        }
        connection
            .execute(
                "INSERT INTO app_meta(key,value) VALUES('schema_version',?1)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                [SCHEMA_VERSION.to_string()],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

pub fn ensure_parent(path: &Path) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "数据库路径缺少父目录".to_string())?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn database_health(state: tauri::State<'_, DatabaseState>) -> Result<DatabaseHealth, String> {
    Ok(DatabaseHealth {
        path: state.path.display().to_string(),
        schema_version: SCHEMA_VERSION,
    })
}

#[tauri::command]
pub fn list_tasks(state: tauri::State<'_, DatabaseState>) -> Result<Vec<WorkTask>, String> {
    let connection = state.connect()?;
    let mut statement = connection
        .prepare("SELECT id,title,project,scope,status,priority,planned_date,week_start,start_date,end_date,progress,note,source,source_id,created_at,updated_at,completed_at FROM tasks ORDER BY created_at DESC")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(WorkTask {
                id: row.get(0)?,
                title: row.get(1)?,
                project: row.get(2)?,
                scope: row.get(3)?,
                status: row.get(4)?,
                priority: row.get(5)?,
                planned_date: row.get(6)?,
                week_start: row.get(7)?,
                start_date: row.get(8)?,
                end_date: row.get(9)?,
                progress: row.get(10)?,
                note: row.get(11)?,
                source: row.get(12)?,
                source_id: row.get(13)?,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
                completed_at: row.get(16)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn save_task(state: tauri::State<'_, DatabaseState>, task: WorkTask) -> Result<(), String> {
    let connection = state.connect()?;
    connection.execute(
        "INSERT INTO tasks(id,title,project,scope,status,priority,planned_date,week_start,start_date,end_date,progress,note,source,source_id,created_at,updated_at,completed_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
         ON CONFLICT(id) DO UPDATE SET title=excluded.title,project=excluded.project,scope=excluded.scope,status=excluded.status,priority=excluded.priority,planned_date=excluded.planned_date,week_start=excluded.week_start,start_date=excluded.start_date,end_date=excluded.end_date,progress=excluded.progress,note=excluded.note,source=excluded.source,source_id=excluded.source_id,updated_at=excluded.updated_at,completed_at=excluded.completed_at",
        params![task.id,task.title,task.project,task.scope,task.status,task.priority,task.planned_date,task.week_start,task.start_date,task.end_date,task.progress,task.note,task.source,task.source_id,task.created_at,task.updated_at,task.completed_at],
    ).map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_task(state: tauri::State<'_, DatabaseState>, id: String) -> Result<(), String> {
    state
        .connect()?
        .execute("DELETE FROM tasks WHERE id=?1", [id])
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn token_summary(
    state: tauri::State<'_, DatabaseState>,
    project: Option<String>,
) -> Result<TokenSummary, String> {
    let database = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = database.connect()?;
        token_summary_for(&db, project.as_deref().unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn token_summary_for(
    connection: &Connection,
    project: &str,
) -> Result<TokenSummary, String> {
    crate::project_identity::register_project_lookup(connection)?;
    connection.query_row(
        "WITH scoped AS MATERIALIZED (SELECT id,archived,input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,total_tokens
            FROM conversations WHERE ?1='' OR workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd))=?1),
        amounts AS (SELECT conversation_id,SUM(input_delta) i,SUM(cached_delta) c,SUM(output_delta) o,SUM(reasoning_delta) r,SUM(total_delta) t,
                   SUM(is_reset) resets,SUM(CASE WHEN date(event_time,'localtime') IS NULL THEN total_delta ELSE 0 END) undated
                FROM token_deltas WHERE conversation_id IN (SELECT id FROM scoped) GROUP BY conversation_id),
        checked AS (SELECT s.*,a.*,
                   CASE WHEN a.t IS NULL AND s.total_tokens>0 AND NOT EXISTS(
                       SELECT 1 FROM token_events WHERE conversation_id=s.id AND total_tokens>0) THEN 1 ELSE 0 END AS unverified
                FROM scoped s LEFT JOIN amounts a ON s.id=a.conversation_id)
         SELECT COUNT(*),(SELECT COUNT(*) FROM conversation_messages WHERE conversation_id IN (SELECT id FROM scoped)),
            (SELECT COUNT(DISTINCT date(event_time,'localtime')) FROM token_deltas WHERE conversation_id IN (SELECT id FROM scoped)),
            COALESCE(SUM(input_tokens),0),COALESCE(SUM(cached_input_tokens),0),COALESCE(SUM(output_tokens),0),
            COALESCE(SUM(reasoning_output_tokens),0),COALESCE(SUM(total_tokens),0),COALESCE(SUM(archived),0),
            COALESCE(SUM(resets),0),COALESCE(SUM(undated),0),COALESCE(SUM(total_tokens=0 AND t IS NULL),0),
            COALESCE(SUM(unverified=0 AND (input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,total_tokens)<>
                (COALESCE(i,0),COALESCE(c,0),COALESCE(o,0),COALESCE(r,0),COALESCE(t,0))),0),
            COALESCE(SUM(total_tokens*unverified),0) FROM checked",
        [project],
        |row| Ok(TokenSummary { conversation_count: row.get(0)?, message_count: row.get(1)?, active_days: row.get(2)?, input_tokens: row.get(3)?, cached_input_tokens: row.get(4)?, output_tokens: row.get(5)?, reasoning_output_tokens: row.get(6)?, total_tokens: row.get(7)?,archived_count:row.get(8)?,reset_count:row.get(9)?,undated_tokens:row.get(10)?,missing_usage:row.get(11)?,mismatch_count:row.get(12)?,unverified_tokens:row.get(13)? }),
    ).map_err(|error| error.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenAnalysis {
    summary: TokenSummary,
    conversations: Vec<ConversationMetric>,
    trend: Vec<TokenTrendPoint>,
    projects: Vec<ProjectTokenMetric>,
    models: Vec<ModelTokenMetric>,
}

fn analysis_for(connection: &Connection, project: Option<String>) -> Result<TokenAnalysis, String> {
    // 同一次刷新使用一个只读快照，避免后台扫描夹在趋势与汇总查询之间。
    let tx = connection
        .unchecked_transaction()
        .map_err(|e| e.to_string())?;
    let data = TokenAnalysis {
        summary: token_summary_for(&tx, project.as_deref().unwrap_or_default())?,
        conversations: conversation_rows(&tx, Some(10), None, project.clone())?,
        trend: trend_rows(&tx, Some(0), project.clone())?,
        projects: project_rows(&tx)?,
        models: model_rows(&tx, project)?,
    };
    tx.commit().map_err(|e| e.to_string())?;
    Ok(data)
}

#[tauri::command]
pub async fn token_analysis(
    state: tauri::State<'_, DatabaseState>,
    project: Option<String>,
    sync_profiles: Option<bool>,
) -> Result<TokenAnalysis, String> {
    let database = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if sync_profiles.unwrap_or(false) {
            crate::project_identity::sync_project_profiles_for_state(&database)?;
        }
        let db = database.connect()?;
        analysis_for(&db, project)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_conversation_metrics(
    state: tauri::State<'_, DatabaseState>,
    limit: Option<i64>,
    conversation_id: Option<String>,
    project: Option<String>,
) -> Result<Vec<ConversationMetric>, String> {
    let database = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = database.connect()?;
        crate::project_identity::register_project_lookup(&db)?;
        conversation_rows(&db, limit, conversation_id, project)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn conversation_rows(
    connection: &Connection,
    limit: Option<i64>,
    conversation_id: Option<String>,
    project: Option<String>,
) -> Result<Vec<ConversationMetric>, String> {
    let mut statement = connection.prepare(
        "SELECT id,title,cwd,workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd)) AS canonical,model,updated_at,input_tokens,cached_input_tokens,output_tokens,reasoning_output_tokens,total_tokens,context_used_tokens,context_window,archived FROM conversations WHERE (?2 IS NULL OR id=?2) AND (?3='' OR canonical=?3) ORDER BY total_tokens DESC,updated_at DESC,id LIMIT ?1"
    ).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(
            params![
                limit.unwrap_or(50).clamp(1, 1000),
                conversation_id,
                project.unwrap_or_default()
            ],
            |row| {
                Ok(ConversationMetric {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    cwd: row.get(2)?,
                    project: row.get(3)?,
                    model: row.get(4)?,
                    updated_at: row.get(5)?,
                    input_tokens: row.get(6)?,
                    cached_input_tokens: row.get(7)?,
                    output_tokens: row.get(8)?,
                    reasoning_output_tokens: row.get(9)?,
                    total_tokens: row.get(10)?,
                    context_used_tokens: row.get(11)?,
                    context_window: row.get(12)?,
                    archived: row.get::<_, i64>(13)? != 0,
                })
            },
        )
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "camelCase")]
pub fn set_conversation_project(
    state: tauri::State<'_, DatabaseState>,
    id: String,
    project: Option<String>,
) -> Result<(), String> {
    let value = project
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    state
        .connect()?
        .execute(
            "UPDATE conversations SET project_override=?1 WHERE id=?2",
            params![value, id],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn token_trend(
    state: tauri::State<'_, DatabaseState>,
    days: Option<i64>,
    project: Option<String>,
) -> Result<Vec<TokenTrendPoint>, String> {
    let database = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = database.connect()?;
        crate::project_identity::register_project_lookup(&db)?;
        trend_rows(&db, days, project)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn trend_rows(
    connection: &Connection,
    days: Option<i64>,
    project: Option<String>,
) -> Result<Vec<TokenTrendPoint>, String> {
    let mut statement = connection.prepare(
        "SELECT date(event_time,'localtime'),SUM(input_delta),SUM(cached_delta),SUM(output_delta),SUM(reasoning_delta),SUM(total_delta)
         FROM token_deltas WHERE date(event_time,'localtime') IS NOT NULL
         AND (?2='' OR conversation_id IN (SELECT id FROM conversations WHERE workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd))=?2)) GROUP BY 1 ORDER BY 1 DESC LIMIT ?1",
    ).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(
            params![
                match days.unwrap_or(14) {
                    value if value <= 0 => -1,
                    value => value.clamp(1, 3650),
                },
                project.unwrap_or_default()
            ],
            |row| {
                Ok(TokenTrendPoint {
                    date: row.get(0)?,
                    input_tokens: row.get(1)?,
                    cached_input_tokens: row.get(2)?,
                    output_tokens: row.get(3)?,
                    reasoning_output_tokens: row.get(4)?,
                    total_tokens: row.get(5)?,
                })
            },
        )
        .map_err(|error| error.to_string())?;
    let mut points = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    points.reverse();
    Ok(points)
}

#[tauri::command]
pub async fn project_token_metrics(
    state: tauri::State<'_, DatabaseState>,
) -> Result<Vec<ProjectTokenMetric>, String> {
    let database = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::project_identity::sync_project_profiles_for_state(&database)?;
        let db = database.connect()?;
        crate::project_identity::register_project_lookup(&db)?;
        project_rows(&db)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn project_rows(connection: &Connection) -> Result<Vec<ProjectTokenMetric>, String> {
    let mut statement = connection.prepare(
        "SELECT workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd)) AS project,
            COUNT(*),SUM(input_tokens),SUM(cached_input_tokens),SUM(output_tokens),SUM(reasoning_output_tokens),SUM(total_tokens)
         FROM conversations GROUP BY 1 ORDER BY SUM(total_tokens) DESC,project",
    ).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(ProjectTokenMetric {
                project: row.get(0)?,
                conversation_count: row.get(1)?,
                input_tokens: row.get(2)?,
                cached_input_tokens: row.get(3)?,
                output_tokens: row.get(4)?,
                reasoning_output_tokens: row.get(5)?,
                total_tokens: row.get(6)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn model_token_metrics(
    state: tauri::State<'_, DatabaseState>,
    project: Option<String>,
) -> Result<Vec<ModelTokenMetric>, String> {
    let database = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = database.connect()?;
        crate::project_identity::register_project_lookup(&db)?;
        model_rows(&db, project)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn model_rows(
    connection: &Connection,
    project: Option<String>,
) -> Result<Vec<ModelTokenMetric>, String> {
    let mut statement = connection.prepare(
        "WITH contributions AS (
            SELECT c.id,COALESCE(NULLIF(t.model,''),NULLIF(c.model,''),'未知模型') label,
              COALESCE(d.input_delta,c.input_tokens) i,COALESCE(d.cached_delta,c.cached_input_tokens) cached,
              COALESCE(d.output_delta,c.output_tokens) o,COALESCE(d.reasoning_delta,c.reasoning_output_tokens) r,
              COALESCE(d.total_delta,c.total_tokens) total
            FROM conversations c LEFT JOIN token_deltas d ON d.conversation_id=c.id LEFT JOIN token_events t ON t.id=d.event_id
            WHERE ?1='' OR workspace_project(COALESCE(NULLIF(c.project_override,''),c.cwd),COALESCE(NULLIF(c.project_override,''),c.cwd))=?1
        ) SELECT label,COUNT(DISTINCT id),SUM(i),SUM(cached),SUM(o),SUM(r),SUM(total)
          FROM contributions GROUP BY label ORDER BY SUM(total) DESC,label",
    ).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([project.unwrap_or_default()], |row| {
            Ok(ModelTokenMetric {
                model: row.get(0)?,
                conversation_count: row.get(1)?,
                input_tokens: row.get(2)?,
                cached_input_tokens: row.get(3)?,
                output_tokens: row.get(4)?,
                reasoning_output_tokens: row.get(5)?,
                total_tokens: row.get(6)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub(crate) fn internal_route(path: &str, query: &[(&str, &str)]) -> String {
    // 仅用 URL 编码器生成站内链接，避免项目名、路径中的 &、# 等字符改变筛选条件。
    let mut url = reqwest::Url::parse("https://localhost/").expect("固定站内 URL");
    url.query_pairs_mut().extend_pairs(query);
    format!("{path}?{}", url.query().unwrap_or_default())
}

#[tauri::command]
pub async fn search_workspace(
    state: tauri::State<'_, DatabaseState>,
    query: String,
    kind: Option<String>,
    offset: Option<u32>,
) -> Result<Vec<WorkspaceSearchResult>, String> {
    let db = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let connection = db.connect()?;
        search_rows(
            &connection,
            &query,
            kind.as_deref().unwrap_or_default(),
            offset.unwrap_or_default(),
        )
    })
    .await
    .map_err(|cause| cause.to_string())?
}

pub(crate) fn search_rows(
    db: &Connection,
    query: &str,
    kind: &str,
    offset: u32,
) -> Result<Vec<WorkspaceSearchResult>, String> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let words = serde_json::json!(query.split_whitespace().collect::<Vec<_>>()).to_string();
    // 只投影列表显示信息。以字面量搜索，路径中的反斜线、% 和 _ 不再改变匹配范围。
    let mut stmt=db.prepare(
        "WITH records(kind,id,title,subtitle,stamp,body,extra,target) AS (
          SELECT '任务',id,title,project,updated_at,note,'',id FROM tasks
          UNION ALL SELECT 'Codex 对话',id,COALESCE(NULLIF(title,''),'未命名会话'),
            COALESCE(NULLIF(project_override,''),NULLIF(cwd,''),'未归类项目') || CASE WHEN archived=1 THEN ' · 归档' ELSE '' END,
            COALESCE(updated_at,started_at,''),cwd,'',id FROM conversations
          UNION ALL SELECT '报告',id,title,CASE WHEN project<>'' THEN project||' · ' ELSE '' END || report_type || ' · ' || period_start,period_start,
            content_markdown || ' ' || COALESCE(ai_summary,''),'',id FROM reports
          UNION ALL SELECT '知识',id,title,COALESCE(project,'未归类项目'),updated_at,content || ' ' || COALESCE(tags,''),'',id FROM knowledge_items
          UNION ALL SELECT '内容',id,title,category || ' · ' || CASE status WHEN 'selected' THEN '已选择' WHEN 'rejected' THEN '已淘汰' WHEN 'published' THEN '已发布' ELSE '候选' END,
            idea_date,hook || ' ' || script,content_type,id FROM content_ideas
          UNION ALL SELECT '接口',e.id,e.title,upper(e.method) || ' ' || e.path || ' · ' ||
            COALESCE(NULLIF(s.apifox_project_name,''),NULLIF(s.document_title,''),'Apifox ' || s.external_project_id)
            || CASE WHEN e.remote_id<>'' THEN ' · #' || e.remote_id ELSE '' END,
            e.updated_at,e.search_text,'',e.id FROM api_endpoints e JOIN api_sources s ON s.id=e.source_id
          UNION ALL SELECT '接口',s.id||':issue:'||(j.value->>'$.id'),j.value->>'$.label',
            s.apifox_project_name||' · 详情待补全 #'||(j.value->>'$.id'),c.checked_at,COALESCE(j.value->>'$.fieldNames',''),s.id,j.value->>'$.id'
            FROM api_sync_results c JOIN api_sources s ON s.id=c.source_id,
            json_each(CASE WHEN json_valid(c.summary_json) THEN c.summary_json ELSE '{}' END,'$.failed') j
            WHERE s.sync_status IN ('partial','stale','error') AND (j.value->>'$.id') IS NOT NULL
          UNION ALL SELECT '项目',path,name,path,updated_at,category || ' ' || purpose || ' ' || technology_stack || ' ' || main_modules,'',path FROM repository_assets WHERE is_hidden=0
          UNION ALL SELECT '缺陷',t.item_key,t.title,p.workspace_name || ' · ' || t.id || ' · ' || t.status_label,
            COALESCE(NULLIF(t.modified_at,''),t.synced_at),t.description,t.workspace_id,t.id FROM tapd_work_items t
            JOIN tapd_projects p ON p.workspace_id=t.workspace_id WHERE t.item_type='bug'
        )
        SELECT kind,id,COALESCE(title,''),COALESCE(subtitle,''),substr(stamp,1,10),COALESCE(extra,''),target FROM records
        WHERE (?1='' OR kind=?1) AND NOT EXISTS(SELECT 1 FROM json_each(?2) terms
          WHERE instr(lower(COALESCE(title,'') || ' ' || COALESCE(subtitle,'') || ' ' || COALESCE(body,'')),terms.value)=0)
        ORDER BY CASE WHEN lower(title)=?3 THEN 0 WHEN instr(lower(title),?3)=1 THEN 1
          WHEN instr(lower(title),?3)>0 THEN 2 WHEN instr(lower(subtitle),?3)>0 THEN 3 ELSE 4 END,
          stamp DESC,kind,id LIMIT 51 OFFSET ?4"
    ).map_err(|err|err.to_string())?;
    let rows = stmt
        .query_map(params![kind, words, query, offset], |row| {
            let kind: String = row.get(0)?;
            let date: Option<String> = row.get(4)?;
            let extra: String = row.get(5)?;
            let target: String = row.get(6)?;
            let (route, key) = match kind.as_str() {
                "任务" => ("/tasks", "task"),
                "Codex 对话" => ("/tokens", "conversation"),
                "报告" => ("/reports", "report"),
                "知识" => ("/knowledge", "item"),
                "内容" => ("/content", "idea"),
                "接口" if !extra.is_empty() => ("/api-docs", "issue"),
                "项目" => ("/projects", "project"),
                "缺陷" => ("/tapd", "item"),
                _ => ("/api-docs", "endpoint"),
            };
            let mut query = vec![(key, target.as_str())];
            if kind == "缺陷" {
                query.push(("project", &extra));
            }
            if key == "issue" {
                query.push(("source", &extra));
                query.push(("history", "1"));
            }
            if kind == "内容" {
                query.push(("type", &extra));
                query.push(("date", date.as_deref().unwrap_or_default()));
            }
            let route = internal_route(route, &query);
            Ok(WorkspaceSearchResult {
                kind,
                id: row.get(1)?,
                title: row.get(2)?,
                subtitle: row.get(3)?,
                date,
                route,
            })
        })
        .map_err(|err| err.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod migration_tests {
    #[test]
    fn v51_upgrade_protects_reports_and_reindexes_fields_without_touching_saved_ids() {
        let dir = test_directory("upgrade51");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fixture.sqlite3");
        let old = Connection::open(&path).unwrap();
        old.execute_batch("CREATE TABLE app_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            INSERT INTO app_meta VALUES('schema_version','51');
            CREATE TABLE reports(id TEXT PRIMARY KEY,report_type TEXT NOT NULL,period_start TEXT NOT NULL,period_end TEXT NOT NULL,
              title TEXT NOT NULL,content_markdown TEXT NOT NULL,ai_summary TEXT NOT NULL,status TEXT NOT NULL,created_at TEXT NOT NULL,updated_at TEXT NOT NULL);
            INSERT INTO reports VALUES('daily','daily','2026-07-01','2026-07-01','日报','我的正文','手写摘要','draft','then','then');").unwrap();
        let legacy = API_ENDPOINTS_SCHEMA.replace(
            "remote_id TEXT NOT NULL DEFAULT ''",
            "UNIQUE(source_id,module_id,method,path)",
        );
        old.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        old.execute_batch(&legacy).unwrap();
        old.execute("INSERT INTO api_endpoints(id,source_id,module_id,method,path,title,document_json,is_favorite,updated_at)
            VALUES('old','s','10','GET','/abc','我的接口',?1,1,'then')",
            [serde_json::json!({"parameters":[{"name":"testParam","in":"query","example":"not-an-index"}]}).to_string()]).unwrap();
        drop(old);
        // 还原版本 51 的来源记录，保留当时使用的字段和约束。
        let template = DatabaseState::new(dir.join("empty.sqlite3")).unwrap();
        let create: String = template
            .connect()
            .unwrap()
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='api_sources'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let old = Connection::open(&path).unwrap();
        old.execute_batch(&format!("PRAGMA foreign_keys=OFF;{create}; INSERT INTO api_sources(id,external_project_id,created_at,updated_at) VALUES('s','100','t','t');")).unwrap();
        let assets: String = template
            .connect()
            .unwrap()
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='repository_assets'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        old.execute_batch(&format!("{assets}; INSERT INTO repository_assets(path,name,remote_url,last_scanned_at,updated_at) VALUES('demo','项目','https://demo@example.test/repo?key=demo','t','t');")).unwrap();
        drop(old);
        let state = DatabaseState::new(path.clone()).unwrap();
        assert_eq!(backup_files(&dir).len(), 1);
        let db = state.connect().unwrap();
        assert_eq!(schema_version(&db).unwrap(), Some(SCHEMA_VERSION));
        assert_eq!(
            db.query_row(
                "SELECT remote_url FROM repository_assets WHERE path='demo'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "https://example.test/repo"
        );
        let indexed:String=db.query_row("SELECT search_text FROM api_endpoints WHERE id='old' AND is_favorite=1 AND module_id='10' AND remote_id=''",[],|r|r.get(0)).unwrap();
        assert!(indexed.contains("testParam") && !indexed.contains("not-an-index"));
        db.execute_batch("INSERT INTO api_endpoints(id,source_id,module_id,method,path,title,remote_id,updated_at) VALUES('copy','s','10','GET','/abc','另一接口','12','now');
            UPDATE reports SET title='修订' WHERE id='daily';").unwrap();
        assert!(db
            .query_row(
                "SELECT manual FROM report_edits WHERE report_id='daily'",
                [],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
        assert_eq!(
            db.query_row(
                "SELECT content_markdown FROM report_versions WHERE title='日报'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "我的正文"
        );
        drop(db);
        let reopened = DatabaseState::new(path).unwrap();
        assert_eq!(backup_files(&dir).len(), 1);
        assert_eq!(
            reopened
                .connect()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r
                    .get::<_, i64>(
                    0
                ))
                .unwrap(),
            0
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn token_analysis_agrees_across_models_projects_days_and_older_conversations() {
        let dir = test_directory("token-analysis");
        std::fs::create_dir_all(&dir).unwrap();
        let state = DatabaseState::new(dir.join("db.sqlite")).unwrap();
        let db = state.connect().unwrap();
        db.execute_batch("INSERT INTO conversations(id,source_file,imported_at,total_tokens,cwd,project_override,archived)
           VALUES('x','x','','150','temp/one',NULL,0),('y','y','',5,'elsewhere','one',1),('z','z','',73,'temp/two',NULL,0);
           INSERT INTO token_events(conversation_id,event_time,total_tokens,model) VALUES
           ('x','2026-06-10T01:00:00Z',100,'A'),('x',NULL,0,'A'),('x','2026-06-11T01:00:00Z',150,'B'),
           ('y','2026-06-10T01:00:00Z',5,'B'),('z','2026-06-10T01:00:00Z',73,'A');
           INSERT INTO token_deltas SELECT * FROM valid_token_deltas;").unwrap();
        let data = analysis_for(&db, Some("one".into())).unwrap();
        assert_eq!(
            (
                data.summary.total_tokens,
                data.summary.archived_count,
                data.summary.mismatch_count
            ),
            (155, 1, 0)
        );
        assert_eq!(data.conversations.len(), 2);
        assert_eq!(data.trend.iter().map(|d| d.total_tokens).sum::<i64>(), 155);
        assert_eq!(
            data.models
                .iter()
                .map(|d| d.total_tokens)
                .collect::<Vec<_>>(),
            [100, 55]
        );
        assert_eq!(
            data.projects
                .iter()
                .map(|d| d.total_tokens)
                .collect::<Vec<_>>(),
            [155, 73]
        );
        assert_eq!(analysis_for(&db, None).unwrap().summary.total_tokens, 228);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn workspace_search_paginates_literal_terms_and_encodes_navigation() {
        let dir = test_directory("paged-search");
        std::fs::create_dir_all(&dir).unwrap();
        let state = DatabaseState::new(dir.join("db.sqlite")).unwrap();
        let db = state.connect().unwrap();
        db.execute_batch("INSERT INTO api_sources(id,external_project_id,created_at,updated_at) VALUES('s','123','t','t');
          WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<71)
          INSERT INTO api_endpoints(id,source_id,method,path,title,remote_id,search_text,updated_at)
          SELECT 'e'||n,'s','GET','/item','查询'||n,n,'响应 data.userId 用户编号','2026-02-03' FROM seq;
          INSERT INTO repository_assets(path,name,last_scanned_at,updated_at) VALUES('C:\\A#1&B_20%','项目示例','t','t');").unwrap();
        let page = search_rows(&db, "GET 用户编号", "", 0).unwrap();
        let next = search_rows(&db, "GET 用户编号", "接口", 50).unwrap();
        assert_eq!((page.len(), next.len()), (51, 21));
        assert_eq!(page[50].id, next[0].id);
        assert_eq!(search_rows(&db, "查询7", "", 0).unwrap()[0].title, "查询7");
        assert_eq!(
            search_rows(&db, "_20%", "", 0).unwrap()[0].route,
            "/projects?project=C%3A%5CA%231%26B_20%25"
        );
        assert_eq!(search_rows(&db, "用户编号", "项目", 0).unwrap().len(), 0);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn module_endpoint_migration_preserves_cached_rows_and_accepts_overlapping_paths() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "PRAGMA foreign_keys=ON;
            CREATE TABLE api_sources(id TEXT PRIMARY KEY);
            INSERT INTO api_sources VALUES('project');",
        )
        .unwrap();
        let legacy = super::API_ENDPOINTS_SCHEMA
            .replace("module_id TEXT NOT NULL DEFAULT '',", "")
            .replace(
                "remote_id TEXT NOT NULL DEFAULT ''",
                "UNIQUE(source_id,method,path)",
            );
        db.execute_batch(&legacy).unwrap();
        db.execute_batch(
            "INSERT INTO api_endpoints(id,source_id,method,path,title,updated_at,is_favorite)
            VALUES('legacy','project','GET','/items','默认接口','now',1)",
        )
        .unwrap();
        super::migrate_module_endpoints(&db).unwrap();
        db.execute_batch(
            "INSERT INTO api_endpoints(id,source_id,module_id,method,path,title,updated_at)
            VALUES('other','project','2','GET','/items','组态接口','now')",
        )
        .unwrap();
        super::migrate_module_endpoints(&db).unwrap();
        assert_eq!(db.query_row("SELECT is_favorite FROM api_endpoints WHERE id='legacy' AND module_id='' AND title='默认接口'",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        assert_eq!(
            db.query_row("SELECT count(*) FROM api_endpoints", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
            0
        );
    }
    use super::*;

    fn test_directory(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("workbench-{name}-{}", uuid::Uuid::new_v4()))
    }

    fn backup_files(directory: &Path) -> Vec<PathBuf> {
        let backup_directory = directory.join("backups");
        if !backup_directory.exists() {
            return Vec::new();
        }
        std::fs::read_dir(backup_directory)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("sqlite3"))
            .collect()
    }

    #[test]
    fn fresh_databases_have_no_tapd_projects_or_cached_items() {
        let directory = test_directory("empty-tapd");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("workbench.sqlite3");
        for _ in 0..2 {
            let state = DatabaseState::new(path.clone()).unwrap();
            let connection = state.connect().unwrap();
            for table in ["tapd_projects", "tapd_work_items", "tapd_codex_jobs"] {
                assert_eq!(
                    connection
                        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row
                            .get::<_, i64>(0))
                        .unwrap(),
                    0
                );
            }
        }
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn legacy_tapd_configuration_is_migrated_once_and_existing_settings_are_preserved() {
        let directory = test_directory("legacy-tapd-config");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("workbench.sqlite3");
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE app_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            INSERT INTO app_meta VALUES('schema_version','15'),('tapd_owner','匿名负责人'),('tapd_auto_fix_repository_path','X:/anonymous-project'),('tapd_auto_fix_enabled','1'),('tapd_last_synced_at','2026-09-01T00:00:00Z');").unwrap();
        drop(connection);
        let state = DatabaseState::new(path.clone()).unwrap();
        let connection = state.connect().unwrap();
        let migrated: (String, String, i64, String) = connection
            .query_row(
                "SELECT owner,repository_path,auto_enabled,last_synced_at FROM tapd_projects",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            migrated,
            (
                "匿名负责人".into(),
                "X:/anonymous-project".into(),
                1,
                "2026-09-01T00:00:00Z".into()
            )
        );
        connection.execute("UPDATE tapd_projects SET workspace_name='用户修改',owner='新负责人',enabled=0,auto_enabled=0,auto_execute=0", []).unwrap();
        drop(connection);
        drop(state);
        let state = DatabaseState::new(path).unwrap();
        let connection = state.connect().unwrap();
        let preserved: (String, String, i64, i64, i64) = connection
            .query_row(
                "SELECT workspace_name,owner,enabled,auto_enabled,auto_execute FROM tapd_projects",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(preserved, ("用户修改".into(), "新负责人".into(), 0, 0, 0));
        drop(connection);
        drop(state);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn an_existing_empty_tapd_registry_is_not_repopulated_from_legacy_metadata() {
        let directory = test_directory("removed-tapd-projects");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("workbench.sqlite3");
        let state = DatabaseState::new(path.clone()).unwrap();
        state
            .connect()
            .unwrap()
            .execute(
                "INSERT INTO app_meta VALUES('tapd_owner','匿名历史负责人')",
                [],
            )
            .unwrap();
        drop(state);
        let reopened = DatabaseState::new(path).unwrap();
        assert_eq!(
            reopened
                .connect()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM tapd_projects", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        drop(reopened);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn legacy_tapd_data_without_settings_is_still_migrated() {
        let directory = test_directory("legacy-tapd-data");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("workbench.sqlite3");
        let state = DatabaseState::new(path.clone()).unwrap();
        state.connect().unwrap().execute_batch("DROP TABLE tapd_projects;
            UPDATE app_meta SET value='32' WHERE key='schema_version';
            INSERT INTO tapd_work_items(item_key,id,workspace_id,item_type,title,synced_at) VALUES('37583308:anonymous','anonymous','37583308','bug','匿名历史条目','2026-09-01T00:00:00Z');").unwrap();
        drop(state);
        let reopened = DatabaseState::new(path).unwrap();
        let connection = reopened.connect().unwrap();
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM tapd_projects", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM tapd_work_items", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(connection);
        drop(reopened);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn additive_migrations_skip_existing_columns_but_report_real_errors() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch("CREATE TABLE example(id TEXT);")
            .unwrap();
        add_column_if_missing(&connection, "ALTER TABLE example ADD COLUMN note TEXT").unwrap();
        add_column_if_missing(&connection, "ALTER TABLE example ADD COLUMN note TEXT").unwrap();
        assert!(
            add_column_if_missing(&connection, "ALTER TABLE missing ADD COLUMN note TEXT").is_err()
        );
        assert!(add_column_if_missing(
            &connection,
            "ALTER TABLE example ADD COLUMN invalid TEXT UNIQUE"
        )
        .is_err());
    }

    #[test]
    fn failed_initialization_does_not_advance_schema_version() {
        let directory = test_directory("failed-migration");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("workbench.sqlite3");
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE app_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            INSERT INTO app_meta(key,value) VALUES('schema_version','15');
            CREATE TABLE tasks(id TEXT PRIMARY KEY);",
            )
            .unwrap();
        drop(connection);
        assert!(DatabaseState::new(path.clone()).is_err());
        let connection = Connection::open(path).unwrap();
        assert_eq!(schema_version(&connection).unwrap(), Some(15));
        assert_eq!(
            connection
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap(),
            2
        );
        assert_eq!(backup_files(&directory).len(), 1);
        drop(connection);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_future_schema_without_downgrading_metadata() {
        let directory = test_directory("future-schema");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("workbench.sqlite3");
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch("CREATE TABLE app_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);")
            .unwrap();
        connection
            .execute(
                "INSERT INTO app_meta(key,value) VALUES('schema_version',?1)",
                [(SCHEMA_VERSION + 1).to_string()],
            )
            .unwrap();
        drop(connection);
        assert!(DatabaseState::new(path.clone()).is_err());
        let connection = Connection::open(path).unwrap();
        assert_eq!(
            schema_version(&connection).unwrap(),
            Some(SCHEMA_VERSION + 1)
        );
        assert!(backup_files(&directory).is_empty());
        drop(connection);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn restore_gate_timeout_releases_normal_connections() {
        let directory = test_directory("restore-timeout");
        std::fs::create_dir_all(&directory).unwrap();
        let state = DatabaseState::new(directory.join("workbench.sqlite3")).unwrap();
        let held = state.connect().unwrap();
        assert!(state
            .access
            .begin_restore(std::time::Duration::ZERO)
            .is_err());
        assert!(state.connect().is_ok());
        drop(held);
        let gate = state.begin_restore().unwrap();
        assert!(state.connect().is_err());
        drop(gate);
        assert!(state.connect().is_ok());
        drop(state);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn backs_up_existing_database_before_additive_migration() {
        let directory = test_directory("migration-backup");
        std::fs::create_dir_all(&directory).unwrap();
        let database_path = directory.join("workbench.sqlite3");
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO app_meta(key,value) VALUES('schema_version','15');
                 CREATE TABLE preserved_data (value TEXT NOT NULL);
                 INSERT INTO preserved_data(value) VALUES('keep-me');
                 CREATE TABLE test_runs (
                   id TEXT PRIMARY KEY,
                   menu_id TEXT NOT NULL,
                   project TEXT NOT NULL,
                   menu_name TEXT NOT NULL,
                   mode TEXT NOT NULL,
                   status TEXT NOT NULL,
                   started_at TEXT NOT NULL,
                   finished_at TEXT,
                   report_markdown TEXT NOT NULL DEFAULT '',
                   source_report_path TEXT,
                   output_excerpt TEXT NOT NULL DEFAULT '',
                   error_message TEXT NOT NULL DEFAULT ''
                 );",
            )
            .unwrap();
        drop(connection);

        let state = DatabaseState::new(database_path.clone()).unwrap();
        let upgraded = state.connect().unwrap();
        let version: String = upgraded
            .query_row(
                "SELECT value FROM app_meta WHERE key='schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION.to_string());
        let repository_assets_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='repository_assets')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(repository_assets_exists);
        let repository_pin_column_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('repository_assets') WHERE name='is_pinned')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(repository_pin_column_exists);
        let repository_hidden_column_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('repository_assets') WHERE name='is_hidden')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(repository_hidden_column_exists);
        for column in ["changed_file_count", "ahead_count", "behind_count"] {
            let exists: bool = upgraded
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('repository_assets') WHERE name=?1)",
                    [column],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "repository_assets 缺少 {column}");
        }
        let repository_runtime_runs_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='repository_runtime_runs')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(repository_runtime_runs_exists);
        for table in [
            "jenkins_favorite_jobs",
            "jenkins_job_aliases",
            "jenkins_publish_records",
        ] {
            let exists: bool = upgraded
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "数据库升级后缺少 {table}");
        }
        for column in ["changes_json", "image_version"] {
            let exists: bool = upgraded
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('jenkins_publish_records') WHERE name=?1)",
                    [column],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "jenkins_publish_records 缺少 {column}");
        }
        for table in ["api_sources", "api_endpoints", "api_tag_exports"] {
            let exists: bool = upgraded
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "数据库升级后缺少 {table}");
        }
        for (table, column) in [
            ("api_sources", "request_base_url"),
            ("api_sources", "request_token_header"),
            ("api_sources", "apifox_project_name"),
            ("api_sources", "openapi_document_json"),
            ("api_sources", "code_client"),
            ("api_sources", "code_function_prefix"),
            ("api_sources", "code_import_path"),
            ("api_sources", "code_include_import"),
            ("api_sources", "code_typescript"),
            ("api_endpoints", "is_favorite"),
        ] {
            let exists: bool = upgraded
                .query_row(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name=?1)"
                    ),
                    [column],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "{table} 缺少 {column}");
        }
        for column in [
            "grouping_mode",
            "generator",
            "model",
            "generation_warning",
            "excluded_files_json",
        ] {
            let exists: bool = upgraded
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('commit_plans') WHERE name=?1)",
                    [column],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(exists, "commit_plans 缺少 {column}");
        }
        let tapd_sort_column_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tapd_projects') WHERE name='sort_order')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(tapd_sort_column_exists);
        let email_deliveries_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='email_deliveries')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(email_deliveries_exists);
        let test_project_path_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('test_runs') WHERE name='project_path')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(test_project_path_exists);
        let test_project_index_exists: bool = upgraded
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_test_runs_project_menu')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(test_project_index_exists);
        upgraded
            .execute(
                "INSERT INTO notifications(id,kind,title,created_at) VALUES('codex-complete-test','codex_complete','测试完成','2026-08-07T10:00:00Z')",
                [],
            )
            .unwrap();
        let inserted = upgraded
            .execute(
                "INSERT OR IGNORE INTO email_deliveries(notification_id,status,created_at,updated_at) VALUES('codex-complete-test','pending','2026-08-07T10:00:00Z','2026-08-07T10:00:00Z')",
                [],
            )
            .unwrap();
        let duplicate = upgraded
            .execute(
                "INSERT OR IGNORE INTO email_deliveries(notification_id,status,created_at,updated_at) VALUES('codex-complete-test','pending','2026-08-07T10:00:01Z','2026-08-07T10:00:01Z')",
                [],
            )
            .unwrap();
        assert_eq!(inserted, 1);
        assert_eq!(duplicate, 0);
        drop(upgraded);

        let backups = backup_files(&directory);
        assert_eq!(backups.len(), 1);
        let backup = Connection::open(&backups[0]).unwrap();
        let backup_version: String = backup
            .query_row(
                "SELECT value FROM app_meta WHERE key='schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let preserved: String = backup
            .query_row("SELECT value FROM preserved_data", [], |row| row.get(0))
            .unwrap();
        assert_eq!(backup_version, "15");
        assert_eq!(preserved, "keep-me");
        drop(backup);

        DatabaseState::new(database_path).unwrap();
        assert_eq!(backup_files(&directory).len(), 1);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn report_ai_summary_migration_preserves_original_content() {
        let directory = test_directory("report-ai-summary");
        std::fs::create_dir_all(&directory).unwrap();
        let database_path = directory.join("workbench.sqlite3");
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO app_meta(key,value) VALUES('schema_version','47');
                 CREATE TABLE reports (
                   id TEXT PRIMARY KEY,
                   report_type TEXT NOT NULL,
                   period_start TEXT NOT NULL,
                   period_end TEXT NOT NULL,
                   title TEXT NOT NULL,
                   content_markdown TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT 'draft',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 INSERT INTO reports(id,report_type,period_start,period_end,title,content_markdown,status,created_at,updated_at)
                 VALUES('report-1','weekly','2026-08-31','2026-09-06','周报','原报告内容','draft','2026-09-04T00:00:00Z','2026-09-04T00:00:00Z');",
            )
            .unwrap();
        drop(connection);

        let state = DatabaseState::new(database_path).unwrap();
        let upgraded = state.connect().unwrap();
        let (content, summary): (String, String) = upgraded
            .query_row(
                "SELECT content_markdown,ai_summary FROM reports WHERE id='report-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(content, "原报告内容");
        assert_eq!(summary, "");
        drop(upgraded);

        assert_eq!(backup_files(&directory).len(), 1);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn tapd_composite_key_migration_preserves_history_and_allows_same_id_per_project() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "PRAGMA foreign_keys=ON;
                 CREATE TABLE repository_assets (
                   path TEXT PRIMARY KEY,
                   test_command TEXT NOT NULL DEFAULT ''
                 );
                 INSERT INTO repository_assets(path,test_command) VALUES('F:/client','npm test');
                 CREATE TABLE tapd_work_items (
                   id TEXT PRIMARY KEY,
                   workspace_id TEXT NOT NULL,
                   item_type TEXT NOT NULL,
                   title TEXT NOT NULL,
                   description TEXT NOT NULL DEFAULT '',
                   status TEXT NOT NULL DEFAULT '',
                   status_label TEXT NOT NULL DEFAULT '',
                   priority TEXT NOT NULL DEFAULT '',
                   owner TEXT NOT NULL DEFAULT '',
                   creator TEXT NOT NULL DEFAULT '',
                   iteration_id TEXT NOT NULL DEFAULT '',
                   begin_date TEXT NOT NULL DEFAULT '',
                   due_date TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL DEFAULT '',
                   modified_at TEXT NOT NULL DEFAULT '',
                   source_url TEXT NOT NULL DEFAULT '',
                   synced_at TEXT NOT NULL
                 );
                 INSERT INTO tapd_work_items VALUES(
                   '1001','63985424','bug','旧缺陷','','new','待处理','高','张三','','','','',
                   '2026-08-01T08:00:00Z','2026-08-02T08:00:00Z','https://tapd.cn','2026-08-02T08:01:00Z'
                 );
                 CREATE TABLE tapd_codex_jobs (
                   id TEXT PRIMARY KEY,
                   item_id TEXT NOT NULL,
                   repository_path TEXT NOT NULL,
                   status TEXT NOT NULL DEFAULT 'running',
                   thread_id TEXT,
                   output TEXT NOT NULL DEFAULT '',
                   error_message TEXT NOT NULL DEFAULT '',
                   baseline_head TEXT NOT NULL DEFAULT '',
                   baseline_worktree TEXT NOT NULL DEFAULT '',
                   result_head TEXT NOT NULL DEFAULT '',
                   changed_files TEXT NOT NULL DEFAULT '',
                   test_summary TEXT NOT NULL DEFAULT '',
                   review_status TEXT NOT NULL DEFAULT 'pending',
                   review_note TEXT NOT NULL DEFAULT '',
                   reviewed_at TEXT,
                   trigger_source TEXT NOT NULL DEFAULT 'manual',
                   process_report_path TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 INSERT INTO tapd_codex_jobs VALUES(
                   'job-1','1001','F:/client','completed',NULL,'','', '', '', '', '',
                   '项目测试通过','accepted','',NULL,'auto','',
                   '2026-08-02T09:00:00Z','2026-08-02T09:10:00Z'
                 );
                 INSERT INTO tapd_codex_jobs VALUES(
                   'job-2','1001','F:/client','completed',NULL,'','', '', '', '', '',
                   '项目测试通过','accepted','',NULL,'auto','',
                   '2026-08-03T09:00:00Z','2026-08-03T09:10:00Z'
                 );",
            )
            .unwrap();

        migrate_tapd_composite_keys(&connection).unwrap();

        let item_key: String = connection
            .query_row("SELECT item_key FROM tapd_work_items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(item_key, "63985424:1001");
        let jobs: (i64, i64) = connection
            .query_row(
                "SELECT COUNT(*),SUM(CASE WHEN source_modified_at='' THEN 1 ELSE 0 END) FROM tapd_codex_jobs",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(jobs, (2, 2));
        connection
            .execute_batch(
                "INSERT INTO tapd_work_items(
                   item_key,id,workspace_id,item_type,title,synced_at,automation_version
                 ) VALUES(
                   '99887766:1001','1001','99887766','bug','另一项目的同号缺陷','2026-08-04T08:00:00Z',''
                 );",
            )
            .unwrap();
        let same_raw_id_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM tapd_work_items WHERE id='1001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(same_raw_id_count, 2);
        let foreign_key_errors: i64 = connection
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(foreign_key_errors, 0);
    }

    #[test]
    fn apifox_source_migration_allows_shared_external_project_id() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "PRAGMA foreign_keys=ON;
                 CREATE TABLE project_profiles (
                   id TEXT PRIMARY KEY,
                   display_name TEXT NOT NULL,
                   repository_path TEXT NOT NULL DEFAULT '',
                   tapd_workspace_id TEXT NOT NULL DEFAULT '',
                   aliases_json TEXT NOT NULL DEFAULT '[]',
                   category TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL
                 );
                 INSERT INTO project_profiles VALUES('project-1','项目一','','','[]','','now','now');
                 INSERT INTO project_profiles VALUES('project-2','项目二','','','[]','','now','now');
                 CREATE TABLE api_sources (
                   id TEXT PRIMARY KEY,
                   project_profile_id TEXT NOT NULL UNIQUE,
                   provider TEXT NOT NULL DEFAULT 'apifox',
                   external_project_id TEXT NOT NULL UNIQUE,
                   document_title TEXT NOT NULL DEFAULT '',
                   openapi_version TEXT NOT NULL DEFAULT '',
                   sync_status TEXT NOT NULL DEFAULT 'never',
                   endpoint_count INTEGER NOT NULL DEFAULT 0,
                   content_hash TEXT NOT NULL DEFAULT '',
                   last_synced_at TEXT,
                   last_error TEXT NOT NULL DEFAULT '',
                   created_at TEXT NOT NULL,
                   updated_at TEXT NOT NULL,
                   FOREIGN KEY(project_profile_id) REFERENCES project_profiles(id) ON DELETE CASCADE
                 );
                 CREATE INDEX idx_api_sources_status ON api_sources(sync_status,updated_at DESC);
                 INSERT INTO api_sources(id,project_profile_id,external_project_id,created_at,updated_at)
                 VALUES('source-1','project-1','1001','now','now');
                 CREATE TABLE api_endpoints (
                   id TEXT PRIMARY KEY,
                   source_id TEXT NOT NULL,
                   method TEXT NOT NULL,
                   path TEXT NOT NULL,
                   FOREIGN KEY(source_id) REFERENCES api_sources(id) ON DELETE CASCADE
                 );
                 INSERT INTO api_endpoints VALUES('endpoint-1','source-1','GET','/users');",
            )
            .unwrap();

        migrate_api_sources_shared_external_project_id(&connection).unwrap();
        connection
            .execute(
                "INSERT INTO api_sources(id,project_profile_id,external_project_id,created_at,updated_at)
                 VALUES('source-2','project-2','1001','now','now')",
                [],
            )
            .unwrap();

        let source_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM api_sources WHERE external_project_id='1001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let endpoint_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM api_endpoints", [], |row| row.get(0))
            .unwrap();
        let foreign_key_errors: i64 = connection
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(source_count, 2);
        assert_eq!(endpoint_count, 1);
        assert_eq!(foreign_key_errors, 0);
    }

    fn assert_apifox_project_survives_upgrade_and_restarts(profile_id: Option<&str>) {
        fn snapshot(connection: &Connection, table: &str) -> Vec<Vec<rusqlite::types::Value>> {
            let mut statement = connection
                .prepare(&format!("SELECT * FROM {table} ORDER BY 1"))
                .unwrap();
            let column_count = statement.column_count();
            statement
                .query_map([], |row| {
                    (0..column_count).map(|index| row.get(index)).collect()
                })
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        }

        let directory = test_directory("apifox-restart");
        std::fs::create_dir_all(&directory).unwrap();
        let database_path = directory.join("workbench.sqlite3");
        let state = DatabaseState::new(database_path.clone()).unwrap();
        let connection = state.connect().unwrap();
        connection
            .execute_batch(
                r#"INSERT INTO project_profiles(id,display_name,created_at,updated_at)
             VALUES('profile-demo','测试项目','now','now');
             INSERT INTO api_sources(
               id,external_project_id,apifox_project_name,document_title,openapi_version,
               sync_status,endpoint_count,content_hash,openapi_document_json,
               request_base_url,request_token_header,code_client,code_function_prefix,
               code_import_path,code_include_import,code_typescript,last_synced_at,
               created_at,updated_at
             ) VALUES(
               'source-demo','1001','自定义项目名','默认模块','3.1.0',
               'ready',1,'test-hash','{"openapi":"3.1.0"}',
               'https://example.invalid','X-Test-Auth','axios','api_',
               '@/utils/http',1,1,'2026-09-01T00:00:00Z','now','now'
             );
             INSERT INTO api_endpoints(id,source_id,method,path,title,document_json,updated_at)
             VALUES('endpoint-demo','source-demo','GET','/items','列表','{}','now');
             INSERT INTO api_tag_exports(source_id,tag_path,openapi_url,created_at,updated_at)
             VALUES('source-demo','通用接口','http://127.0.0.1:4523/export/openapi/1','now','now');
             UPDATE app_meta SET value='45' WHERE key='schema_version';"#,
            )
            .unwrap();
        connection
            .execute(
                "UPDATE api_sources SET project_profile_id=?1 WHERE id='source-demo'",
                [profile_id],
            )
            .unwrap();
        let tables = ["api_sources", "api_endpoints", "api_tag_exports"];
        let expected = tables.map(|table| snapshot(&connection, table));
        drop(connection);
        drop(state);

        // 第一次模拟 V45 升级，后两次模拟当前版本重启；必须保留所有设置及缓存。
        for _ in 0..3 {
            let reopened = DatabaseState::new(database_path.clone()).unwrap();
            let connection = reopened.connect().unwrap();
            for (table, expected_rows) in tables.iter().zip(&expected) {
                assert_eq!(&snapshot(&connection, table), expected_rows, "{table}");
            }
            let foreign_key_errors: i64 = connection
                .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(foreign_key_errors, 0);
            assert_eq!(
                reopened.stored_schema_version().unwrap(),
                Some(SCHEMA_VERSION)
            );
        }
        assert_eq!(backup_files(&directory).len(), 1);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn apifox_project_settings_survive_upgrade_and_restarts() {
        assert_apifox_project_survives_upgrade_and_restarts(Some("profile-demo"));
    }

    #[test]
    fn apifox_standalone_project_survives_upgrade_and_restarts() {
        assert_apifox_project_survives_upgrade_and_restarts(None);
    }

    #[test]
    fn apifox_project_migration_deduplicates_legacy_profile_sources() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE project_profiles (
               id TEXT PRIMARY KEY,
               display_name TEXT NOT NULL,
               repository_path TEXT NOT NULL DEFAULT '',
               tapd_workspace_id TEXT NOT NULL DEFAULT '',
               aliases_json TEXT NOT NULL DEFAULT '[]',
               category TEXT NOT NULL DEFAULT '',
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL
             );
             INSERT INTO project_profiles VALUES('project-1','项目一','','','[]','','now','now');
             INSERT INTO project_profiles VALUES('project-2','项目二','','','[]','','now','now');
             CREATE TABLE api_sources (
               id TEXT PRIMARY KEY,
               project_profile_id TEXT NOT NULL UNIQUE,
               provider TEXT NOT NULL DEFAULT 'apifox',
               external_project_id TEXT NOT NULL,
               apifox_project_name TEXT NOT NULL DEFAULT '',
               document_title TEXT NOT NULL DEFAULT '',
               openapi_version TEXT NOT NULL DEFAULT '',
               sync_status TEXT NOT NULL DEFAULT 'never',
               endpoint_count INTEGER NOT NULL DEFAULT 0,
               content_hash TEXT NOT NULL DEFAULT '',
               openapi_document_json TEXT NOT NULL DEFAULT '{}',
               request_base_url TEXT NOT NULL DEFAULT '',
               request_token_header TEXT NOT NULL DEFAULT 'Authorization',
               code_client TEXT NOT NULL DEFAULT 'request',
               code_function_prefix TEXT NOT NULL DEFAULT '_',
               code_import_path TEXT NOT NULL DEFAULT '',
               code_include_import INTEGER NOT NULL DEFAULT 0,
               code_typescript INTEGER NOT NULL DEFAULT 0,
               last_synced_at TEXT,
               last_error TEXT NOT NULL DEFAULT '',
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL,
               FOREIGN KEY(project_profile_id) REFERENCES project_profiles(id) ON DELETE CASCADE
             );
             INSERT INTO api_sources(id,project_profile_id,external_project_id,apifox_project_name,sync_status,last_synced_at,created_at,updated_at)
             VALUES('source-old','project-1','1001','统一接口','stale','2026-01-01','2026-01-01','2026-01-01');
             INSERT INTO api_sources(id,project_profile_id,external_project_id,apifox_project_name,sync_status,last_synced_at,created_at,updated_at)
             VALUES('source-current','project-2','1001','统一接口','ready','2026-02-01','2026-02-01','2026-02-01');
             CREATE TABLE api_endpoints (
               id TEXT PRIMARY KEY,
               source_id TEXT NOT NULL,
               method TEXT NOT NULL,
               path TEXT NOT NULL,
               UNIQUE(source_id,method,path),
               FOREIGN KEY(source_id) REFERENCES api_sources(id) ON DELETE CASCADE
             );
             INSERT INTO api_endpoints VALUES('endpoint-old','source-old','GET','/legacy');
             INSERT INTO api_endpoints VALUES('endpoint-old-duplicate','source-old','GET','/users');
             INSERT INTO api_endpoints VALUES('endpoint-current','source-current','GET','/users');
             CREATE TABLE api_tag_exports (
               source_id TEXT NOT NULL,
               tag_path TEXT NOT NULL,
               openapi_url TEXT NOT NULL,
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL,
               PRIMARY KEY(source_id,tag_path),
               FOREIGN KEY(source_id) REFERENCES api_sources(id) ON DELETE CASCADE
             );",
        ).unwrap();

        migrate_api_sources_to_apifox_projects(&connection).unwrap();

        let sources: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM api_sources WHERE external_project_id='1001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let endpoints: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM api_endpoints WHERE source_id='source-current'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let project_profile_not_null: i64 = connection.query_row(
            "SELECT \"notnull\" FROM pragma_table_info('api_sources') WHERE name='project_profile_id'",
            [],
            |row| row.get(0),
        ).unwrap();
        let foreign_key_errors: i64 = connection
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(sources, 1);
        assert_eq!(endpoints, 2);
        assert_eq!(project_profile_not_null, 0);
        assert_eq!(foreign_key_errors, 0);
    }
}
