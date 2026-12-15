use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub provider: String,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub groq_api_key: String,
    pub groq_llm_model: String,
    pub mode: String,
    pub auto_paste: bool,
    #[serde(default)]
    pub auto_start: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            provider: "gemini".to_string(),
            gemini_api_key: std::env::var("GEMINI_API_KEY").unwrap_or_default(),
            gemini_model: "gemini-2.5-flash".to_string(),
            groq_api_key: std::env::var("GROQ_API_KEY").unwrap_or_default(),
            groq_llm_model: "openai/gpt-oss-120b".to_string(),
            mode: "coding".to_string(),
            auto_paste: true,
            auto_start: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Glossary {
    pub whisper_bias_terms: Vec<String>,
    pub mappings: BTreeMap<String, String>,
}

impl Default for Glossary {
    fn default() -> Self {
        let mut mappings = BTreeMap::new();
        mappings.insert(
            "yung grid ng lupa".into(),
            "16x16 px terrain TileMap grid".into(),
        );
        mappings.insert(
            "yung sprite sheet".into(),
            "native 1x PNG sprite sheet with Godot SpriteFrames".into(),
        );
        mappings.insert(
            "yung bahay".into(),
            "32x32 px building asset (2x2 tiles)".into(),
        );
        mappings.insert(
            "yung villager".into(),
            "four-directional top-down villager sprite".into(),
        );
        mappings.insert(
            "yung collider".into(),
            "CollisionShape2D / TileMap physics collider".into(),
        );

        Self {
            whisper_bias_terms: vec![
                "Godot".into(),
                "GDScript".into(),
                "TileMap".into(),
                "TileMapLayer".into(),
                "SpriteFrames".into(),
                "Aseprite".into(),
                "PixelForge".into(),
                "16x16".into(),
                "32x32".into(),
                "shader".into(),
                "collider".into(),
                "hitbox".into(),
                "autoload".into(),
                "MCP".into(),
            ],
            mappings,
        }
    }
}

pub fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Could not resolve config directory: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create config directory: {e}"))?;
    Ok(dir)
}

pub fn load_settings(app: &AppHandle) -> AppSettings {
    let Ok(dir) = config_dir(app) else {
        return AppSettings::default();
    };
    let path = dir.join("settings.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<AppSettings>(&raw) {
            if matches!(
                parsed.groq_llm_model.trim(),
                "" | "llama-3.3-70b-versatile" | "llama-3.1-70b-versatile"
            ) {
                parsed.groq_llm_model = "openai/gpt-oss-120b".to_string();
                let _ = save_settings(app, &parsed);
            }
            return parsed;
        }
    }
    let defaults = AppSettings::default();
    let _ = save_settings(app, &defaults);
    defaults
}

pub fn save_settings(app: &AppHandle, settings: &AppSettings) -> Result<(), String> {
    let dir = config_dir(app)?;
    let path = dir.join("settings.json");
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write settings.json: {e}"))
}

pub fn load_glossary(app: &AppHandle) -> Glossary {
    let Ok(dir) = config_dir(app) else {
        return Glossary::default();
    };
    let path = dir.join("glossary.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<Glossary>(&raw) {
            return parsed;
        }
    }
    let defaults = Glossary::default();
    let _ = save_glossary(app, &defaults);
    defaults
}

pub fn save_glossary(app: &AppHandle, glossary: &Glossary) -> Result<(), String> {
    let dir = config_dir(app)?;
    let path = dir.join("glossary.json");
    let json = serde_json::to_string_pretty(glossary)
        .map_err(|e| format!("Failed to serialize glossary: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write glossary.json: {e}"))
}
