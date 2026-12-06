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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub presets: Vec<i32>,
    pub key: String,
    pub reverse_modifier: Option<u32>,
    pub notify: bool,
    pub notify_style: NotifyStyle,
    pub notify_duration_ms: u64,
}

pub struct ConfigFields<'a> {
    pub presets: &'a str,
    pub key: &'a str,
    pub reverse_modifier: &'a str,
    pub notify: bool,
    pub notify_style: NotifyStyle,
    pub notify_duration_ms: &'a str,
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
                if let Err(error) = config.save(dir) {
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

    pub fn from_fields(fields: ConfigFields<'_>) -> Result<Self, String> {
        let presets =
            strict_presets(fields.presets).map_err(|reason| format!("presets: {reason}"))?;
        let key = strict_key(fields.key).map_err(|reason| format!("key: {reason}"))?;
        let reverse_modifier = strict_modifier(fields.reverse_modifier)
            .map_err(|reason| format!("reverse_modifier: {reason}"))?;
        let notify_duration_ms = strict_duration(fields.notify_duration_ms)
            .map_err(|reason| format!("notify_duration_ms: {reason}"))?;
        Ok(Self {
            presets,
            key,
            reverse_modifier,
            notify: fields.notify,
            notify_style: fields.notify_style,
            notify_duration_ms,
        })
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(FILE_NAME), self.to_text())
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

    fn to_text(&self) -> String {
        let presets = self
            .presets
            .iter()
            .map(|preset| preset.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let key = display_key(&self.key);
        let reverse = self.reverse_modifier.map(modifier_name).unwrap_or("");
        let style = style_name(self.notify_style);
        format!(
            "# Render Distance Cycler settings. Edit, then restart the game.\n\
             # Render distances the key cycles through, in order. Two or more, each 2 to 128.\n\
             presets = [{presets}]\n\
             # Trigger key.\n\
             key = \"{key}\"\n\
             # Held with the key to step backward. Empty disables reverse.\n\
             reverse_modifier = \"{reverse}\"\n\
             # Show the notification after each change.\n\
             notify = {notify}\n\
             # toast, hud or chat.\n\
             notify_style = \"{style}\"\n\
             # How long the notification stays visible, in milliseconds.\n\
             notify_duration_ms = {duration}\n",
            notify = self.notify,
            duration = self.notify_duration_ms,
        )
    }
}

fn display_key(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("key.keyboard.")
        && rest.chars().count() == 1
    {
        return rest.to_ascii_uppercase();
    }
    key.to_owned()
}

fn modifier_name(bits: u32) -> &'static str {
    match bits {
        1 => "Shift",
        2 => "Control",
        4 => "Alt",
        8 => "Super",
        _ => "",
    }
}

fn style_name(style: NotifyStyle) -> &'static str {
    match style {
        NotifyStyle::Toast => "toast",
        NotifyStyle::Hud => "hud",
        NotifyStyle::Chat => "chat",
    }
}

fn strict_presets(value: &str) -> Result<Vec<i32>, &'static str> {
    let inner = value.trim().trim_start_matches('[').trim_end_matches(']');
    let mut presets = Vec::new();
    for part in inner.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.parse::<i32>() {
            Ok(n) => presets.push(n),
            Err(_) => return Err("each entry must be a whole number from 2 to 128"),
        }
    }
    validate_presets(&presets)?;
    Ok(presets)
}

pub(crate) fn validate_presets(presets: &[i32]) -> Result<(), &'static str> {
    if presets.len() < 2 {
        return Err("at least two entries are needed");
    }
    if presets
        .iter()
        .any(|preset| !(MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(preset))
    {
        return Err("each entry must be a whole number from 2 to 128");
    }
    let mut seen = std::collections::BTreeSet::new();
    if presets.iter().any(|preset| !seen.insert(*preset)) {
        return Err("entries must be distinct");
    }
    Ok(())
}

fn parse_presets(value: &str) -> Vec<i32> {
    strict_presets(value).unwrap_or_else(|reason| {
        warn_option("presets", reason);
        DEFAULT_PRESETS.to_vec()
    })
}

pub(crate) fn strict_key(value: &str) -> Result<String, &'static str> {
    let value = value.trim().trim_matches('"').trim();
    if value.is_empty() {
        return Err("empty");
    }
    if let Some(rest) = value.strip_prefix("key.") {
        return Ok(format!("key.{rest}"));
    }
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => {
            Ok(format!("key.keyboard.{}", c.to_ascii_lowercase()))
        }
        _ => Err("not a single letter or digit"),
    }
}

fn parse_key(value: &str) -> String {
    strict_key(value).unwrap_or_else(|reason| {
        warn_option("key", &format!("{reason}, using R"));
        "key.keyboard.r".to_owned()
    })
}

fn strict_modifier(value: &str) -> Result<Option<u32>, &'static str> {
    let value = value.trim().trim_matches('"').trim();
    if value.is_empty() {
        return Ok(None);
    }
    match value.to_ascii_lowercase().as_str() {
        "shift" => Ok(Some(1)),
        "control" | "ctrl" => Ok(Some(2)),
        "alt" => Ok(Some(4)),
        "super" | "meta" => Ok(Some(8)),
        _ => Err("unknown name"),
    }
}

fn parse_modifier(value: &str) -> Option<u32> {
    strict_modifier(value).unwrap_or_else(|reason| {
        warn_option("reverse_modifier", &format!("{reason}, using Shift"));
        Some(1)
    })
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

pub(crate) fn strict_duration(value: &str) -> Result<u64, &'static str> {
    match value.trim().parse::<u64>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err("not a positive number"),
    }
}

fn parse_duration(value: &str) -> u64 {
    strict_duration(value).unwrap_or_else(|reason| {
        warn_option("notify_duration_ms", &format!("{reason}, using 2000"));
        DEFAULT_DURATION_MS
    })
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
        assert_eq!(
            Config::parse("reverse_modifier = \"\"").reverse_modifier,
            None
        );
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

    #[test]
    fn the_default_text_round_trips() {
        let config = Config::default();
        let parsed = Config::parse(&config.to_text());
        assert_eq!(parsed.presets, config.presets);
        assert_eq!(parsed.key, config.key);
        assert_eq!(parsed.reverse_modifier, config.reverse_modifier);
        assert_eq!(parsed.notify, config.notify);
        assert_eq!(parsed.notify_style, config.notify_style);
        assert_eq!(parsed.notify_duration_ms, config.notify_duration_ms);
    }

    #[test]
    fn fields_reject_bad_values() {
        let fields = |presets: &'static str| ConfigFields {
            presets,
            key: "R",
            reverse_modifier: "Shift",
            notify: true,
            notify_style: NotifyStyle::Toast,
            notify_duration_ms: "2000",
        };
        assert!(Config::from_fields(fields("[8, 2]")).is_ok());
        assert_eq!(
            Config::from_fields(fields("[8]")).unwrap_err(),
            "presets: at least two entries are needed"
        );
        assert_eq!(
            Config::from_fields(fields("[8, 8]")).unwrap_err(),
            "presets: entries must be distinct"
        );
        assert_eq!(
            Config::from_fields(fields("[8, 300]")).unwrap_err(),
            "presets: each entry must be a whole number from 2 to 128"
        );
    }

    #[test]
    fn load_writes_the_default_file() {
        let dir = std::env::temp_dir().join(format!(
            "render-distance-cycler-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let config = Config::load(&dir);
        let text = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap();
        assert!(text.contains("presets = [8, 2, 120]"));
        assert!(text.contains("key = \"R\""));
        assert_eq!(config.presets, DEFAULT_PRESETS);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
