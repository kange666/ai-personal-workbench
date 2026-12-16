use super::{DatabaseState, DEEPSEEK_MODEL};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct FeatureModels {
    pub commit: String,
    pub report: String,
    pub knowledge: String,
}

pub fn validate(input: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    if value.len() > 80
        || !value.starts_with("deepseek-")
        || value.len() <= 9
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(
            "模型名称需以 deepseek- 开头，只能使用字母、数字、点、短横线或下划线，最多 80 个字符。"
                .into(),
        );
    }
    Ok(value.to_string())
}

pub fn effective(value: &str) -> &str {
    if value.is_empty() {
        DEEPSEEK_MODEL
    } else {
        value
    }
}

fn normalized(models: FeatureModels) -> Result<FeatureModels, String> {
    Ok(FeatureModels {
        commit: validate(&models.commit)?,
        report: validate(&models.report)?,
        knowledge: validate(&models.knowledge)?,
    })
}

pub fn read(db: &Connection) -> Result<FeatureModels, String> {
    let saved = db
        .query_row(
            "SELECT value FROM app_meta WHERE key='deepseek_feature_models'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(|_| "无法读取 AI 模型设置。".to_string())?;
    match saved {
        None => Ok(FeatureModels::default()),
        Some(value) => normalized(
            serde_json::from_str(&value)
                .map_err(|_| "AI 模型配置无法识别，请重新保存。".to_string())?,
        ),
    }
}

fn save(db: &Connection, models: FeatureModels) -> Result<FeatureModels, String> {
    let models = normalized(models)?;
    let value = serde_json::to_string(&models).map_err(|_| "无法保存模型设置。".to_string())?;
    db.execute(
        "INSERT INTO app_meta(key,value) VALUES('deepseek_feature_models',?1)
        ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [value],
    )
    .map_err(|_| "无法保存模型设置。".to_string())?;
    Ok(models)
}

#[tauri::command]
pub fn save_ai_models(
    state: tauri::State<'_, DatabaseState>,
    models: FeatureModels,
) -> Result<FeatureModels, String> {
    save(&*state.connect()?, models)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_per_feature_choices_are_independent_and_reject_credentials_and_urls() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE app_meta(key TEXT PRIMARY KEY,value TEXT NOT NULL)")
            .unwrap();
        assert_eq!(effective(&read(&db).unwrap().commit), DEEPSEEK_MODEL);
        let models = FeatureModels {
            commit: " deepseek-demo-a  ".into(),
            report: String::new(),
            knowledge: "deepseek-demo-b".into(),
        };
        let saved = save(&db, models).unwrap();
        assert_eq!(read(&db).unwrap(), saved);
        assert_eq!(effective(&saved.commit), "deepseek-demo-a");
        assert_eq!(effective(&saved.report), DEEPSEEK_MODEL);
        assert_eq!(effective(&saved.knowledge), "deepseek-demo-b");
        for invalid in [
            "not-a-model",
            "https://example.test",
            "deepseek-with whitespace",
            "deepseek-",
            "deepseek-a?key=x",
        ] {
            assert!(save(
                &db,
                FeatureModels {
                    commit: invalid.into(),
                    ..Default::default()
                }
            )
            .is_err());
        }
        assert_eq!(read(&db).unwrap(), saved);
    }
}
