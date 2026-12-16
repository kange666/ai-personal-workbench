-- 从原始累计事件生成增量。空额度通知不参与相减，计数器回落时新一段从零开始。
-- 正常扫描仅更新本次变化的会话，日期转换留在查询时，尊重当前本地时区。
CREATE TABLE IF NOT EXISTS token_deltas (
    event_id INTEGER PRIMARY KEY REFERENCES token_events(id) ON DELETE CASCADE,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    event_time TEXT,
    input_delta INTEGER NOT NULL,
    cached_delta INTEGER NOT NULL,
    output_delta INTEGER NOT NULL,
    reasoning_delta INTEGER NOT NULL,
    total_delta INTEGER NOT NULL,
    is_reset INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_token_delta_conversation ON token_deltas(conversation_id);
CREATE INDEX IF NOT EXISTS idx_token_delta_time ON token_deltas(event_time);
CREATE INDEX IF NOT EXISTS idx_token_events_order ON token_events(conversation_id,id);
CREATE VIEW IF NOT EXISTS valid_token_deltas AS
WITH previous AS (
  SELECT t.*,lag(total_tokens,1,0) OVER seq AS prev_total,
    lag(input_tokens,1,0) OVER seq AS prev_input,
    lag(cached_input_tokens,1,0) OVER seq AS prev_cached,
    lag(output_tokens,1,0) OVER seq AS prev_output,
    lag(reasoning_output_tokens,1,0) OVER seq AS prev_reasoning
  FROM token_events t WHERE total_tokens>0
  WINDOW seq AS (PARTITION BY conversation_id ORDER BY id)
)
SELECT id AS event_id,conversation_id,event_time,
  max(0,input_tokens - CASE WHEN total_tokens<prev_total THEN 0 ELSE prev_input END) AS input_delta,
  max(0,cached_input_tokens - CASE WHEN total_tokens<prev_total THEN 0 ELSE prev_cached END) AS cached_delta,
  max(0,output_tokens - CASE WHEN total_tokens<prev_total THEN 0 ELSE prev_output END) AS output_delta,
  max(0,reasoning_output_tokens - CASE WHEN total_tokens<prev_total THEN 0 ELSE prev_reasoning END) AS reasoning_delta,
  total_tokens - CASE WHEN total_tokens<prev_total THEN 0 ELSE prev_total END AS total_delta,
  (total_tokens<prev_total) AS is_reset
FROM previous WHERE total_tokens<>prev_total;

-- 3.0 增量结构。旧接口先保留本地 ID，远端 ID 只在核对清单后赋值。
CREATE UNIQUE INDEX IF NOT EXISTS idx_api_endpoint_by_module
    ON api_endpoints(source_id, module_id, remote_id) WHERE remote_id <> '';
CREATE TABLE IF NOT EXISTS api_project_links (
    repository_path TEXT PRIMARY KEY COLLATE NOCASE,
    source_id TEXT NOT NULL REFERENCES api_sources(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS api_sync_results (
    source_id TEXT PRIMARY KEY REFERENCES api_sources(id) ON DELETE CASCADE,
    summary_json TEXT NOT NULL,
    checked_at TEXT NOT NULL
);
-- 仅保留字段定义的变化，不保存请求凭据、示例值或真实响应。
CREATE TABLE IF NOT EXISTS api_changes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_id TEXT NOT NULL REFERENCES api_sources(id) ON DELETE CASCADE,
    endpoint_id TEXT NOT NULL,
    title TEXT NOT NULL,
    method TEXT NOT NULL,
    path TEXT NOT NULL,
    kind TEXT NOT NULL,
    changes_json TEXT NOT NULL,
    changed_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_api_changes_source ON api_changes(source_id,id DESC);
CREATE INDEX IF NOT EXISTS idx_api_changes_endpoint ON api_changes(endpoint_id,id DESC);
-- 每批保存一份导出规范，增量同步只切换本批的引用，避免不同模块的同名模型互相覆盖。
CREATE TABLE IF NOT EXISTS api_export_batches (
    id TEXT PRIMARY KEY,
    source_id TEXT NOT NULL REFERENCES api_sources(id) ON DELETE CASCADE,
    document_json TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS api_export_members (
    endpoint_id TEXT PRIMARY KEY REFERENCES api_endpoints(id) ON DELETE CASCADE,
    batch_id TEXT NOT NULL REFERENCES api_export_batches(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_api_export_batch ON api_export_members(batch_id);
-- 用户稿和自动生成的候选稿分离，历史版本支持还原。
CREATE UNIQUE INDEX IF NOT EXISTS idx_reports_scoped_period ON reports(report_type,period_start,period_end,project);
DROP INDEX IF EXISTS idx_reports_period;
CREATE TABLE IF NOT EXISTS report_edits (
    report_id TEXT PRIMARY KEY REFERENCES reports(id) ON DELETE CASCADE,
    manual INTEGER NOT NULL DEFAULT 0,
    generated_hash TEXT NOT NULL DEFAULT '',
    candidate_json TEXT,
    draft_json TEXT
);
CREATE TABLE IF NOT EXISTS report_versions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    report_id TEXT NOT NULL REFERENCES reports(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    content_markdown TEXT NOT NULL,
    ai_summary TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    saved_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_report_versions_report ON report_versions(report_id,id DESC);
CREATE TRIGGER IF NOT EXISTS remember_report_version
BEFORE UPDATE OF title, content_markdown, ai_summary ON reports
WHEN OLD.title <> NEW.title OR OLD.content_markdown <> NEW.content_markdown OR OLD.ai_summary <> NEW.ai_summary
BEGIN
    INSERT INTO report_versions(report_id,title,content_markdown,ai_summary,updated_at,saved_at)
    VALUES(OLD.id,OLD.title,OLD.content_markdown,OLD.ai_summary,OLD.updated_at,strftime('%Y-%m-%dT%H:%M:%fZ','now'));
    DELETE FROM report_versions WHERE report_id=OLD.id AND id NOT IN (
        SELECT id FROM report_versions WHERE report_id=OLD.id ORDER BY id DESC LIMIT 30
    );
END;
-- 旧版没有手动编辑标记，升级时保护已有报告，避免后台整理覆盖。
INSERT INTO report_edits(report_id,manual)
SELECT id,1 FROM reports WHERE NOT EXISTS(SELECT 1 FROM app_meta WHERE key='reports_v3_protected')
ON CONFLICT(report_id) DO NOTHING;
INSERT OR IGNORE INTO app_meta(key,value) VALUES('reports_v3_protected','1');
-- 已归档的缺陷与后续资料整理分开重试。
CREATE TABLE IF NOT EXISTS tapd_review_steps (
    job_id TEXT PRIMARY KEY REFERENCES tapd_codex_jobs(id) ON DELETE CASCADE,
    status_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
-- 人工确认与自动提炼分开记录，历史 confirmed=1 无法单独证明自动条目已由用户看过。
CREATE TABLE IF NOT EXISTS knowledge_review (
    knowledge_id TEXT PRIMARY KEY REFERENCES knowledge_items(id) ON DELETE CASCADE,
    manual INTEGER NOT NULL DEFAULT 0,
    source_hash TEXT,
    reviewed_hash TEXT
);
INSERT OR IGNORE INTO knowledge_review(knowledge_id,manual)
  SELECT k.id,1 FROM knowledge_items k WHERE k.id LIKE 'auto:%' AND EXISTS(
    SELECT 1 FROM knowledge_versions v WHERE v.knowledge_id=k.id AND v.change_source='manual_edit'
  );
CREATE VIEW IF NOT EXISTS knowledge_catalog AS
  SELECT k.*,
    (k.id LIKE 'auto:%' AND COALESCE(k.source_type,'')='conversation' AND COALESCE(r.manual,0)=0) AS automatic,
    CASE WHEN r.source_hash='missing' AND r.reviewed_hash IS NOT 'missing' THEN '最近提炼未再找到这条来源'
         WHEN r.reviewed_hash IS NOT NULL AND r.source_hash<>r.reviewed_hash THEN '确认后来源内容有变化'
         WHEN julianday(k.updated_at)<julianday('now','-180 days') THEN '已超过 180 天未更新'
         ELSE '' END AS stale_reason
  FROM knowledge_items k LEFT JOIN knowledge_review r ON r.knowledge_id=k.id;
-- 只缓存提炼结果和来源修订号，未发生变化的会话无需再次扫描消息正文。
CREATE TABLE IF NOT EXISTS knowledge_candidates (
    conversation_id TEXT PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE,
    revision TEXT NOT NULL,
    candidate TEXT NOT NULL
);
