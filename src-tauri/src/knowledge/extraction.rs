use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) struct Batch {
    pub scanned: usize,
    pub candidates: Vec<GeneratedKnowledge>,
    updates: Vec<(String, String, String)>,
}

impl Batch {
    pub fn cache(&self, tx: &rusqlite::Transaction<'_>) -> Result<(), String> {
        let mut stmt = tx.prepare("INSERT INTO knowledge_candidates(conversation_id,revision,candidate)
            SELECT ?1,?2,?3 WHERE EXISTS(SELECT 1 FROM conversations WHERE id=?1)
            ON CONFLICT(conversation_id) DO UPDATE SET revision=excluded.revision,candidate=excluded.candidate")
            .map_err(|e|e.to_string())?;
        for (id, revision, candidate) in &self.updates {
            stmt.execute(params![id, revision, candidate])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

// 导入会话时消息与 imported_at 在同一事务更新。项目映射、归档或提炼规则变化也会使缓存失效。
pub(super) fn read(db: &rusqlite::Connection) -> Result<Batch, String> {
    crate::project_identity::register_project_lookup(db)?;
    let mut metadata=db.prepare("WITH sources AS (
        SELECT id,COALESCE(NULLIF(title,''),'未命名会话') AS title,archived,imported_at,
            workspace_project(COALESCE(NULLIF(project_override,''),cwd),COALESCE(NULLIF(project_override,''),cwd)) AS project
        FROM conversations
    ) SELECT c.id,c.title,c.archived,c.project,json_array(1,c.imported_at,c.title,c.archived,c.project),k.revision,k.candidate
        FROM sources c LEFT JOIN knowledge_candidates k ON k.conversation_id=c.id ORDER BY c.id")
        .map_err(|e|e.to_string())?;
    let rows = metadata
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut messages = db
        .prepare(
            "SELECT role,content FROM conversation_messages
        WHERE conversation_id=?1 AND role IN ('user','assistant') ORDER BY source_index",
        )
        .map_err(|e| e.to_string())?;
    let mut batch = Batch {
        scanned: 0,
        candidates: Vec::new(),
        updates: Vec::new(),
    };
    for row in rows {
        let (id, title, archived, project, revision, prior, cached) =
            row.map_err(|e| e.to_string())?;
        batch.scanned += 1;
        if prior.as_ref() == Some(&revision) {
            if let Some(candidate) = cached
                .as_deref()
                .and_then(|s| serde_json::from_str::<Option<GeneratedKnowledge>>(s).ok())
            {
                batch.candidates.extend(candidate);
                continue;
            }
        }
        let mut fact = ConversationKnowledge {
            id: id.clone(),
            title: clean_excerpt(&title, 100),
            project,
            archived,
            outcome_score: -100,
            ..Default::default()
        };
        let rows = messages
            .query_map([&id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        for message in rows {
            let (role, content) = message.map_err(|e| e.to_string())?;
            let excerpt = if role == "user" {
                simplify_work_item(&clean_excerpt(&content, 220))
            } else {
                simplify_work_item(&clean_knowledge_excerpt(&content, 4000))
            };
            if !is_meaningful_work_text(&excerpt) {
                continue;
            }
            if role == "user" {
                fact.current_request.clear();
                if !is_low_value_knowledge_request(&excerpt) {
                    fact.current_request = excerpt;
                }
            } else if role == "assistant" {
                let score = knowledge_candidate_score(&excerpt);
                if score > fact.outcome_score && !fact.current_request.trim().is_empty() {
                    fact.outcome = excerpt;
                    fact.outcome_request = fact.current_request.clone();
                    fact.outcome_score = score;
                }
            }
        }
        let item = build_knowledge(&fact);
        batch.updates.push((
            id,
            revision,
            serde_json::to_string(&item).map_err(|e| e.to_string())?,
        ));
        batch.candidates.extend(item);
    }
    Ok(batch)
}

// 比较的是来源版本，不能拿人工改过的正文与自动结果直接比较。
pub(super) fn record_source(
    tx: &rusqlite::Transaction<'_>,
    item: &GeneratedKnowledge,
) -> Result<(), String> {
    let mut hash = DefaultHasher::new();
    (&item.title, &item.content, &item.tags, &item.source_id).hash(&mut hash);
    tx.execute("INSERT INTO knowledge_review(knowledge_id,source_hash) VALUES(?1,?2)
        ON CONFLICT(knowledge_id) DO UPDATE SET source_hash=excluded.source_hash,
          reviewed_hash=CASE WHEN manual=1 AND reviewed_hash IS NULL THEN excluded.source_hash ELSE reviewed_hash END
        WHERE source_hash IS NOT excluded.source_hash",
        params![item.id,format!("{:016x}",hash.finish())]).map_err(|e|e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_unconfirmed_and_legacy_automatic_records_never_overwrite_a_manual_revision() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let state = DatabaseState::new(dir.join("test.sqlite3")).unwrap();
        let mut db = state.connect().unwrap();
        let generate = |db: &mut rusqlite::Connection, content: Option<&str>| {
            let candidate = content.map(|text| GeneratedKnowledge {
                id: "auto:demo".into(),
                kind: "experience".into(),
                title: "分页".into(),
                content: text.into(),
                project: "样例".into(),
                source_id: "c".into(),
                tags: "".into(),
                score: 1,
            });
            let tx = db.transaction().unwrap();
            let summary = store_candidates(&tx, 1, candidate.into_iter().collect()).unwrap();
            tx.commit().unwrap();
            summary.items_generated
        };
        assert_eq!(generate(&mut db, Some("来源一")), 1);
        assert_eq!(generate(&mut db, Some("来源一")), 0);
        db.execute("UPDATE knowledge_items SET confirmed=1", [])
            .unwrap();
        let mut first = read_items(&db).unwrap().remove(0);
        assert!(first.automatic && !first.confirmed);
        first.confirmed = true;
        first.content = "人工核实".into();
        let saved = save_knowledge_for_state(&state, first.clone()).unwrap();
        assert!(saved.confirmed && !saved.automatic);
        assert!(save_knowledge_for_state(&state, first).is_err());
        assert_eq!(generate(&mut db, Some("来源一")), 0);
        assert!(read_items(&db).unwrap()[0].stale_reason.is_empty());
        assert_eq!(generate(&mut db, Some("来源二")), 0);
        let changed = read_items(&db).unwrap().remove(0);
        assert_eq!(changed.content, "人工核实");
        assert!(changed.stale_reason.contains("变化"));
        assert!(save_knowledge_for_state(&state, changed)
            .unwrap()
            .stale_reason
            .is_empty());
        assert_eq!(generate(&mut db, None), 0);
        let missing = read_items(&db).unwrap().remove(0);
        assert!(missing.stale_reason.contains("未再找到"));
        assert_eq!(missing.content, "人工核实");
        assert!(save_knowledge_for_state(&state, missing)
            .unwrap()
            .stale_reason
            .is_empty());
        db.execute(
            "UPDATE knowledge_items SET updated_at=datetime('now','-181 days')",
            [],
        )
        .unwrap();
        assert!(read_items(&db).unwrap()[0].stale_reason.contains("180 天"));
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unchanged_messages_use_cache_but_project_or_import_changes_invalidate_it() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let state = DatabaseState::new(dir.join("test.sqlite3")).unwrap();
        let mut db = state.connect().unwrap();
        db.execute("INSERT INTO conversations(id,source_file,imported_at,cwd) VALUES('c','demo','v1','old')",[]).unwrap();
        let first = read(&db).unwrap();
        assert_eq!(first.updates.len(), 1);
        let tx = db.transaction().unwrap();
        first.cache(&tx).unwrap();
        tx.commit().unwrap();
        assert!(read(&db).unwrap().updates.is_empty());
        db.execute("UPDATE conversations SET project_override='new'", [])
            .unwrap();
        assert_eq!(read(&db).unwrap().updates.len(), 1);
        db.execute(
            "UPDATE conversations SET project_override=NULL,imported_at='v2'",
            [],
        )
        .unwrap();
        assert_eq!(read(&db).unwrap().updates.len(), 1);
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
