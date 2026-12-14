use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::core::browser_filter::BrowserFilter;

pub const CONFIG_FILE_NAME: &str = "autohotkey-browser.conf";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiLang {
    #[default]
    Id,
    En,
}

impl UiLang {
    pub fn as_code(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::En => "en",
        }
    }

    pub fn from_code(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Self::En,
            _ => Self::Id,
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Id => Self::En,
            Self::En => Self::Id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortableSettings {
    pub filter: BrowserFilter,
    pub lang: UiLang,
}

impl Default for PortableSettings {
    fn default() -> Self {
        Self {
            filter: BrowserFilter::default_presets(),
            lang: UiLang::Id,
        }
    }
}

pub fn default_config_path() -> Option<PathBuf> {
    let exe_path = std::env::current_exe().ok()?;
    let parent = exe_path.parent()?;
    Some(parent.join(CONFIG_FILE_NAME))
}

pub fn load_portable_settings(
    cli_browsers: Option<&str>,
    config_path: Option<&Path>,
) -> PortableSettings {
    let mut settings = match config_path.and_then(|p| fs::read_to_string(p).ok()) {
        Some(contents) => parse_settings_contents(&contents),
        None => PortableSettings::default(),
    };

    if let Some(csv) = cli_browsers {
        settings.filter = BrowserFilter::from_csv(csv);
    }

    settings
}

pub fn save_portable_settings(path: &Path, filter: &BrowserFilter, lang: UiLang) -> io::Result<()> {
    let content = format_settings_contents(filter, lang);
    fs::write(path, content)
}

pub fn parse_settings_contents(contents: &str) -> PortableSettings {
    let mut settings = PortableSettings::default();
    let mut saw_browsers = false;

    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(value) = trimmed.strip_prefix("browsers=") {
            settings.filter = BrowserFilter::from_csv(value);
            saw_browsers = true;
        } else if let Some(value) = trimmed.strip_prefix("lang=") {
            settings.lang = UiLang::from_code(value);
        } else if !saw_browsers {
            settings.filter = BrowserFilter::from_csv(trimmed);
            saw_browsers = true;
        }
    }

    settings
}

pub fn format_settings_contents(filter: &BrowserFilter, lang: UiLang) -> String {
    format!(
        "# AutoHotkey-Browser portable config (no Windows Registry used)\nbrowsers={}\nlang={}\n",
        filter.to_csv(),
        lang.as_code()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("ahb_test_{name}_{nanos}.conf"))
    }

    #[test]
    fn cli_override_wins_over_disk_and_never_writes() {
        let missing = unique_temp_path("missing");
        let loaded = load_portable_settings(Some("zen.exe,vivaldi"), Some(&missing));
        assert_eq!(loaded.filter.to_csv(), "zen,vivaldi");
        assert_eq!(loaded.lang, UiLang::Id);
        assert!(!missing.exists());
    }

    #[test]
    fn missing_config_returns_defaults_without_creating_file() {
        let missing = unique_temp_path("no_create");
        let loaded = load_portable_settings(None, Some(&missing));
        assert_eq!(loaded, PortableSettings::default());
        assert!(!missing.exists());
    }

    #[test]
    fn save_and_reload_roundtrip_with_language() {
        let path = unique_temp_path("roundtrip");
        let original = BrowserFilter::from_csv("firefox,zen.exe,arc");
        assert!(save_portable_settings(&path, &original, UiLang::En).is_ok());

        let reloaded = load_portable_settings(None, Some(&path));
        assert_eq!(reloaded.filter, original);
        assert_eq!(reloaded.lang, UiLang::En);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn legacy_config_without_lang_defaults_to_indonesian() {
        let parsed = parse_settings_contents("browsers=chrome,msedge\n");
        assert_eq!(parsed.filter.to_csv(), "chrome,msedge");
        assert_eq!(parsed.lang, UiLang::Id);
    }
}
