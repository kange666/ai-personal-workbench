//! 只用本地 Git、已登记页面和该项目绑定的接口文档给出建议，不执行测试。
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub(super) struct Evidence {
    file: String,
    reason: &'static str,
    origin: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Endpoint {
    id: String,
    source_id: String,
    title: String,
    method: String,
    path: String,
    file: String,
}

type Changes = BTreeMap<String, u8>;
type Catalog = HashMap<String, Vec<Endpoint>>;

fn git_paths(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = codex_video::hidden_command(Path::new("git"))
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .output()
        .map_err(|_| "不能启动 Git，仍可手动配置测试。")?;
    if !output.status.success() {
        return Err("无法读取当前项目的 Git 状态，请检查仓库目录和访问权限。".into());
    }
    Ok(output.stdout)
}

fn collect_paths(changes: &mut Changes, bytes: &[u8], worktree: bool) {
    // 使用 NUL 分隔，保留中文、空格及文件名中合法的 “ -> ”。
    let mut records = bytes.split(|&b| b == 0).filter(|value| !value.is_empty());
    let mut add = |path: &[u8]| {
        let value = String::from_utf8_lossy(path).replace('\\', "/");
        if !value.is_empty() {
            *changes.entry(value).or_default() |= if worktree { 1 } else { 2 };
        }
    };
    while let Some(record) = records.next() {
        if worktree {
            if record.len() < 4 || record[2] != b' ' {
                continue;
            }
            add(&record[3..]);
            if record[..2].iter().any(|c| matches!(c, b'R' | b'C')) {
                if let Some(previous) = records.next() {
                    add(previous)
                }
            }
        } else {
            add(record)
        }
    }
}

fn git_changes(root: &Path) -> Result<Changes, String> {
    let mut changes = Changes::new();
    if !root.join(".git").exists() {
        return Ok(changes);
    }
    let current = git_paths(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    collect_paths(&mut changes, &current, true);
    // 新建仓库尚无 HEAD 时仍可依据工作区给出建议。
    if let Ok(recent) = git_paths(
        root,
        &[
            "diff-tree",
            "--root",
            "--first-parent",
            "-m",
            "--no-commit-id",
            "--name-only",
            "--no-renames",
            "-r",
            "-z",
            "HEAD",
        ],
    ) {
        collect_paths(&mut changes, &recent, false);
    }
    Ok(changes)
}

fn route_key(path: &str) -> Option<String> {
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    if !path.starts_with('/') || path.starts_with("//") || path.is_empty() {
        return None;
    }
    let mut key = String::new();
    for part in path[1..].split('/') {
        key.push('/');
        if part.starts_with(':')
            || ((part.starts_with('{') || part.starts_with("${")) && part.ends_with('}'))
        {
            key.push_str("{}");
        } else {
            key.push_str(part);
        }
    }
    Some(key)
}

fn api_catalog(state: &DatabaseState, root: &Path) -> Result<Catalog, String> {
    let db = state.connect()?;
    let mut catalog = Catalog::new();
    let Some(source) = crate::apifox::catalog::linked_source(&db, &display_path(root))? else {
        return Ok(catalog);
    };
    let mut stmt=db.prepare("SELECT id,title,method,path FROM api_endpoints WHERE source_id=?1 ORDER BY path,method,title,id").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map([&source], |r| {
            Ok(Endpoint {
                id: r.get(0)?,
                source_id: source.clone(),
                title: r.get(1)?,
                method: r.get(2)?,
                path: r.get(3)?,
                file: String::new(),
            })
        })
        .map_err(|e| e.to_string())?;
    for row in rows {
        let item = row.map_err(|e| e.to_string())?;
        if let Some(key) = route_key(&item.path) {
            catalog.entry(key).or_default().push(item);
        }
    }
    Ok(catalog)
}

fn quoted(source: &str) -> Vec<(&str, &str)> {
    let bytes = source.as_bytes();
    let mut output = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let quote = bytes[i];
        if !matches!(quote, b'\'' | b'"' | 96) {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < bytes.len() && bytes[i] != quote {
            if bytes[i] == b'\\' {
                i += 1;
            }
            i += 1;
        }
        if i < bytes.len() {
            output.push((&source[..start], &source[start + 1..i]));
        }
        i += 1;
    }
    output
}

fn import_path(parent: &str, value: &str) -> Option<String> {
    let value = value.split('?').next()?;
    if value.contains(['\\', ':', '\0']) {
        return None;
    }
    let mut path = if let Some(relative) = value
        .strip_prefix("@/")
        .or_else(|| value.strip_prefix("~/"))
    {
        PathBuf::from("src").join(relative)
    } else if value.starts_with("./") || value.starts_with("../") {
        Path::new(parent).parent()?.join(value)
    } else if value.starts_with("/src/") {
        PathBuf::from(&value[1..])
    } else {
        return None;
    };
    let mut parts = Vec::new();
    for item in path.components() {
        match item {
            std::path::Component::ParentDir => {
                parts.pop()?;
            }
            std::path::Component::Normal(part) => parts.push(part.to_str()?.to_owned()),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    if !matches!(
        parts.first()?.as_str(),
        "src" | "pages" | "components" | "api" | "services"
    ) {
        return None;
    }
    path = parts.iter().collect();
    Some(path.to_string_lossy().replace('\\', "/"))
}

fn code(root: &Path, relative: &str) -> Option<String> {
    let path = root.join(relative).canonicalize().ok()?;
    let ext = path.extension()?.to_str()?;
    if !path.starts_with(root)
        || !matches!(ext, "vue" | "js" | "ts" | "jsx" | "tsx" | "mjs" | "nvue")
        || !path.is_file()
    {
        return None;
    }
    let mut buffer = String::new();
    File::open(path)
        .ok()?
        .take(2 * 1024 * 1024)
        .read_to_string(&mut buffer)
        .ok()?;
    Some(strip_js_comments_preserving_offsets(&buffer))
}

fn module_key(file: &str) -> String {
    let (base, extension) = file.rsplit_once('.').unwrap_or((file, ""));
    let key = if matches!(
        extension,
        "js" | "ts" | "jsx" | "tsx" | "mjs" | "vue" | "nvue"
    ) {
        base
    } else {
        file
    };
    key.strip_suffix("/index").unwrap_or(key).to_lowercase()
}

fn references(file: &str, source: &str) -> (BTreeMap<String, String>, BTreeSet<String>) {
    let (mut imports, mut routes) = (BTreeMap::new(), BTreeSet::new());
    for (prefix, literal) in quoted(source) {
        let before = prefix.trim_end();
        if ["from", "import", "require(", "import(", "src="]
            .iter()
            .any(|s| before.ends_with(s))
        {
            if let Some(path) = import_path(file, literal) {
                imports.insert(module_key(&path), path);
            }
        } else if !before.ends_with("path:") && !before.ends_with("route:") {
            if let Some(path) = route_key(literal) {
                routes.insert(path);
            }
        }
    }
    (imports, routes)
}

fn linked_endpoints(
    catalog: &Catalog,
    file: &str,
    routes: BTreeSet<String>,
    result: &mut BTreeMap<String, Endpoint>,
) {
    for path in routes {
        for item in catalog.get(&path).into_iter().flatten() {
            result.entry(item.id.clone()).or_insert_with(|| Endpoint {
                file: file.to_owned(),
                ..item.clone()
            });
        }
    }
}

fn recommend(
    root: &Path,
    menu: &TestMenu,
    changes: &Changes,
    catalog: &Catalog,
) -> Option<TestRecommendation> {
    let file = menu.source_path.replace('\\', "/");
    let source = code(root, &file)?;
    let (imports, routes) = references(&file, &source);
    let lower = source.to_lowercase();
    let folder = file
        .rsplit_once('/')
        .map(|(dir, _)| format!("{dir}/"))
        .unwrap_or_default();
    let mut evidence = Vec::new();
    let mut endpoints = BTreeMap::new();
    let case = menu
        .case_file_path
        .as_ref()
        .and_then(|path| Path::new(path).canonicalize().ok())
        .and_then(|path| {
            path.strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        });
    for (changed, origin) in changes {
        let direct = imports.contains_key(&module_key(changed));
        let stem = Path::new(changed)
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_lowercase();
        let reason = if file.eq_ignore_ascii_case(changed) {
            "页面源码变更"
        } else if case
            .as_ref()
            .is_some_and(|p| p.eq_ignore_ascii_case(changed))
        {
            "关联测试配置变更"
        } else if direct {
            "页面直接引用该文件"
        } else if !folder.is_empty() && changed.starts_with(&folder) {
            "同一页面目录，需核对影响"
        } else if stem.chars().count() > 3
            && !matches!(
                stem.as_str(),
                "index" | "main" | "types" | "style" | "config"
            )
            && lower.contains(&stem)
        {
            "页面含同名标识，需核对影响"
        } else {
            continue;
        };
        evidence.push(Evidence {
            file: changed.clone(),
            reason,
            origin: match origin {
                1 => "工作区",
                2 => "最近提交",
                _ => "工作区与最近提交",
            },
        });
        if direct && !catalog.is_empty() {
            if let Some(dependency) = code(root, changed) {
                linked_endpoints(
                    catalog,
                    changed,
                    references(changed, &dependency).1,
                    &mut endpoints,
                );
            }
        }
    }
    if evidence.is_empty() {
        return None;
    }
    if !catalog.is_empty() {
        // 页面本身发生变化时也列出直接引用的接口文件，不去执行所引用的代码。
        for (key, base) in imports {
            if !(key.contains("/api/")
                || key.contains("/services/")
                || key.starts_with("api/")
                || key.starts_with("services/"))
            {
                continue;
            }
            for ext in ["", ".ts", ".js", "/index.ts", "/index.js"] {
                let path = format!("{base}{ext}");
                if changes.contains_key(&path) {
                    break;
                }
                if let Some(source) = code(root, &path) {
                    linked_endpoints(catalog, &path, references(&path, &source).1, &mut endpoints);
                    break;
                }
            }
        }
    }
    linked_endpoints(catalog, &file, routes, &mut endpoints);
    let mut mode = "source-style";
    let mut scenarios = Vec::new();
    if menu.capabilities.mock && menu.has_case_file {
        scenarios = scenario_titles_for_menu_and_suite(root, menu, "mock", None);
        if !scenarios.is_empty() {
            mode = "mock";
        }
    }
    if scenarios.is_empty() && menu.capabilities.source_style {
        scenarios = scenario_titles_for_menu_and_suite(root, menu, "source-style", None);
    }
    let executable = !scenarios.is_empty();
    let reason = if executable {
        format!(
            "{} 项文件变更 · {} 个可选场景",
            evidence.len(),
            scenarios.len()
        )
    } else {
        "缺少可用的本地场景或运行器，无法批量执行".into()
    };
    Some(TestRecommendation {
        menu_id: menu.id.clone(),
        project: menu.project.clone(),
        project_path: menu.project_path.clone(),
        menu_name: menu.name.clone(),
        changed_files: evidence.iter().map(|e| e.file.clone()).collect(),
        reason,
        recommended_mode: mode.into(),
        evidence,
        endpoints: endpoints.into_values().collect(),
        scenarios,
        executable,
    })
}

pub(super) fn for_project(
    state: &DatabaseState,
    project_path: Option<String>,
) -> Result<Vec<TestRecommendation>, String> {
    let roots = if let Some(path) = project_path.filter(|s| !s.trim().is_empty()) {
        vec![canonical_project_asset(state, &path)?]
    } else {
        [client_root(), app_root()]
            .into_iter()
            .filter_map(|path| canonical_project_asset(state, &display_path(&path)).ok())
            .collect()
    };
    let mut items = Vec::new();
    for (root, name) in roots {
        let changes = git_changes(&root)?;
        if changes.is_empty() {
            continue;
        }
        let catalog = api_catalog(state, &root)?;
        for menu in project_menus(state, &root, &name)? {
            if let Some(item) = recommend(&root, &menu, &changes, &catalog) {
                items.push(item);
            }
        }
    }
    items.sort_by(|a, b| {
        b.changed_files
            .len()
            .cmp(&a.changed_files.len())
            .then(a.menu_name.cmp(&b.menu_name))
            .then(a.menu_id.cmp(&b.menu_id))
    });
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_git_paths_and_marks_both_worktree_and_last_commit() {
        let mut changes = Changes::new();
        collect_paths(
            &mut changes,
            "R  src/新 名.ts\0src/旧 名.ts\0?? src/测试页面.vue\0".as_bytes(),
            true,
        );
        collect_paths(
            &mut changes,
            "src/新 名.ts\0src/保 留.ts\0".as_bytes(),
            false,
        );
        assert_eq!(changes.len(), 4);
        assert_eq!(changes["src/新 名.ts"], 3);
        assert_eq!(changes["src/旧 名.ts"], 1);
        assert_eq!(changes["src/保 留.ts"], 2);
    }

    #[test]
    fn shows_the_actual_route_variants_and_runnable_scenarios_without_touching_the_project() {
        let folder = std::env::temp_dir().join(format!("recommend-{}", Uuid::new_v4()));
        fs::create_dir_all(folder.join("src/views/example")).unwrap();
        fs::create_dir_all(folder.join("src/api")).unwrap();
        let root = folder.canonicalize().unwrap();
        let menu = super::super::tests::sample_menu(&root);
        let page="<template><main>示例</main></template><script>import { list } from '@/api/查询 订单'; // '/ignored'\n</script>";
        fs::write(root.join(&menu.source_path), page).unwrap();
        fs::write(
            root.join("src/api/查询 订单.ts"),
            "export const list=()=>request({url:'/orders/list?page=2'})",
        )
        .unwrap();
        let db = DatabaseState::new(root.join("sample.sqlite")).unwrap();
        let c = db.connect().unwrap();
        c.execute_batch("INSERT INTO api_sources(id,external_project_id,created_at,updated_at)
           VALUES('s','101','now','now'),('other','102','now','now');
          INSERT INTO api_endpoints(id,source_id,remote_id,title,path,method,updated_at) VALUES
           ('e1','s','1','按机构','/orders/list','POST','now'),('e2','s','2','按日期','/orders/list','POST','now'),
           ('e3','other','1','其他项目','/orders/list','POST','now'),('e4','s','3','注释里的地址','/ignored','GET','now');").unwrap();
        c.execute(
            "INSERT INTO api_project_links VALUES(?1,'s')",
            [display_path(&root)],
        )
        .unwrap();
        let catalog = api_catalog(&db, &root).unwrap();
        let changes = Changes::from([("src/api/查询 订单.ts".to_string(), 2)]);
        let item = recommend(&root, &menu, &changes, &catalog).unwrap();
        assert_eq!(item.endpoints.len(), 2);
        assert_eq!(item.evidence[0].origin, "最近提交");
        assert!(item.executable && !item.scenarios.is_empty());
        assert_eq!(item.recommended_mode, "source-style");
        let only_page = Changes::from([(menu.source_path.clone(), 1)]);
        assert_eq!(
            recommend(&root, &menu, &only_page, &catalog)
                .unwrap()
                .endpoints
                .len(),
            2
        );
        assert!(recommend(
            &root,
            &menu,
            &Changes::from([("src/api/other.ts".into(), 2)]),
            &catalog
        )
        .is_none());
        assert!(import_path(&menu.source_path, "../../../../outside").is_none());
        let spec = common_spec_target(&root).unwrap();
        assert!(!spec.exists() && !root.join("e2e").exists());
        fs::create_dir_all(spec.parent().unwrap()).unwrap();
        fs::write(&spec, "用户保留内容").unwrap();
        assert_ne!(ensure_common_real_spec(&root).unwrap(), spec);
        assert_eq!(fs::read_to_string(spec).unwrap(), "用户保留内容");
        drop(c);
        drop(db);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn routes_are_compared_by_definition_not_query_or_parameter_name() {
        assert_eq!(
            route_key("/ticket/{id}"),
            route_key("/ticket/:number?foo=1")
        );
        assert!(route_key("https://invalid.test/example").is_none());
        assert_ne!(route_key("/a/list"), route_key("/b/list"));
    }
}
