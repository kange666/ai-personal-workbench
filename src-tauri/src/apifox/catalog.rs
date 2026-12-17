//! 先读取独立的 HTTP 接口清单，再根据 ID 分批导出。
//! 每一批中同一路径和方法只出现一次，避免 OpenAPI 对象键覆盖。
use super::*;
use std::collections::{BTreeMap, VecDeque};

#[cfg(test)]
mod tests;

const CATALOG_VERSION: &str = "2026-05-28";
const PAGE_SIZE: u64 = 1000;
const LIMITED_PAGE_SIZE: u64 = 200;
const MAX_RETRY_PAGE_SIZE: u64 = 5000;
const BATCH: usize = 80;

#[derive(Clone, Debug, PartialEq)]
struct EntryInfo {
    id: u64,
    module: String,
    title: String,
    path: String,
    method: String,
}

#[derive(Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Selection {
    pub ids: Vec<String>,
    pub tag: String,
    pub module: String,
    pub confirm_removed: Vec<String>,
}

#[derive(Default)]
struct Catalog {
    entries: Vec<EntryInfo>,
    modules: BTreeMap<String, String>,
    default_module: String,
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

// 清单可以填完整网址。保留路径模板的原文，避免 Url::path 将 {id} 编成 %7Bid%7D。
// 只取路径，不访问主机，也不解码原本就存在的 %2F 等转义。
fn catalog_path(item: &Value) -> String {
    let path = text(item.get("path"));
    if let Ok(url) = Url::parse(&path) {
        if matches!(url.scheme(), "http" | "https") && url.has_host() {
            if let Some((_, tail)) = path.split_once("://") {
                let raw = tail.split(['?', '#']).next().unwrap_or_default();
                if let Some((_, route)) = raw.split_once('/') {
                    if route.contains('{') && route.contains('}') {
                        return format!("/{route}");
                    }
                }
            }
            return url.path().to_owned();
        }
    }
    path
}

fn operation_path(path: &str) -> &str {
    path.split('?')
        .next()
        .unwrap_or_default()
        .trim_end_matches('/')
}

fn read_limited(mut response: reqwest::blocking::Response) -> Result<Value, String> {
    if !response.status().is_success() {
        return Err(format!(
            "Apifox 返回 HTTP {}，请检查访问权限或稍后重试。",
            response.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    response
        .by_ref()
        .take(MAX_OPENAPI_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "读取 Apifox 数据失败。")?;
    if bytes.len() as u64 > MAX_OPENAPI_BYTES {
        return Err("单批接口超过 32 MB。".into());
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| "Apifox 返回的数据格式异常。")?;
    if data["success"] == false {
        return Err("Apifox 未能返回完整结果。".into());
    }
    Ok(data)
}

struct Remote<'a> {
    client: Client,
    host: &'a str,
    project: &'a str,
    token: &'a str,
}

impl<'a> Remote<'a> {
    fn new(host: &'a str, project: &'a str, token: &'a str) -> Result<Self, String> {
        if !valid_external_project_id(project) {
            return Err("无效的接口项目编号。".into());
        }
        let client = Client::builder()
            .timeout(Duration::from_secs(90))
            .connect_timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "无法创建接口同步请求。")?;
        Ok(Self {
            client,
            host,
            project,
            token,
        })
    }

    fn request(&self, path: &str, payload: Option<&Value>) -> Result<Value, String> {
        let url = format!("{}/api/v1/projects/{}/{}", self.host, self.project, path);
        let request = match payload {
            Some(payload) => self.client.post(url).json(payload),
            None => self.client.get(url),
        };
        let response = request
            .header("X-Apifox-Api-Version", CATALOG_VERSION)
            .header("X-Project-Id", self.project)
            .bearer_auth(self.token)
            .send()
            .map_err(|_| "无法连接 Apifox，请稍后重试。")?;
        read_limited(response)
    }

    fn catalog(&self) -> Result<Catalog, String> {
        let modules = self.request("modules", None)?;
        let mut catalog = Catalog::default();
        let rows = array(&modules)?;
        for row in rows {
            let id = number(&row["id"]).ok_or("模块缺少编号。")?.to_string();
            let label = text(row.get("name")).replace(['/', '\\', '›', '>'], "／");
            if row["isDefault"] == true || label == "默认模块" || rows.len() == 1 {
                catalog.default_module = id.clone();
            }
            let duplicate = rows
                .iter()
                .filter(|other| other["name"] == row["name"])
                .count()
                > 1;
            let name = if duplicate || label.is_empty() {
                format!("{label} ({id})")
            } else {
                label
            };
            if catalog.modules.insert(id, name).is_some() {
                return Err("模块清单重复，已停止同步。".into());
            }
        }
        if catalog.modules.is_empty() {
            return Err("没有获取到有效模块。".into());
        }
        let mut seen = HashSet::new();
        let mut pages = HashSet::new();
        let mut page = 1u64;
        let mut total = None;
        let mut folders = HashMap::new();
        let mut page_size = PAGE_SIZE;
        let mut page_limit = MAX_RETRY_PAGE_SIZE;
        let mut restarted = false;
        'pages: loop {
            if !pages.insert(page) || pages.len() > 5000 {
                return Err("接口分页重复或异常，已保留原缓存。".into());
            }
            let result =
                match self.request(&format!("http-apis?page={page}&perPage={page_size}"), None) {
                    // 兼容仍限制单页数量的服务端。
                    Err(reason)
                        if page == 1
                            && page_size > LIMITED_PAGE_SIZE
                            && ["HTTP 400", "HTTP 413", "HTTP 422", "32 MB"]
                                .iter()
                                .any(|kind| reason.contains(kind)) =>
                    {
                        page_size = LIMITED_PAGE_SIZE;
                        page_limit = page_limit.min(page_size);
                        pages.clear();
                        continue;
                    }
                    result => result?,
                };
            let data = array(&result)?;
            let meta = result
                .get("meta")
                .or_else(|| result.pointer("/data/meta"))
                .or_else(|| result.get("pagination"))
                .or_else(|| result.pointer("/data/pagination"))
                .or_else(|| result.get("data").filter(|d| d.get("total").is_some()))
                .unwrap_or(&Value::Null);
            if number(&meta["page"]).is_some_and(|current| current != page) {
                return Err("返回页码与请求不符，已保留旧接口。".into());
            }
            // 服务端也可能不报错，直接按较小的每页数量返回。
            if let Some(actual) = number(&meta["perPage"]).filter(|&n| n > 0 && n < page_size) {
                page_limit = page_limit.min(actual);
            }
            if let Some(n) = number(&meta["total"]) {
                if total.is_some_and(|expected| n != expected) {
                    return Err("接口清单在同步期间发生变化，请重新同步。".into());
                }
                total = Some(n);
            }
            let mut page_ids = HashSet::new();
            for row in data {
                let id = number(&row["id"]).ok_or("接口清单缺少 ID。")?;
                let mut module = number(&row["moduleId"])
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                if (module.is_empty() || module == "0") && catalog.modules.len() > 1 {
                    if folders.is_empty() {
                        for module_id in catalog.modules.keys() {
                            let list =
                                self.request(&format!("api-folders?moduleId={module_id}"), None)?;
                            collect_folder_modules(array(&list)?, module_id, &mut folders);
                        }
                    }
                    if let Some(folder) = number(&row["folderId"]) {
                        module = folders.get(&folder).cloned().unwrap_or_default();
                    }
                }
                if module.is_empty() || module == "0" {
                    module.clone_from(&catalog.default_module);
                }
                if !page_ids.insert((module.clone(), id)) {
                    return Err("清单同一页返回重复 ID，已保留原缓存。".into());
                }
                if !seen.insert((module.clone(), id)) {
                    // 跨页顺序可能不稳定。丢弃本轮结果，换一个分页大小从头核对一次，不能直接跳过重复项。
                    if let Some(expected) = total.filter(|&n| !restarted && n > 0) {
                        let size = expected.min(page_limit);
                        page_size = if size == page_size.min(page_limit) {
                            (size / 2).max(1)
                        } else {
                            size
                        };
                        restarted = true;
                        catalog.entries.clear();
                        seen.clear();
                        pages.clear();
                        page = 1;
                        continue 'pages;
                    }
                    return Err(
                        "接口清单跨页重复，无法确认所有接口均已获取。已保留原缓存，请稍后重试。"
                            .into(),
                    );
                }
                if !catalog.modules.contains_key(&module) {
                    return Err("接口所属模块不明确，请刷新清单。".into());
                }
                let path = catalog_path(row);
                let method = text(row.get("method")).to_ascii_uppercase();
                if path.is_empty()
                    || !operation_methods().contains(&method.to_ascii_lowercase().as_str())
                {
                    return Err(format!("接口 {id} 的路径或请求方式不完整。"));
                }
                catalog.entries.push(EntryInfo {
                    id,
                    module,
                    title: text(row.get("name")),
                    path,
                    method,
                });
            }
            if let Some(next) = number(&meta["nextPage"]) {
                if next == 0 {
                    if number(&meta["totalPages"]).is_some_and(|n| page < n) {
                        return Err("接口分页提前结束，已保留原缓存。".into());
                    }
                    break;
                }
                if next != page + 1 {
                    return Err("接口分页重复或跳页，已保留原缓存。".into());
                }
                page = next;
            } else if meta.get("nextPage") == Some(&Value::Null)
                || data.is_empty()
                || total.is_some_and(|n| seen.len() as u64 >= n)
                || number(&meta["totalPages"]).is_some_and(|n| page >= n)
            {
                if number(&meta["totalPages"]).is_some_and(|n| page < n) {
                    return Err("接口分页信息不完整。".into());
                }
                break;
            } else {
                // 没有总数或明确末页标志时，服务端可能收紧每页数量，再读一页确认。
                page += 1;
            }
        }
        if total.is_some_and(|n| seen.len() as u64 != n) {
            return Err(format!(
                "接口清单不完整，预期 {} 项，实际收到 {} 项。",
                total.unwrap(),
                seen.len()
            ));
        }
        catalog
            .entries
            .sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.module.cmp(&b.module)));
        Ok(catalog)
    }

    // 导出丢项时，只读取原始接口的字段名供定位。绝不把简略结构当作可执行的 OpenAPI。
    fn field_names(&self, row: &EntryInfo) -> Result<String, String> {
        let response = self.request(&format!("http-apis/{}", row.id), None)?;
        let item = response.get("data").unwrap_or(&response);
        if number(&item["id"]) != Some(row.id)
            || number(&item["moduleId"]).is_some_and(|v| v.to_string() != row.module)
            || catalog_path(item) != row.path
            || !text(item.get("method")).eq_ignore_ascii_case(&row.method)
        {
            return Ok(String::new());
        }
        let mut names = BTreeSet::new();
        for kind in ["query", "path", "header", "cookie"] {
            add_parameter_names(&item["parameters"][kind], kind, &mut names);
        }
        let body = &item["requestBody"];
        add_parameter_names(&body["parameters"], "请求体", &mut names);
        for (prefix, schema) in std::iter::once(("请求体", &body["jsonSchema"])).chain(
            item["responses"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| ("响应", &r["jsonSchema"])),
        ) {
            let mut fields = Fields::new();
            schema_fields(schema, prefix, &mut fields, 0);
            names.extend(fields.into_keys());
        }
        Ok(names
            .into_iter()
            .take(500)
            .collect::<Vec<_>>()
            .join("\n")
            .chars()
            .take(12000)
            .collect())
    }

    fn export(
        &self,
        batch: &[&EntryInfo],
        catalog: &Catalog,
    ) -> Result<(Vec<ParsedEndpoint>, Value), String> {
        let mut payload = export_payload();
        // 只用扩展字段核对原始 ID，入库前仍移除所有 x-apifox-* 和敏感示例。
        payload["options"]["includeApifoxExtensionProperties"] = json!(true);
        let module_id = batch[0]
            .module
            .parse::<u64>()
            .map_err(|_| "模块编号无效。")?;
        payload["moduleId"] = json!(module_id);
        payload["scope"] = json!({"type":"SELECTED_ENDPOINTS","selectedEndpointIds":batch.iter().map(|row|row.id).collect::<Vec<_>>()});
        // /api/v1 的部分部署会忽略 selectedEndpointIds，整模块导出会合并同路径接口。
        // 优先使用支持按 ID 筛选的导出入口。仅在该入口不可用时尝试另一入口。
        let (response, alternate) =
            match fetch_openapi(&self.client, self.host, self.project, self.token, &payload) {
                Ok((doc, _)) => (doc, false),
                Err(message)
                    if ["HTTP 403", "HTTP 404", "HTTP 405"]
                        .iter()
                        .any(|code| message.contains(code)) =>
                {
                    if let Some(body) = payload.as_object_mut() {
                        body.remove("exportFormat");
                    }
                    (self.request("export-openapi", Some(&payload))?, true)
                }
                Err(message) => return Err(message),
            };
        let doc = response
            .get("data")
            .filter(|v| v.get("paths").is_some())
            .unwrap_or(&response);
        let raw = doc;
        let mut doc = sanitize_openapi_export(raw, "", false);
        let (_, _, mut parsed) = parse_openapi(&doc, self.project)?;
        if parsed.len() > batch.len() {
            return Err("导出结果超出指定接口范围。".into());
        }
        let mut entries = Vec::new();
        for row in batch {
            let index = parsed
                .iter()
                .position(|e| e.method == row.method && e.path == row.path)
                .or_else(|| {
                    (batch.len() == 1
                        && parsed.len() == 1
                        && parsed[0].method == row.method
                        && parsed[0].path.trim_end_matches('/') == operation_path(&row.path))
                    .then_some(0)
                })
                .ok_or_else(|| format!("导出缺少接口 {}。", row.id))?;
            let mut item = parsed.swap_remove(index);
            let original = &raw["paths"][&item.path][item.method.to_ascii_lowercase()];
            let mut verified = false;
            for key in ["x-apifox-id", "x-apifox-api-id"] {
                if let Some(id) = number(&original[key]) {
                    if id != row.id {
                        return Err(format!("接口 {} 与清单 ID 不一致，已保留旧定义。", row.id));
                    }
                    verified = true;
                }
            }
            let has_summary = !text(original.get("summary")).is_empty();
            // 备用入口可能忽略所选 ID。即使只重试一条，也必须对照整个模块排除歧义。
            if alternate
                && !verified
                && catalog.entries.iter().any(|other| {
                    other.id != row.id
                        && other.module == row.module
                        && other.method == row.method
                        && operation_path(&other.path) == operation_path(&row.path)
                        && (!has_summary
                            || row.title.is_empty()
                            || other.title.is_empty()
                            || other.title == row.title)
                })
            {
                return Err(format!(
                    "备用导出缺少原始 ID，无法区分接口 {} 的同路径定义，已保留本地缓存。",
                    row.id
                ));
            }
            // 编号已核实时，以 Apifox 刚导出的定义为准。没有标题时才使用清单名称。
            if !verified && has_summary && !row.title.is_empty() && item.title != row.title {
                return Err(format!("接口 {} 与清单标题不一致，请重新同步。", row.id));
            }
            if !has_summary && !row.title.is_empty() {
                item.title.clone_from(&row.title)
            }
            item.remote_id = row.id.to_string();
            item.module_id.clone_from(&row.module);
            item.id = format!(
                "api-endpoint-{}",
                stable_hash(&format!(
                    "{}:module:{}:id:{}",
                    self.project, row.module, row.id
                ))
            );
            if catalog.modules.len() > 1 {
                let label = &catalog.modules[&row.module];
                item.tags = item
                    .tags
                    .iter()
                    .map(|tag| normalized_tag(tag))
                    .filter(|tag| !tag.is_empty())
                    .map(|tag| format!("{label}/{tag}"))
                    .collect();
                if item.tags.is_empty() {
                    item.tags.push(label.clone())
                }
            }
            if item.tags.is_empty() {
                item.tags.push("未分组".into())
            }
            let op = &mut doc["paths"][&item.path][item.method.to_ascii_lowercase()];
            op["tags"] = json!(item.tags);
            op["summary"] = json!(item.title);
            entries.push(item);
        }
        Ok((entries, doc))
    }
}

fn collect_folder_modules(rows: &[Value], module: &str, lookup: &mut HashMap<u64, String>) {
    for row in rows {
        if let Some(id) = number(&row["id"]) {
            lookup.insert(id, module.to_owned());
        }
        if let Some(children) = row["children"].as_array() {
            collect_folder_modules(children, module, lookup)
        }
    }
}

fn add_parameter_names(values: &Value, location: &str, names: &mut BTreeSet<String>) {
    for param in values.as_array().into_iter().flatten() {
        let name = text(param.get("name"));
        if !name.is_empty() {
            names.insert(format!("{location}.{name}"));
        }
    }
}

fn array(value: &Value) -> Result<&[Value], String> {
    let data = value.get("data").unwrap_or(value);
    data.as_array()
        .or_else(|| data["items"].as_array())
        .or_else(|| data["modules"].as_array())
        .map(Vec::as_slice)
        .ok_or_else(|| "Apifox 清单格式异常，已保留本地数据。".into())
}

fn batches<'a>(items: impl Iterator<Item = &'a EntryInfo>) -> VecDeque<Vec<&'a EntryInfo>> {
    let mut layers = BTreeMap::<(String, usize), Vec<&EntryInfo>>::new();
    let mut counts = HashMap::new();
    for item in items {
        let level = counts
            .entry((&item.module, &item.method, &item.path))
            .or_insert(0);
        layers
            .entry((item.module.clone(), *level))
            .or_default()
            .push(item);
        *level += 1;
    }
    layers
        .into_values()
        .flat_map(|rows| {
            rows.chunks(BATCH)
                .map(|batch| batch.to_vec())
                .collect::<Vec<_>>()
        })
        .collect()
}

type Fields = BTreeMap<String, String>;

fn schema_fields(schema: &Value, prefix: &str, fields: &mut Fields, depth: u8) {
    if depth > 24 || fields.len() >= 5000 {
        return;
    }
    if let Some(obj) = schema["properties"].as_object() {
        for (name, property) in obj {
            if fields.len() >= 5000 {
                break;
            }
            let location = format!("{prefix}.{name}");
            let required = schema["required"]
                .as_array()
                .is_some_and(|list| list.iter().any(|key| key == name));
            let description = text(property.get("description"));
            let kind = property
                .get("type")
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
                .unwrap_or_default();
            let detail = format!(
                "{kind} {} {}",
                if required { "必填" } else { "可选" },
                description.chars().take(500).collect::<String>()
            );
            fields
                .entry(location.clone())
                .and_modify(|old| {
                    if !old.split(" / ").any(|v| v == detail) {
                        old.push_str(" / ");
                        old.push_str(&detail);
                    }
                })
                .or_insert(detail);
            schema_fields(property, &location, fields, depth + 1);
        }
    }
    if let Some(items) = schema.get("items") {
        schema_fields(items, &format!("{prefix}[]"), fields, depth + 1);
    }
    for key in ["oneOf", "anyOf", "allOf"] {
        if let Some(items) = schema[key].as_array() {
            for child in items {
                schema_fields(child, prefix, fields, depth + 1);
            }
        }
    }
}

fn fields(doc: &Value) -> Fields {
    let mut result = Fields::new();
    for item in doc["parameters"].as_array().into_iter().flatten() {
        if let Some(name) = item["name"].as_str() {
            let key = format!("请求参数 {}.{name}", text(item.get("in")));
            let kind = text(item["schema"].get("type"));
            let desc = [
                text(item.get("description")),
                text(item["schema"].get("description")),
            ]
            .join(" ");
            result.insert(
                key.clone(),
                format!(
                    "{kind} {} {}",
                    if item["required"] == true {
                        "必填"
                    } else {
                        "可选"
                    },
                    desc.chars().take(500).collect::<String>()
                ),
            );
            schema_fields(&item["schema"], &key, &mut result, 0);
        }
    }
    let mut contents = vec![("请求体".to_owned(), &doc["requestBody"])];
    for (code, res) in doc["responses"].as_object().into_iter().flatten() {
        contents.push((format!("响应 {code}"), res));
    }
    for (kind, body) in contents {
        let description = text(body.get("description"));
        if !description.is_empty() {
            result.insert(kind.clone(), description.chars().take(500).collect());
        }
        for (mime, value) in body["content"].as_object().into_iter().flatten() {
            let root_description = text(value["schema"].get("description"));
            let ty = value["schema"]
                .get("type")
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
                .unwrap_or_default();
            if !root_description.is_empty() || !ty.is_empty() {
                result.insert(
                    format!("{kind} {mime}"),
                    format!(
                        "{ty} {}",
                        root_description.chars().take(500).collect::<String>()
                    ),
                );
            }
            schema_fields(&value["schema"], &format!("{kind} {mime}"), &mut result, 0);
        }
    }
    result
}

fn field_text(fields: &Fields) -> String {
    fields
        .iter()
        .map(|(key, value)| format!("{key} {}", value.replace(['\n', '\r'], " ")))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn index_legacy_fields(db: &rusqlite::Connection) -> Result<(), String> {
    if db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM app_meta WHERE key='api_fields_v3')",
            [],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)?
    {
        return Ok(());
    }
    let tx = db.unchecked_transaction().map_err(err)?;
    {
        let mut statement=tx.prepare("SELECT id,document_json,method||' '||path||' '||title||' '||description||' '||operation_id||' '||tags_json||' '||remote_id FROM api_endpoints ORDER BY id").map_err(err)?;
        let mut rows = statement.query([]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let id: String = row.get(0).map_err(err)?;
            let raw: String = row.get(1).map_err(err)?;
            let base: String = row.get(2).map_err(err)?;
            if let Ok(doc) = serde_json::from_str(&raw) {
                let search = format!("{base}\n{}", field_text(&fields(&doc)));
                tx.execute(
                    "UPDATE api_endpoints SET search_text=?2 WHERE id=?1",
                    params![id, search],
                )
                .map_err(err)?;
            }
        }
    }
    tx.execute(
        "INSERT OR REPLACE INTO app_meta(key,value) VALUES('api_fields_v3','1')",
        [],
    )
    .map_err(err)?;
    tx.commit().map_err(err)
}

fn err(error: rusqlite::Error) -> String {
    error.to_string()
}

#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Check {
    expected: Option<usize>,
    received: usize,
    duplicates: usize,
    added: usize,
    updated: usize,
    removed: usize,
    failed: Vec<Issue>,
    missing: Vec<Issue>,
    scope: String,
    note: String,
    checked_at: String,
    last_complete_at: Option<String>,
}

#[derive(Default, Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
struct Issue {
    id: String,
    label: String,
    reason: String,
    module: String,
    method: String,
    field_names: String,
}

#[derive(Default)]
struct Delta {
    added: usize,
    updated: usize,
    removed: usize,
}

fn compare(before: &Fields, after: &Fields) -> Vec<String> {
    let mut changes = Vec::new();
    for (key, value) in after {
        if let Some(old) = before.get(key) {
            if old != value {
                changes.push(format!("修改 {key} · {old} → {value}"))
            }
        } else {
            changes.push(format!("新增 {key} · {value}"))
        }
    }
    for key in before.keys().filter(|key| !after.contains_key(*key)) {
        changes.push(format!("移除 {key}"));
    }
    if changes.is_empty() {
        changes.push("名称、说明、目录或其他接口定义发生变化".into());
    }
    changes.truncate(200);
    changes
}

fn persist_batch(
    db: &rusqlite::Connection,
    source: &str,
    entries: Vec<ParsedEndpoint>,
    root: Option<Value>,
    now: &str,
    default_module: &str,
) -> Result<Delta, String> {
    let tx = db.unchecked_transaction().map_err(err)?;
    let mut delta = Delta::default();
    let batch_id = uuid::Uuid::new_v4().to_string();
    if let Some(ref root) = root {
        tx.execute(
            "INSERT INTO api_export_batches(id,source_id,document_json) VALUES(?1,?2,?3)",
            params![batch_id, source, root.to_string()],
        )
        .map_err(err)?;
    }
    for mut item in entries {
        let previous=tx.query_row(
            "SELECT id,document_hash,document_json,title,method,path,tags_json,operation_id,description,deprecated FROM api_endpoints
             WHERE source_id=?1 AND ((remote_id=?2 AND ?2<>'' AND (module_id=?3 OR
                 (?11 AND (SELECT COUNT(*) FROM api_endpoints x WHERE x.source_id=?1 AND x.remote_id=?2)=1))) OR
             (remote_id='' AND (module_id=?3 OR (module_id='' AND ?3=?6)) AND method=?4 AND path=?5
              AND (?2='' OR (title=?7 AND ?10) OR document_hash=?8 OR ?9)))
             ORDER BY (remote_id<>'') DESC,(document_hash=?8) DESC,id LIMIT 1",
            params![source,item.remote_id,item.module_id,item.method,item.path,default_module,item.title,item.document_hash,item.unambiguous,item.unique_title,item.unique_remote],
            |r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?,r.get::<_,String>(8)?,r.get::<_,bool>(9)?))).optional().map_err(err)?;
        let tags = json!(item.tags).to_string();
        let field_map = fields(&item.document);
        let search = format!(
            "{} {} {} {} {} {} {}\n{}",
            item.method,
            item.path,
            item.title,
            item.description,
            item.operation_id,
            item.tags.join(" "),
            item.remote_id,
            field_text(&field_map)
        );
        let (change, notes) = match previous {
            Some((
                id,
                hash,
                doc,
                title,
                method,
                path,
                old_tags,
                operation,
                description,
                deprecated,
            )) => {
                item.id = id;
                if hash == item.document_hash
                    && title == item.title
                    && method == item.method
                    && path == item.path
                    && old_tags == tags
                    && operation == item.operation_id
                    && description == item.description
                    && deprecated == item.deprecated
                {
                    ("", vec![])
                } else {
                    delta.updated += 1;
                    let mut notes = compare(
                        &fields(&serde_json::from_str(&doc).unwrap_or(Value::Null)),
                        &field_map,
                    );
                    if (title.as_str(), method.as_str(), path.as_str())
                        != (
                            item.title.as_str(),
                            item.method.as_str(),
                            item.path.as_str(),
                        )
                    {
                        notes.insert(0, format!("原接口 {title} · {method} {path}"));
                    }
                    ("updated", notes)
                }
            }
            None => {
                delta.added += 1;
                ("added", vec![])
            }
        };
        // 按本地 ID 更新已有条目，保留收藏和历史链接。不使用 REPLACE 触发外键级联。
        tx.execute("INSERT INTO api_endpoints(id,source_id,operation_id,method,path,title,description,tags_json,deprecated,document_json,document_hash,search_text,updated_at,module_id,remote_id)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)
            ON CONFLICT(id) DO UPDATE SET operation_id=excluded.operation_id,method=excluded.method,path=excluded.path,title=excluded.title,description=excluded.description,
            tags_json=excluded.tags_json,deprecated=excluded.deprecated,document_json=excluded.document_json,document_hash=excluded.document_hash,search_text=excluded.search_text,
            updated_at=CASE WHEN ?16<>'' THEN excluded.updated_at ELSE api_endpoints.updated_at END,module_id=excluded.module_id,remote_id=excluded.remote_id
            WHERE api_endpoints.source_id=excluded.source_id AND (api_endpoints.remote_id='' OR api_endpoints.remote_id=excluded.remote_id)",
            params![item.id,source,item.operation_id,item.method,item.path,item.title,item.description,tags,item.deprecated,item.document.to_string(),item.document_hash,search,now,item.module_id,item.remote_id,change])
            .map_err(err).and_then(|n|if n==1{Ok(())}else{Err("接口标识冲突，已保留原数据。".into())})?;
        if root.is_some() {
            tx.execute(
                "INSERT OR REPLACE INTO api_export_members(endpoint_id,batch_id) VALUES(?1,?2)",
                params![item.id, batch_id],
            )
            .map_err(err)?;
        }
        if !change.is_empty() {
            tx.execute("INSERT INTO api_changes(source_id,endpoint_id,title,method,path,kind,changes_json,changed_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![source,item.id,item.title,item.method,item.path,change,json!(notes).to_string(),now]).map_err(err)?;
        }
    }
    tx.execute("DELETE FROM api_export_batches WHERE source_id=?1 AND NOT EXISTS(SELECT 1 FROM api_export_members WHERE batch_id=api_export_batches.id)",[source]).map_err(err)?;
    tx.execute("UPDATE api_sources SET endpoint_count=(SELECT COUNT(*) FROM api_endpoints WHERE source_id=?1) WHERE id=?1",[source]).map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(delta)
}

fn sync_scope(
    db: &rusqlite::Connection,
    source: &str,
    selection: &Selection,
) -> Result<HashSet<String>, String> {
    let mut selected = selection.ids.iter().cloned().collect::<HashSet<_>>();
    if !selection.tag.is_empty() {
        let mut stmt=db.prepare("SELECT module_id||':'||remote_id,tags_json FROM api_endpoints WHERE source_id=?1 AND remote_id<>''").map_err(err)?;
        let rows = stmt
            .query_map([source], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(err)?;
        for row in rows {
            let (id, tags) = row.map_err(err)?;
            if !id.is_empty()
                && tags_from_json(tags)
                    .iter()
                    .any(|t| tag_includes(t, &selection.tag))
            {
                selected.insert(id);
            }
        }
    }
    Ok(selected)
}

fn reconcile(
    db: &rusqlite::Connection,
    source: &str,
    inventory: &HashSet<String>,
    confirmed: &[String],
    check: &mut Check,
    now: &str,
) -> Result<usize, String> {
    let tx = db.unchecked_transaction().map_err(err)?;
    let mut removed = 0;
    {
        let mut stmt=tx.prepare("SELECT id,module_id||':'||remote_id,title,method,path FROM api_endpoints WHERE source_id=?1 ORDER BY id").map_err(err)?;
        let rows = stmt
            .query_map([source], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        let complete = check.failed.is_empty() && check.received == inventory.len();
        let present = rows
            .iter()
            .filter(|(_, remote, _, _, _)| inventory.contains(remote))
            .count();
        if complete && present != inventory.len() {
            return Err("本地接口与远端清单数量不符，已保留旧接口。".into());
        }
        for (id, remote, title, method, path) in rows {
            if inventory.contains(&remote) {
                continue;
            }
            // 旧版尚未绑定远端 ID 的副本，可能正对应本次导出失败的接口。
            if !complete && remote.ends_with(':') {
                check.note = "部分旧接口尚未核对，请重新完整同步。".into();
                continue;
            }
            if complete && confirmed.contains(&id) {
                tx.execute("INSERT INTO api_changes(source_id,endpoint_id,title,method,path,kind,changes_json,changed_at) VALUES(?1,?2,?3,?4,?5,'removed','[]',?6)",params![source,id,title,method,path,now]).map_err(err)?;
                removed += tx
                    .execute(
                        "DELETE FROM api_endpoints WHERE source_id=?1 AND id=?2",
                        params![source, id],
                    )
                    .map_err(err)?;
            } else {
                check.missing.push(Issue {
                    id,
                    label: format!("{title} · {method} {path}"),
                    reason: "当前清单中未找到，已保留本地副本".into(),
                    ..Default::default()
                });
            }
        }
    }
    tx.execute("DELETE FROM api_export_batches WHERE source_id=?1 AND NOT EXISTS(SELECT 1 FROM api_export_members WHERE batch_id=api_export_batches.id)",[source]).map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(removed)
}

pub(super) fn sync(
    state: &DatabaseState,
    source: &SourceRow,
    selection: &Selection,
) -> Result<ApiSyncSummary, String> {
    let token = access_token()?;
    let remote = Remote::new(
        "https://api.apifox.com",
        &source.external_project_id,
        &token,
    )?;
    sync_with(state, source, selection, &remote)
}

fn sync_with(
    state: &DatabaseState,
    source: &SourceRow,
    selection: &Selection,
    remote: &Remote,
) -> Result<ApiSyncSummary, String> {
    let db = state.connect()?;
    let now = Utc::now().to_rfc3339();
    let mut check = Check {
        checked_at: now.clone(),
        scope: "全部接口".into(),
        ..Default::default()
    };
    let mut delta = Delta::default();
    let ids = sync_scope(&db, &source.id, selection)?;
    let full = ids.is_empty() && selection.module.is_empty() && selection.tag.is_empty();
    let mut recovered = HashSet::new();
    let mut title = source.apifox_project_name.clone();
    match remote.catalog() {
        Ok(catalog) => {
            let mut counts = HashMap::new();
            let mut titles = HashMap::new();
            let mut remote_counts = HashMap::new();
            for row in &catalog.entries {
                *remote_counts.entry(row.id).or_insert(0) += 1;
                *titles
                    .entry((&row.module, &row.method, &row.path, &row.title))
                    .or_insert(0) += 1;
                let count = counts
                    .entry((&row.module, &row.method, &row.path))
                    .or_insert(0);
                if *count > 0 {
                    check.duplicates += 1;
                }
                *count += 1;
            }
            let key = |row: &EntryInfo| format!("{}:{}", row.module, row.id);
            let label_id = |row: &EntryInfo| {
                if remote_counts.get(&row.id) == Some(&1) {
                    row.id.to_string()
                } else {
                    key(row)
                }
            };
            let inventory = catalog.entries.iter().map(key).collect::<HashSet<_>>();
            if !full {
                check.scope = if !selection.tag.is_empty() {
                    format!("目录 {} · 核查所在模块", selection.tag)
                } else if !selection.module.is_empty() {
                    format!(
                        "模块 {}",
                        catalog
                            .modules
                            .get(&selection.module)
                            .unwrap_or(&selection.module)
                    )
                } else {
                    "指定接口".into()
                };
            }
            let directory = !selection.tag.is_empty();
            let directory_module = if directory && catalog.modules.len() > 1 {
                catalog
                    .modules
                    .iter()
                    .find(|(_, label)| tag_includes(&selection.tag, label))
                    .map(|(id, _)| id)
            } else {
                None
            };
            // 清单未必携带目录。检查该模块后只保存归属这个目录或刚从它移走的条目。
            let requested = catalog
                .entries
                .iter()
                .filter(|row| {
                    if directory {
                        return directory_module.is_none_or(|module| module == &row.module)
                            || ids.contains(&key(row));
                    }
                    (ids.is_empty() || ids.contains(&row.id.to_string()) || ids.contains(&key(row)))
                        && (selection.module.is_empty() || row.module == selection.module)
                })
                .collect::<Vec<_>>();
            let returned = requested
                .iter()
                .flat_map(|row| [key(row), row.id.to_string()])
                .collect::<HashSet<_>>();
            for id in ids.difference(&returned) {
                check.failed.push(Issue {
                    id: id.clone(),
                    label: format!("接口 {id}"),
                    reason: "清单未返回此 ID，已保留旧数据".into(),
                    ..Default::default()
                });
            }
            if requested.is_empty()
                && !selection.module.is_empty()
                && !catalog.modules.contains_key(&selection.module)
            {
                return Err("清单中未找到该模块。".into());
            }
            check.expected = Some(requested.len() + check.failed.len());
            let mut queue = batches(requested.into_iter());
            let mut stop_reason: Option<String> = None;
            while let Some(batch) = queue.pop_front() {
                let result = if let Some(reason) = &stop_reason {
                    Err(reason.clone())
                } else {
                    remote.export(&batch, &catalog)
                };
                match result {
                    Ok((mut items, doc)) => {
                        if let Some(label) = doc
                            .pointer("/info/title")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            title = if catalog.modules.len() > 1 {
                                "多模块接口文档".into()
                            } else {
                                label.to_string()
                            };
                        }
                        for (item, row) in items.iter_mut().zip(&batch) {
                            item.unambiguous =
                                counts.get(&(&row.module, &row.method, &row.path)) == Some(&1);
                            item.unique_title =
                                titles.get(&(&row.module, &row.method, &row.path, &row.title))
                                    == Some(&1);
                            item.unique_remote = remote_counts.get(&row.id) == Some(&1);
                            if !directory
                                || ids.contains(&key(row))
                                || item.tags.iter().any(|t| tag_includes(t, &selection.tag))
                            {
                                recovered.insert(label_id(row));
                                recovered.insert(key(row));
                            }
                        }
                        if directory {
                            items.retain(|item| {
                                ids.contains(&format!("{}:{}", item.module_id, item.remote_id))
                                    || item.tags.iter().any(|t| tag_includes(t, &selection.tag))
                            });
                        }
                        check.received += batch.len();
                        if items.is_empty() {
                            continue;
                        }
                        let changes = persist_batch(
                            &db,
                            &source.id,
                            items,
                            Some(doc),
                            &now,
                            &catalog.default_module,
                        )?;
                        delta.added += changes.added;
                        delta.updated += changes.updated;
                    }
                    Err(reason) => {
                        let retry_smaller = reason.contains("32 MB")
                            || reason.contains("缺少接口")
                            || reason.contains("标题不一致")
                            || reason.contains("ID 不一致")
                            || reason.contains("备用导出缺少原始 ID")
                            || ["HTTP 413", "HTTP 422", "HTTP 400"]
                                .iter()
                                .any(|kind| reason.contains(kind));
                        if batch.len() > 1 && retry_smaller && stop_reason.is_none() {
                            let (a, b) = batch.split_at(batch.len() / 2);
                            queue.push_front(b.to_vec());
                            queue.push_front(a.to_vec());
                            continue;
                        }
                        if reason.contains("HTTP 429")
                            || reason.contains("HTTP 401")
                            || reason.contains("HTTP 403")
                            || reason.contains("无法连接")
                            || reason.contains("超出指定")
                        {
                            stop_reason = Some(reason.clone());
                        }
                        for row in batch {
                            let mut field_names = String::new();
                            if stop_reason.is_none()
                                && (reason.contains("缺少接口") || reason.contains("HTTP 422"))
                            {
                                match remote.field_names(row) {
                                    Ok(names) => field_names = names,
                                    Err(e)
                                        if e.contains("HTTP 429")
                                            || e.contains("HTTP 401")
                                            || e.contains("无法连接") =>
                                    {
                                        stop_reason = Some(e)
                                    }
                                    Err(_) => {}
                                }
                            }
                            check.failed.push(Issue {
                                id: label_id(row),
                                label: format!(
                                    "{} · {} {}",
                                    row.title,
                                    row.method,
                                    row.path.split('?').next().unwrap_or("")
                                ),
                                field_names,
                                method: row.method.clone(),
                                module: row.module.clone(),
                                reason: reason.clone(),
                            });
                        }
                    }
                }
            }
            // 清单已经完整。即使个别详情失败，也要保留待确认的缺失项，避免单项重试误报成功。
            if full {
                delta.removed = reconcile(
                    &db,
                    &source.id,
                    &inventory,
                    &selection.confirm_removed,
                    &mut check,
                    &now,
                )?;
            }
        }
        Err(reason) => {
            // 兼容仅授予旧导出权限的项目，不允许兼容模式覆盖按 ID 核对过的数据。
            let known=db.query_row("SELECT EXISTS(SELECT 1 FROM api_endpoints WHERE source_id=?1 AND remote_id<>'')",[&source.id],|r|r.get::<_,bool>(0)).map_err(err)?;
            if known
                || !full
                || !(reason.contains("HTTP 403")
                    || reason.contains("HTTP 404")
                    || reason.contains("HTTP 405"))
            {
                return Err(reason);
            }
            let documents = fetch_project_documents_from(
                remote.host,
                &source.external_project_id,
                remote.token,
            )?;
            let (root, document_title, _, items) = parse_project_documents(documents, &source.id)?;
            title = document_title;
            check.received = items.len();
            delta = persist_batch(&db, &source.id, items, None, &now, "")?;
            db.execute(
                "UPDATE api_sources SET openapi_document_json=?2 WHERE id=?1",
                params![source.id, root.to_string()],
            )
            .map_err(err)?;
            check.note =
                "清单不可用，已兼容导入 OpenAPI。相同方法和路径可能缺失，未移除旧接口。".into();
        }
    }
    let prior: Option<String> = db
        .query_row(
            "SELECT summary_json FROM api_sync_results WHERE source_id=?1",
            [&source.id],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if let Some(old) = prior.and_then(|s| serde_json::from_str::<Check>(&s).ok()) {
        check.last_complete_at = old.last_complete_at;
        // 重试期间暂时断网时仍可用上一次核对过的字段名称查找，查找线索不用于接口测试。
        let previous = old
            .failed
            .iter()
            .map(|issue| ((&issue.id, &issue.module, &issue.label), &issue.field_names))
            .collect::<HashMap<_, _>>();
        for issue in &mut check.failed {
            if issue.field_names.is_empty() {
                if let Some(fields) = previous.get(&(&issue.id, &issue.module, &issue.label)) {
                    issue.field_names.clone_from(fields);
                }
            }
        }
        if !full {
            if !old.note.is_empty() {
                check.note = old.note;
            }
            check.missing = old.missing;
            let unresolved = old
                .failed
                .into_iter()
                .filter(|issue| {
                    !recovered.contains(&issue.id)
                        && !check.failed.iter().any(|row| row.id == issue.id)
                })
                .collect::<Vec<_>>();
            check.failed.extend(unresolved);
        }
    }
    if !full
        && check.last_complete_at.is_none()
        && check.note.is_empty()
        && check.failed.is_empty()
        && check.missing.is_empty()
    {
        check.note = "本次已核对选中范围。请完整同步一次以核对全部接口。".into();
    }
    let total: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM api_endpoints WHERE source_id=?1",
            [&source.id],
            |r| r.get(0),
        )
        .map_err(err)?;
    check.added = delta.added;
    check.updated = delta.updated;
    check.removed = delta.removed;
    let status = if check.received == 0 && !check.failed.is_empty() {
        if total > 0 {
            "stale"
        } else {
            "error"
        }
    } else if check.failed.is_empty() && check.missing.is_empty() && check.note.is_empty() {
        "ready"
    } else {
        "partial"
    };
    check.checked_at = Utc::now().to_rfc3339();
    if full && status == "ready" {
        check.last_complete_at = Some(check.checked_at.clone());
    }
    let error = match status {
        "stale" => format!(
            "本次未取得有效定义，{} 项待重试。正在使用上次缓存。",
            check.failed.len()
        ),
        "error" => format!("本次未取得有效定义，{} 项待重试。", check.failed.len()),
        _ if !check.note.is_empty() => check.note.clone(),
        "partial" => format!(
            "{} 项待重试，{} 项待核对。已保留上次可用内容。",
            check.failed.len(),
            check.missing.len()
        ),
        _ => String::new(),
    };
    let tx = db.unchecked_transaction().map_err(err)?;
    let synced = if check.received > 0 || status == "ready" {
        Some(check.checked_at.clone())
    } else {
        source.last_synced_at.clone()
    };
    tx.execute("UPDATE api_sources SET document_title=CASE WHEN ?2='' THEN document_title ELSE ?2 END,openapi_version='3.1',sync_status=?3,endpoint_count=?4,last_synced_at=?5,last_error=?6,updated_at=?7 WHERE id=?1",
        params![source.id,title,status,total,synced,error,now]).map_err(err)?;
    tx.execute("INSERT OR REPLACE INTO api_sync_results(source_id,summary_json,checked_at) VALUES(?1,?2,?3)",params![source.id,json!(check).to_string(),check.checked_at]).map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(ApiSyncSummary {
        source_id: source.id.clone(),
        project_name: source.apifox_project_name.clone(),
        status: status.into(),
        added: delta.added,
        updated: delta.updated,
        removed: delta.removed,
        total: total as usize,
        synced_at: synced,
        error,
    })
}

#[tauri::command]
pub fn api_sync_check(
    state: tauri::State<'_, DatabaseState>,
    source_id: String,
) -> Result<Option<Check>, String> {
    let raw: Option<String> = state
        .connect()?
        .query_row(
            "SELECT summary_json FROM api_sync_results WHERE source_id=?1",
            [source_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    raw.map(|v| serde_json::from_str(&v).map_err(|_| "无法读取同步结果。".to_owned()))
        .transpose()
}

#[tauri::command]
pub fn api_change_log(
    state: tauri::State<'_, DatabaseState>,
    source_id: String,
    endpoint_id: Option<String>,
    before: Option<i64>,
) -> Result<Vec<Value>, String> {
    let db = state.connect()?;
    let mut statement=db.prepare("SELECT id,endpoint_id,title,method,path,kind,changes_json,changed_at FROM api_changes WHERE source_id=?1 AND (?2 IS NULL OR endpoint_id=?2) AND id<?3 ORDER BY id DESC LIMIT 50").map_err(err)?;
    let rows=statement.query_map(params![source_id,endpoint_id,before.unwrap_or(i64::MAX)],|row|{
        let get=|i|row.get::<_,String>(i);
        Ok(json!({"id":row.get::<_,i64>(0)?,"endpointId":get(1)?,"title":get(2)?,"method":get(3)?,"path":get(4)?,"kind":get(5)?,"changes":serde_json::from_str::<Vec<String>>(&get(6)?).unwrap_or_default(),"at":get(7)?}))
    }).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}

#[tauri::command]
pub fn set_api_favorite(
    state: tauri::State<'_, DatabaseState>,
    endpoint_id: String,
    favorite: bool,
) -> Result<(), String> {
    if state
        .connect()?
        .execute(
            "UPDATE api_endpoints SET is_favorite=?2 WHERE id=?1",
            params![endpoint_id, favorite],
        )
        .map_err(err)?
        == 0
    {
        return Err("该接口已不存在。".into());
    }
    Ok(())
}

#[tauri::command]
pub fn api_project_link(
    state: tauri::State<'_, DatabaseState>,
    repository_path: String,
    source_id: Option<String>,
) -> Result<Option<String>, String> {
    let db = state.connect()?;
    if let Some(id) = source_id {
        let allowed = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM repository_assets WHERE path=?1 COLLATE NOCASE)",
                [&repository_path],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?;
        if !allowed {
            return Err("请选择已有的项目资产。".into());
        }
        if id.is_empty() {
            db.execute(
                "DELETE FROM api_project_links WHERE repository_path=?1",
                [&repository_path],
            )
            .map_err(err)?;
        } else {
            db.execute("INSERT INTO api_project_links(repository_path,source_id) VALUES(?1,?2) ON CONFLICT(repository_path) DO UPDATE SET source_id=excluded.source_id",params![repository_path,id]).map_err(err)?;
        }
    }
    linked_source(&db, &repository_path)
}

pub(crate) fn linked_source(
    db: &rusqlite::Connection,
    repository_path: &str,
) -> Result<Option<String>, String> {
    // 明确关联优先。旧映射有多个来源时由用户选择，不能按数据库返回顺序猜一个。
    db.query_row("WITH links AS (
        SELECT source_id,1 AS priority FROM api_project_links WHERE replace(repository_path,'/','\\')=replace(?1,'/','\\') COLLATE NOCASE
        UNION ALL SELECT s.id,2 FROM api_sources s JOIN project_profiles p ON s.project_profile_id=p.id
            WHERE replace(p.repository_path,'/','\\')=replace(?1,'/','\\') COLLATE NOCASE
        ) SELECT min(source_id) FROM links WHERE priority=(SELECT min(priority) FROM links) HAVING count(DISTINCT source_id)=1",
        [repository_path],|row|row.get(0)).optional().map_err(err)
}

// OpenAPI 每个方法和路径只能有一个定义。相同组合的第 N 个接口放在第 N 份规范中。
pub(super) fn tag_parts(
    state: &DatabaseState,
    source: &str,
    tag: &str,
    part: usize,
) -> Result<(usize, Option<Value>), String> {
    let db = state.connect()?;
    let mut statement=db.prepare("SELECT e.path,e.method,e.tags_json,m.batch_id,e.title,e.document_json,e.operation_id,e.description
        FROM api_endpoints e LEFT JOIN api_export_members m ON m.endpoint_id=e.id WHERE e.source_id=?1 ORDER BY e.path,e.method,e.remote_id,e.id").map_err(err)?;
    let mut rows = statement.query([source]).map_err(err)?;
    let mut parts = 0;
    let mut has_native = false;
    let mut count = HashMap::<(String, String), usize>::new();
    let mut selected = BTreeMap::<String, Vec<(String, String)>>::new();
    let mut root = json!({"openapi":"3.1.0","info":{"title":"接口文档","version":"1.0"},"paths":{},"components":{}});
    while let Some(row) = rows.next().map_err(err)? {
        let get = |i| row.get::<_, String>(i).map_err(err);
        let tags = tags_from_json(get(2)?);
        if !tags.iter().any(|t| tag_includes(t, tag)) {
            continue;
        }
        let path = get(0)?;
        let method = get(1)?.to_ascii_lowercase();
        let n = count.entry((path.clone(), method.clone())).or_insert(0);
        *n += 1;
        parts = parts.max(*n);
        let batch: Option<String> = row.get(3).map_err(err)?;
        has_native |= batch.is_some();
        if part != *n {
            continue;
        }
        if let Some(key) = batch {
            selected.entry(key).or_default().push((path, method));
        } else {
            let mut item: Value =
                serde_json::from_str(&get(5)?).map_err(|_| "缓存详情无法解析。")?;
            if !item.is_object() {
                continue;
            }
            item["tags"] = json!(tags);
            item["summary"] = json!(get(4)?);
            item["operationId"] = json!(get(6)?);
            item["description"] = json!(get(7)?);
            item.as_object_mut().unwrap().remove("warnings");
            root["paths"][&path][&method] = item;
        }
    }
    if !has_native {
        return Ok((parts, None));
    }
    if part == 0 || part > parts {
        return Err("接口分卷不存在。".into());
    }
    let mut batches = selected.into_iter().collect::<Vec<_>>();
    batches.sort_by(|a, b| a.1.first().cmp(&b.1.first()));
    for (index, (batch, items)) in batches.into_iter().enumerate() {
        let raw: String = db
            .query_row(
                "SELECT document_json FROM api_export_batches WHERE source_id=?1 AND id=?2",
                params![source, batch],
                |r| r.get(0),
            )
            .map_err(err)?;
        let doc: Value = serde_json::from_str(&raw).map_err(|_| "分批缓存异常，请重新同步。")?;
        super::export::merge(&mut root, doc, &items, index + 1)?;
    }
    Ok((parts, Some(root)))
}
