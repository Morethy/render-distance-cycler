use crate::config::{Config, ConfigFields, NotifyStyle};
use crate::{CONFIG, MOD_ID};
use mod_api::client::widgets::{Button, ScreenWidgets, TextField};
use mod_api::{ClientHost, DrawContext, ScreenView, Text};
use std::sync::Mutex;

const PANEL_W: f32 = 320.0;
const PANEL_H: f32 = 230.0;
const ROW_TOP: f32 = 32.0;
const ROW_H: f32 = 22.0;
const FIELD_X: f32 = 140.0;
const FIELD_W: f32 = 168.0;
const FIELD_H: f32 = 20.0;

const DIM: u32 = 0x80_00_00_00;
const PANEL: u32 = 0xFF_14_15_17;
const BORDER: u32 = 0xFF_34_37_3D;
const TEXT: u32 = 0xFF_F4_F5_F7;
const MUTED: u32 = 0xFF_A0_A4_AC;
const ERROR: u32 = 0xFF_FF_6B_6B;

const LABELS: [&str; 6] = [
    "Presets",
    "Key",
    "Reverse modifier",
    "Notify",
    "Style",
    "Duration (ms)",
];

static DRAFT: Mutex<Option<Draft>> = Mutex::new(None);

#[derive(Clone)]
struct Draft {
    presets: String,
    key: String,
    reverse_modifier: String,
    notify: bool,
    notify_style: NotifyStyle,
    notify_duration_ms: String,
    error: Option<String>,
}

impl Draft {
    fn from_config(config: &Config) -> Self {
        Self {
            presets: config
                .presets
                .iter()
                .map(|preset| preset.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            key: config.key.clone(),
            reverse_modifier: modifier_name(config.reverse_modifier),
            notify: config.notify,
            notify_style: config.notify_style,
            notify_duration_ms: config.notify_duration_ms.to_string(),
            error: None,
        }
    }
}

pub(crate) fn open(host: &dyn ClientHost) {
    let loaded = crate::config(host);
    if let Ok(mut slot) = DRAFT.lock() {
        *slot = Some(Draft::from_config(&loaded));
    }
}

pub(crate) fn init(screen: &ScreenView<'_>, widgets: &mut dyn ScreenWidgets) {
    if screen.mod_screen != Some(MOD_ID) {
        return;
    }
    let draft = draft().unwrap_or_else(|| Draft::from_config(&Config::default()));
    let [x, y, ..] = panel_rect([screen.rect[2], screen.rect[3]]);
    let field_x = x + FIELD_X;
    let row = |index: usize| y + ROW_TOP + index as f32 * ROW_H;

    widgets.add_text_field(
        TextField::new([field_x, row(0), FIELD_W, FIELD_H], 64)
            .value(draft.presets)
            .on_change(|text, _| update(|draft| draft.presets = text.to_owned())),
    );
    widgets.add_text_field(
        TextField::new([field_x, row(1), FIELD_W, FIELD_H], 32)
            .value(draft.key)
            .on_change(|text, _| update(|draft| draft.key = text.to_owned())),
    );
    widgets.add_text_field(
        TextField::new([field_x, row(2), FIELD_W, FIELD_H], 16)
            .value(draft.reverse_modifier)
            .on_change(|text, _| update(|draft| draft.reverse_modifier = text.to_owned())),
    );
    widgets.add_button(Button::new(
        [field_x, row(3), 80.0, FIELD_H],
        Text::literal(if draft.notify { "On" } else { "Off" }),
        |state, _| {
            update(|draft| {
                draft.notify = !draft.notify;
                state.message = Text::literal(if draft.notify { "On" } else { "Off" });
            });
        },
    ));
    widgets.add_button(Button::new(
        [field_x, row(4), 80.0, FIELD_H],
        Text::literal(style_name(draft.notify_style)),
        |state, _| {
            update(|draft| {
                draft.notify_style = next_style(draft.notify_style);
                state.message = Text::literal(style_name(draft.notify_style));
            });
        },
    ));
    widgets.add_text_field(
        TextField::new([field_x, row(5), 80.0, FIELD_H], 10)
            .value(draft.notify_duration_ms)
            .on_change(|text, _| update(|draft| draft.notify_duration_ms = text.to_owned())),
    );
    widgets.add_button(Button::new(
        [x + 80.0, y + 176.0, 80.0, 20.0],
        Text::literal("Save"),
        |_, host| save(host),
    ));
    widgets.add_button(Button::new(
        [x + 168.0, y + 176.0, 80.0, 20.0],
        Text::literal("Cancel"),
        |_, host| {
            if let Ok(mut slot) = DRAFT.lock() {
                *slot = None;
            }
            host.mod_screen_close(MOD_ID);
        },
    ));
}

pub(crate) fn background(draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    if screen.mod_screen != Some(MOD_ID) {
        return;
    }
    let size = draw.size();
    draw.fill([0.0, 0.0, size[0], size[1]], DIM);
    let [x, y, width, height] = panel_rect(size);
    draw.fill([x, y, width, height], PANEL);
    draw.fill([x, y, width, 1.0], BORDER);
    draw.fill([x, y + height - 1.0, width, 1.0], BORDER);
    draw.fill([x, y, 1.0, height], BORDER);
    draw.fill([x + width - 1.0, y, 1.0, height], BORDER);
}

pub(crate) fn foreground(draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    if screen.mod_screen != Some(MOD_ID) {
        return;
    }
    let [x, y, ..] = panel_rect(draw.size());
    draw.text("Render Distance Cycler", [x + 12.0, y + 10.0], TEXT, false);
    for (index, label) in LABELS.iter().enumerate() {
        let row_y = y + ROW_TOP + index as f32 * ROW_H;
        draw.text(label, [x + 12.0, row_y + 6.0], MUTED, false);
    }
    if let Some(error) = draft().and_then(|draft| draft.error) {
        draw.text(&error, [x + 12.0, y + 200.0], ERROR, false);
    }
}

fn save(host: &mut dyn ClientHost) {
    let Some(draft) = draft() else {
        return;
    };
    let fields = ConfigFields {
        presets: &draft.presets,
        key: &draft.key,
        reverse_modifier: &draft.reverse_modifier,
        notify: draft.notify,
        notify_style: draft.notify_style,
        notify_duration_ms: &draft.notify_duration_ms,
    };
    match Config::from_fields(fields) {
        Ok(config) => match config.save(host.config_dir()) {
            Ok(()) => {
                if let Ok(mut slot) = CONFIG.lock() {
                    *slot = Some(config);
                }
                if let Ok(mut slot) = DRAFT.lock() {
                    *slot = None;
                }
                host.mod_screen_close(MOD_ID);
            }
            Err(error) => set_error(format!("Cannot write the config: {error}")),
        },
        Err(error) => set_error(error),
    }
}

fn set_error(message: String) {
    update(|draft| draft.error = Some(message));
}

fn update(f: impl FnOnce(&mut Draft)) {
    if let Ok(mut slot) = DRAFT.lock()
        && let Some(draft) = slot.as_mut()
    {
        f(draft);
    }
}

fn draft() -> Option<Draft> {
    DRAFT.lock().ok().and_then(|slot| slot.clone())
}

fn panel_rect(size: [f32; 2]) -> [f32; 4] {
    let x = ((size[0] - PANEL_W) / 2.0).max(0.0);
    let y = ((size[1] - PANEL_H) / 2.0).max(0.0);
    [x, y, PANEL_W, PANEL_H]
}

fn modifier_name(bits: Option<u32>) -> String {
    match bits {
        Some(1) => "Shift".to_owned(),
        Some(2) => "Control".to_owned(),
        Some(4) => "Alt".to_owned(),
        Some(8) => "Super".to_owned(),
        _ => String::new(),
    }
}

fn style_name(style: NotifyStyle) -> &'static str {
    match style {
        NotifyStyle::Toast => "Toast",
        NotifyStyle::Hud => "HUD",
        NotifyStyle::Chat => "Chat",
    }
}

fn next_style(style: NotifyStyle) -> NotifyStyle {
    match style {
        NotifyStyle::Toast => NotifyStyle::Hud,
        NotifyStyle::Hud => NotifyStyle::Chat,
        NotifyStyle::Chat => NotifyStyle::Toast,
    }
}
