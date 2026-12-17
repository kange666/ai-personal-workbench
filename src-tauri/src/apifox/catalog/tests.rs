use super::*;
use std::io::{BufRead, BufReader};
use std::thread;

struct TempDb(std::path::PathBuf);
impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn setup() -> (TempDb, DatabaseState, SourceRow) {
    let dir = TempDb(std::env::temp_dir().join(format!("astrion-api-{}", uuid::Uuid::new_v4())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let db = DatabaseState::new(dir.0.join("test.sqlite")).unwrap();
    let id = save_api_source_record(
        &db,
        &ApiSourceUpdate {
            id: String::new(),
            external_project_id: "123".into(),
            apifox_project_name: "验证文档".into(),
        },
    )
    .unwrap();
    let source = source_row(&db, &id).unwrap();
    (dir, db, source)
}

fn modules() -> Value {
    json!({"success":true,"data":[{"id":1,"name":"默认模块","isDefault":true},{"id":"2","name":"订单"}]})
}

fn entry(id: u64, name: &str) -> Value {
    json!({"id":id,"moduleId":if id==13 {2}else{1},"name":name,"path":"/get","method":"post"})
}

fn api(name: &str, field: &str) -> Value {
    json!({"data":{"openapi":"3.1.0","info":{"title":"模拟项目","version":"1"},"paths":{"/get":{"post":{
        "summary":name,"operationId":"read","tags":["查询"],
        "parameters":[{"in":"query","name":field,"description":"项目编号","schema":{"type":"string"},"example":"never-index-parameters"}],
        "requestBody":{"content":{"application/json":{"schema":{"type":"object","properties":{"filter":{"type":"array","items":{"type":"object","properties":{"filterKey":{"type":"string","description":"筛选条件"}}}}}}}}},
        "responses":{"200":{"description":"成功","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Item"}}}}}
    }}},"components":{"schemas":{"Item":{"type":"object","properties":{"owner":{"type":"string","description":"归属人","example":"never-index-response"}}}}}}})
}

// 接口名称、路径、operationId 均允许重复。每个 POST 断言所选原始 ID，避免用全量导出来冒充按 ID 读取。
fn run(
    state: &DatabaseState,
    source: &SourceRow,
    selection: Selection,
    requests: Vec<(&'static str, Value)>,
) -> Result<ApiSyncSummary, String> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        for (expected, response) in requests {
            let start = Instant::now();
            let mut stream = loop {
                if let Ok((s, _)) = listener.accept() {
                    break s;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "未收到 {expected}"
                );
                thread::sleep(Duration::from_millis(5));
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            let mut size = 0;
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                if header.trim().is_empty() {
                    break;
                }
                if let Some(length) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    size = length.trim().parse().unwrap();
                }
            }
            let alternate = expected.starts_with("alternate/");
            let expected = expected.strip_prefix("alternate/").unwrap_or(expected);
            let (module, target) = expected.split_once(':').unwrap_or(("", expected));
            if target.split(',').all(|i| i.parse::<u64>().is_ok()) {
                let ids = target
                    .split(',')
                    .map(|i| i.parse::<u64>().unwrap())
                    .collect::<Vec<_>>();
                let id = ids[0];
                let route = if alternate {
                    "POST /api/v1/projects/123/export-openapi "
                } else {
                    "POST /v1/projects/123/export-openapi?locale=zh-CN "
                };
                assert!(request.starts_with(route), "{request}");
                let mut body = vec![0; size];
                reader.read_exact(&mut body).unwrap();
                let payload: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(
                    payload["moduleId"],
                    module
                        .parse::<u64>()
                        .unwrap_or(if id == 13 { 2 } else { 1 })
                );
                assert_eq!(
                    payload["scope"],
                    json!({"type":"SELECTED_ENDPOINTS","selectedEndpointIds":ids})
                );
                assert_eq!(payload["options"]["includeApifoxExtensionProperties"], true);
                assert_eq!(payload.get("exportFormat").is_none(), alternate);
            } else {
                assert!(
                    request.starts_with(&format!("GET /api/v1/projects/123/{expected}")),
                    "{request}"
                );
            }
            let code = response.as_u64().unwrap_or(200);
            let body = response.to_string();
            write!(stream,"HTTP/1.1 {code} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let remote = Remote::new(&host, "123", "fixture").unwrap();
    let result = sync_with(state, source, &selection, &remote);
    server.join().unwrap();
    result
}

fn page(items: Value) -> Value {
    json!({"meta":{"nextPage":null,"total":items.as_array().unwrap().len()},"data":items})
}

fn search(db: &DatabaseState, query: &str) -> Vec<ApiEndpointSummary> {
    matching_endpoints(
        db,
        String::new(),
        Some(ApiEndpointFilter {
            query: query.into(),
            ..Default::default()
        }),
    )
    .unwrap()
}

fn status(db: &DatabaseState) -> Check {
    let summary: String = db
        .connect()
        .unwrap()
        .query_row("SELECT summary_json FROM api_sync_results", [], |r| {
            r.get(0)
        })
        .unwrap();
    serde_json::from_str(&summary).unwrap()
}

#[test]
fn same_number_in_different_modules_and_no_page_metadata_are_safe() {
    let (_dir, db, source) = setup();
    let one = entry(11, "查询");
    let mut other = one.clone();
    other["moduleId"] = json!(2);
    let result = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis?page=1", json!({"data":[one]})),
            ("http-apis?page=2", json!({"data":[other]})),
            ("http-apis?page=3", json!({"data":[]})),
            ("1:11", api("查询", "oneField")),
            ("2:11", api("查询", "twoField")),
        ],
    )
    .unwrap();
    assert_eq!((result.total, result.added), (2, 2));
    let first = search(&db, "oneField").pop().unwrap();
    let second = search(&db, "twoField").pop().unwrap();
    assert_ne!(first.id, second.id);
    let result = run(
        &db,
        &source,
        Selection {
            module: "2".into(),
            ids: vec!["11".into()],
            ..Default::default()
        },
        vec![
            ("modules", modules()),
            ("http-apis", page(json!([one, other]))),
            ("2:11", api("查询", "changedField")),
        ],
    )
    .unwrap();
    assert_eq!(result.updated, 1);
    assert_eq!(search(&db, "oneField")[0].id, first.id);
    assert_eq!(search(&db, "changedField")[0].id, second.id);
    assert!(search(&db, "changedField")[0].changed);
}

#[test]
fn resyncing_folder_finds_new_entries_and_keeps_other_folders_untouched() {
    let (_dir, db, source) = setup();
    let mut other = api("另一个目录", "otherField");
    other["data"]["paths"]["/get"]["post"]["tags"] = json!(["其他"]);
    let result = run(
        &db,
        &source,
        Selection {
            tag: "默认模块/查询".into(),
            ..Default::default()
        },
        vec![
            ("modules", modules()),
            (
                "http-apis",
                page(json!([
                    entry(11, "新接口"),
                    entry(12, "另一个目录"),
                    entry(13, "其他模块")
                ])),
            ),
            ("11", api("新接口", "newField")),
            ("12", other),
        ],
    )
    .unwrap();
    assert_eq!((result.total, result.added), (1, 1));
    assert!(search(&db, "otherField").is_empty());
    assert_eq!(search(&db, "newField").len(), 1);
}

#[test]
fn mismatched_remote_operation_is_not_written_to_the_requested_id() {
    let (_dir, db, source) = setup();
    let mut invalid = api("样例", "wrongField");
    invalid["data"]["paths"]["/get"]["post"]["x-apifox-id"] = json!(999);
    let result = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", page(json!([entry(11, "样例")]))),
            ("11", invalid),
        ],
    )
    .unwrap();
    assert_eq!((result.total, result.status.as_str()), (0, "error"));
    assert_eq!(status(&db).failed[0].id, "11");
}

#[test]
fn rejected_batch_retries_by_id_and_only_failed_refresh_uses_cache() {
    let (_dir, db, source) = setup();
    let mut other = entry(12, "按编码查询");
    other["path"] = json!("/other");
    let inventory = page(json!([entry(11, "查询"), other]));
    let mut response = api("查询", "id");
    response["data"]["paths"]["/get"]["post"]["parameters"][0]["schema"]["description"] =
        json!("资产编号");
    response["data"]["paths"]["/get"]["post"]["responses"]["200"]["description"] =
        json!("资产集合");
    let report=run(&db,&source,Selection::default(),vec![
        ("modules",modules()),("http-apis",inventory.clone()),("11,12",json!(422)),
        ("11",response),("12",json!(422)),
        ("http-apis/12",json!({"data":{"id":12,"moduleId":1,"name":"按编码查询","method":"post","path":"/other",
        "parameters":{"query":[{"name":"clientCode","example":"private-sample"}]},
        "requestBody":{"jsonSchema":{"properties":{"contact":{"type":"string","default":"private-default"}}}},
        "responses":[{"jsonSchema":{"properties":{"clientName":{"type":"string","example":"private-content"}}}}]}}))
    ]).unwrap();
    assert_eq!(
        (report.status.as_str(), report.added, report.total),
        ("partial", 1, 1)
    );
    assert_eq!(status(&db).added, 1);
    assert_eq!(status(&db).failed[0].id, "12");
    let gap = &status(&db).failed[0];
    assert!(
        gap.field_names.contains("clientCode")
            && gap.field_names.contains("clientName")
            && gap.field_names.contains("contact")
    );
    assert!(!gap.field_names.contains("private"));
    let hits =
        crate::database::search_rows(&db.connect().unwrap(), "post clientCode", "接口", 0).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].route.contains("issue=12") && hits[0].route.contains("history=1"));
    assert_eq!(search(&db, "POST 资产集合 资产编号").len(), 1);
    let latest = source_row(&db, &source.id).unwrap();
    let failed = run(
        &db,
        &latest,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", inventory),
            ("11,12", json!(503)),
        ],
    )
    .unwrap();
    assert_eq!(failed.status, "stale");
    assert_eq!(failed.synced_at, latest.last_synced_at);
    assert_eq!(status(&db).failed.len(), 2);
    assert_eq!(
        crate::database::search_rows(&db.connect().unwrap(), "clientCode", "接口", 0)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(search(&db, "资产编号").len(), 1);
}

#[test]
fn identical_paths_titles_and_methods_remain_individually_searchable_by_request_and_response() {
    let (_dir, db, source) = setup();
    let mut second = api("查询", "orderId");
    second["data"]["paths"]["/get"]["post"]["x-apifox-api-id"] = json!("12");
    let property = &mut second["data"]["components"]["schemas"]["Item"]["properties"]["owner"];
    property["description"] = json!("开单人");
    property["type"] = json!("integer");
    let all = page(json!([entry(11, "查询"), entry(12, "查询")]));
    let report = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", all.clone()),
            ("11", api("查询", "customerId")),
            ("12", second.clone()),
        ],
    )
    .unwrap();
    assert_eq!((report.status.as_str(), report.added), ("ready", 2));
    assert_eq!(search(&db, "POST 查询 /get").len(), 2);
    assert_eq!(search(&db, "customerId 归属人")[0].remote_id, "11");
    assert_eq!(search(&db, "orderId 开单人")[0].remote_id, "12");
    second["data"]["components"]["schemas"]["Item"]["properties"]["owner"]["type"] =
        json!("string");
    run(
        &db,
        &source,
        Selection {
            ids: vec!["12".into()],
            ..Default::default()
        },
        vec![("modules", modules()), ("http-apis", all), ("12", second)],
    )
    .unwrap();
    let notes: String = db
        .connect()
        .unwrap()
        .query_row(
            "SELECT changes_json FROM api_changes WHERE kind='updated'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(notes.contains("integer") && notes.contains("string") && notes.contains("owner"));
    assert_eq!(status(&db).updated, 1);
}

#[test]
fn keeps_same_method_path_across_pages_modules_and_recovers_failed_ids() {
    let (_dir, db, source) = setup();
    let all = json!([
        entry(11, "根据公司查询"),
        entry(12, "根据姓名查询"),
        entry(13, "根据姓名查询")
    ]);
    let first = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            (
                "http-apis?page=1",
                json!({"data":[all[0],all[1]],"meta":{"nextPage":2,"total":3}}),
            ),
            (
                "http-apis?page=2",
                json!({"data":{"items":[all[2]],"meta":{"nextPage":null,"total":3}}}),
            ),
            ("11", api("根据公司查询", "companyId")),
            ("12", api("根据姓名查询", "userName")),
            ("13", api("根据姓名查询", "ownerName")),
        ],
    )
    .unwrap();
    assert_eq!(
        (first.status.as_str(), first.added, first.total),
        ("ready", 3, 3)
    );
    let check = status(&db);
    assert_eq!(
        (check.received, check.expected, check.duplicates),
        (3, Some(3), 1)
    );
    let complete_at = check.last_complete_at.unwrap();
    assert_eq!(search(&db, "post /get").len(), 3);
    assert_eq!(search(&db, "根据姓名查询").len(), 2);
    assert!(search(&db, "never-index").is_empty());
    assert_eq!(search(&db, "filterKey 筛选条件").len(), 3);
    assert_eq!(search(&db, "归属人 owner").len(), 3);
    let item = search(&db, "POST userName").pop().unwrap();
    assert_eq!(item.remote_id, "12");
    assert!(item.field_match.contains("userName"));
    db.connect()
        .unwrap()
        .execute(
            "UPDATE api_endpoints SET is_favorite=1 WHERE id=?1",
            [&item.id],
        )
        .unwrap();
    for (n, name) in [(1, "根据公司查询"), (2, "根据姓名查询")] {
        let (parts, document) = tag_parts(&db, &source.id, "默认模块/查询", n).unwrap();
        assert_eq!(parts, 2);
        let filtered =
            build_tag_openapi_document(document.unwrap(), "默认模块/查询", "3.1").unwrap();
        assert_eq!(filtered["paths"]["/get"]["post"]["summary"], name);
    }
    let retry = run(
        &db,
        &source,
        Selection {
            module: "1".into(),
            ..Default::default()
        },
        vec![
            ("modules", modules()),
            ("http-apis", page(all.clone())),
            ("11", api("根据公司查询", "companyId")),
            ("12", json!(503)),
        ],
    )
    .unwrap();
    assert_eq!(
        (retry.status.as_str(), retry.updated, retry.total),
        ("partial", 0, 3)
    );
    assert_eq!(status(&db).failed[0].id, "12");
    assert_eq!(status(&db).last_complete_at.as_ref(), Some(&complete_at));
    assert_eq!(search(&db, "userName")[0].id, item.id);
    let fixed = run(
        &db,
        &source,
        Selection {
            ids: vec!["12".into()],
            ..Default::default()
        },
        vec![
            ("modules", modules()),
            ("http-apis", page(all.clone())),
            ("12", api("根据姓名查询", "newName")),
        ],
    )
    .unwrap();
    assert_eq!(
        (fixed.status.as_str(), fixed.updated, fixed.total),
        ("ready", 1, 3)
    );
    assert_eq!(status(&db).last_complete_at.as_ref(), Some(&complete_at));
    let updated = search(&db, "newName").pop().unwrap();
    assert_eq!(updated.id, item.id);
    assert!(updated.favorite);
    let notes: String = db
        .connect()
        .unwrap()
        .query_row(
            "SELECT changes_json FROM api_changes WHERE kind='updated'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        notes.contains("newName") && notes.contains("userName") && !notes.contains("never-index")
    );
    let reduced = || {
        vec![
            ("modules", modules()),
            ("http-apis", page(json!([all[0], all[2]]))),
            ("11", api("根据公司查询", "companyId")),
            ("13", api("根据姓名查询", "ownerName")),
        ]
    };
    let missing = run(&db, &source, Selection::default(), reduced()).unwrap();
    assert_eq!(
        (missing.status.as_str(), missing.removed, missing.total),
        ("partial", 0, 3)
    );
    assert_eq!(status(&db).missing[0].id, item.id);
    let confirmed = run(
        &db,
        &source,
        Selection {
            confirm_removed: vec![updated.id, search(&db, "companyId")[0].id.clone()],
            ..Default::default()
        },
        reduced(),
    )
    .unwrap();
    assert_eq!(
        (
            confirmed.status.as_str(),
            confirmed.removed,
            confirmed.total
        ),
        ("ready", 1, 2)
    );
    assert_eq!(search(&db, "companyId").len(), 1);
}

#[test]
fn alternate_export_needs_identity_for_ambiguous_definitions_even_on_single_retry() {
    let (_dir, db, source) = setup();
    let both = page(json!([entry(11, "查询"), entry(12, "查询")]));
    run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", both.clone()),
            ("11", api("查询", "clientNumber")),
            ("12", api("查询", "orderNumber")),
        ],
    )
    .unwrap();
    let original = search(&db, "clientNumber").pop().unwrap();
    let one = Selection {
        ids: vec!["11".into()],
        ..Default::default()
    };
    let retry = |response: Value| {
        run(
            &db,
            &source,
            one.clone(),
            vec![
                ("modules", modules()),
                ("http-apis", both.clone()),
                ("11", json!(403)),
                ("alternate/11", response),
            ],
        )
        .unwrap()
    };
    let failed = retry(api("查询", "orderNumber"));
    assert_eq!(failed.status, "stale");
    assert!(status(&db).failed[0].reason.contains("缺少原始 ID"));
    assert_eq!(search(&db, "clientNumber")[0].id, original.id);
    assert_eq!(search(&db, "orderNumber").len(), 1);

    let mut changed = api("按区域查询", "regionCode");
    changed["data"]["paths"]["/get"]["post"]["x-apifox-id"] = json!("11");
    changed["data"]["paths"]["/get"]["post"]["x-apifox-api-id"] = json!(12);
    assert_eq!(retry(changed.clone()).status, "stale");
    assert!(search(&db, "regionCode").is_empty());
    changed["data"]["paths"]["/get"]["post"]["x-apifox-api-id"] = json!(11);
    let updated = retry(changed);
    assert_eq!(
        (updated.status.as_str(), updated.updated, updated.total),
        ("ready", 1, 2)
    );
    assert_eq!(search(&db, "regionCode 按区域查询")[0].id, original.id);
    assert!(search(&db, "clientNumber").is_empty());
    assert_eq!(search(&db, "orderNumber")[0].remote_id, "12");
}

#[test]
fn retry_does_not_exceed_the_explicit_or_implicit_page_limit() {
    let (_dir, db, source) = setup();
    let rows = (100..634).map(|id| entry(id, "样例")).collect::<Vec<_>>();
    for explicit in [true, false] {
        let mut requests = vec![("modules", modules())];
        if explicit {
            requests.push(("http-apis?page=1&perPage=1000 ", json!(422)));
        }
        let first = if explicit {
            "http-apis?page=1&perPage=200 "
        } else {
            "http-apis?page=1&perPage=1000 "
        };
        let mut meta = json!({"total":534,"page":1,"nextPage":2});
        if !explicit {
            meta["perPage"] = json!("200");
        }
        requests.push((first, json!({"data":&rows[..200],"meta":meta})));
        requests.push((
            "http-apis?page=2",
            json!({"data":&rows[199..399],"meta":{"total":534,"page":2,"nextPage":3}}),
        ));
        for (i, chunk) in rows.chunks(100).enumerate() {
            requests.push((
                if i == 0 {
                    "http-apis?page=1&perPage=100 "
                } else {
                    "http-apis?page="
                },
                json!({"data":chunk,"meta":{"total":534,"page":i+1,"totalPages":6,"perPage":100}}),
            ));
        }
        requests.push(("100", api("样例", "selectedKey")));
        let result = run(
            &db,
            &source,
            Selection {
                ids: vec!["100".into()],
                ..Default::default()
            },
            requests,
        )
        .unwrap();
        assert_eq!(result.total, 1);
        assert_eq!(status(&db).received, 1);
        assert_eq!(status(&db).duplicates, 533);
        assert_eq!(search(&db, "selectedKey")[0].remote_id, "100");
    }
}

#[test]
fn absolute_url_keeps_openapi_parameters_and_literal_escapes() {
    let (_dir, db, source) = setup();
    let mut row = entry(11, "按编号查询");
    row["path"] = json!("https://example.invalid/teams/{teamId}/items/{id}?format=short#example");
    let mut doc = api("按编号查询", "teamId");
    let paths = doc["data"]["paths"].as_object_mut().unwrap();
    let op = paths.remove("/get").unwrap();
    paths.insert("/teams/{teamId}/items/{id}".into(), op);
    let result = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", page(json!([row]))),
            ("11", doc),
        ],
    )
    .unwrap();
    assert_eq!(result.status, "ready");
    assert_eq!(search(&db, "teamId")[0].path, "/teams/{teamId}/items/{id}");
    assert_eq!(
        catalog_path(&json!({"path":"https://example.invalid/a%2Fb/%7Bliteral%7D/{id}"})),
        "/a%2Fb/%7Bliteral%7D/{id}"
    );
    assert_eq!(
        catalog_path(&json!({"path":"https://example.invalid?to=/wrong"})),
        "/"
    );
    assert_eq!(
        catalog_path(&json!({"path":"https://example.invalid/items/a b?key={key}"})),
        "/items/a%20b"
    );
    assert_eq!(catalog_path(&json!({"path":"/local/{id}"})), "/local/{id}");
}

#[test]
fn overlapping_pages_restart_once_and_only_export_the_complete_new_inventory() {
    let (_dir, db, source) = setup();
    let one = entry(11, "同名查询");
    let other = entry(12, "同名查询");
    let mut absolute = entry(14, "网址查询");
    absolute["path"] = json!("https://example.invalid/get?filter=a");
    let result = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            (
                "http-apis?page=1&perPage=1000",
                json!({"data":[one,other],"meta":{"total":3,"page":1,"nextPage":2}}),
            ),
            (
                "http-apis?page=2",
                json!({"data":[other],"meta":{"total":3,"page":2,"nextPage":null}}),
            ),
            (
                "http-apis?page=1&perPage=3 ",
                page(json!([other, one, absolute])),
            ),
            ("11", api("同名查询", "deptId")),
            ("12", api("同名查询", "teamId")),
            ("14", api("网址查询", "siteId")),
        ],
    )
    .unwrap();
    assert_eq!((result.status.as_str(), result.total), ("ready", 3));
    assert_eq!(status(&db).duplicates, 2);
    assert_eq!(search(&db, "deptId")[0].remote_id, "11");
    assert_eq!(search(&db, "teamId")[0].remote_id, "12");
    assert_eq!(search(&db, "siteId")[0].path, "/get");
}

#[test]
fn persistent_overlap_or_changed_total_keeps_the_last_cache() {
    let (_dir, db, source) = setup();
    let one = entry(11, "原接口");
    run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", page(json!([one]))),
            ("11", api("原接口", "retainedKey")),
        ],
    )
    .unwrap();
    let first = json!({"data":[one],"meta":{"total":2,"nextPage":2}});
    let second = json!({"data":[one],"meta":{"total":2,"nextPage":null}});
    for changed in [true, false] {
        let mut responses = vec![
            ("modules", modules()),
            ("http-apis?page=1", first.clone()),
            ("http-apis?page=2", second.clone()),
        ];
        if changed {
            responses.push(("http-apis?page=1&perPage=2 ", page(json!([one]))));
        } else {
            responses.push(("http-apis?page=1&perPage=2 ", first.clone()));
            responses.push(("http-apis?page=2&perPage=2 ", second.clone()));
        }
        let err = run(&db, &source, Selection::default(), responses).unwrap_err();
        assert!(err.contains(if changed {
            "发生变化"
        } else {
            "跨页重复"
        }));
        assert_eq!(search(&db, "retainedKey").len(), 1);
    }
}

#[test]
fn limited_page_size_and_unavailable_export_can_fall_back_without_importing_extra_paths() {
    let (_dir, db, source) = setup();
    let inventory = page(json!([entry(11, "目标")]));
    let result = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis?page=1&perPage=1000", json!(422)),
            ("http-apis?page=1&perPage=200 ", inventory.clone()),
            ("11", json!(404)),
            ("alternate/11", api("目标", "oldField")),
        ],
    )
    .unwrap();
    assert_eq!(result.status, "ready");
    let mut extra = api("目标", "wrongField");
    extra["data"]["paths"]["/extra"] = json!({"post":{"summary":"越界内容"}});
    let result = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", inventory),
            ("11", json!(405)),
            ("alternate/11", extra),
        ],
    )
    .unwrap();
    assert_eq!(result.status, "stale");
    assert_eq!(search(&db, "oldField").len(), 1);
    assert!(search(&db, "wrongField").is_empty());
}

#[test]
fn retry_after_partial_export_keeps_unconfirmed_missing_entries() {
    let (_dir, db, source) = setup();
    let one = entry(11, "旧接口");
    run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            ("http-apis", page(json!([one]))),
            ("11", api("旧接口", "oldKey")),
        ],
    )
    .unwrap();
    let old_id = search(&db, "oldKey")[0].id.clone();
    let replacement = page(json!([entry(12, "新接口")]));
    let failed = run(
        &db,
        &source,
        Selection {
            confirm_removed: vec![old_id.clone()],
            ..Default::default()
        },
        vec![
            ("modules", modules()),
            ("http-apis", replacement.clone()),
            ("12", json!(503)),
        ],
    )
    .unwrap();
    assert_eq!(failed.removed, 0);
    assert_eq!(status(&db).missing[0].id, old_id);
    let retried = run(
        &db,
        &source,
        Selection {
            ids: vec!["12".into()],
            ..Default::default()
        },
        vec![
            ("modules", modules()),
            ("http-apis", replacement),
            ("12", api("新接口", "newKey")),
        ],
    )
    .unwrap();
    assert_eq!((retried.status.as_str(), retried.total), ("partial", 2));
    assert!(status(&db).failed.is_empty());
    assert_eq!(status(&db).missing[0].id, old_id);
    assert_eq!(search(&db, "oldKey").len(), 1);
}

#[test]
fn catalog_rejects_missing_repeated_and_inconsistent_pages() {
    let (_dir, db, source) = setup();
    for (meta, reason) in [
        (json!({"totalPages":3,"nextPage":0}), "提前结束"),
        (json!({"total":2,"nextPage":null}), "不完整"),
        (json!({"total":2,"nextPage":1}), "分页重复"),
    ] {
        let msg = run(
            &db,
            &source,
            Selection::default(),
            vec![
                ("modules", modules()),
                ("http-apis", json!({"data":[entry(11,"接口")],"meta":meta})),
            ],
        )
        .unwrap_err();
        assert!(msg.contains(reason));
    }
    let msg = run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            (
                "http-apis",
                page(json!([entry(11, "接口"), entry(11, "接口")])),
            ),
        ],
    )
    .unwrap_err();
    assert!(msg.contains("重复 ID"));
    assert!(search(&db, "/get").is_empty());
}

#[test]
fn original_local_id_and_favorite_survive_first_remote_binding() {
    let (_dir, db, source) = setup();
    db.connect()
        .unwrap()
        .execute(
            "INSERT INTO api_endpoints(id,source_id,method,path,title,is_favorite,updated_at)
        VALUES('saved-id',?1,'POST','/get','根据姓名查询',1,'2025-01-01')",
            [&source.id],
        )
        .unwrap();
    run(
        &db,
        &source,
        Selection::default(),
        vec![
            ("modules", modules()),
            (
                "http-apis",
                page(json!([
                    entry(11, "根据公司查询"),
                    entry(12, "根据姓名查询")
                ])),
            ),
            ("11", api("根据公司查询", "a")),
            ("12", api("根据姓名查询", "b")),
        ],
    )
    .unwrap();
    let bound = search(&db, "根据姓名查询").pop().unwrap();
    assert_eq!(bound.id, "saved-id");
    assert!(bound.favorite);
    assert_eq!(bound.remote_id, "12");
}
