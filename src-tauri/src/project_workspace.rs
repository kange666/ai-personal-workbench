//! 项目概览只读取本机已同步的证据，不触发仓库扫描、测试或外部请求。
use crate::{apifox::catalog, database::DatabaseState, project_identity, worktime};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    name: String,
    ambiguous: bool,
    minutes: Option<i64>,
    tokens: i64,
    tapd: Vec<DefectGroup>,
    api: Option<ApiStats>,
    failed_tests: Vec<Reference>,
    tasks: Vec<Reference>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DefectGroup {
    id: String,
    name: String,
    pending: Option<i64>,
    sync_failed: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiStats {
    source_id: String,
    status: String,
    added: i64,
    updated: i64,
    removed: i64,
}
#[derive(Serialize)]
struct Reference {
    id: String,
    title: String,
}

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

fn reference(row: &rusqlite::Row<'_>) -> rusqlite::Result<Reference> {
    Ok(Reference {
        id: row.get(0)?,
        title: row.get(1)?,
    })
}

fn api_stats(db: &Connection, path: &str, day: &str) -> Result<Option<ApiStats>, String> {
    let Some(source) = catalog::linked_source(db, path)? else {
        return Ok(None);
    };
    db.query_row(
        "SELECT s.id,s.sync_status,count(DISTINCT CASE WHEN c.kind='added' THEN c.endpoint_id END),
          count(DISTINCT CASE WHEN c.kind='updated' THEN c.endpoint_id END),
          count(DISTINCT CASE WHEN c.kind='removed' THEN c.endpoint_id END)
         FROM api_sources s LEFT JOIN api_changes c ON s.id=c.source_id
           AND date(c.changed_at,'localtime') BETWEEN date(?2,'-6 days') AND ?2
         WHERE s.id=?1 GROUP BY s.id",
        params![source, day],
        |r| {
            Ok(ApiStats {
                source_id: r.get(0)?,
                status: r.get(1)?,
                added: r.get(2)?,
                updated: r.get(3)?,
                removed: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(err)
}

fn overview(state: &DatabaseState, path: &str, day: &str) -> Result<Overview, String> {
    let db = state.connect()?;
    let repo: String = db
        .query_row(
            "SELECT name FROM repository_assets WHERE path=?1",
            [path],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?
        .ok_or("未找到已登记的项目资产。")?;
    let profiles = project_identity::ProjectIdentityMap::load(&db)?;
    let name = profiles.canonical_name(&repo, path);
    let key = profiles.identity_key(&repo, path);
    project_identity::register_project_key(&db)?;
    project_identity::register_project_lookup(&db)?;
    // 同名不同路径仍能查看有明确路径的记录。纯名称汇总须先区分身份。
    let ambiguous:bool=db.query_row(
        "SELECT EXISTS(SELECT 1 FROM repository_assets WHERE workspace_project(name,path)=?1 AND workspace_identity(name,path)<>?2)
          OR EXISTS(SELECT 1 FROM project_profiles WHERE display_name=?1 AND 'project:'||id<>?2)",
        params![name,key],|r|r.get(0)).map_err(err)?;
    let tokens=db.query_row(
        "SELECT COALESCE(SUM(d.total_delta),0) FROM token_deltas d JOIN conversations c ON c.id=d.conversation_id
           WHERE d.event_time>=date(?1,'-1 day') AND date(d.event_time,'localtime')=?1
           AND workspace_identity(COALESCE(NULLIF(c.project_override,''),c.cwd),COALESCE(NULLIF(c.project_override,''),c.cwd))=?2",
        params![day,key],|r|r.get(0)).map_err(err)?;
    let tapd = db.prepare(
        "SELECT p.workspace_id,p.workspace_name,
           CASE WHEN COALESCE(p.last_synced_at,'')<>'' THEN count(i.item_key) END,p.last_error<>''
         FROM tapd_projects p LEFT JOIN tapd_work_items i ON i.workspace_id=p.workspace_id
             AND i.item_type='bug' AND i.synced_at=p.last_synced_at AND i.status IN ('new','reopened')
             AND i.status<>p.completion_status AND i.status_label<>p.completion_status
         WHERE (p.repository_path<>'' AND workspace_identity(p.repository_path,p.repository_path)=?1)
            OR (p.repository_path='' AND EXISTS(SELECT 1 FROM project_profiles f WHERE 'project:'||f.id=?1 AND f.tapd_workspace_id=p.workspace_id))
         GROUP BY p.workspace_id ORDER BY p.sort_order,p.workspace_id"
    ).map_err(err)?.query_map([&key],|r|Ok(DefectGroup{
        id:r.get(0)?,name:r.get(1)?,pending:r.get(2)?,sync_failed:r.get(3)?,
    })).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)?;
    // 同一个页面同一种测试只看最近一次终态，重跑已通过的历史失败不再报警。
    let failed_tests = db.prepare(
        "WITH latest AS (
            SELECT id,menu_name,started_at,status,row_number() OVER(PARTITION BY menu_id,mode ORDER BY started_at DESC,id DESC) AS seq
            FROM test_runs WHERE workspace_identity(project,project_path)=?1 AND status IN ('passed','failed','blocked'))
         SELECT id,menu_name FROM latest WHERE seq=1 AND status='failed' ORDER BY started_at DESC,id DESC"
    ).map_err(err)?.query_map([&key],reference).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)?;
    let tasks = if ambiguous {
        Vec::new()
    } else {
        db.prepare(
            "SELECT id,title FROM tasks WHERE workspace_project(project,project)=?1 AND status IN ('doing','todo','blocked','overdue')
             ORDER BY CASE status WHEN 'doing' THEN 0 WHEN 'blocked' THEN 1 ELSE 2 END,updated_at DESC,id LIMIT 3"
        ).map_err(err)?.query_map([&name],reference).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)?
    };
    let api = api_stats(&db, path, day)?;
    drop(db);
    let minutes = if ambiguous {
        None
    } else {
        Some(worktime::summary_for_project(state, day, day, true, Some(&name))?.total_minutes)
    };
    Ok(Overview {
        name,
        ambiguous,
        minutes,
        tokens,
        tapd,
        api,
        failed_tests,
        tasks,
    })
}

#[tauri::command]
pub async fn project_overview(
    state: tauri::State<'_, DatabaseState>,
    path: String,
) -> Result<Overview, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        overview(
            &state,
            &path,
            &chrono::Local::now().date_naive().to_string(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecordContext {
    projects: Vec<String>,
    repository_path: Option<String>,
    paths: Vec<String>,
    conversations: Vec<RecentItem>,
    commits: Vec<RecentItem>,
    recent_test: Option<RecentTest>,
    knowledge: Vec<KnowledgeLink>,
    task_ids: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentItem {
    id: String,
    title: String,
    time: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentTest {
    id: String,
    menu_name: String,
    status: String,
    started_at: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KnowledgeLink {
    id: String,
    title: String,
    updated_at: String,
}

fn recent_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<RecentItem> {
    let title: String = row.get(1)?;
    Ok(RecentItem {
        id: row.get(0)?,
        title: crate::reports::clean_excerpt(&title, 160),
        time: row.get(2)?,
    })
}

// 工作记录只查本机索引。生成续接说明时再单独读取所选仓库的测试菜单。
fn record_context(db: &Connection, project: &str) -> Result<RecordContext, String> {
    project_identity::register_project_lookup(db)?;
    let mut data = RecordContext::default();
    data.projects=db.prepare(
        "SELECT display_name FROM project_profiles UNION
         SELECT workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd)) FROM conversations
         UNION SELECT workspace_project(project,project_path) FROM test_runs ORDER BY 1"
    ).map_err(err)?.query_map([],|r|r.get(0)).map_err(err)?.collect::<Result<_,_>>().map_err(err)?;
    if project.is_empty() {
        return Ok(data);
    }
    data.repository_path = db
        .query_row(
            "SELECT CASE WHEN count(*)=1 THEN min(path) END FROM repository_assets
            WHERE is_hidden=0 AND workspace_project(name,path)=?1",
            [project],
            |r| r.get(0),
        )
        .map_err(err)?;
    let roots=db.prepare(
        "SELECT COALESCE(cwd,''),MAX(updated_at) FROM conversations
          WHERE workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd))=?1
          GROUP BY 1 ORDER BY 2 DESC,1"
    ).map_err(err)?.query_map([project],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?)))
        .map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)?;
    data.conversations=db.prepare(
        "SELECT id,COALESCE(NULLIF(title,''),'未命名会话'),COALESCE(updated_at,started_at,'')
         FROM conversations
         WHERE workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd))=?1
         ORDER BY 3 DESC,id LIMIT 3"
    ).map_err(err)?.query_map([project],recent_item).map_err(err)?.collect::<Result<_,_>>().map_err(err)?;
    data.commits=db.prepare(
        "SELECT g.commit_hash,g.subject,g.committed_at FROM git_commits g JOIN git_repositories repo ON repo.path=g.repository_path
         WHERE workspace_project(repo.name,repo.path)=?1
           AND (repo.user_name='' OR lower(trim(repo.user_name))=lower(trim(g.author_name)))
         ORDER BY g.committed_at DESC,g.commit_hash,g.repository_path LIMIT 3"
    ).map_err(err)?.query_map([project],recent_item).map_err(err)?.collect::<Result<_,_>>().map_err(err)?;
    data.paths = roots
        .into_iter()
        .map(|r| r.0)
        .filter(|s| !s.is_empty())
        .collect();
    data.recent_test=db.query_row(
        "SELECT id,menu_name,status,started_at FROM test_runs
           WHERE workspace_project(project,project_path)=?1 ORDER BY started_at DESC,id DESC LIMIT 1",
        [project],|r| Ok(RecentTest{id:r.get(0)?,menu_name:r.get(1)?,status:r.get(2)?,started_at:r.get(3)?})
    ).optional().map_err(err)?;
    data.knowledge=db.prepare(
        "SELECT id,title,updated_at FROM knowledge_items WHERE workspace_project(project,project)=?1 ORDER BY updated_at DESC,id LIMIT 5"
    ).map_err(err)?.query_map([project],|r|Ok(KnowledgeLink{id:r.get(0)?,title:r.get(1)?,updated_at:r.get(2)?}))
        .map_err(err)?.collect::<Result<_,_>>().map_err(err)?;
    data.task_ids=db.prepare(
        "SELECT id FROM tasks WHERE workspace_project(project,project)=?1 AND status NOT IN ('done','cancelled') ORDER BY updated_at DESC,id"
    ).map_err(err)?.query_map([project],|r|r.get(0)).map_err(err)?.collect::<Result<_,_>>().map_err(err)?;
    Ok(data)
}

#[tauri::command]
pub async fn work_record_context(
    state: tauri::State<'_, DatabaseState>,
    project: String,
) -> Result<RecordContext, String> {
    let db = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let connection = db.connect()?;
        record_context(&connection, &project)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_uses_project_identity_current_sync_and_latest_test_only() {
        let temp = std::env::temp_dir().join(format!("astrion-workspace-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp).unwrap();
        let state = DatabaseState::new(temp.join("test.sqlite3")).unwrap();
        let db = state.connect().unwrap();
        db.execute_batch("INSERT INTO repository_assets(path,name,remote_url,default_branch,last_scanned_at,updated_at)
            VALUES('V:/desk/a','a','','main','now','now'),('V:/desk/b','b','','main','now','now');
            INSERT INTO project_profiles(id,display_name,repository_path,tapd_workspace_id,aliases_json,created_at,updated_at)
            VALUES('a','样例 A','V:/desk/a','101','[\"旧 A\"]','now','now'),('b','样例 B','V:/desk/b','','[]','now','now');
            INSERT INTO conversations(id,source_file,cwd,imported_at)
            VALUES('a','a.jsonl','V:/desk/a','now'),('b','b.jsonl','V:/desk/b','now');
            INSERT INTO token_events(id,conversation_id,event_time,total_tokens)
            VALUES(1,'a','2026-03-01T12:00:00',30),(2,'b','2026-03-01T12:00:00',40);
            INSERT INTO token_deltas SELECT * FROM valid_token_deltas;
            INSERT INTO work_sessions(id,date,start_time,end_time,duration_minutes,project,work_type,source,created_at,updated_at)
            VALUES('manual','2026-03-01','00:00','24:00',120,'旧 A','开发','manual','now','now');
            INSERT INTO test_runs(id,menu_id,project,project_path,menu_name,mode,status,started_at)
            VALUES('old','x','a','V:/desk/a','已修复','mock','failed','2026-02-26'),
             ('new','x','a','V:/desk/a','已修复','mock','passed','2026-02-28'),
             ('other','x','b','V:/desk/b','另一项目','mock','failed','2026-03-01'),
             ('current','y','a','V:/desk/a','待复测','mock','failed','2026-03-01');
            INSERT INTO tapd_projects(workspace_id,workspace_name,last_synced_at,created_at,updated_at)
            VALUES('101','缺陷组','s2','now','now');
            INSERT INTO tapd_work_items(item_key,id,workspace_id,item_type,title,status,synced_at)
            VALUES('101:1','1','101','bug','旧批次','new','s1'),('101:2','2','101','bug','待处理','new','s2');
            INSERT INTO api_sources(id,external_project_id,created_at,updated_at) VALUES('source','101','now','now');
            INSERT INTO api_project_links VALUES('V:/desk/a','source');
            INSERT INTO api_changes(source_id,endpoint_id,title,method,path,kind,changes_json,changed_at)
            VALUES('source','a','样例','GET','/a','updated','[]','2026-03-01T10:00:00'),
              ('source','a','样例','GET','/a','updated','[]','2026-03-01T11:00:00'),
              ('source','b','旧记录','GET','/b','added','[]','2026-01-01T12:00:00');").unwrap();
        db.execute_batch("INSERT INTO knowledge_items(id,kind,title,content,project,created_at,updated_at)
          VALUES('k','lesson','小结','私有正文','旧 A','t','t'),('z','lesson','其他','无关内容','样例 B','t','t');
          INSERT INTO git_repositories(path,name,user_name,last_scanned_at) VALUES('V:/desk/a','a','author','t');
          INSERT INTO git_commits(repository_path,commit_hash,subject,author_name,committed_at) VALUES
           ('V:/desk/a','abc','当前提交','author','2026-03-02'),('V:/desk/a','def','其他提交','other','2026-03-03');
          WITH RECURSIVE n(id) AS (SELECT 1 UNION ALL SELECT id+1 FROM n WHERE id<305)
          INSERT INTO test_runs(id,menu_id,project,project_path,menu_name,mode,status,started_at)
          SELECT 'b'||id,'y','b','V:/desk/b','新任务','mock','passed','2026-05-01' FROM n;").unwrap();
        let context = record_context(&db, "样例 A").unwrap();
        assert_eq!(context.projects, ["样例 A", "样例 B"]);
        assert_eq!(context.paths, ["V:/desk/a"]);
        assert_eq!(context.repository_path.as_deref(), Some("V:/desk/a"));
        assert_eq!(context.conversations.len(), 1);
        assert_eq!(context.conversations[0].id, "a");
        assert_eq!(context.commits.len(), 1);
        assert_eq!(context.commits[0].id, "abc");
        assert_eq!(context.knowledge.len(), 1);
        assert_eq!(context.knowledge[0].id, "k");
        assert!(!serde_json::to_string(&context)
            .unwrap()
            .contains("私有正文"));
        assert_eq!(context.recent_test.unwrap().id, "current");
        assert!(record_context(&db, "").unwrap().recent_test.is_none());
        let day = db
            .query_row(
                "SELECT date(event_time,'localtime') FROM token_events WHERE id=1",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        let a = overview(&state, "V:/desk/a", &day).unwrap();
        assert_eq!(a.name, "样例 A");
        assert_eq!(a.tokens, 30);
        assert_eq!(a.minutes, Some(120));
        assert_eq!(a.failed_tests.len(), 1);
        assert_eq!(a.failed_tests[0].id, "current");
        assert_eq!(a.tapd[0].pending, Some(1));
        let api = a.api.unwrap();
        assert_eq!((api.added, api.updated), (0, 1));
        let b = overview(&state, "V:/desk/b", &day).unwrap();
        assert_eq!(b.tokens, 40);
        assert!(b.api.is_none() && b.tapd.is_empty());
        assert!(overview(&state, "not-an-asset", &day).is_err());
        drop(db);
        drop(state);
        let _ = std::fs::remove_dir_all(temp);
    }
}
