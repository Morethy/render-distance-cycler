use std::path::Path;

pub const DEFAULT_PRESETS: [i32; 3] = [8, 2, 120];
pub const MIN_RENDER_DISTANCE: i32 = 2;
pub const MAX_RENDER_DISTANCE: i32 = 128;
pub const DEFAULT_DURATION_MS: u64 = 2000;
pub const FILE_NAME: &str = "render-distance-cycler.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyStyle {
    Toast,
    Hud,
    Chat,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub presets: Vec<i32>,
    pub key: String,
    pub reverse_modifier: Option<u32>,
    pub notify: bool,
    pub notify_style: NotifyStyle,
    pub notify_duration_ms: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            presets: DEFAULT_PRESETS.to_vec(),
            key: "key.keyboard.r".to_owned(),
            reverse_modifier: Some(1),
            notify: true,
            notify_style: NotifyStyle::Toast,
            notify_duration_ms: DEFAULT_DURATION_MS,
        }
    }
}

impl Config {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE_NAME);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let config = Self::default();
                if let Err(error) = std::fs::create_dir_all(dir) {
                    eprintln!("[render_distance_cycler] cannot make the config folder: {error}");
                } else if let Err(error) = std::fs::write(&path, Self::default_text()) {
                    eprintln!("[render_distance_cycler] cannot write {FILE_NAME}: {error}");
                }
                config
            }
            Err(error) => {
                eprintln!("[render_distance_cycler] cannot read {FILE_NAME}: {error}");
                Self::default()
            }
        }
    }

    fn parse(text: &str) -> Self {
        let mut config = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            match name {
                "presets" => config.presets = parse_presets(value),
                "key" => config.key = parse_key(value),
                "reverse_modifier" => config.reverse_modifier = parse_modifier(value),
                "notify" => config.notify = parse_bool(value),
                "notify_style" => config.notify_style = parse_style(value),
                "notify_duration_ms" => config.notify_duration_ms = parse_duration(value),
                _ => {}
            }
        }
        config
    }

    fn default_text() -> String {
        let config = Self::default();
        let presets = config
            .presets
            .iter()
            .map(|preset| preset.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "# Render Distance Cycler settings. Edit, then restart the game.\n\
             # Render distances the key cycles through, in order. Two or more, each 2 to 128.\n\
             presets = [{presets}]\n\
             # Trigger key.\n\
             key = \"R\"\n\
             # Held with the key to step backward. Empty disables reverse.\n\
             reverse_modifier = \"Shift\"\n\
             # Show the notification after each change.\n\
             notify = true\n\
             # toast, hud or chat.\n\
             notify_style = \"toast\"\n\
             # How long the notification stays visible, in milliseconds.\n\
             notify_duration_ms = {}\n",
            config.notify_duration_ms,
        )
    }
}

fn parse_presets(value: &str) -> Vec<i32> {
    let inner = value.trim().trim_start_matches('[').trim_end_matches(']');
    let mut presets = Vec::new();
    for part in inner.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.parse::<i32>() {
            Ok(n) if (MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(&n) => presets.push(n),
            _ => {
                warn_option("presets", "each entry must be a whole number from 2 to 128");
                return DEFAULT_PRESETS.to_vec();
            }
        }
    }
    if presets.len() < 2 {
        warn_option("presets", "at least two entries are needed");
        return DEFAULT_PRESETS.to_vec();
    }
    let mut seen = std::collections::BTreeSet::new();
    if presets.iter().any(|preset| !seen.insert(*preset)) {
        warn_option("presets", "entries must be distinct");
        return DEFAULT_PRESETS.to_vec();
    }
    presets
}

fn parse_key(value: &str) -> String {
    let value = value.trim().trim_matches('"').trim();
    if value.is_empty() {
        warn_option("key", "empty, using R");
        return "key.keyboard.r".to_owned();
    }
    if let Some(rest) = value.strip_prefix("key.") {
        return format!("key.{rest}");
    }
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => {
            format!("key.keyboard.{}", c.to_ascii_lowercase())
        }
        _ => {
            warn_option("key", "not a single letter or digit, using R");
            "key.keyboard.r".to_owned()
        }
    }
}

fn parse_modifier(value: &str) -> Option<u32> {
    let value = value.trim().trim_matches('"').trim();
    if value.is_empty() {
        return None;
    }
    match value.to_ascii_lowercase().as_str() {
        "shift" => Some(1),
        "control" | "ctrl" => Some(2),
        "alt" => Some(4),
        "super" | "meta" => Some(8),
        _ => {
            warn_option("reverse_modifier", "unknown name, using Shift");
            Some(1)
        }
    }
}

fn parse_bool(value: &str) -> bool {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" => true,
        "false" => false,
        _ => {
            warn_option("notify", "not true or false, using true");
            true
        }
    }
}

fn parse_style(value: &str) -> NotifyStyle {
    match value.trim().trim_matches('"').to_ascii_lowercase().as_str() {
        "toast" => NotifyStyle::Toast,
        "hud" => NotifyStyle::Hud,
        "chat" => NotifyStyle::Chat,
        _ => {
            warn_option("notify_style", "not toast, hud or chat, using toast");
            NotifyStyle::Toast
        }
    }
}

fn parse_duration(value: &str) -> u64 {
    match value.trim().parse::<u64>() {
        Ok(n) if n > 0 => n,
        _ => {
            warn_option("notify_duration_ms", "not a positive number, using 2000");
            DEFAULT_DURATION_MS
        }
    }
}

fn warn_option(name: &str, reason: &str) {
    eprintln!("[render_distance_cycler] {name}: {reason}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_file_is_the_defaults() {
        let config = Config::parse("");
        assert_eq!(config.presets, DEFAULT_PRESETS);
        assert_eq!(config.key, "key.keyboard.r");
        assert_eq!(config.reverse_modifier, Some(1));
        assert!(config.notify);
        assert_eq!(config.notify_style, NotifyStyle::Toast);
        assert_eq!(config.notify_duration_ms, DEFAULT_DURATION_MS);
    }

    #[test]
    fn every_option_is_read() {
        let text = "presets = [4, 12]\nkey = \"G\"\nreverse_modifier = \"Alt\"\n\
                    notify = false\nnotify_style = \"hud\"\nnotify_duration_ms = 1500\n";
        let config = Config::parse(text);
        assert_eq!(config.presets, vec![4, 12]);
        assert_eq!(config.key, "key.keyboard.g");
        assert_eq!(config.reverse_modifier, Some(4));
        assert!(!config.notify);
        assert_eq!(config.notify_style, NotifyStyle::Hud);
        assert_eq!(config.notify_duration_ms, 1500);
    }

    #[test]
    fn an_empty_modifier_disables_reverse() {
        assert_eq!(Config::parse("reverse_modifier = \"\"").reverse_modifier, None);
    }

    #[test]
    fn a_single_preset_falls_back() {
        assert_eq!(Config::parse("presets = [8]").presets, DEFAULT_PRESETS);
    }

    #[test]
    fn duplicate_presets_fall_back() {
        assert_eq!(Config::parse("presets = [8, 8]").presets, DEFAULT_PRESETS);
    }

    #[test]
    fn an_out_of_range_preset_falls_back() {
        assert_eq!(Config::parse("presets = [8, 300]").presets, DEFAULT_PRESETS);
    }

    #[test]
    fn a_full_key_name_is_kept() {
        assert_eq!(
            Config::parse("key = \"key.keyboard.f8\"").key,
            "key.keyboard.f8"
        );
    }

    #[test]
    fn an_unknown_style_falls_back_to_toast() {
        assert_eq!(
            Config::parse("notify_style = \"banner\"").notify_style,
            NotifyStyle::Toast
        );
    }
}
