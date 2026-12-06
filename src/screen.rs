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
const WINDOW_W: f32 = 920.0;
const WINDOW_H: f32 = 655.0;
const PAD: f32 = 31.0;
const HEADER_H: f32 = 70.0;

const PRESET_SLOTS: usize = 5;
const CHIP_H: f32 = 54.0;
const CHIP_GAP: f32 = 24.5;
const PLUS_W: f32 = 55.0;
const PLUS_GAP: f32 = 7.0;
const CHIP_MIN_W: f32 = 71.0;
const CHIP_DIGIT_W: f32 = 45.0;
const CONTROL_H: f32 = 43.0;
const SEGMENT_H: f32 = 41.0;
const STYLE_H: f32 = 41.0;
const TOGGLE_W: f32 = 66.0;
const TOGGLE_H: f32 = 38.0;
const KEY_W: f32 = 141.0;
const DURATION_W: f32 = 124.0;
const SLIDER_W: f32 = 234.0;
const SLIDER_GAP: f32 = 21.5;

const PRESETS_LABEL_Y: f32 = 101.0;
const PRESETS_ROW_Y: f32 = 130.0;
const KEYS_LABEL_Y: f32 = 218.0;
const KEY_ROW1_Y: f32 = 252.0;
const KEY_ROW2_Y: f32 = 324.0;
const NOTIFY_LABEL_Y: f32 = 403.0;
const NOTIFY_ROW1_Y: f32 = 441.0;
const NOTIFY_ROW2_Y: f32 = 510.0;
const NOTIFY_ROW3_Y: f32 = 581.0;
const DIVIDER_1_Y: f32 = 309.0;
const DIVIDER_2_Y: f32 = 495.0;
const DIVIDER_3_Y: f32 = 567.0;

const SCRIM: u32 = 0x6607_090C;
const WINDOW: u32 = 0xFF14_171B;
const WINDOW_BORDER: u32 = 0xFF43_4D58;
const HEADER_LINE: u32 = 0xFF25_2A30;
const TEXT: u32 = 0xFFEC_E8DD;
const MUTED: u32 = 0xFFA9_B0B7;
const FAINT: u32 = 0xFF64_6D77;
const SURFACE: u32 = 0xFF25_2A30;
const SURFACE_HOVER: u32 = 0xFF2F_353D;
const FIELD: u32 = 0xFF0D_0F12;
const BORDER: u32 = 0xFF43_4D58;
const ACCENT: u32 = 0xFF86_C06A;
const ACCENT_HOVER: u32 = 0xFF98_D07C;
const ACCENT_TEXT: u32 = 0xFF10_1410;
const RED: u32 = 0xFFF0_7A6E;
const RED_TEXT: u32 = 0xFFF0_7A6E;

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
        let config = crate::config(host);
        Self {
            presets: config.presets.clone(),
            key_text: display_key(&config.key),
            reverse_modifier: config.reverse_modifier,
            notify: config.notify,
            notify_style: config.notify_style,
            duration_text: config.notify_duration_ms.to_string(),
            add_text: String::new(),
            add_error: None,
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

    fn persist(&mut self, host: &dyn ClientHost) {
        if !self.valid() {
            return;
        }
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
                        *slot = Some(config);
                    }
                    self.status = Status::Idle;
                }
                Err(error) => self.status = Status::Failed(format!("cannot write config: {error}")),
            },
            Err(error) => self.status = Status::Failed(error),
        }
    }

    fn add_preset(&mut self) -> bool {
        let text = self.add_text.trim();
        if text.is_empty() {
            self.add_error = Some("Enter a value.".to_owned());
            return false;
        }
        let Ok(value) = text.parse::<i32>() else {
            self.add_error = Some("Use a whole number.".to_owned());
            return false;
        };
        if !(MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(&value) {
            self.add_error = Some("Use a number from 2 to 128.".to_owned());
            return false;
        }
        if self.presets.contains(&value) {
            self.add_error = Some("That value is already in the list.".to_owned());
            return false;
        }
        self.presets.push(value);
        self.add_text.clear();
        self.add_error = None;
        self.status = Status::Idle;
        self.preset_scroll = self.presets.len().saturating_sub(PRESET_SLOTS);
        true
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
        let start = state.preset_scroll.min(count);
        if state.focus == Focus::Add {
            let view = &state.presets[start..];
            let popover = layout.add_popover(view);
            let field = add_field_rect(&layout, view);
            let add = add_button_rect(&layout, view);
            let cancel = cancel_button_rect(&layout, view);
            if inside(field, p) {
                state.focus = Focus::Add;
                return true;
            }
            if inside(add, p) {
                if state.add_preset() {
                    state.persist(host);
                }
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
        if inside(layout.notify_toggle(), p) {
            state.notify = !state.notify;
            state.status = Status::Idle;
            state.focus = Focus::None;
            state.persist(host);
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
                    state.persist(host);
                    return true;
                }
            }
            if inside(hit(layout.slider(), 0.0, 10.0), p) {
                state.slider_drag = true;
                state.focus = Focus::None;
                state.set_duration_from_slider(layout.slider(), p[0]);
                state.persist(host);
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
                state.persist(host);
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
            let view = &state.presets[start..];
            let chip = layout.preset_chip(view, slot);
            if inside(remove_rect(chip), p) {
                state.remove_preset(index);
                state.persist(host);
                return true;
            }
            if inside(chip, p) {
                state.focus = Focus::None;
                state.preset_drag = Some(index);
                state.preset_drag_target = Some(index);
                return true;
            }
        }
        let view = &state.presets[start..];
        if inside(layout.plus_chip(view), p) {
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
        host: &mut dyn ClientHost,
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
            state.persist(host);
            return true;
        }
        if slider {
            state.persist(host);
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
                let start = state.preset_scroll.min(state.presets.len());
                let view = &state.presets[start..];
                let mut target = state.preset_scroll;
                for slot in 0..slots {
                    let chip = layout.preset_chip(view, slot);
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
        host: &mut dyn ClientHost,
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
            state.persist(host);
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
                    if state.add_preset() {
                        state.persist(host);
                    }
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
                    state.persist(host);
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
                    state.persist(host);
                    true
                } else {
                    state.focus != Focus::None
                }
            }
        }
    }

    fn char_typed(&mut self, host: &mut dyn ClientHost, c: char, _modifiers: u32) -> bool {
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
                    state.persist(host);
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
                "Preset cycling settings. Current render distance {}. Presets {presets}. Cycle key {}. Reverse modifier {}. {notification} Changes save automatically when valid. Drag preset values to reorder, or use each remove button. Tab moves between the key and duration fields.",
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

    fn header_line(&self) -> [f32; 4] {
        [self.x() + 3.0, self.y() + HEADER_H, WINDOW_W - 6.0, 2.0]
    }

    fn close(&self) -> [f32; 4] {
        [self.x() + WINDOW_W - 61.0, self.y() + 14.0, 42.0, 42.0]
    }

    fn presets_control(&self) -> [f32; 4] {
        [
            self.content_x(),
            self.y() + PRESETS_ROW_Y,
            self.content_right() - self.content_x(),
            CHIP_H,
        ]
    }

    fn visible_slots(&self, count: usize) -> usize {
        count.min(PRESET_SLOTS)
    }

    fn scrolls(&self, count: usize) -> bool {
        count > PRESET_SLOTS
    }

    fn preset_group_left(&self, presets: &[i32]) -> f32 {
        self.content_right() - preset_group_width(presets)
    }

    fn preset_chip(&self, presets: &[i32], slot: usize) -> [f32; 4] {
        let mut x = self.preset_group_left(presets);
        for value in presets.iter().take(slot) {
            x += chip_width(*value) + CHIP_GAP;
        }
        [
            x,
            self.y() + PRESETS_ROW_Y,
            chip_width(presets[slot]),
            CHIP_H,
        ]
    }

    fn plus_chip(&self, presets: &[i32]) -> [f32; 4] {
        let slots = self.visible_slots(presets.len());
        let x = if slots == 0 {
            self.content_right() - PLUS_W
        } else {
            let last = self.preset_chip(presets, slots - 1);
            last[0] + last[2] + PLUS_GAP
        };
        [x, self.y() + PRESETS_ROW_Y, PLUS_W, CHIP_H]
    }

    fn scroll_left(&self) -> [f32; 4] {
        [
            self.content_right() - 46.0,
            self.y() + PRESETS_ROW_Y - 22.0,
            18.0,
            18.0,
        ]
    }

    fn scroll_right(&self) -> [f32; 4] {
        [
            self.content_right() - 24.0,
            self.y() + PRESETS_ROW_Y - 22.0,
            18.0,
            18.0,
        ]
    }

    fn key_field(&self) -> [f32; 4] {
        [
            self.content_right() - KEY_W,
            self.y() + KEY_ROW1_Y,
            KEY_W,
            CONTROL_H,
        ]
    }

    fn modifier_group_w(&self) -> f32 {
        modifier_widths().iter().sum::<f32>() + 4.0 * 6.0
    }

    fn modifier_rect(&self, index: usize) -> [f32; 4] {
        let widths = modifier_widths();
        let start = self.content_right() - self.modifier_group_w();
        let x = start + widths[..index].iter().sum::<f32>() + index as f32 * 6.0;
        [x, self.y() + KEY_ROW2_Y, widths[index], SEGMENT_H]
    }

    fn notify_toggle(&self) -> [f32; 4] {
        [
            self.content_right() - TOGGLE_W,
            self.y() + NOTIFY_ROW1_Y,
            TOGGLE_W,
            TOGGLE_H,
        ]
    }

    fn style_group_w(&self) -> f32 {
        style_widths().iter().sum::<f32>() + 2.0 * 6.0
    }

    fn style_rect(&self, index: usize) -> [f32; 4] {
        let widths = style_widths();
        let start = self.content_right() - self.style_group_w();
        [
            start + widths[..index].iter().sum::<f32>() + index as f32 * 6.0,
            self.y() + NOTIFY_ROW2_Y,
            widths[index],
            STYLE_H,
        ]
    }

    fn slider(&self) -> [f32; 4] {
        [
            self.content_right() - DURATION_W - SLIDER_GAP - SLIDER_W,
            self.y() + NOTIFY_ROW3_Y + 18.0,
            SLIDER_W,
            8.0,
        ]
    }

    fn duration_field(&self) -> [f32; 4] {
        [
            self.content_right() - DURATION_W,
            self.y() + NOTIFY_ROW3_Y,
            DURATION_W,
            CONTROL_H,
        ]
    }

    fn add_popover(&self, presets: &[i32]) -> [f32; 4] {
        let plus = self.plus_chip(presets);
        let left = (plus[0] + plus[2] / 2.0 - 130.0)
            .min(self.content_right() - 260.0)
            .max(self.content_x());
        [left, self.y() + PRESETS_ROW_Y + CHIP_H + 8.0, 260.0, 140.0]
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
    draw_dividers(draw, layout);
    draw_notification(draw, layout, state, mouse, millis);
    draw_save_error(draw, layout, state);
    if state.focus == Focus::Add {
        draw_add_popover(draw, layout, state, mouse, millis);
    }
}

fn modifier_widths() -> [f32; 5] {
    [67.0, 86.0, 52.0, 75.0, 70.0]
}

fn style_widths() -> [f32; 3] {
    [71.0, 64.0, 66.0]
}

fn chip_width(value: i32) -> f32 {
    let digits = value.unsigned_abs().to_string().len().max(1);
    CHIP_MIN_W + digits.saturating_sub(2) as f32 * CHIP_DIGIT_W
}

fn preset_group_width(presets: &[i32]) -> f32 {
    let slots = presets.len().min(PRESET_SLOTS);
    let chips = presets
        .iter()
        .take(slots)
        .map(|value| chip_width(*value))
        .sum::<f32>()
        + slots.saturating_sub(1) as f32 * CHIP_GAP;
    chips + if slots == 0 { 0.0 } else { PLUS_GAP } + PLUS_W
}

fn draw_window(draw: &mut dyn DrawContext, layout: &Layout) {
    let window = layout.window();
    fill_round_rect(draw, layout, window, 4.0, WINDOW_BORDER);
    fill_round_rect(draw, layout, inset(window, 3.0), 2.0, WINDOW);
}

fn draw_header(draw: &mut dyn DrawContext, layout: &Layout, mouse: [f32; 2]) {
    text(
        draw,
        layout,
        "Preset cycling",
        layout.content_x(),
        layout.y() + 23.0,
        2.3,
        TEXT,
    );
    let close = layout.close();
    let hover = inside(close, mouse);
    if hover {
        fill_round_rect(draw, layout, close, 4.0, SURFACE);
    }
    cross(
        draw,
        layout,
        [
            close[0] + close[2] / 2.0,
            close[1] + close[3] / 2.0,
            14.0,
            14.0,
        ],
        1.8,
        if hover { TEXT } else { MUTED },
    );
    let line = layout.header_line();
    draw.fill(layout.rect(line), HEADER_LINE);
}

fn draw_dividers(draw: &mut dyn DrawContext, layout: &Layout) {
    for y in [DIVIDER_1_Y, DIVIDER_2_Y, DIVIDER_3_Y] {
        draw.fill(
            layout.rect([
                layout.content_x(),
                layout.y() + y,
                layout.content_right() - layout.content_x(),
                1.0,
            ]),
            SURFACE,
        );
    }
}

fn draw_presets(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let x = layout.content_x();
    text(
        draw,
        layout,
        "Presets",
        x,
        layout.y() + PRESETS_LABEL_Y,
        1.15,
        MUTED,
    );
    text(
        draw,
        layout,
        "Preset values",
        x,
        layout.y() + PRESETS_ROW_Y + 8.0,
        1.4,
        TEXT,
    );
    let count = state.presets.len();
    let start = state.preset_scroll.min(count);
    let view = &state.presets[start..];
    let desc_max = (layout.preset_group_left(view) - x - 24.0).max(80.0);
    if let Some(problem) = presets_problem(&state.presets) {
        let shown = elide(draw, problem, desc_max, 1.15);
        text(
            draw,
            layout,
            &shown,
            x,
            layout.y() + PRESETS_ROW_Y + 31.0,
            1.4,
            RED_TEXT,
        );
    } else {
        let shown = elide(
            draw,
            "At least 2 different values, each from 2 to 128. Drag to reorder.",
            desc_max,
            1.15,
        );
        text(
            draw,
            layout,
            &shown,
            x,
            layout.y() + PRESETS_ROW_Y + 31.0,
            1.4,
            MUTED,
        );
    }
    if layout.scrolls(count) {
        let left = layout.scroll_left();
        let right = layout.scroll_right();
        text_center(
            draw,
            layout,
            "<",
            left[0] + left[2] / 2.0,
            left[1] + 1.0,
            1.2,
            if state.preset_scroll > 0 { TEXT } else { FAINT },
        );
        text_center(
            draw,
            layout,
            ">",
            right[0] + right[2] / 2.0,
            right[1] + 1.0,
            1.2,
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
        let chip = layout.preset_chip(view, slot);
        draw_preset_chip(draw, layout, state, chip, index, mouse);
    }

    if slots > 0
        && let (Some(_), Some(target)) = (state.preset_drag, state.preset_drag_target)
    {
        let marker_x = if target <= state.preset_scroll {
            layout.preset_chip(view, 0)[0] - CHIP_GAP / 2.0
        } else {
            let last = state.preset_scroll + slots - 1;
            if target > last {
                let chip = layout.preset_chip(view, slots - 1);
                chip[0] + chip[2] + CHIP_GAP / 2.0
            } else {
                let chip = layout.preset_chip(view, target - state.preset_scroll);
                chip[0] - CHIP_GAP / 2.0
            }
        };
        draw.fill(
            layout.rect([marker_x - 1.0, layout.y() + PRESETS_ROW_Y + 7.0, 2.0, 38.0]),
            ACCENT,
        );
    }

    let plus = layout.plus_chip(view);
    let hover = inside(plus, mouse);
    let focused = state.focus == Focus::Add;
    card(
        draw,
        layout,
        plus,
        if hover || focused {
            SURFACE_HOVER
        } else {
            SURFACE
        },
        if hover || focused { ACCENT } else { BORDER },
        4.0,
    );
    plus_sign(
        draw,
        layout,
        plus[0] + plus[2] / 2.0,
        plus[1] + plus[3] / 2.0,
        16.0,
        if hover || focused { TEXT } else { MUTED },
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
    let hover = inside(chip, mouse);
    let dragging = state.preset_drag == Some(index);
    let border = if invalid {
        RED
    } else if dragging {
        ACCENT
    } else {
        BORDER
    };
    let fill = if hover || dragging {
        SURFACE_HOVER
    } else {
        SURFACE
    };
    card(draw, layout, chip, fill, border, 4.0);
    text_center(
        draw,
        layout,
        &value.to_string(),
        chip[0] + chip[2] / 2.0,
        chip[1] + 14.0,
        2.9,
        if invalid { RED_TEXT } else { TEXT },
    );
    let remove = remove_rect(chip);
    let remove_hover = inside(remove, mouse);
    if remove_hover && !dragging {
        fill_round_rect(draw, layout, remove, 3.0, SURFACE_HOVER);
    }
    cross(
        draw,
        layout,
        [
            remove[0] + remove[2] / 2.0,
            remove[1] + remove[3] / 2.0,
            9.0,
            9.0,
        ],
        1.4,
        if remove_hover { TEXT } else { MUTED },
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
        1.15,
        MUTED,
    );
    text(
        draw,
        layout,
        "Cycle key",
        x,
        layout.y() + KEY_ROW1_Y + 3.0,
        1.4,
        TEXT,
    );
    if state.key_ok() {
        text(
            draw,
            layout,
            "One letter or digit, or a full key name like key.keyboard.j.",
            x,
            layout.y() + KEY_ROW1_Y + 27.0,
            1.15,
            MUTED,
        );
    } else {
        text(
            draw,
            layout,
            "This binding is not valid.",
            x,
            layout.y() + KEY_ROW1_Y + 27.0,
            1.15,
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
        1.4,
        TEXT,
    );
    text(
        draw,
        layout,
        "Hold it with the cycle key to go to the previous preset.",
        x,
        layout.y() + KEY_ROW2_Y + 26.0,
        1.15,
        MUTED,
    );
    let labels = ["Shift", "Control", "Alt", "Super", "None"];
    for (index, label) in labels.into_iter().enumerate() {
        let rect = layout.modifier_rect(index);
        let selected = state.reverse_modifier == modifier_bits(index);
        let hover = inside(rect, mouse);
        fill_round_rect(
            draw,
            layout,
            rect,
            4.0,
            if selected {
                ACCENT
            } else if hover {
                SURFACE_HOVER
            } else {
                SURFACE
            },
        );
        text_center(
            draw,
            layout,
            label,
            rect[0] + rect[2] / 2.0,
            rect[1] + 14.0,
            1.2,
            if selected { ACCENT_TEXT } else { TEXT },
        );
    }
}

fn draw_key_field(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let rect = layout.key_field();
    let hover = inside(rect, mouse);
    let focused = state.capture_key || state.focus == Focus::Key;
    let border = if focused {
        ACCENT
    } else if !state.key_ok() {
        RED
    } else {
        BORDER
    };
    let fill = if hover { SURFACE } else { FIELD };
    card(draw, layout, rect, fill, border, 4.0);
    let (label, size, color) = if state.capture_key {
        ("Press a key".to_owned(), 1.0, ACCENT)
    } else {
        let label = key_label(&state.key_text);
        let size = if label.chars().count() > 3 { 1.0 } else { 1.3 };
        (label, size, if state.key_ok() { TEXT } else { RED_TEXT })
    };
    text_center(
        draw,
        layout,
        &label,
        rect[0] + rect[2] / 2.0,
        rect[1] + 13.0,
        size,
        color,
    );
}

fn draw_save_error(draw: &mut dyn DrawContext, layout: &Layout, state: &State) {
    let Status::Failed(error) = &state.status else {
        return;
    };
    let message = format!("Could not save: {error}");
    let max = layout.content_right() - layout.content_x();
    let shown = elide(draw, &message, max, 0.8);
    text(
        draw,
        layout,
        &shown,
        layout.content_x(),
        layout.y() + 632.0,
        0.75,
        RED_TEXT,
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
        1.15,
        MUTED,
    );
    text(
        draw,
        layout,
        "Show a message on change",
        x,
        layout.y() + NOTIFY_ROW1_Y + 2.0,
        1.4,
        TEXT,
    );
    text(
        draw,
        layout,
        "Tells you which preset you switched to.",
        x,
        layout.y() + NOTIFY_ROW1_Y + 25.0,
        1.15,
        MUTED,
    );
    draw_toggle(draw, layout, state, mouse);

    text(
        draw,
        layout,
        "Style",
        x,
        layout.y() + NOTIFY_ROW2_Y + 2.0,
        1.4,
        if state.notify { TEXT } else { FAINT },
    );
    text(
        draw,
        layout,
        "Toast in the corner, HUD above the hotbar, or in chat.",
        x,
        layout.y() + NOTIFY_ROW2_Y + 27.0,
        1.15,
        if state.notify { MUTED } else { FAINT },
    );
    let labels = ["Toast", "HUD", "Chat"];
    for (index, style) in [NotifyStyle::Toast, NotifyStyle::Hud, NotifyStyle::Chat]
        .into_iter()
        .enumerate()
    {
        let rect = layout.style_rect(index);
        let selected = state.notify_style == style;
        let hover = state.notify && inside(rect, mouse);
        fill_round_rect(
            draw,
            layout,
            rect,
            4.0,
            if selected && state.notify {
                ACCENT
            } else if hover {
                SURFACE_HOVER
            } else {
                SURFACE
            },
        );
        text_center(
            draw,
            layout,
            labels[index],
            rect[0] + rect[2] / 2.0,
            rect[1] + 14.0,
            1.2,
            if !state.notify {
                FAINT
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
        layout.y() + NOTIFY_ROW3_Y + 3.0,
        1.4,
        if state.notify { TEXT } else { FAINT },
    );
    if state.duration_ok() {
        text(
            draw,
            layout,
            "How long the message stays, in milliseconds.",
            x,
            layout.y() + NOTIFY_ROW3_Y + 27.0,
            1.15,
            if state.notify { MUTED } else { FAINT },
        );
    } else {
        text(
            draw,
            layout,
            "Use a positive whole number.",
            x,
            layout.y() + NOTIFY_ROW3_Y + 27.0,
            1.15,
            RED_TEXT,
        );
    }
    draw_duration(draw, layout, state, mouse, millis);
}

fn draw_toggle(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let rect = layout.notify_toggle();
    let hover = inside(rect, mouse);
    fill_round_rect(
        draw,
        layout,
        rect,
        18.0,
        if state.notify {
            if hover { ACCENT_HOVER } else { ACCENT }
        } else if hover {
            SURFACE_HOVER
        } else {
            SURFACE
        },
    );
    let knob = if state.notify {
        [rect[0] + rect[2] - 30.0, rect[1] + 6.0, 26.0, 26.0]
    } else {
        [rect[0] + 6.0, rect[1] + 6.0, 26.0, 26.0]
    };
    fill_round_rect(
        draw,
        layout,
        knob,
        13.0,
        if state.notify { WINDOW } else { MUTED },
    );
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
    fill_round_rect(draw, layout, slider, 4.0, SURFACE_HOVER);
    let milliseconds = strict_duration(&state.duration_text).unwrap_or(0);
    let fraction = ((milliseconds.saturating_sub(500)) as f32 / 9_500.0).clamp(0.0, 1.0);
    let filled = slider[2] * fraction;
    if filled > 0.0 {
        fill_round_rect(
            draw,
            layout,
            [slider[0], slider[1], filled.max(8.0), slider[3]],
            4.0,
            if enabled { ACCENT } else { FAINT },
        );
    }
    for tick in [0.1579, 0.4737, 1.0] {
        let tick_x = slider[0] + tick * slider[2];
        draw.fill(
            layout.rect([tick_x, slider[1], 1.0, slider[3]]),
            if enabled { WINDOW } else { SURFACE },
        );
    }
    let handle = [
        slider[0] + fraction * slider[2] - 8.0,
        slider[1] - 11.0,
        16.0,
        28.0,
    ];
    fill_round_rect(
        draw,
        layout,
        handle,
        3.0,
        if enabled { TEXT } else { FAINT },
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
            size: 1.3,
        },
        millis,
    );
}

fn draw_add_popover(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let start = state.preset_scroll.min(state.presets.len());
    let view = &state.presets[start..];
    let popover = layout.add_popover(view);
    card(
        draw,
        layout,
        popover,
        SURFACE,
        if state.add_error.is_some() {
            RED
        } else {
            BORDER
        },
        4.0,
    );
    text(
        draw,
        layout,
        "New preset",
        popover[0] + 12.0,
        popover[1] + 12.0,
        1.2,
        TEXT,
    );
    let field_rect = add_field_rect(layout, view);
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
            size: 0.95,
        },
        millis,
    );
    if let Some(error) = state.add_error.as_deref() {
        text(
            draw,
            layout,
            error,
            popover[0] + 12.0,
            popover[1] + 68.0,
            0.8,
            RED_TEXT,
        );
    } else {
        text(
            draw,
            layout,
            "Press Enter to add.",
            popover[0] + 12.0,
            popover[1] + 68.0,
            0.8,
            MUTED,
        );
    }
    button(
        draw,
        layout,
        cancel_button_rect(layout, view),
        "Cancel",
        false,
        true,
        inside(cancel_button_rect(layout, view), mouse),
    );
    button(
        draw,
        layout,
        add_button_rect(layout, view),
        "Add",
        true,
        true,
        inside(add_button_rect(layout, view), mouse),
    );
}

fn add_field_rect(layout: &Layout, presets: &[i32]) -> [f32; 4] {
    let popover = layout.add_popover(presets);
    [
        popover[0] + 12.0,
        popover[1] + 34.0,
        popover[2] - 24.0,
        30.0,
    ]
}

fn add_button_rect(layout: &Layout, presets: &[i32]) -> [f32; 4] {
    let popover = layout.add_popover(presets);
    [
        popover[0] + popover[2] - 80.0,
        popover[1] + 94.0,
        68.0,
        30.0,
    ]
}

fn cancel_button_rect(layout: &Layout, presets: &[i32]) -> [f32; 4] {
    let add = add_button_rect(layout, presets);
    [add[0] - 8.0 - 68.0, add[1], 68.0, 30.0]
}

fn remove_rect(chip: [f32; 4]) -> [f32; 4] {
    [chip[0] + chip[2] - 29.0, chip[1] + 2.0, 18.0, 18.0]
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
        inset(rect, 2.0),
        (radius - 2.0).max(0.0),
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
        SURFACE
    } else if primary {
        if hover { ACCENT_HOVER } else { ACCENT }
    } else if hover {
        SURFACE_HOVER
    } else {
        SURFACE
    };
    let border = if !enabled {
        BORDER
    } else if primary {
        ACCENT
    } else {
        BORDER
    };
    card(draw, layout, rect, fill, border, 4.0);
    text_center(
        draw,
        layout,
        label,
        rect[0] + rect[2] / 2.0,
        rect[1] + rect[3] / 2.0 - 5.0,
        1.0,
        if !enabled {
            FAINT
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
        ACCENT
    } else {
        BORDER
    };
    let fill = if !enabled || hover { SURFACE } else { FIELD };
    card(draw, layout, rect, fill, border, 4.0);
    let suffix_w = suffix.map_or(0.0, |text| text_width(draw, text, 0.72) + 8.0);
    let max = rect[2] - 20.0 - suffix_w;
    let shown = elide(draw, value, max, size);
    let text_y = rect[1] + rect[3] / 2.0 - 6.5;
    if value.is_empty() && !focused {
        text(
            draw,
            layout,
            placeholder,
            rect[0] + 10.0,
            text_y,
            size,
            MUTED,
        );
    } else {
        text(
            draw,
            layout,
            &shown,
            rect[0] + 10.0,
            text_y,
            size,
            if !enabled {
                FAINT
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
            rect[0] + rect[2] - 10.0,
            text_y + 1.0,
            0.72,
            if enabled { MUTED } else { FAINT },
        );
    }
    if focused && enabled && (millis / 500).is_multiple_of(2) {
        let cursor_x = rect[0] + 10.0 + text_width(draw, &shown, size);
        draw.fill(
            layout.rect([cursor_x, rect[1] + 9.0, 1.0, rect[3] - 18.0]),
            ACCENT,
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

    fn sample_presets(count: usize) -> Vec<i32> {
        (0..count).map(|index| 8 + index as i32 * 10).collect()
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
        assert_close(layout.window()[0], 180.0);
    }

    #[test]
    fn preset_chips_fit_the_control_column() {
        let layout = Layout::new([1280.0, 720.0]);
        for count in 0..=PRESET_SLOTS {
            let presets = sample_presets(count);
            let slots = layout.visible_slots(count);
            let plus = layout.plus_chip(&presets);
            assert!(plus[0] + plus[2] <= layout.content_right() + 0.001);
            for slot in 0..slots {
                let chip = layout.preset_chip(&presets, slot);
                assert!(chip[0] + chip[2] <= plus[0] + 0.001);
                assert!(chip[0] >= layout.content_x() - 0.001);
            }
        }
        let left = layout.scroll_left();
        let right = layout.scroll_right();
        assert!(left[0] >= layout.content_x());
        assert!(right[0] + right[2] <= layout.content_right());
        assert!(left[1] + left[3] <= layout.y() + PRESETS_ROW_Y);
    }

    #[test]
    fn controls_match_the_concept_metrics() {
        let layout = Layout::new([1280.0, 720.0]);
        let window = layout.window();
        assert_close(window[2], 920.0);
        assert_close(window[3], 655.0);
        assert_close(layout.header_line()[1] - window[1], 70.0);
        assert_close(layout.key_field()[2], 141.0);
        assert_close(layout.duration_field()[2], 124.0);
        assert_close(layout.slider()[2], 234.0);
        assert_close(layout.notify_toggle()[2], 66.0);
        assert_close(layout.notify_toggle()[3], 38.0);
        assert_close(layout.style_rect(0)[3], 41.0);
        assert_close(layout.modifier_rect(0)[3], 41.0);
        assert_close(layout.preset_chip(&[8, 64, 120], 2)[2], 116.0);
    }

    #[test]
    fn chips_align_to_the_right_edge() {
        let layout = Layout::new([1280.0, 720.0]);
        for count in 1..=PRESET_SLOTS {
            let presets = sample_presets(count);
            let plus = layout.plus_chip(&presets);
            assert_close(plus[0] + plus[2], layout.content_right());
            let last = layout.preset_chip(&presets, count - 1);
            assert_close(last[0] + last[2] + PLUS_GAP, plus[0]);
        }
    }

    #[test]
    fn chip_width_grows_with_digits() {
        assert_close(chip_width(8), CHIP_MIN_W);
        assert_close(chip_width(64), CHIP_MIN_W);
        assert_close(chip_width(128), CHIP_MIN_W + CHIP_DIGIT_W);
    }

    #[test]
    fn add_popover_stays_inside_the_window() {
        for count in 0..=9 {
            let layout = Layout::new([1280.0, 720.0]);
            let presets = sample_presets(count);
            let start = count.saturating_sub(PRESET_SLOTS);
            let popover = layout.add_popover(&presets[start..]);
            let window = layout.window();
            assert!(popover[0] >= window[0]);
            assert!(popover[1] >= window[1]);
            assert!(popover[0] + popover[2] <= window[0] + window[2] + 0.001);
            assert!(popover[1] + popover[3] <= window[1] + window[3] + 0.001);
        }
    }

    #[test]
    fn controls_fit_the_window() {
        let layout = Layout::new([1280.0, 720.0]);
        let left = layout.content_x();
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
        assert!(layout.y() + NOTIFY_ROW3_Y + CONTROL_H <= layout.y() + WINDOW_H);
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
