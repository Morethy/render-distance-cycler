use crate::config::{
    Config, ConfigFields, MAX_RENDER_DISTANCE, MIN_RENDER_DISTANCE, NotifyStyle, strict_duration,
    strict_key, validate_presets,
};
use crate::{CONFIG, MOD_ID};
use mod_api::Text;
use mod_api::client::widgets::{Button, ScreenWidget, ScreenWidgets, WidgetNarration};
use mod_api::{ClientHost, DrawContext, ScreenView};
use std::sync::{Arc, Mutex, MutexGuard};

const VW: f32 = 1280.0;
const VH: f32 = 720.0;
const WINDOW_W: f32 = 1000.0;
const WINDOW_H: f32 = 600.0;
const PAD: f32 = 24.0;
const HEADER_H: f32 = 56.0;
const LABEL_W: f32 = 320.0;

const PRESET_SLOTS: usize = 5;
const CHIP_W: f32 = 84.0;
const CHIP_H: f32 = 52.0;
const CHIP_GAP: f32 = 22.0;
const PLUS_W: f32 = 48.0;
const PLUS_GAP: f32 = 10.0;
const CONTROL_H: f32 = 34.0;

const PRESETS_LABEL_Y: f32 = 88.0;
const PRESETS_ROW_Y: f32 = 108.0;
const KEYS_LABEL_Y: f32 = 190.0;
const KEY_ROW1_Y: f32 = 210.0;
const KEY_ROW2_Y: f32 = 256.0;
const DIVIDER_Y: f32 = 310.0;
const NOTIFY_LABEL_Y: f32 = 330.0;
const NOTIFY_ROW1_Y: f32 = 350.0;
const NOTIFY_ROW2_Y: f32 = 396.0;
const NOTIFY_ROW3_Y: f32 = 448.0;
const FOOTER_LINE_Y: f32 = 536.0;
const FOOTER_Y: f32 = 552.0;

const SCRIM: u32 = 0x6607_090C;
const WINDOW: u32 = 0xFFF7_F7F5;
const WINDOW_BORDER: u32 = 0xFFDC_DCD6;
const HEADER_LINE: u32 = 0xFFE6_E6E0;
const TEXT: u32 = 0xFF17_181A;
const MUTED: u32 = 0xFF6B_6E74;
const FAINT: u32 = 0xFF9A_9DA3;
const CARD: u32 = 0xFFFF_FFFF;
const CARD_BORDER: u32 = 0xFFE3_E3DD;
const CARD_HOVER: u32 = 0xFFF1_F1EC;
const TRACK: u32 = 0xFFEC_ECE7;
const ACCENT: u32 = 0xFF7F_DB93;
const ACCENT_HOVER: u32 = 0xFF6F_D287;
const ACCENT_DARK: u32 = 0xFF3F_8F52;
const ACCENT_TEXT: u32 = 0xFF10_3A1D;
const ACCENT_SOFT: u32 = 0xFFEA_F6EC;
const ACCENT_OFF: u32 = 0xFFCD_E5D2;
const ACCENT_OFF_TEXT: u32 = 0xFF5E_7A64;
const RED: u32 = 0xFFD2_4F42;
const RED_TEXT: u32 = 0xFFA8_2F24;
const GREEN_TEXT: u32 = 0xFF2F_6F3E;
const AMBER_TEXT: u32 = 0xFF8A_5A12;
const DOT_OFF: u32 = 0xFFD0_D0CA;

static OPEN: Mutex<Option<Arc<Mutex<State>>>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    None,
    Add,
    Key,
    Duration,
}

#[derive(Clone, Debug)]
enum Status {
    Idle,
    Saved,
    Failed(String),
}

struct State {
    presets: Vec<i32>,
    key_text: String,
    reverse_modifier: Option<u32>,
    notify: bool,
    notify_style: NotifyStyle,
    duration_text: String,
    add_text: String,
    add_error: Option<String>,
    saved: Config,
    focus: Focus,
    capture_key: bool,
    slider_drag: bool,
    preset_drag: Option<usize>,
    preset_drag_target: Option<usize>,
    preset_scroll: usize,
    status: Status,
    live_distance: i32,
}

impl State {
    fn new(host: &dyn ClientHost) -> Self {
        let saved = crate::config(host);
        Self {
            presets: saved.presets.clone(),
            key_text: display_key(&saved.key),
            reverse_modifier: saved.reverse_modifier,
            notify: saved.notify,
            notify_style: saved.notify_style,
            duration_text: saved.notify_duration_ms.to_string(),
            add_text: String::new(),
            add_error: None,
            saved,
            focus: Focus::None,
            capture_key: false,
            slider_drag: false,
            preset_drag: None,
            preset_drag_target: None,
            preset_scroll: 0,
            status: Status::Idle,
            live_distance: host.graphics_options().render_distance,
        }
    }

    fn presets_text(&self) -> String {
        let inner = self
            .presets
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        format!("[{inner}]")
    }

    fn presets_ok(&self) -> bool {
        validate_presets(&self.presets).is_ok()
    }

    fn key_ok(&self) -> bool {
        strict_key(&self.key_text).is_ok()
    }

    fn duration_ok(&self) -> bool {
        strict_duration(&self.duration_text).is_ok()
    }

    fn valid(&self) -> bool {
        self.presets_ok() && self.key_ok() && self.duration_ok()
    }

    fn issues(&self) -> usize {
        usize::from(!self.presets_ok())
            + usize::from(!self.key_ok())
            + usize::from(!self.duration_ok())
    }

    fn dirty(&self) -> bool {
        if self.presets != self.saved.presets
            || self.reverse_modifier != self.saved.reverse_modifier
            || self.notify != self.saved.notify
            || self.notify_style != self.saved.notify_style
        {
            return true;
        }
        let key_matches = strict_key(&self.key_text).is_ok_and(|key| key == self.saved.key);
        let duration_matches = strict_duration(&self.duration_text)
            .is_ok_and(|ms| ms == self.saved.notify_duration_ms);
        !(key_matches && duration_matches)
    }

    fn save(&mut self, host: &dyn ClientHost) {
        let presets = self.presets_text();
        let modifier = modifier_name(self.reverse_modifier)
            .unwrap_or("")
            .to_owned();
        let fields = ConfigFields {
            presets: &presets,
            key: &self.key_text,
            reverse_modifier: &modifier,
            notify: self.notify,
            notify_style: self.notify_style,
            notify_duration_ms: &self.duration_text,
        };
        match Config::from_fields(fields) {
            Ok(config) => match config.save(host.config_dir()) {
                Ok(()) => {
                    if let Ok(mut slot) = CONFIG.lock() {
                        *slot = Some(config.clone());
                    }
                    self.saved = config;
                    self.status = Status::Saved;
                    self.focus = Focus::None;
                    self.capture_key = false;
                    self.slider_drag = false;
                    self.preset_drag = None;
                    self.preset_drag_target = None;
                }
                Err(error) => self.status = Status::Failed(format!("cannot write config: {error}")),
            },
            Err(error) => self.status = Status::Failed(error),
        }
    }

    fn reset(&mut self) {
        let config = Config::default();
        self.presets = config.presets.clone();
        self.key_text = display_key(&config.key);
        self.reverse_modifier = config.reverse_modifier;
        self.notify = config.notify;
        self.notify_style = config.notify_style;
        self.duration_text = config.notify_duration_ms.to_string();
        self.add_text.clear();
        self.add_error = None;
        self.focus = Focus::None;
        self.capture_key = false;
        self.slider_drag = false;
        self.preset_drag = None;
        self.preset_drag_target = None;
        self.preset_scroll = 0;
        self.status = Status::Idle;
    }

    fn add_preset(&mut self) {
        let text = self.add_text.trim();
        if text.is_empty() {
            self.add_error = Some("Enter a value.".to_owned());
            return;
        }
        let Ok(value) = text.parse::<i32>() else {
            self.add_error = Some("Use a whole number.".to_owned());
            return;
        };
        if !(MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(&value) {
            self.add_error = Some("Use a number from 2 to 128.".to_owned());
            return;
        }
        if self.presets.contains(&value) {
            self.add_error = Some("That value is already in the list.".to_owned());
            return;
        }
        self.presets.push(value);
        self.add_text.clear();
        self.add_error = None;
        self.status = Status::Idle;
        self.preset_scroll = self.presets.len().saturating_sub(PRESET_SLOTS);
    }

    fn remove_preset(&mut self, index: usize) {
        if index < self.presets.len() {
            self.presets.remove(index);
            self.preset_scroll = self
                .preset_scroll
                .min(self.presets.len().saturating_sub(PRESET_SLOTS));
            self.status = Status::Idle;
        }
    }

    fn move_preset_to(&mut self, from: usize, to: usize) {
        move_preset(&mut self.presets, from, to);
        self.status = Status::Idle;
    }

    fn scroll_presets(&mut self, delta: isize) {
        let max = self.presets.len().saturating_sub(PRESET_SLOTS);
        let next = self.preset_scroll as isize + delta;
        self.preset_scroll = next.clamp(0, max as isize) as usize;
    }

    fn clamp_scroll(&mut self) {
        self.preset_scroll = self
            .preset_scroll
            .min(self.presets.len().saturating_sub(PRESET_SLOTS));
    }

    fn set_duration_from_slider(&mut self, slider: [f32; 4], pointer_x: f32) {
        let fraction = ((pointer_x - slider[0]) / slider[2]).clamp(0.0, 1.0);
        let value = (500.0 + fraction * 9_500.0).round() as u64 / 100;
        self.duration_text = (value * 100).max(500).to_string();
        self.status = Status::Idle;
    }
}

struct ConfigWidget {
    state: Arc<Mutex<State>>,
    bounds: [f32; 4],
    size: [f32; 2],
}

impl ConfigWidget {
    fn state(&self) -> MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

impl ScreenWidget for ConfigWidget {
    fn bounds(&self) -> [f32; 4] {
        self.bounds
    }

    fn render(
        &mut self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        mouse: [f32; 2],
        _hovered: bool,
        _focused: bool,
        _partial_tick: f32,
    ) {
        self.size = draw.size();
        let layout = Layout::new(self.size);
        let _ = host.apply_screen_blur();
        let mut state = self.state();
        state.live_distance = host.graphics_options().render_distance;
        state.clamp_scroll();
        draw_screen(
            draw,
            &layout,
            &state,
            layout.virtual_mouse(mouse),
            host.millis(),
        );
    }

    fn mouse_clicked(
        &mut self,
        host: &mut dyn ClientHost,
        mouse: [f32; 2],
        button: i32,
        _modifiers: u32,
        _double_click: bool,
    ) -> bool {
        if button != 0 {
            return false;
        }
        let layout = Layout::new(self.size);
        let p = layout.virtual_mouse(mouse);
        let mut state = self.state();
        if !inside(layout.window(), p) {
            state.focus = Focus::None;
            state.capture_key = false;
            state.slider_drag = false;
            state.preset_drag = None;
            state.preset_drag_target = None;
            state.add_error = None;
            state.add_text.clear();
            return true;
        }
        let count = state.presets.len();
        if state.focus == Focus::Add {
            let popover = layout.add_popover(count);
            let field = add_field_rect(&layout, count);
            let add = add_button_rect(&layout, count);
            let cancel = cancel_button_rect(&layout, count);
            if inside(field, p) {
                state.focus = Focus::Add;
                return true;
            }
            if inside(add, p) {
                state.add_preset();
                state.focus = Focus::Add;
                return true;
            }
            if inside(cancel, p) {
                close_add(&mut state);
                return true;
            }
            if inside(popover, p) {
                return true;
            }
            close_add(&mut state);
            return true;
        }
        if state.capture_key {
            state.capture_key = false;
            state.focus = Focus::None;
        }
        state.slider_drag = false;
        state.preset_drag = None;
        state.preset_drag_target = None;
        if inside(layout.close(), p) {
            state.focus = Focus::None;
            host.mod_screen_close(MOD_ID);
            return true;
        }
        if inside(layout.save(), p) {
            if state.valid() {
                state.save(host);
            } else {
                state.status = Status::Failed("fix the highlighted values first".to_owned());
            }
            return true;
        }
        if inside(layout.reset(), p) {
            state.reset();
            return true;
        }
        if inside(layout.notify_toggle(), p) {
            state.notify = !state.notify;
            state.status = Status::Idle;
            state.focus = Focus::None;
            return true;
        }
        if state.notify {
            for (index, style) in [NotifyStyle::Toast, NotifyStyle::Hud, NotifyStyle::Chat]
                .into_iter()
                .enumerate()
            {
                if inside(layout.style_rect(index), p) {
                    state.notify_style = style;
                    state.status = Status::Idle;
                    state.focus = Focus::None;
                    return true;
                }
            }
            if inside(hit(layout.slider(), 0.0, 10.0), p) {
                state.slider_drag = true;
                state.focus = Focus::None;
                state.set_duration_from_slider(layout.slider(), p[0]);
                return true;
            }
            if inside(layout.duration_field(), p) {
                state.focus = Focus::Duration;
                return true;
            }
        }
        if inside(layout.key_field(), p) {
            state.focus = Focus::Key;
            state.capture_key = true;
            return true;
        }
        for index in 0..5 {
            if inside(layout.modifier_rect(index), p) {
                state.reverse_modifier = modifier_bits(index);
                state.status = Status::Idle;
                state.focus = Focus::None;
                return true;
            }
        }
        if layout.scrolls(count) {
            if inside(layout.scroll_left(), p) {
                state.scroll_presets(-1);
                return true;
            }
            if inside(layout.scroll_right(), p) {
                state.scroll_presets(1);
                return true;
            }
        }
        let slots = layout.visible_slots(count);
        for slot in 0..slots {
            let index = state.preset_scroll + slot;
            if index >= count {
                break;
            }
            let chip = layout.preset_chip(slot);
            if inside(remove_rect(chip), p) {
                state.remove_preset(index);
                return true;
            }
            if inside(chip, p) {
                state.focus = Focus::None;
                state.preset_drag = Some(index);
                state.preset_drag_target = Some(index);
                return true;
            }
        }
        if inside(layout.plus_chip(count), p) {
            state.focus = Focus::Add;
            state.add_text.clear();
            state.add_error = None;
            state.capture_key = false;
            return true;
        }
        state.focus = Focus::None;
        true
    }

    fn mouse_released(
        &mut self,
        _host: &mut dyn ClientHost,
        _mouse: [f32; 2],
        _button: i32,
        _modifiers: u32,
    ) -> bool {
        let mut state = self.state();
        let slider = state.slider_drag;
        state.slider_drag = false;
        let from = state.preset_drag.take();
        let to = state.preset_drag_target.take();
        if let (Some(from), Some(to)) = (from, to) {
            state.move_preset_to(from, to);
            return true;
        }
        slider
    }

    fn mouse_dragged(
        &mut self,
        _host: &mut dyn ClientHost,
        mouse: [f32; 2],
        _button: i32,
        _delta: [f32; 2],
        _modifiers: u32,
    ) -> bool {
        let layout = Layout::new(self.size);
        let p = layout.virtual_mouse(mouse);
        let mut state = self.state();
        if state.slider_drag {
            state.set_duration_from_slider(layout.slider(), p[0]);
            return true;
        }
        if state.preset_drag.is_some() {
            let count = state.presets.len();
            let slots = layout.visible_slots(count);
            if slots > 0 {
                let mut target = state.preset_scroll;
                for slot in 0..slots {
                    let chip = layout.preset_chip(slot);
                    if p[0] >= chip[0] + chip[2] * 0.5 {
                        target = state.preset_scroll + slot + 1;
                    } else {
                        break;
                    }
                }
                state.preset_drag_target = Some(target);
            }
            return true;
        }
        false
    }

    fn mouse_scrolled(
        &mut self,
        _host: &mut dyn ClientHost,
        mouse: [f32; 2],
        scroll: [f64; 2],
        _modifiers: u32,
    ) -> bool {
        let layout = Layout::new(self.size);
        let p = layout.virtual_mouse(mouse);
        let mut state = self.state();
        if !inside(layout.presets_control(), p) || !layout.scrolls(state.presets.len()) {
            return false;
        }
        let delta = if scroll[1] > 0.0 {
            1
        } else if scroll[1] < 0.0 {
            -1
        } else {
            0
        };
        if delta == 0 {
            return false;
        }
        state.scroll_presets(delta);
        true
    }

    fn key_pressed(
        &mut self,
        _host: &mut dyn ClientHost,
        key: &str,
        _repeat: bool,
        _modifiers: u32,
    ) -> bool {
        let mut state = self.state();
        if state.capture_key {
            if key == "key.keyboard.escape" {
                state.capture_key = false;
                state.focus = Focus::None;
                return true;
            }
            if is_modifier_key(key) {
                return true;
            }
            state.key_text = display_key(key);
            state.capture_key = false;
            state.focus = Focus::None;
            state.status = Status::Idle;
            return true;
        }
        match key {
            "key.keyboard.escape" => {
                if state.focus == Focus::None {
                    return false;
                }
                close_add(&mut state);
                state.focus = Focus::None;
                true
            }
            "key.keyboard.tab" => {
                state.focus = match state.focus {
                    Focus::None => Focus::Key,
                    Focus::Add => {
                        state.add_text.clear();
                        state.add_error = None;
                        Focus::Key
                    }
                    Focus::Key => {
                        if state.notify {
                            Focus::Duration
                        } else {
                            Focus::None
                        }
                    }
                    Focus::Duration => Focus::None,
                };
                state.capture_key = false;
                true
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => match state.focus {
                Focus::Add => {
                    state.add_preset();
                    state.focus = Focus::Add;
                    true
                }
                Focus::Key => {
                    state.capture_key = true;
                    true
                }
                Focus::Duration => {
                    state.focus = Focus::None;
                    true
                }
                Focus::None => false,
            },
            "key.keyboard.backspace" => match state.focus {
                Focus::Add => {
                    state.add_text.pop();
                    state.add_error = None;
                    state.status = Status::Idle;
                    true
                }
                Focus::Duration => {
                    state.duration_text.pop();
                    state.status = Status::Idle;
                    true
                }
                Focus::Key => {
                    state.key_text.clear();
                    state.status = Status::Idle;
                    true
                }
                Focus::None => false,
            },
            _ => {
                if state.focus == Focus::Key {
                    if is_modifier_key(key) {
                        return true;
                    }
                    state.key_text = display_key(key);
                    state.focus = Focus::None;
                    state.status = Status::Idle;
                    true
                } else {
                    state.focus != Focus::None
                }
            }
        }
    }

    fn char_typed(&mut self, _host: &mut dyn ClientHost, c: char, _modifiers: u32) -> bool {
        let mut state = self.state();
        if state.capture_key {
            return true;
        }
        match state.focus {
            Focus::Add => {
                if (c.is_ascii_digit() || c == '-') && state.add_text.len() < 5 {
                    state.add_text.push(c);
                    state.add_error = None;
                    state.status = Status::Idle;
                }
                true
            }
            Focus::Duration => {
                if c.is_ascii_digit() && state.duration_text.len() < 9 {
                    state.duration_text.push(c);
                    state.status = Status::Idle;
                }
                true
            }
            Focus::Key => true,
            Focus::None => false,
        }
    }

    fn captures_input(&self) -> bool {
        let state = self.state();
        state.capture_key || state.focus != Focus::None
    }

    fn narration(&self, _mouse: [f32; 2]) -> Option<WidgetNarration> {
        let state = self.state();
        let presets = state
            .presets
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let notification = if state.notify {
            format!(
                "Notifications on, {}, {}.",
                style_name(state.notify_style),
                format_duration(strict_duration(&state.duration_text).unwrap_or(0))
            )
        } else {
            "Notifications off.".to_owned()
        };
        Some(WidgetNarration::Text {
            message: Text::literal(format!(
                "Preset cycling settings. Current render distance {}. Presets {presets}. Cycle key {}. Reverse modifier {}. {notification} Drag preset values to reorder, or use each remove button. Tab moves between the key and duration fields.",
                state.live_distance,
                key_label(&state.key_text),
                modifier_name(state.reverse_modifier).unwrap_or("None")
            )),
        })
    }
}

fn open_state(host: &dyn ClientHost) -> Arc<Mutex<State>> {
    let mut slot = match OPEN.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(state) = slot.as_ref() {
        return state.clone();
    }
    let state = Arc::new(Mutex::new(State::new(host)));
    *slot = Some(state.clone());
    state
}

pub(crate) fn init(
    host: &dyn ClientHost,
    screen: &ScreenView<'_>,
    widgets: &mut dyn ScreenWidgets,
) {
    if screen.id == "options" {
        let [x, y, _, _] = screen.rect;
        widgets.add_button(Button::new(
            [x + 8.0, y + 8.0, 150.0, 20.0],
            Text::literal("Config"),
            |_button, host| {
                host.mod_screen_open_child(MOD_ID);
            },
        ));
        return;
    }
    if screen.mod_screen != Some(MOD_ID) {
        return;
    }
    let state = open_state(host);
    let id = widgets.add_widget(Box::new(ConfigWidget {
        state,
        bounds: screen.rect,
        size: [screen.rect[2], screen.rect[3]],
    }));
    widgets.set_initial_focus(id);
}

pub(crate) fn closing(screen: &ScreenView<'_>) {
    if screen.mod_screen == Some(MOD_ID)
        && let Ok(mut slot) = OPEN.lock()
    {
        *slot = None;
    }
}

struct Layout {
    scale: f32,
    oy: f32,
    window: [f32; 4],
}

impl Layout {
    fn new(size: [f32; 2]) -> Self {
        let scale = (size[0] / VW).min(size[1] / VH).max(0.01);
        let oy = (size[1] - VH * scale) / 2.0;
        let vw = size[0] / scale;
        let wx = ((vw - WINDOW_W) * 0.5).max(0.0);
        let wy = ((VH - WINDOW_H) * 0.5).max(0.0);
        Self {
            scale,
            oy,
            window: [wx, wy, WINDOW_W, WINDOW_H],
        }
    }

    fn window(&self) -> [f32; 4] {
        self.window
    }

    fn x(&self) -> f32 {
        self.window[0]
    }

    fn y(&self) -> f32 {
        self.window[1]
    }

    fn content_x(&self) -> f32 {
        self.x() + PAD
    }

    fn content_right(&self) -> f32 {
        self.x() + WINDOW_W - PAD
    }

    fn control_x(&self) -> f32 {
        self.content_x() + LABEL_W
    }

    fn control_w(&self) -> f32 {
        self.content_right() - self.control_x()
    }

    fn header_line(&self) -> [f32; 4] {
        [self.x() + 1.0, self.y() + HEADER_H, WINDOW_W - 2.0, 1.0]
    }

    fn close(&self) -> [f32; 4] {
        [self.content_right() - 32.0, self.y() + 12.0, 32.0, 32.0]
    }

    fn presets_control(&self) -> [f32; 4] {
        [
            self.control_x(),
            self.y() + PRESETS_ROW_Y,
            self.control_w(),
            CHIP_H,
        ]
    }

    fn visible_slots(&self, count: usize) -> usize {
        count.min(PRESET_SLOTS)
    }

    fn scrolls(&self, count: usize) -> bool {
        count > PRESET_SLOTS
    }

    fn preset_chip(&self, slot: usize) -> [f32; 4] {
        [
            self.control_x() + slot as f32 * (CHIP_W + CHIP_GAP),
            self.y() + PRESETS_ROW_Y,
            CHIP_W,
            CHIP_H,
        ]
    }

    fn plus_chip(&self, count: usize) -> [f32; 4] {
        let slots = self.visible_slots(count);
        let x = if slots == 0 {
            self.control_x()
        } else {
            self.preset_chip(slots - 1)[0] + CHIP_W + PLUS_GAP
        };
        [x, self.y() + PRESETS_ROW_Y, PLUS_W, CHIP_H]
    }

    fn scroll_left(&self) -> [f32; 4] {
        [
            self.control_x() + 576.0,
            self.y() + PRESETS_ROW_Y + 16.0,
            20.0,
            20.0,
        ]
    }

    fn scroll_right(&self) -> [f32; 4] {
        [
            self.control_x() + 600.0,
            self.y() + PRESETS_ROW_Y + 16.0,
            20.0,
            20.0,
        ]
    }

    fn key_field(&self) -> [f32; 4] {
        [
            self.content_right() - 96.0,
            self.y() + KEY_ROW1_Y,
            96.0,
            CONTROL_H,
        ]
    }

    fn modifier_group_w(&self) -> f32 {
        let widths = [78.0, 86.0, 56.0, 70.0, 62.0];
        widths.iter().sum::<f32>() + 4.0 * 6.0
    }

    fn modifier_rect(&self, index: usize) -> [f32; 4] {
        let widths = [78.0, 86.0, 56.0, 70.0, 62.0];
        let start = self.content_right() - self.modifier_group_w();
        let x = start + widths[..index].iter().sum::<f32>() + index as f32 * 6.0;
        [x, self.y() + KEY_ROW2_Y, widths[index], CONTROL_H]
    }

    fn modifier_track(&self) -> [f32; 4] {
        [
            self.content_right() - self.modifier_group_w() - 3.0,
            self.y() + KEY_ROW2_Y - 3.0,
            self.modifier_group_w() + 6.0,
            CONTROL_H + 6.0,
        ]
    }

    fn notify_toggle(&self) -> [f32; 4] {
        [
            self.content_right() - 44.0,
            self.y() + NOTIFY_ROW1_Y + 5.0,
            44.0,
            24.0,
        ]
    }

    fn style_group_w(&self) -> f32 {
        3.0 * 100.0 + 2.0 * 6.0
    }

    fn style_rect(&self, index: usize) -> [f32; 4] {
        [
            self.content_right() - self.style_group_w() + index as f32 * 106.0,
            self.y() + NOTIFY_ROW2_Y,
            100.0,
            CONTROL_H,
        ]
    }

    fn style_track(&self) -> [f32; 4] {
        [
            self.content_right() - self.style_group_w() - 3.0,
            self.y() + NOTIFY_ROW2_Y - 3.0,
            self.style_group_w() + 6.0,
            CONTROL_H + 6.0,
        ]
    }

    fn slider(&self) -> [f32; 4] {
        [
            self.control_x(),
            self.y() + NOTIFY_ROW3_Y + 13.0,
            self.control_w() - 110.0,
            8.0,
        ]
    }

    fn duration_field(&self) -> [f32; 4] {
        [
            self.content_right() - 96.0,
            self.y() + NOTIFY_ROW3_Y,
            96.0,
            CONTROL_H,
        ]
    }

    fn footer_line(&self) -> [f32; 4] {
        [
            self.content_x(),
            self.y() + FOOTER_LINE_Y,
            self.content_right() - self.content_x(),
            1.0,
        ]
    }

    fn save(&self) -> [f32; 4] {
        [
            self.content_right() - 148.0,
            self.y() + FOOTER_Y,
            148.0,
            32.0,
        ]
    }

    fn reset(&self) -> [f32; 4] {
        [
            self.content_right() - 148.0 - 8.0 - 128.0,
            self.y() + FOOTER_Y,
            128.0,
            32.0,
        ]
    }

    fn add_popover(&self, count: usize) -> [f32; 4] {
        let plus = self.plus_chip(count);
        let left = (plus[0] + plus[2] / 2.0 - 120.0)
            .min(self.content_right() - 240.0)
            .max(self.content_x());
        [left, self.y() + PRESETS_ROW_Y + CHIP_H + 8.0, 240.0, 126.0]
    }

    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.scale, self.oy + y * self.scale]
    }

    fn rect(&self, rect: [f32; 4]) -> [f32; 4] {
        [
            rect[0] * self.scale,
            self.oy + rect[1] * self.scale,
            rect[2] * self.scale,
            rect[3] * self.scale,
        ]
    }

    fn virtual_mouse(&self, mouse: [f32; 2]) -> [f32; 2] {
        [mouse[0] / self.scale, (mouse[1] - self.oy) / self.scale]
    }
}

fn draw_screen(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let size = draw.size();
    draw.fill([0.0, 0.0, size[0], size[1]], SCRIM);
    draw_window(draw, layout);
    draw_header(draw, layout, mouse);
    draw_presets(draw, layout, state, mouse);
    draw_keys(draw, layout, state, mouse);
    draw_divider(draw, layout);
    draw_notification(draw, layout, state, mouse, millis);
    draw_footer(draw, layout, state, mouse);
    if state.focus == Focus::Add {
        draw_add_popover(draw, layout, state, mouse, millis);
    }
}

fn draw_window(draw: &mut dyn DrawContext, layout: &Layout) {
    let window = layout.window();
    fill_round_rect(draw, layout, window, 12.0, WINDOW_BORDER);
    fill_round_rect(draw, layout, inset(window, 1.0), 11.0, WINDOW);
}

fn draw_header(draw: &mut dyn DrawContext, layout: &Layout, mouse: [f32; 2]) {
    text(
        draw,
        layout,
        "Preset cycling",
        layout.content_x(),
        layout.y() + 17.0,
        2.1,
        TEXT,
    );
    let close = layout.close();
    let hover = inside(close, mouse);
    card(
        draw,
        layout,
        close,
        if hover { CARD_HOVER } else { CARD },
        CARD_BORDER,
        8.0,
    );
    cross(
        draw,
        layout,
        [
            close[0] + close[2] / 2.0,
            close[1] + close[3] / 2.0,
            10.0,
            10.0,
        ],
        1.4,
        if hover { RED_TEXT } else { MUTED },
    );
    let line = layout.header_line();
    draw.fill(layout.rect(line), HEADER_LINE);
}

fn draw_presets(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let x = layout.content_x();
    text(
        draw,
        layout,
        "Presets",
        x,
        layout.y() + PRESETS_LABEL_Y,
        0.9,
        MUTED,
    );
    right_text(
        draw,
        layout,
        "Drag to reorder.",
        layout.content_right(),
        layout.y() + PRESETS_LABEL_Y,
        0.76,
        MUTED,
    );
    text(
        draw,
        layout,
        "Preset values",
        x,
        layout.y() + PRESETS_ROW_Y + 2.0,
        1.0,
        TEXT,
    );
    if let Some(problem) = presets_problem(&state.presets) {
        text(
            draw,
            layout,
            problem,
            x,
            layout.y() + PRESETS_ROW_Y + 22.0,
            0.76,
            RED_TEXT,
        );
    }

    let count = state.presets.len();
    if layout.scrolls(count) {
        let left = layout.scroll_left();
        let right = layout.scroll_right();
        text_center(
            draw,
            layout,
            "<",
            left[0] + left[2] / 2.0,
            left[1] + 5.0,
            0.9,
            if state.preset_scroll > 0 { TEXT } else { FAINT },
        );
        text_center(
            draw,
            layout,
            ">",
            right[0] + right[2] / 2.0,
            right[1] + 5.0,
            0.9,
            if state.preset_scroll < count.saturating_sub(PRESET_SLOTS) {
                TEXT
            } else {
                FAINT
            },
        );
    }

    let slots = layout.visible_slots(count);
    for slot in 0..slots {
        let index = state.preset_scroll + slot;
        if index >= count {
            break;
        }
        let chip = layout.preset_chip(slot);
        if slot > 0 {
            text_center(
                draw,
                layout,
                ">",
                chip[0] - CHIP_GAP / 2.0,
                chip[1] + 18.0,
                0.85,
                FAINT,
            );
        }
        draw_preset_chip(draw, layout, state, chip, index, mouse);
    }

    if slots > 0
        && let (Some(_), Some(target)) = (state.preset_drag, state.preset_drag_target)
    {
        let marker_x = if target <= state.preset_scroll {
            layout.preset_chip(0)[0] - CHIP_GAP / 2.0
        } else {
            let last = state.preset_scroll + slots - 1;
            if target > last {
                let chip = layout.preset_chip(slots - 1);
                chip[0] + chip[2] + CHIP_GAP / 2.0
            } else {
                let chip = layout.preset_chip(target - state.preset_scroll);
                chip[0] - CHIP_GAP / 2.0
            }
        };
        draw.fill(
            layout.rect([marker_x - 1.0, layout.y() + PRESETS_ROW_Y + 7.0, 2.0, 38.0]),
            ACCENT_DARK,
        );
    }

    let plus = layout.plus_chip(count);
    let hover = inside(plus, mouse);
    card(
        draw,
        layout,
        plus,
        if hover || state.focus == Focus::Add {
            CARD_HOVER
        } else {
            CARD
        },
        if hover || state.focus == Focus::Add {
            ACCENT_DARK
        } else {
            CARD_BORDER
        },
        8.0,
    );
    plus_sign(
        draw,
        layout,
        plus[0] + plus[2] / 2.0,
        plus[1] + plus[3] / 2.0,
        12.0,
        if hover || state.focus == Focus::Add {
            ACCENT_DARK
        } else {
            MUTED
        },
    );
}

fn draw_preset_chip(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    chip: [f32; 4],
    index: usize,
    mouse: [f32; 2],
) {
    let value = state.presets[index];
    let invalid = !(MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(&value);
    let active = value == state.live_distance;
    let hover = inside(chip, mouse);
    let dragging = state.preset_drag == Some(index);
    let border = if invalid {
        RED
    } else if dragging || active {
        ACCENT_DARK
    } else if hover {
        ACCENT
    } else {
        CARD_BORDER
    };
    let fill = if active && !invalid {
        ACCENT_SOFT
    } else if dragging {
        CARD_HOVER
    } else {
        CARD
    };
    card(draw, layout, chip, fill, border, 8.0);
    if active && !invalid {
        check(
            draw,
            layout,
            chip[0] + 11.0,
            chip[1] + 11.0,
            7.0,
            ACCENT_DARK,
        );
    }
    text_center(
        draw,
        layout,
        &value.to_string(),
        chip[0] + chip[2] / 2.0,
        chip[1] + 18.0,
        1.7,
        if invalid { RED_TEXT } else { TEXT },
    );
    let remove = remove_rect(chip);
    let remove_hover = inside(remove, mouse);
    if remove_hover && !dragging {
        card(draw, layout, remove, CARD_HOVER, CARD_BORDER, 5.0);
    }
    cross(
        draw,
        layout,
        [
            remove[0] + remove[2] / 2.0,
            remove[1] + remove[3] / 2.0,
            6.0,
            6.0,
        ],
        1.2,
        if remove_hover { RED_TEXT } else { MUTED },
    );
}

fn draw_keys(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let x = layout.content_x();
    text(
        draw,
        layout,
        "Keys",
        x,
        layout.y() + KEYS_LABEL_Y,
        0.9,
        MUTED,
    );
    text(
        draw,
        layout,
        "Cycle key",
        x,
        layout.y() + KEY_ROW1_Y + 2.0,
        1.0,
        TEXT,
    );
    if state.key_ok() {
        text(
            draw,
            layout,
            "The key that steps through the presets.",
            x,
            layout.y() + KEY_ROW1_Y + 22.0,
            0.76,
            MUTED,
        );
    } else {
        text(
            draw,
            layout,
            "This binding is not valid.",
            x,
            layout.y() + KEY_ROW1_Y + 22.0,
            0.76,
            RED_TEXT,
        );
    }
    draw_key_field(draw, layout, state, mouse);

    text(
        draw,
        layout,
        "Reverse modifier",
        x,
        layout.y() + KEY_ROW2_Y + 2.0,
        1.0,
        TEXT,
    );
    text(
        draw,
        layout,
        "Hold it with the cycle key to step backward.",
        x,
        layout.y() + KEY_ROW2_Y + 22.0,
        0.76,
        MUTED,
    );
    let track = layout.modifier_track();
    fill_round_rect(draw, layout, track, 9.0, TRACK);
    let labels = ["Shift", "Control", "Alt", "Super", "None"];
    for (index, label) in labels.into_iter().enumerate() {
        let rect = layout.modifier_rect(index);
        let selected = state.reverse_modifier == modifier_bits(index);
        let hover = inside(rect, mouse);
        if selected {
            fill_round_rect(draw, layout, rect, 6.0, ACCENT);
            check(
                draw,
                layout,
                rect[0] + 10.0,
                rect[1] + rect[3] / 2.0,
                6.0,
                ACCENT_TEXT,
            );
        } else if hover {
            fill_round_rect(draw, layout, rect, 6.0, CARD_HOVER);
        }
        text_center(
            draw,
            layout,
            label,
            rect[0] + rect[2] / 2.0,
            rect[1] + 9.0,
            0.8,
            if selected { ACCENT_TEXT } else { TEXT },
        );
    }
}

fn draw_key_field(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let rect = layout.key_field();
    let hover = inside(rect, mouse);
    let focused = state.capture_key || state.focus == Focus::Key;
    let border = if focused {
        ACCENT_DARK
    } else if !state.key_ok() {
        RED
    } else if hover {
        ACCENT
    } else {
        CARD_BORDER
    };
    let fill = if focused {
        ACCENT_SOFT
    } else if hover {
        CARD_HOVER
    } else {
        CARD
    };
    card(draw, layout, rect, fill, border, 6.0);
    let (label, size, color) = if state.capture_key {
        ("Press a key".to_owned(), 0.66, ACCENT_TEXT)
    } else {
        let label = key_label(&state.key_text);
        let size = if label.chars().count() > 3 { 0.72 } else { 1.0 };
        (label, size, if state.key_ok() { TEXT } else { RED_TEXT })
    };
    text_center(
        draw,
        layout,
        &label,
        rect[0] + rect[2] / 2.0,
        rect[1] + 9.0,
        size,
        color,
    );
}

fn draw_divider(draw: &mut dyn DrawContext, layout: &Layout) {
    draw.fill(
        layout.rect([
            layout.content_x(),
            layout.y() + DIVIDER_Y,
            layout.content_right() - layout.content_x(),
            1.0,
        ]),
        HEADER_LINE,
    );
}

fn draw_notification(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let x = layout.content_x();
    text(
        draw,
        layout,
        "Notification",
        x,
        layout.y() + NOTIFY_LABEL_Y,
        0.9,
        MUTED,
    );
    text(
        draw,
        layout,
        "Show a message on change",
        x,
        layout.y() + NOTIFY_ROW1_Y + 2.0,
        1.0,
        TEXT,
    );
    text(
        draw,
        layout,
        "Show a message when the preset changes.",
        x,
        layout.y() + NOTIFY_ROW1_Y + 22.0,
        0.76,
        MUTED,
    );
    draw_toggle(draw, layout, state, mouse);

    text(
        draw,
        layout,
        "Style",
        x,
        layout.y() + NOTIFY_ROW2_Y + 2.0,
        1.0,
        if state.notify { TEXT } else { FAINT },
    );
    text(
        draw,
        layout,
        if state.notify {
            "Where the message appears."
        } else {
            "Turn notifications on to choose a style."
        },
        x,
        layout.y() + NOTIFY_ROW2_Y + 22.0,
        0.76,
        if state.notify { MUTED } else { FAINT },
    );
    let track = layout.style_track();
    fill_round_rect(draw, layout, track, 9.0, TRACK);
    let labels = ["Toast", "HUD", "Chat"];
    for (index, style) in [NotifyStyle::Toast, NotifyStyle::Hud, NotifyStyle::Chat]
        .into_iter()
        .enumerate()
    {
        let rect = layout.style_rect(index);
        let selected = state.notify_style == style;
        let hover = state.notify && inside(rect, mouse);
        if selected {
            fill_round_rect(
                draw,
                layout,
                rect,
                6.0,
                if state.notify { ACCENT } else { ACCENT_OFF },
            );
            check(
                draw,
                layout,
                rect[0] + 10.0,
                rect[1] + rect[3] / 2.0,
                6.0,
                if state.notify {
                    ACCENT_TEXT
                } else {
                    ACCENT_OFF_TEXT
                },
            );
        } else if hover {
            fill_round_rect(draw, layout, rect, 6.0, CARD_HOVER);
        }
        text_center(
            draw,
            layout,
            labels[index],
            rect[0] + rect[2] / 2.0,
            rect[1] + 9.0,
            0.8,
            if !state.notify {
                ACCENT_OFF_TEXT
            } else if selected {
                ACCENT_TEXT
            } else {
                TEXT
            },
        );
    }

    text(
        draw,
        layout,
        "Duration",
        x,
        layout.y() + NOTIFY_ROW3_Y + 2.0,
        1.0,
        if state.notify { TEXT } else { FAINT },
    );
    if state.duration_ok() {
        text(
            draw,
            layout,
            "How long it stays on screen.",
            x,
            layout.y() + NOTIFY_ROW3_Y + 22.0,
            0.76,
            if state.notify { MUTED } else { FAINT },
        );
    } else {
        text(
            draw,
            layout,
            "Use a positive whole number.",
            x,
            layout.y() + NOTIFY_ROW3_Y + 22.0,
            0.76,
            RED_TEXT,
        );
    }
    draw_duration(draw, layout, state, mouse, millis);
}

fn draw_toggle(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let rect = layout.notify_toggle();
    let hover = inside(rect, mouse);
    if state.notify {
        fill_round_rect(
            draw,
            layout,
            rect,
            12.0,
            if hover { ACCENT_HOVER } else { ACCENT },
        );
    } else {
        fill_round_rect(draw, layout, rect, 12.0, TRACK);
    }
    let knob = if state.notify {
        [rect[0] + rect[2] - 21.0, rect[1] + 3.0, 18.0, 18.0]
    } else {
        [rect[0] + 3.0, rect[1] + 3.0, 18.0, 18.0]
    };
    fill_round_rect(draw, layout, knob, 8.0, CARD);
}

fn draw_duration(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let slider = layout.slider();
    let enabled = state.notify;
    fill_round_rect(draw, layout, slider, 4.0, TRACK);
    let milliseconds = strict_duration(&state.duration_text).unwrap_or(0);
    let fraction = ((milliseconds.saturating_sub(500)) as f32 / 9_500.0).clamp(0.0, 1.0);
    let filled = slider[2] * fraction;
    if filled > 0.0 {
        fill_round_rect(
            draw,
            layout,
            [slider[0], slider[1], filled.max(6.0), slider[3]],
            4.0,
            if enabled { ACCENT } else { DOT_OFF },
        );
    }
    for tick in [0.1579, 0.4737, 1.0] {
        let tick_x = slider[0] + tick * slider[2];
        draw.fill(
            layout.rect([tick_x, slider[1], 1.0, slider[3]]),
            if enabled { CARD } else { CARD_BORDER },
        );
    }
    let handle = [
        slider[0] + fraction * slider[2] - 5.0,
        slider[1] - 5.0,
        10.0,
        18.0,
    ];
    fill_round_rect(
        draw,
        layout,
        handle,
        4.0,
        if enabled { ACCENT_DARK } else { DOT_OFF },
    );

    let field_rect = layout.duration_field();
    field(
        draw,
        layout,
        FieldSpec {
            rect: field_rect,
            value: &state.duration_text,
            placeholder: "2000",
            focused: enabled && state.focus == Focus::Duration,
            invalid: enabled && !state.duration_ok(),
            hover: enabled && inside(field_rect, mouse),
            enabled,
            suffix: Some("ms"),
            size: 0.9,
        },
        millis,
    );
}

fn draw_footer(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    draw.fill(layout.rect(layout.footer_line()), HEADER_LINE);
    let (message, color) = match &state.status {
        Status::Failed(error) => (format!("Could not save: {error}"), RED_TEXT),
        _ if !state.valid() => (
            format!(
                "Fix {} {} to save",
                state.issues(),
                if state.issues() == 1 {
                    "issue"
                } else {
                    "issues"
                }
            ),
            RED_TEXT,
        ),
        _ if state.dirty() => ("Unsaved changes".to_owned(), AMBER_TEXT),
        Status::Saved | Status::Idle => ("All changes saved".to_owned(), GREEN_TEXT),
    };
    draw.fill(
        layout.rect([layout.content_x(), layout.y() + FOOTER_Y + 13.0, 6.0, 6.0]),
        color,
    );
    let max = layout.reset()[0] - (layout.content_x() + 16.0) - 16.0;
    let shown = elide(draw, &message, max, 0.8);
    text(
        draw,
        layout,
        &shown,
        layout.content_x() + 16.0,
        layout.y() + FOOTER_Y + 10.0,
        0.8,
        color,
    );
    button(
        draw,
        layout,
        layout.reset(),
        "Reset",
        false,
        true,
        inside(layout.reset(), mouse),
    );
    button(
        draw,
        layout,
        layout.save(),
        "Save changes",
        true,
        state.valid(),
        inside(layout.save(), mouse),
    );
}

fn draw_add_popover(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let popover = layout.add_popover(state.presets.len());
    card(
        draw,
        layout,
        popover,
        CARD,
        if state.add_error.is_some() {
            RED
        } else {
            CARD_BORDER
        },
        8.0,
    );
    text(
        draw,
        layout,
        "New preset",
        popover[0] + 12.0,
        popover[1] + 10.0,
        0.9,
        TEXT,
    );
    let field_rect = add_field_rect(layout, state.presets.len());
    field(
        draw,
        layout,
        FieldSpec {
            rect: field_rect,
            value: &state.add_text,
            placeholder: "2 to 128",
            focused: true,
            invalid: state.add_error.is_some(),
            hover: false,
            enabled: true,
            suffix: None,
            size: 0.82,
        },
        millis,
    );
    if let Some(error) = state.add_error.as_deref() {
        text(
            draw,
            layout,
            error,
            popover[0] + 12.0,
            popover[1] + 66.0,
            0.68,
            RED_TEXT,
        );
    } else {
        text(
            draw,
            layout,
            "Press Enter to add.",
            popover[0] + 12.0,
            popover[1] + 66.0,
            0.68,
            MUTED,
        );
    }
    button(
        draw,
        layout,
        cancel_button_rect(layout, state.presets.len()),
        "Cancel",
        false,
        true,
        inside(cancel_button_rect(layout, state.presets.len()), mouse),
    );
    button(
        draw,
        layout,
        add_button_rect(layout, state.presets.len()),
        "Add",
        true,
        true,
        inside(add_button_rect(layout, state.presets.len()), mouse),
    );
}

fn add_field_rect(layout: &Layout, count: usize) -> [f32; 4] {
    let popover = layout.add_popover(count);
    [
        popover[0] + 12.0,
        popover[1] + 32.0,
        popover[2] - 24.0,
        30.0,
    ]
}

fn add_button_rect(layout: &Layout, count: usize) -> [f32; 4] {
    let popover = layout.add_popover(count);
    [
        popover[0] + popover[2] - 80.0,
        popover[1] + 90.0,
        68.0,
        28.0,
    ]
}

fn cancel_button_rect(layout: &Layout, count: usize) -> [f32; 4] {
    let add = add_button_rect(layout, count);
    [add[0] - 8.0 - 68.0, add[1], 68.0, 28.0]
}

fn remove_rect(chip: [f32; 4]) -> [f32; 4] {
    [chip[0] + chip[2] - 22.0, chip[1] + 2.0, 18.0, 18.0]
}

fn move_preset(presets: &mut Vec<i32>, from: usize, to: usize) {
    if from >= presets.len() || to > presets.len() {
        return;
    }
    let value = presets.remove(from);
    let insert = if from < to { to - 1 } else { to };
    presets.insert(insert.min(presets.len()), value);
}

fn presets_problem(presets: &[i32]) -> Option<&'static str> {
    if presets.len() < 2 {
        return Some("Add at least two values.");
    }
    for (index, value) in presets.iter().enumerate() {
        if !(MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(value) {
            return Some("Each value must be 2 to 128.");
        }
        if presets[..index].contains(value) {
            return Some("Values must be distinct.");
        }
    }
    None
}

fn close_add(state: &mut State) {
    state.add_text.clear();
    state.add_error = None;
    state.focus = Focus::None;
}

fn card(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    rect: [f32; 4],
    fill: u32,
    border: u32,
    radius: f32,
) {
    fill_round_rect(draw, layout, rect, radius, border);
    fill_round_rect(
        draw,
        layout,
        inset(rect, 1.0),
        (radius - 1.0).max(0.0),
        fill,
    );
}

fn fill_round_rect(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    rect: [f32; 4],
    radius: f32,
    color: u32,
) {
    let r = radius.min(rect[2] / 2.0).min(rect[3] / 2.0).max(0.0);
    if r < 0.5 {
        draw.fill(layout.rect(rect), color);
        return;
    }
    let x = rect[0];
    let y = rect[1];
    let w = rect[2];
    let h = rect[3];
    draw.fill(layout.rect([x, y + r, w, h - r * 2.0]), color);
    let steps = r.ceil() as usize;
    for step in 0..steps {
        let dy = step as f32;
        let offset = r - (r * r - (r - dy) * (r - dy)).max(0.0).sqrt();
        draw.fill(
            layout.rect([x + offset, y + dy, w - offset * 2.0, 1.0]),
            color,
        );
        draw.fill(
            layout.rect([x + offset, y + h - 1.0 - dy, w - offset * 2.0, 1.0]),
            color,
        );
    }
}

fn line_quad(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    a: [f32; 2],
    b: [f32; 2],
    thickness: f32,
    color: u32,
) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = (dx * dx + dy * dy).sqrt().max(0.001);
    let nx = -dy / length * thickness / 2.0;
    let ny = dx / length * thickness / 2.0;
    draw.quad(
        [
            layout.point(a[0] + nx, a[1] + ny),
            layout.point(b[0] + nx, b[1] + ny),
            layout.point(b[0] - nx, b[1] - ny),
            layout.point(a[0] - nx, a[1] - ny),
        ],
        color,
    );
}

fn cross(draw: &mut dyn DrawContext, layout: &Layout, cross: [f32; 4], thickness: f32, color: u32) {
    let cx = cross[0];
    let cy = cross[1];
    let half = cross[2] / 2.0;
    line_quad(
        draw,
        layout,
        [cx - half, cy - half],
        [cx + half, cy + half],
        thickness,
        color,
    );
    line_quad(
        draw,
        layout,
        [cx + half, cy - half],
        [cx - half, cy + half],
        thickness,
        color,
    );
}

fn check(draw: &mut dyn DrawContext, layout: &Layout, cx: f32, cy: f32, size: f32, color: u32) {
    let half = size / 2.0;
    line_quad(
        draw,
        layout,
        [cx - half, cy],
        [cx - half * 0.15, cy + half * 0.7],
        1.2,
        color,
    );
    line_quad(
        draw,
        layout,
        [cx - half * 0.15, cy + half * 0.7],
        [cx + half, cy - half * 0.7],
        1.2,
        color,
    );
}

fn plus_sign(draw: &mut dyn DrawContext, layout: &Layout, cx: f32, cy: f32, size: f32, color: u32) {
    let half = size / 2.0;
    draw.fill(layout.rect([cx - half, cy - 1.0, size, 2.0]), color);
    draw.fill(layout.rect([cx - 1.0, cy - half, 2.0, size]), color);
}

fn button(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    rect: [f32; 4],
    label: &str,
    primary: bool,
    enabled: bool,
    hover: bool,
) {
    let fill = if !enabled {
        TRACK
    } else if primary {
        if hover { ACCENT_HOVER } else { ACCENT }
    } else if hover {
        CARD_HOVER
    } else {
        CARD
    };
    let border = if !enabled {
        CARD_BORDER
    } else if primary {
        ACCENT
    } else {
        CARD_BORDER
    };
    card(draw, layout, rect, fill, border, 6.0);
    text_center(
        draw,
        layout,
        label,
        rect[0] + rect[2] / 2.0,
        rect[1] + rect[3] / 2.0 - 4.0,
        0.82,
        if !enabled {
            MUTED
        } else if primary {
            ACCENT_TEXT
        } else {
            TEXT
        },
    );
}

struct FieldSpec<'a> {
    rect: [f32; 4],
    value: &'a str,
    placeholder: &'a str,
    focused: bool,
    invalid: bool,
    hover: bool,
    enabled: bool,
    suffix: Option<&'a str>,
    size: f32,
}

fn field(draw: &mut dyn DrawContext, layout: &Layout, spec: FieldSpec<'_>, millis: u64) {
    let FieldSpec {
        rect,
        value,
        placeholder,
        focused,
        invalid,
        hover,
        enabled,
        suffix,
        size,
    } = spec;
    let border = if invalid {
        RED
    } else if focused && enabled {
        ACCENT_DARK
    } else if hover && enabled {
        ACCENT
    } else {
        CARD_BORDER
    };
    let fill = if !enabled {
        TRACK
    } else if invalid {
        CARD
    } else if focused {
        ACCENT_SOFT
    } else if hover {
        CARD_HOVER
    } else {
        CARD
    };
    card(draw, layout, rect, fill, border, 6.0);
    let suffix_w = suffix.map_or(0.0, |text| text_width(draw, text, 0.68) + 6.0);
    let max = rect[2] - 16.0 - suffix_w;
    let shown = elide(draw, value, max, size);
    if value.is_empty() && !focused {
        text(
            draw,
            layout,
            placeholder,
            rect[0] + 8.0,
            rect[1] + 10.0,
            size,
            MUTED,
        );
    } else {
        text(
            draw,
            layout,
            &shown,
            rect[0] + 8.0,
            rect[1] + 10.0,
            size,
            if !enabled {
                MUTED
            } else if invalid {
                RED_TEXT
            } else {
                TEXT
            },
        );
    }
    if let Some(suffix) = suffix {
        right_text(
            draw,
            layout,
            suffix,
            rect[0] + rect[2] - 8.0,
            rect[1] + 11.0,
            0.68,
            if enabled { MUTED } else { FAINT },
        );
    }
    if focused && enabled && (millis / 500).is_multiple_of(2) {
        let cursor_x = rect[0] + 8.0 + text_width(draw, &shown, size);
        draw.fill(
            layout.rect([cursor_x, rect[1] + 8.0, 1.0, rect[3] - 16.0]),
            ACCENT_DARK,
        );
    }
}

fn text(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    value: &str,
    x: f32,
    y: f32,
    size: f32,
    color: u32,
) {
    draw.text_scaled(value, layout.point(x, y), layout.scale * size, color, false);
}

fn text_center(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    value: &str,
    center_x: f32,
    y: f32,
    size: f32,
    color: u32,
) {
    let x = center_x - text_width(draw, value, size) / 2.0;
    text(draw, layout, value, x, y, size, color);
}

fn right_text(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    value: &str,
    right_x: f32,
    y: f32,
    size: f32,
    color: u32,
) {
    let x = right_x - text_width(draw, value, size);
    text(draw, layout, value, x, y, size, color);
}

fn text_width(draw: &dyn DrawContext, value: &str, size: f32) -> f32 {
    draw.text_width(value) * size
}

fn elide(draw: &dyn DrawContext, value: &str, max: f32, size: f32) -> String {
    if text_width(draw, value, size) <= max {
        return value.to_owned();
    }
    let ellipsis = "...";
    let available = (max - text_width(draw, ellipsis, size)).max(0.0);
    let mut out = String::new();
    for ch in value.chars() {
        let mut trial = out.clone();
        trial.push(ch);
        if text_width(draw, &trial, size) > available {
            break;
        }
        out = trial;
    }
    out.push_str(ellipsis);
    out
}

fn hit(rect: [f32; 4], pad_x: f32, pad_y: f32) -> [f32; 4] {
    [
        rect[0] - pad_x,
        rect[1] - pad_y,
        rect[2] + pad_x * 2.0,
        rect[3] + pad_y * 2.0,
    ]
}

fn inside(rect: [f32; 4], point: [f32; 2]) -> bool {
    point[0] >= rect[0]
        && point[1] >= rect[1]
        && point[0] < rect[0] + rect[2]
        && point[1] < rect[1] + rect[3]
}

fn inset(rect: [f32; 4], amount: f32) -> [f32; 4] {
    [
        rect[0] + amount,
        rect[1] + amount,
        rect[2] - amount * 2.0,
        rect[3] - amount * 2.0,
    ]
}

fn display_key(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("key.keyboard.")
        && rest.chars().count() == 1
    {
        return rest.to_ascii_uppercase();
    }
    key.to_owned()
}

fn key_label(key: &str) -> String {
    let rest = key.strip_prefix("key.keyboard.").unwrap_or(key);
    if rest.chars().all(|c| c.is_ascii_alphanumeric()) {
        rest.to_ascii_uppercase()
    } else {
        rest.replace(['.', '_'], " ")
    }
}

fn is_modifier_key(key: &str) -> bool {
    matches!(
        key.strip_prefix("key.keyboard.").unwrap_or(key),
        "left.shift"
            | "right.shift"
            | "left.control"
            | "right.control"
            | "left.alt"
            | "right.alt"
            | "left.super"
            | "right.super"
    )
}

fn modifier_bits(index: usize) -> Option<u32> {
    match index {
        0 => Some(1),
        1 => Some(2),
        2 => Some(4),
        3 => Some(8),
        _ => None,
    }
}

fn modifier_name(bits: Option<u32>) -> Option<&'static str> {
    match bits {
        Some(1) => Some("Shift"),
        Some(2) => Some("Control"),
        Some(4) => Some("Alt"),
        Some(8) => Some("Super"),
        _ => None,
    }
}

fn style_name(style: NotifyStyle) -> &'static str {
    match style {
        NotifyStyle::Toast => "toast",
        NotifyStyle::Hud => "hud",
        NotifyStyle::Chat => "chat",
    }
}

fn format_duration(milliseconds: u64) -> String {
    if milliseconds == 0 {
        "0 seconds".to_owned()
    } else if milliseconds.is_multiple_of(1000) {
        format!("{} seconds", milliseconds / 1000)
    } else {
        format!("{:.1} seconds", milliseconds as f64 / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.001,
            "{actual} is not close to {expected}"
        );
    }

    #[test]
    fn window_is_centered_and_inside_the_view() {
        for size in [[1280.0, 720.0], [1920.0, 1080.0], [1600.0, 720.0]] {
            let layout = Layout::new(size);
            let window = layout.window();
            let vw = size[0] / layout.scale;
            assert_close(window[0], (vw - WINDOW_W) / 2.0);
            assert_close(window[1], (VH - WINDOW_H) / 2.0);
            assert_close(window[2], WINDOW_W);
            assert_close(window[3], WINDOW_H);
            assert!(window[0] >= 0.0);
            assert!(window[1] >= 0.0);
            assert!(window[0] + window[2] <= vw + 0.001);
            assert!(window[1] + window[3] <= VH + 0.001);
        }
    }

    #[test]
    fn narrow_layout_scales_to_width_and_centers() {
        let layout = Layout::new([720.0, 720.0]);
        assert_close(layout.scale, 720.0 / 1280.0);
        assert_close(layout.oy, (720.0 - 720.0 * (720.0 / 1280.0)) / 2.0);
        assert_close(layout.window()[0], 140.0);
    }

    #[test]
    fn preset_chips_fit_the_control_column() {
        for count in [0, 1, 3, 5, 6, 9] {
            let layout = Layout::new([1280.0, 720.0]);
            let slots = layout.visible_slots(count);
            let plus = layout.plus_chip(count);
            assert!(plus[0] + plus[2] <= layout.content_right() + 0.001);
            for slot in 0..slots {
                let chip = layout.preset_chip(slot);
                assert_close(chip[0], layout.control_x() + slot as f32 * 106.0);
                assert!(chip[0] + chip[2] <= plus[0] + 0.001);
            }
            if count > PRESET_SLOTS {
                assert!(layout.scroll_left()[0] > plus[0] + plus[2]);
                assert!(
                    layout.scroll_right()[0] + layout.scroll_right()[2] <= layout.content_right()
                );
            }
        }
    }

    #[test]
    fn add_popover_stays_inside_the_window() {
        for count in [0, 1, 3, 5, 6, 9] {
            let layout = Layout::new([1280.0, 720.0]);
            let popover = layout.add_popover(count);
            let window = layout.window();
            assert!(popover[0] >= window[0]);
            assert!(popover[1] >= window[1]);
            assert!(popover[0] + popover[2] <= window[0] + window[2] + 0.001);
            assert!(popover[1] + popover[3] <= window[1] + window[3] + 0.001);
        }
    }

    #[test]
    fn controls_fit_the_control_column() {
        let layout = Layout::new([1280.0, 720.0]);
        let left = layout.control_x();
        let right = layout.content_right();
        for rect in [
            layout.key_field(),
            layout.duration_field(),
            layout.notify_toggle(),
            layout.slider(),
        ] {
            assert!(rect[0] >= left - 0.001);
            assert!(rect[0] + rect[2] <= right + 0.001);
        }
        let slider = layout.slider();
        assert!(slider[0] + slider[2] < layout.duration_field()[0]);
        for index in 0..5 {
            let rect = layout.modifier_rect(index);
            assert!(rect[0] >= left - 0.001);
            assert!(rect[0] + rect[2] <= right + 0.001);
        }
        for index in 0..3 {
            let rect = layout.style_rect(index);
            assert!(rect[0] >= left - 0.001);
            assert!(rect[0] + rect[2] <= right + 0.001);
        }
    }

    #[test]
    fn footer_controls_fit_the_window() {
        let layout = Layout::new([1280.0, 720.0]);
        let save = layout.save();
        let reset = layout.reset();
        assert!(reset[0] >= layout.content_x());
        assert!(reset[0] + reset[2] < save[0]);
        assert!(save[0] + save[2] <= layout.content_right() + 0.001);
        assert!(save[1] + save[3] <= layout.y() + WINDOW_H);
    }

    #[test]
    fn reordering_moves_a_preset_to_the_drop_slot() {
        let mut presets = vec![8, 2, 120];
        move_preset(&mut presets, 0, 3);
        assert_eq!(presets, vec![2, 120, 8]);

        let mut presets = vec![8, 2, 120];
        move_preset(&mut presets, 2, 0);
        assert_eq!(presets, vec![120, 8, 2]);

        let mut presets = vec![8, 2, 120];
        move_preset(&mut presets, 1, 1);
        assert_eq!(presets, vec![8, 2, 120]);

        let mut presets = vec![8, 2, 120];
        move_preset(&mut presets, 3, 0);
        assert_eq!(presets, vec![8, 2, 120]);

        let mut presets = vec![8, 2, 120];
        move_preset(&mut presets, 0, 4);
        assert_eq!(presets, vec![8, 2, 120]);
    }

    #[test]
    fn mouse_mapping_round_trips() {
        let layout = Layout::new([1200.0, 540.0]);
        let point = [321.0, 456.0];
        let screen = layout.point(point[0], point[1]);
        let back = layout.virtual_mouse(screen);
        assert_close(back[0], point[0]);
        assert_close(back[1], point[1]);
    }
}
