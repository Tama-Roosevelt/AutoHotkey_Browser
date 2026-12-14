use std::collections::HashSet;

pub const DEFAULT_BROWSERS: [&str; 5] = ["firefox", "chrome", "msedge", "brave", "opera"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserFilter {
    ordered: Vec<String>,
    lookup: HashSet<String>,
}

impl Default for BrowserFilter {
    fn default() -> Self {
        Self::default_presets()
    }
}

impl BrowserFilter {
    pub fn default_presets() -> Self {
        let csv = DEFAULT_BROWSERS.join(",");
        Self::from_csv(&csv)
    }

    pub fn from_csv(raw: &str) -> Self {
        let mut ordered = Vec::new();
        let mut lookup = HashSet::new();

        for token in raw.split([',', ';']) {
            if let Some(name) = normalize_process_name(token) {
                if lookup.insert(name.clone()) {
                    ordered.push(name);
                }
            }
        }

        Self { ordered, lookup }
    }

    pub fn from_presets_and_custom(selected_presets: &[&str], custom_csv: &str) -> Self {
        let mut ordered = Vec::new();
        let mut lookup = HashSet::new();

        for preset in selected_presets {
            if let Some(name) = normalize_process_name(preset) {
                if lookup.insert(name.clone()) {
                    ordered.push(name);
                }
            }
        }

        for token in custom_csv.split([',', ';']) {
            if let Some(name) = normalize_process_name(token) {
                if lookup.insert(name.clone()) {
                    ordered.push(name);
                }
            }
        }

        Self { ordered, lookup }
    }

    pub fn matches(&self, process_name: &str) -> bool {
        let Some(normalized) = normalize_process_name(process_name) else {
            return false;
        };
        self.lookup.contains(&normalized)
    }

    pub fn contains_preset(&self, preset: &str) -> bool {
        self.matches(preset)
    }

    pub fn custom_entries(&self) -> Vec<&str> {
        self.ordered
            .iter()
            .filter(|name| !DEFAULT_BROWSERS.contains(&name.as_str()))
            .map(String::as_str)
            .collect()
    }

    pub fn to_csv(&self) -> String {
        self.ordered.join(",")
    }
}

/// Normalizes a process name by trimming, lowercasing, and removing any trailing `.exe`.
pub fn normalize_process_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower.strip_suffix(".exe").unwrap_or(&lower).trim();
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_presets_match_known_browsers() {
        let filter = BrowserFilter::default_presets();
        assert!(filter.matches("firefox"));
        assert!(filter.matches("Firefox.exe"));
        assert!(filter.matches("CHROME.EXE"));
        assert!(filter.matches("msedge"));
        assert!(filter.matches("brave"));
        assert!(filter.matches("opera"));
        assert!(!filter.matches("notepad"));
    }

    #[test]
    fn normalizes_suffix_whitespace_and_duplicates() {
        let filter = BrowserFilter::from_csv("  zen.exe ; Arc.EXE, firefox, ZEN , , .exe ");
        assert_eq!(filter.to_csv(), "zen,arc,firefox");
        assert!(filter.matches("zen"));
        assert!(filter.matches("ZEN.exe"));
        assert!(filter.matches("arc"));
        assert!(!filter.matches(""));
    }

    #[test]
    fn extracts_only_custom_entries() {
        let filter = BrowserFilter::from_csv("firefox,chrome,zen.exe,vivaldi");
        assert_eq!(filter.custom_entries(), vec!["zen", "vivaldi"]);
    }

    #[test]
    fn builds_from_presets_and_custom_without_duplicates() {
        let filter =
            BrowserFilter::from_presets_and_custom(&["firefox", "msedge"], "zen.exe; firefox; arc");
        assert_eq!(filter.to_csv(), "firefox,msedge,zen,arc");
        assert!(filter.contains_preset("firefox"));
        assert!(!filter.contains_preset("chrome"));
    }
}
