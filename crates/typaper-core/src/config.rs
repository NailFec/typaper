//! Persistent user configuration and application directories.

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: ThemeMode,
    pub font_size: f32,
    pub line_height: f32,
    pub show_line_numbers: bool,
    pub show_outline: bool,
    pub show_preview: bool,
    pub preview_zoom: f32,
    pub split_ratio: f32,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            font_size: 14.0,
            line_height: 22.0,
            show_line_numbers: true,
            show_outline: false,
            show_preview: true,
            preview_zoom: 1.0,
            split_ratio: 0.5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    pub realtime_save: bool,
    pub autosave_delay_ms: u64,
    pub restore_untitled_draft: bool,
    pub compile_delay_ms: u64,
    pub auto_pair_asterisk: bool,
    pub auto_pair_underscore: bool,
    pub auto_pair_dollar: bool,
    pub auto_pair_backtick: bool,
    pub auto_pair_brackets: bool,
    pub auto_pair_quotes: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            realtime_save: true,
            autosave_delay_ms: 600,
            restore_untitled_draft: true,
            compile_delay_ms: 250,
            auto_pair_asterisk: true,
            auto_pair_underscore: true,
            auto_pair_dollar: true,
            auto_pair_backtick: true,
            auto_pair_brackets: true,
            auto_pair_quotes: true,
        }
    }
}

impl EditorConfig {
    pub fn auto_pair_enabled(&self, ch: char) -> bool {
        match ch {
            '*' => self.auto_pair_asterisk,
            '_' => self.auto_pair_underscore,
            '$' => self.auto_pair_dollar,
            '`' => self.auto_pair_backtick,
            '(' | ')' | '[' | ']' | '{' | '}' => self.auto_pair_brackets,
            '"' | '\'' => self.auto_pair_quotes,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatConfig {
    pub trim_trailing_whitespace: bool,
    pub ensure_final_newline: bool,
    pub collapse_blank_lines: bool,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self { trim_trailing_whitespace: true, ensure_final_newline: true, collapse_blank_lines: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub appearance: AppearanceConfig,
    pub editor: EditorConfig,
    pub format: FormatConfig,
    /// User-overridden keybindings: action ID -> GPUI keystroke string.
    pub keymaps: BTreeMap<String, String>,
    /// Most-recently opened files (most recent first, capped at 10).
    pub recent_files: Vec<PathBuf>,
}

impl AppConfig {
    pub fn record_recent_file(&mut self, path: &Path) {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent_files.retain(|p| p != &canonical);
        self.recent_files.insert(0, canonical);
        self.recent_files.truncate(10);
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&content).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
            let mut temp =
                tempfile::Builder::new().prefix(".settings-").suffix(".tmp").tempfile_in(parent)?;
            let json = serde_json::to_string_pretty(self)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            temp.as_file_mut().write_all(json.as_bytes())?;
            temp.as_file_mut().sync_all()?;
            temp.persist(path).map_err(|e| e.error)?;
        }
        Ok(())
    }

    pub fn load_default() -> Self {
        Self::load_from(&settings_path())
    }

    pub fn save_default(&self) -> std::io::Result<()> {
        self.save_to(&settings_path())
    }
}

/// Directory for user settings (`settings.json`).
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TYPAPER_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/typaper");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("typaper");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("typaper");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config/typaper");
    }
    PathBuf::from(".typaper")
}

/// Directory for persistent application data (untitled drafts).
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TYPAPER_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/typaper");
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("typaper");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("typaper");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/typaper");
    }
    PathBuf::from(".typaper-data")
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn untitled_draft_path() -> PathBuf {
    data_dir().join("untitled-draft.typ")
}

/// Atomically writes an untitled draft to `path`, or removes `path` if the text is empty.
pub fn save_draft(path: &Path, text: &ropey::Rope) -> std::io::Result<()> {
    if text.len_bytes() == 0 {
        clear_draft(path);
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::Builder::new().prefix(".draft-").suffix(".tmp").tempfile_in(parent)?;
        for chunk in text.chunks() {
            temp.as_file_mut().write_all(chunk.as_bytes())?;
        }
        temp.as_file_mut().sync_all()?;
        temp.persist(path).map_err(|e| e.error)?;
    }
    Ok(())
}

/// Loads a previously saved non-empty untitled draft from `path`.
pub fn load_draft(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    (!text.is_empty()).then_some(text)
}

/// Removes a saved untitled draft if it exists.
pub fn clear_draft(path: &Path) {
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut cfg = AppConfig::default();
        cfg.appearance.font_size = 16.0;
        cfg.appearance.show_preview = false;
        cfg.keymaps.insert("Save".into(), "secondary-s".into());
        cfg.save_to(&path).unwrap();

        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded, cfg);
    }

    #[test]
    fn missing_or_corrupt_config_falls_back_to_default() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.json");
        assert_eq!(AppConfig::load_from(&missing), AppConfig::default());

        let bad = dir.path().join("bad.json");
        fs::write(&bad, "{ not valid json").unwrap();
        assert_eq!(AppConfig::load_from(&bad), AppConfig::default());
    }
}
