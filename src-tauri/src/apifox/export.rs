//! 合并分批导出时保留每个批次自己的参数、认证和模型引用。
use super::*;

fn escaped(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

type Names = HashMap<(String, String), String>;

fn rewrite_ref(value: &mut Value, names: &Names) {
    let Some(rest) = value.as_str().and_then(|s| s.strip_prefix("#/components/")) else {
        return;
    };
    let mut pieces = rest.splitn(3, '/');
    let (Some(group), Some(name)) = (pieces.next(), pieces.next()) else {
        return;
    };
    let name = name.replace("~1", "/").replace("~0", "~");
    if let Some(next) = names.get(&(group.to_string(), name)) {
        let tail = pieces.next().map(|s| format!("/{s}")).unwrap_or_default();
        *value = json!(format!("#/components/{group}/{}{tail}", escaped(next)));
    }
}

fn rewrite(value: &mut Value, names: &Names) {
    match value {
        Value::Object(node) => {
            if let Some(reference) = node.get_mut("$ref") {
                rewrite_ref(reference, names);
            }
            if let Some(mapping) = node
                .get_mut("discriminator")
                .and_then(|v| v.get_mut("mapping"))
                .and_then(Value::as_object_mut)
            {
                for reference in mapping.values_mut() {
                    if let Some(next) = reference
                        .as_str()
                        .and_then(|s| names.get(&("schemas".into(), s.to_owned())))
                    {
                        *reference = json!(next);
                    } else {
                        rewrite_ref(reference, names)
                    }
                }
            }
            if let Some(rules) = node.get_mut("security").and_then(Value::as_array_mut) {
                for rule in rules.iter_mut().filter_map(Value::as_object_mut) {
                    for (key, val) in std::mem::take(rule) {
                        let alias = names
                            .get(&("securitySchemes".to_owned(), key.clone()))
                            .cloned()
                            .unwrap_or(key);
                        rule.insert(alias, val);
                    }
                }
            }
            for child in node.values_mut() {
                rewrite(child, names)
            }
        }
        Value::Array(list) => {
            for child in list {
                rewrite(child, names)
            }
        }
        _ => {}
    }
}

fn merge_components(root: &mut Value, doc: &mut Value, batch: usize) {
    let mut names = Names::new();
    for (group, values) in doc["components"].as_object().into_iter().flatten() {
        for key in values.as_object().into_iter().flat_map(|m| m.keys()) {
            if root["components"][group].get(key).is_none() {
                continue;
            }
            // 不能只比较同名模型自身，模型所引用的其他组件也可能已变更。
            let mut alias = format!("part{batch}_{key}");
            while root["components"][group].get(&alias).is_some() || values.get(&alias).is_some() {
                alias.insert(0, '_');
            }
            names.insert((group.clone(), key.clone()), alias);
        }
    }
    if !names.is_empty() {
        rewrite(doc, &names);
    }
    for (group, values) in doc["components"].as_object().into_iter().flatten() {
        for (key, value) in values.as_object().into_iter().flatten() {
            let alias = names.get(&(group.clone(), key.clone())).unwrap_or(key);
            root["components"][group][alias] = value.clone();
        }
    }
}

/// 标签分卷只汇合该卷所选的操作，先裁剪依赖，避免无关的大模型常驻内存。
pub(super) fn merge(
    root: &mut Value,
    mut doc: Value,
    items: &[(String, String)],
    batch: usize,
) -> Result<(), String> {
    let mut paths = json!({});
    for (path, method) in items {
        let path_item = &doc["paths"][path];
        let mut operation = path_item[method].clone();
        if !operation.is_object() {
            return Err("分批缓存缺少指定接口，请重新同步。".into());
        }
        for (key, default) in [
            ("security", doc.get("security")),
            (
                "servers",
                path_item.get("servers").or_else(|| doc.get("servers")),
            ),
        ] {
            if let Some(value) = default.filter(|_| operation.get(key).is_none()) {
                operation[key] = value.clone()
            }
        }
        let mut parameters = operation["parameters"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for entry in path_item["parameters"].as_array().into_iter().flatten() {
            let duplicate = parameters.iter().any(|p| {
                p == entry
                    || (p.get("name").is_some()
                        && p["name"] == entry["name"]
                        && p["in"] == entry["in"])
            });
            if !duplicate {
                parameters.push(entry.clone())
            }
        }
        if !parameters.is_empty() {
            operation["parameters"] = Value::Array(parameters);
        }
        for k in ["summary", "description"] {
            if let Some(value) = path_item.get(k) {
                paths[path][k] = value.clone();
            }
        }
        paths[path][method] = operation;
    }
    doc["paths"] = paths;
    doc.as_object_mut()
        .ok_or("接口文档无效")?
        .remove("security");
    prune_tag_export(&mut doc);
    merge_components(root, &mut doc, batch);
    if batch == 1 {
        for key in ["info", "externalDocs"] {
            if let Some(value) = doc.get(key) {
                root[key] = value.clone()
            }
        }
    }
    for (path, method) in items {
        let row = &doc["paths"][path];
        for k in ["summary", "description", method.as_str()] {
            if let Some(value) = row.get(k) {
                root["paths"][path][k] = value.clone();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batches_with_same_component_names_do_not_mix_schemas_or_security() {
        let mut root = json!({"openapi":"3.1.0","info":{"title":"示例","version":"1"},"paths":{}});
        for (batch, method, kind) in [(1, "post", "string"), (2, "get", "number")] {
            let doc = json!({"security":[{"Auth":[]}],"components":{
               "schemas":{"A/B":{"type":kind},"Model":{"properties":{"nested":{"$ref":"#/components/schemas/A~1B"}}}},
               "securitySchemes":{"Auth":{"type":"apiKey","in":"header","name":kind}}},
               "paths":{"/one":{"parameters":[{"in":"query","name":kind}],(method):{"tags":["目录"],
                 "responses":{"200":{"description":"示例","content":{"application/json":{"schema":{"$ref":"#/components/schemas/Model"}}}}}}}}});
            merge(&mut root, doc, &[("/one".into(), method.into())], batch).unwrap();
        }
        let filtered = build_tag_openapi_document(root, "目录", "3.1").unwrap();
        for (method, kind) in [("post", "string"), ("get", "number")] {
            let op = &filtered["paths"]["/one"][method];
            assert_eq!(op["parameters"][0]["name"], kind);
            let key = op["security"][0]
                .as_object()
                .unwrap()
                .keys()
                .next()
                .unwrap();
            assert_eq!(filtered["components"]["securitySchemes"][key]["name"], kind);
            let resolve = |node: &Value| {
                filtered
                    .pointer(&node["$ref"].as_str().unwrap()[1..])
                    .unwrap()
            };
            let model = resolve(&op["responses"]["200"]["content"]["application/json"]["schema"]);
            assert_eq!(resolve(&model["properties"]["nested"])["type"], kind);
        }
    }
}
