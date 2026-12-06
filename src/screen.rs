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
const MARGIN: f32 = 24.0;
const GAP: f32 = 16.0;
const RIGHT_W: f32 = 416.0;

const BG: u32 = 0xFF14_171B;
const BG_DARK: u32 = 0xFF0D_0F12;
const PANEL: u32 = 0xFF1B_1F24;
const CARD: u32 = 0xFF0D_0F12;
const BORDER: u32 = 0xFF25_2A30;
const BORDER_LIGHT: u32 = 0xFF31_3840;
const TEXT: u32 = 0xFFEC_E8DD;
const FAINT: u32 = 0xFF43_4D58;
const MUTED: u32 = 0xFF8A_929C;
const MUTED_LIGHT: u32 = 0xFFA4_ACB6;
const GREEN: u32 = 0xFF86_C06A;
const GREEN_DARK: u32 = 0xFF7A_AF61;
const GOLD: u32 = 0xFFF0_B43C;
const RED: u32 = 0xFFF0_7A66;
const TEAL: u32 = 0xFF16_303A;
const TEAL_LIGHT: u32 = 0xFF1B_3B43;
const TEAL_LINE: u32 = 0xFF25_494B;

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

    fn save(&mut self, host: &mut dyn ClientHost) {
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
        if !(-999..=999).contains(&value) {
            self.add_error = Some("Use a number from 2 to 128.".to_owned());
            return;
        }
        self.presets.push(value);
        self.add_text.clear();
        self.add_error = None;
        self.status = Status::Idle;
        self.preset_scroll = self.presets.len().saturating_sub(3);
    }

    fn remove_preset(&mut self, index: usize) {
        if index < self.presets.len() {
            self.presets.remove(index);
            self.preset_scroll = self.preset_scroll.min(self.presets.len().saturating_sub(3));
            self.status = Status::Idle;
        }
    }

    fn move_preset(&mut self, index: usize, delta: isize) {
        if delta < 0 && index > 0 {
            self.presets.swap(index, index - 1);
            self.status = Status::Idle;
        } else if delta > 0 && index + 1 < self.presets.len() {
            self.presets.swap(index, index + 1);
            self.status = Status::Idle;
        }
    }

    fn scroll_presets(&mut self, delta: isize) {
        let max = self.presets.len().saturating_sub(3);
        let next = self.preset_scroll as isize + delta;
        self.preset_scroll = next.clamp(0, max as isize) as usize;
    }

    fn set_duration_from_slider(&mut self, slider: [f32; 4], pointer_x: f32) {
        let fraction = ((pointer_x - slider[0]) / slider[2]).clamp(0.0, 1.0);
        let value = (500.0 + fraction * 9_500.0).round() as u64 / 100;
        self.duration_text = (value * 100).max(500).to_string();
        self.status = Status::Idle;
    }

    fn next_forward(&self) -> Option<i32> {
        if self.presets.is_empty() {
            None
        } else {
            Some(crate::cycle::next_preset(
                self.live_distance,
                &self.presets,
                true,
            ))
        }
    }

    fn next_reverse(&self) -> Option<i32> {
        if self.presets.is_empty() {
            None
        } else {
            Some(crate::cycle::next_preset(
                self.live_distance,
                &self.presets,
                false,
            ))
        }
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
        let mut state = self.state();
        state.live_distance = host.graphics_options().render_distance;
        draw_screen(
            draw,
            &layout,
            &state,
            layout.virtual_mouse(mouse),
            host.millis(),
            host.local_player().is_some(),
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
        if !inside([0.0, 0.0, layout.vw, VH], p) {
            return false;
        }
        let mut state = self.state();
        if state.capture_key {
            state.capture_key = false;
            state.focus = Focus::None;
        }

        if inside(hit(save_rect(&layout), 4.0, 4.0), p) {
            if state.valid() {
                state.save(host);
            }
            return true;
        }
        if inside(hit(reset_rect(&layout), 4.0, 4.0), p) {
            state.reset();
            return true;
        }
        if inside(hit(notify_toggle_rect(&layout), 8.0, 10.0), p) {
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
                if inside(style_rect(&layout, index), p) {
                    state.notify_style = style;
                    state.status = Status::Idle;
                    state.focus = Focus::None;
                    return true;
                }
            }
            if inside(hit(slider_rect(&layout), 4.0, 12.0), p) {
                state.slider_drag = true;
                state.focus = Focus::None;
                state.set_duration_from_slider(slider_rect(&layout), p[0]);
                return true;
            }
            if inside(hit(duration_field_rect(&layout), 4.0, 6.0), p) {
                state.focus = Focus::Duration;
                return true;
            }
        }
        if inside(hit(key_field_rect(&layout), 4.0, 6.0), p) {
            state.focus = Focus::Key;
            return true;
        }
        if inside(hit(key_capture_rect(&layout), 4.0, 6.0), p) {
            state.focus = Focus::Key;
            state.capture_key = true;
            return true;
        }
        for index in 0..5 {
            if inside(hit(modifier_rect(&layout, index), 2.0, 8.0), p) {
                state.reverse_modifier = modifier_bits(index);
                state.status = Status::Idle;
                state.focus = Focus::None;
                return true;
            }
        }
        if inside(hit(scroll_left_rect(&layout), 6.0, 6.0), p) {
            state.scroll_presets(-1);
            return true;
        }
        if inside(hit(scroll_right_rect(&layout), 6.0, 6.0), p) {
            state.scroll_presets(1);
            return true;
        }
        for slot in 0..3 {
            let index = state.preset_scroll + slot;
            if index >= state.presets.len() {
                break;
            }
            let card = preset_card_rect(&layout, slot);
            if inside(hit(remove_rect(card), 6.0, 6.0), p) {
                state.remove_preset(index);
                return true;
            }
            if inside(hit(card_left_rect(card), 3.0, 4.0), p) {
                state.move_preset(index, -1);
                return true;
            }
            if inside(hit(card_right_rect(card), 3.0, 4.0), p) {
                state.move_preset(index, 1);
                return true;
            }
            if inside(card, p) {
                state.focus = Focus::None;
                return true;
            }
        }
        if inside(hit(add_field_rect(&layout), 3.0, 4.0), p) {
            state.focus = Focus::Add;
            return true;
        }
        if inside(hit(add_button_rect(&layout), 3.0, 4.0), p) {
            state.add_preset();
            state.focus = Focus::Add;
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
        let was_dragging = state.slider_drag;
        state.slider_drag = false;
        was_dragging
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
            state.set_duration_from_slider(slider_rect(&layout), p[0]);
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
        if !inside(layout.presets(), p) || self.state().presets.len() <= 3 {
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
        self.state().scroll_presets(delta);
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
        if state.focus == Focus::None && key != "key.keyboard.tab" {
            return false;
        }
        match key {
            "key.keyboard.backspace" => {
                match state.focus {
                    Focus::Add => {
                        state.add_text.pop();
                        state.add_error = None;
                    }
                    Focus::Key => {
                        state.key_text.pop();
                    }
                    Focus::Duration => {
                        state.duration_text.pop();
                    }
                    Focus::None => {}
                }
                state.status = Status::Idle;
                true
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                if state.focus == Focus::Add {
                    state.add_preset();
                } else {
                    state.focus = Focus::None;
                }
                true
            }
            "key.keyboard.tab" => {
                state.focus = match state.focus {
                    Focus::Add => Focus::Key,
                    Focus::Key => Focus::Duration,
                    Focus::Duration => Focus::Add,
                    Focus::None => Focus::Add,
                };
                true
            }
            "key.keyboard.escape" => {
                state.focus = Focus::None;
                false
            }
            _ => false,
        }
    }

    fn char_typed(&mut self, _host: &mut dyn ClientHost, c: char, _modifiers: u32) -> bool {
        let mut state = self.state();
        if state.capture_key || state.focus == Focus::None {
            return state.capture_key;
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
            Focus::Key => {
                if (c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                    && state.key_text.len() < 40
                {
                    state.key_text.push(c);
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
                "Preset cycling settings. Presets {presets}. Cycle key {}. Reverse modifier {}. {notification} Tab moves between add value, cycle key and duration.",
                display_key(&state.key_text),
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
    vw: f32,
}

impl Layout {
    fn new(size: [f32; 2]) -> Self {
        let scale = (size[0] / VW).min(size[1] / VH).max(0.01);
        Self {
            scale,
            oy: (size[1] - VH * scale) / 2.0,
            vw: size[0] / scale,
        }
    }

    fn left_w(&self) -> f32 {
        (self.vw - MARGIN * 2.0 - GAP - RIGHT_W).max(800.0)
    }

    fn right_x(&self) -> f32 {
        self.vw - MARGIN - RIGHT_W
    }

    fn presets(&self) -> [f32; 4] {
        [MARGIN, 96.0, self.left_w(), 216.0]
    }

    fn shortcut(&self) -> [f32; 4] {
        [MARGIN, 324.0, self.left_w(), 164.0]
    }

    fn notify(&self) -> [f32; 4] {
        [MARGIN, 500.0, self.left_w(), 166.0]
    }

    fn preview(&self) -> [f32; 4] {
        [self.right_x(), 118.0, RIGHT_W, 186.0]
    }

    fn cycle(&self) -> [f32; 4] {
        [self.right_x(), 318.0, RIGHT_W, 116.0]
    }

    fn saved(&self) -> [f32; 4] {
        [self.right_x(), 446.0, RIGHT_W, 220.0]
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
    in_world: bool,
) {
    let size = draw.size();
    draw.draw_menu_background([0.0, 0.0, size[0], size[1]], in_world);
    draw.fill([0.0, 0.0, size[0], size[1]], 0x3310_1418);

    text(draw, layout, "Preset cycling", 24.0, 18.0, 2.8, TEXT);
    text(
        draw,
        layout,
        "Press one key to step through your presets in order. Hold the reverse key to step back.",
        24.0,
        58.0,
        0.95,
        MUTED_LIGHT,
    );

    draw_presets(draw, layout, state, mouse, millis);
    draw_shortcut(draw, layout, state, mouse, millis);
    draw_notification(draw, layout, state, mouse, millis);
    draw_preview(draw, layout, state);
    draw_cycle(draw, layout, state);
    draw_saved(draw, layout, state);
    draw_footer(draw, layout, state, mouse);
}

fn draw_presets(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let panel_rect = layout.presets();
    panel(draw, layout, panel_rect);
    let px = panel_rect[0];
    let py = panel_rect[1];
    let pw = panel_rect[2];
    let pad = 20.0;
    text(draw, layout, "Presets", px + pad, py + 16.0, 1.6, TEXT);
    let chip_x = px + pad + text_width(draw, "Presets", 1.6) + 10.0;
    chip(
        draw,
        layout,
        chip_x,
        py + 17.0,
        "presets",
        MUTED_LIGHT,
        BG_DARK,
    );

    let scrolling = state.presets.len() > 3;
    let hint_right = px + pw - pad - if scrolling { 64.0 } else { 0.0 };
    right_text(
        draw,
        layout,
        "Order matters. The key steps from left to right.",
        hint_right,
        py + 20.0,
        0.8,
        MUTED,
    );
    if scrolling {
        small_button(
            draw,
            layout,
            scroll_left_rect(layout),
            "<",
            mouse,
            state.preset_scroll > 0,
        );
        small_button(
            draw,
            layout,
            scroll_right_rect(layout),
            ">",
            mouse,
            state.preset_scroll < state.presets.len().saturating_sub(3),
        );
    }

    if state.presets.is_empty() {
        for slot in 0..2 {
            let card = preset_card_rect(layout, slot);
            draw.fill(layout.rect(card), CARD);
            border(draw, layout, card, BORDER);
            text_center(
                draw,
                layout,
                "+",
                card[0] + card[2] / 2.0,
                card[1] + 30.0,
                1.8,
                MUTED,
            );
        }
        text_center(
            draw,
            layout,
            "No presets yet",
            px + pw / 2.0,
            py + 158.0,
            1.1,
            TEXT,
        );
    } else {
        for slot in 0..3 {
            let index = state.preset_scroll + slot;
            if index >= state.presets.len() {
                break;
            }
            draw_preset_card(draw, layout, state, index, slot, mouse);
        }
    }

    draw_add_card(draw, layout, state, mouse, millis);

    let mut y = py + 166.0;
    if let Some(error) = state.add_error.as_deref() {
        dot(draw, layout, px + pad, y + 4.0, RED);
        text(draw, layout, error, px + pad + 12.0, y, 0.8, RED);
        y += 16.0;
    }
    let distinct = state
        .presets
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let at_least_two = distinct >= 2;
    let in_range = state
        .presets
        .iter()
        .all(|value| (MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(value));
    let unique = distinct == state.presets.len();

    dot(
        draw,
        layout,
        px + pad,
        y + 4.0,
        if at_least_two { GREEN } else { RED },
    );
    text(
        draw,
        layout,
        &format!("At least 2 distinct values  ({distinct} now)"),
        px + pad + 12.0,
        y,
        0.8,
        if at_least_two { MUTED_LIGHT } else { RED },
    );
    y += 16.0;
    dot(
        draw,
        layout,
        px + pad,
        y + 4.0,
        if in_range { GREEN } else { RED },
    );
    text(
        draw,
        layout,
        if in_range {
            "Each value from 2 to 128"
        } else {
            "Each value must be 2 to 128"
        },
        px + pad + 12.0,
        y,
        0.8,
        if in_range { MUTED_LIGHT } else { RED },
    );
    if !unique {
        y += 16.0;
        dot(draw, layout, px + pad, y + 4.0, RED);
        text(
            draw,
            layout,
            "Entries must be distinct",
            px + pad + 12.0,
            y,
            0.8,
            RED,
        );
    }

    if let (Some(next), Some(reverse)) = (state.next_forward(), state.next_reverse())
        && state.add_error.is_none()
        && state.valid()
    {
        let label = format!("Next press goes to {next}   Reverse press goes to {reverse}");
        right_text(draw, layout, &label, px + pw - pad, py + 198.0, 0.8, MUTED);
    }
}

fn draw_preset_card(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    index: usize,
    slot: usize,
    mouse: [f32; 2],
) {
    let card = preset_card_rect(layout, slot);
    let value = state.presets[index];
    let invalid = !(MIN_RENDER_DISTANCE..=MAX_RENDER_DISTANCE).contains(&value);
    let active = value == state.live_distance;
    let border_color = if active {
        GOLD
    } else if invalid {
        RED
    } else {
        BORDER
    };
    draw.fill(layout.rect(card), CARD);
    border(draw, layout, card, border_color);
    if active {
        border(draw, layout, inset(card, 1.0), 0x66F0B43C);
    }

    text(
        draw,
        layout,
        &(index + 1).to_string(),
        card[0] + 8.0,
        card[1] + 6.0,
        0.75,
        MUTED,
    );
    if active {
        chip(
            draw,
            layout,
            card[0] + 8.0,
            card[1] + 20.0,
            "Active",
            GOLD,
            BG_DARK,
        );
    }
    let remove = remove_rect(card);
    small_button(draw, layout, remove, "x", mouse, true);
    text_center(
        draw,
        layout,
        &value.to_string(),
        card[0] + card[2] / 2.0,
        card[1] + 34.0,
        3.05,
        if invalid { RED } else { TEXT },
    );
    let left = card_left_rect(card);
    let right = card_right_rect(card);
    small_button(draw, layout, left, "<", mouse, index > 0);
    small_button(
        draw,
        layout,
        right,
        ">",
        mouse,
        index + 1 < state.presets.len(),
    );
}

fn draw_add_card(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let card = add_card_rect(layout);
    draw.fill(layout.rect(card), CARD);
    border(draw, layout, card, BORDER);
    text(
        draw,
        layout,
        "Add a value",
        card[0] + 12.0,
        card[1] + 9.0,
        0.85,
        MUTED_LIGHT,
    );
    field(
        draw,
        layout,
        FieldSpec {
            rect: add_field_rect(layout),
            value: &state.add_text,
            placeholder: "2 to 128",
            focused: state.focus == Focus::Add,
            invalid: false,
        },
        millis,
    );
    button(
        draw,
        layout,
        add_button_rect(layout),
        "Add to end",
        true,
        true,
        inside(add_button_rect(layout), mouse),
    );
}

fn draw_shortcut(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let panel_rect = layout.shortcut();
    panel(draw, layout, panel_rect);
    let px = panel_rect[0];
    let py = panel_rect[1];
    let pw = panel_rect[2];
    text(draw, layout, "Shortcut", px + 20.0, py + 16.0, 1.6, TEXT);

    let key_label = display_key(&state.key_text);
    keycap(
        draw,
        layout,
        [px + 20.0, py + 54.0, 44.0, 44.0],
        &key_label,
        false,
    );
    text(
        draw,
        layout,
        "Next preset",
        px + 76.0,
        py + 58.0,
        0.95,
        TEXT,
    );
    text(
        draw,
        layout,
        &format!("Press {key_label}"),
        px + 76.0,
        py + 74.0,
        0.75,
        MUTED,
    );

    let modifier = modifier_name(state.reverse_modifier);
    if let Some(modifier) = modifier {
        keycap(
            draw,
            layout,
            [px + 20.0, py + 110.0, 70.0, 40.0],
            modifier,
            false,
        );
        text_center(draw, layout, "+", px + 103.0, py + 120.0, 1.0, MUTED);
        keycap(
            draw,
            layout,
            [px + 116.0, py + 110.0, 44.0, 40.0],
            &key_label,
            false,
        );
        text(
            draw,
            layout,
            "Previous preset",
            px + 176.0,
            py + 114.0,
            0.95,
            TEXT,
        );
        text(
            draw,
            layout,
            &format!("Hold {modifier}, then press {key_label}"),
            px + 176.0,
            py + 130.0,
            0.75,
            MUTED,
        );
    } else {
        text(
            draw,
            layout,
            "Previous preset",
            px + 20.0,
            py + 114.0,
            0.95,
            TEXT,
        );
        text(
            draw,
            layout,
            "Turned off (reverse modifier: None)",
            px + 20.0,
            py + 130.0,
            0.75,
            MUTED,
        );
    }

    let x = px + pw - 500.0;
    text(draw, layout, "Cycle key", x, py + 48.0, 0.85, MUTED_LIGHT);
    field(
        draw,
        layout,
        FieldSpec {
            rect: key_field_rect(layout),
            value: &state.key_text,
            placeholder: "",
            focused: state.focus == Focus::Key,
            invalid: !state.key_ok(),
        },
        millis,
    );
    button(
        draw,
        layout,
        key_capture_rect(layout),
        if state.capture_key {
            "Press any key..."
        } else {
            "Press a key to set"
        },
        false,
        true,
        inside(key_capture_rect(layout), mouse),
    );
    text(
        draw,
        layout,
        "One letter or digit, or a full key name like key.keyboard.j.",
        x,
        py + 98.0,
        0.72,
        MUTED,
    );

    text(
        draw,
        layout,
        "Reverse modifier",
        x,
        py + 112.0,
        0.85,
        MUTED_LIGHT,
    );
    for (index, label) in ["Shift", "Control", "Alt", "Super", "None"]
        .into_iter()
        .enumerate()
    {
        let rect = modifier_rect(layout, index);
        let selected = state.reverse_modifier == modifier_bits(index);
        let hover = inside(rect, mouse);
        let fill = if selected {
            GREEN
        } else if hover {
            BORDER_LIGHT
        } else {
            CARD
        };
        draw.fill(layout.rect(rect), fill);
        border(draw, layout, rect, if selected { GREEN } else { BORDER });
        text_center(
            draw,
            layout,
            label,
            rect[0] + rect[2] / 2.0,
            rect[1] + 8.0,
            0.8,
            if selected { BG } else { TEXT },
        );
    }
    text(
        draw,
        layout,
        "Hold it with the cycle key to step backward. None turns reverse off.",
        x,
        py + 150.0,
        0.72,
        MUTED,
    );
}

fn draw_notification(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mouse: [f32; 2],
    millis: u64,
) {
    let panel_rect = layout.notify();
    panel(draw, layout, panel_rect);
    let px = panel_rect[0];
    let py = panel_rect[1];
    let pad = 20.0;
    text(
        draw,
        layout,
        "Change notification",
        px + pad,
        py + 16.0,
        1.6,
        TEXT,
    );
    let chip_x = px + pad + text_width(draw, "Change notification", 1.6) + 10.0;
    chip(
        draw,
        layout,
        chip_x,
        py + 17.0,
        "notify",
        MUTED_LIGHT,
        BG_DARK,
    );
    right_text(
        draw,
        layout,
        "Show a message when the preset changes",
        notify_toggle_rect(layout)[0] - 10.0,
        py + 20.0,
        0.75,
        MUTED,
    );
    toggle(
        draw,
        layout,
        notify_toggle_rect(layout),
        state.notify,
        mouse,
    );

    text(
        draw,
        layout,
        if state.notify {
            "A short message appears after each preset change."
        } else {
            "Notifications are off. The preset still changes, but nothing appears on screen."
        },
        px + pad,
        py + 40.0,
        0.8,
        if state.notify { MUTED_LIGHT } else { MUTED },
    );

    let labels = ["Toast", "HUD", "Chat"];
    let descriptions = ["Top right corner", "Above the hotbar", "In the chat window"];
    for index in 0..3 {
        let style = [NotifyStyle::Toast, NotifyStyle::Hud, NotifyStyle::Chat][index];
        let rect = style_rect(layout, index);
        let selected = state.notify_style == style;
        let enabled = state.notify;
        let hover = enabled && inside(rect, mouse);
        let border_color = if selected && enabled {
            GREEN
        } else if hover {
            BORDER_LIGHT
        } else {
            BORDER
        };
        draw.fill(layout.rect(rect), CARD);
        border(draw, layout, rect, border_color);
        draw_style_preview(draw, layout, rect, style, enabled);
        text_center(
            draw,
            layout,
            labels[index],
            rect[0] + rect[2] / 2.0,
            rect[1] + 68.0,
            0.85,
            if enabled { TEXT } else { MUTED },
        );
        text_center(
            draw,
            layout,
            descriptions[index],
            rect[0] + rect[2] / 2.0,
            rect[1] + 82.0,
            0.68,
            if enabled { MUTED } else { FAINT },
        );
    }

    draw_duration(draw, layout, state, millis);
}

fn draw_style_preview(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    rect: [f32; 4],
    style: NotifyStyle,
    enabled: bool,
) {
    let color = if enabled { GREEN } else { FAINT };
    let x = rect[0] + (rect[2] - 150.0) / 2.0;
    match style {
        NotifyStyle::Toast => {
            let box_rect = [x + 78.0, rect[1] + 10.0, 58.0, 20.0];
            draw.fill(layout.rect(box_rect), 0xCC0D0F12);
            border(draw, layout, box_rect, BORDER);
            draw.fill(
                layout.rect([box_rect[0] + 5.0, box_rect[1] + 5.0, 10.0, 10.0]),
                color,
            );
            draw.fill(
                layout.rect([box_rect[0] + 20.0, box_rect[1] + 7.0, 30.0, 2.0]),
                color,
            );
            draw.fill(
                layout.rect([box_rect[0] + 20.0, box_rect[1] + 12.0, 22.0, 2.0]),
                MUTED,
            );
        }
        NotifyStyle::Hud => {
            draw.fill(
                layout.rect([x + 18.0, rect[1] + 32.0, 112.0, 12.0]),
                0xCC0D0F12,
            );
            draw.fill(layout.rect([x + 26.0, rect[1] + 36.0, 96.0, 4.0]), color);
        }
        NotifyStyle::Chat => {
            draw.fill(
                layout.rect([x + 12.0, rect[1] + 24.0, 126.0, 20.0]),
                0xCC0D0F12,
            );
            draw.fill(layout.rect([x + 18.0, rect[1] + 29.0, 72.0, 3.0]), color);
            draw.fill(layout.rect([x + 18.0, rect[1] + 35.0, 102.0, 3.0]), MUTED);
        }
    }
}

fn draw_duration(draw: &mut dyn DrawContext, layout: &Layout, state: &State, millis: u64) {
    let panel = layout.notify();
    let x = panel[0] + panel[2] - 280.0;
    let y = panel[1] + 62.0;
    let w = 260.0;
    let enabled = state.notify;
    let label_color = if enabled { MUTED_LIGHT } else { MUTED };
    text(draw, layout, "How long it stays", x, y, 0.85, label_color);
    let milliseconds = strict_duration(&state.duration_text).unwrap_or(0);
    let big = state.duration_text.trim();
    let big = if big.is_empty() { "0" } else { big };
    let color = if enabled {
        if state.duration_ok() { TEXT } else { RED }
    } else {
        MUTED
    };
    text(draw, layout, big, x, y + 18.0, 2.4, color);
    let big_width = text_width(draw, big, 2.4);
    text(
        draw,
        layout,
        "ms",
        x + big_width + 4.0,
        y + 30.0,
        0.85,
        label_color,
    );
    right_text(
        draw,
        layout,
        &format_duration(milliseconds),
        x + w,
        y + 24.0,
        0.75,
        label_color,
    );

    let track = slider_rect(layout);
    draw.fill(
        layout.rect(track),
        if enabled { BORDER_LIGHT } else { BORDER },
    );
    let fraction = ((milliseconds.saturating_sub(500)) as f32 / 9_500.0).clamp(0.0, 1.0);
    let handle_x = track[0] + fraction * track[2] - 4.0;
    draw.fill(
        layout.rect([handle_x, track[1] - 4.0, 8.0, 16.0]),
        if enabled { GREEN } else { FAINT },
    );
    for (fraction, label) in [(0.1579, "2s"), (0.4737, "5s"), (1.0, "10s")] {
        let tick_x = track[0] + fraction * track[2];
        draw.fill(layout.rect([tick_x, track[1] + 12.0, 1.0, 4.0]), MUTED);
        let label_x = tick_x - text_width(draw, label, 0.65) / 2.0;
        text(draw, layout, label, label_x, track[1] + 18.0, 0.65, MUTED);
    }

    let field_rect = duration_field_rect(layout);
    field(
        draw,
        layout,
        FieldSpec {
            rect: field_rect,
            value: &state.duration_text,
            placeholder: "2000",
            focused: enabled && state.focus == Focus::Duration,
            invalid: enabled && !state.duration_ok(),
        },
        millis,
    );
    text(
        draw,
        layout,
        "Any whole number above 0.",
        field_rect[0] + 110.0,
        field_rect[1] + 8.0,
        0.72,
        label_color,
    );
}

fn draw_preview(draw: &mut dyn DrawContext, layout: &Layout, state: &State) {
    let preview = layout.preview();
    text(draw, layout, "Preview", preview[0], 96.0, 1.3, TEXT);
    draw.fill(layout.rect(preview), BG_DARK);
    border(draw, layout, preview, BORDER);
    let inner = inset(preview, 2.0);
    draw.fill_gradient(
        layout.rect([inner[0], inner[1], inner[2], inner[3] * 0.66]),
        TEAL,
        TEAL_LIGHT,
    );
    draw.fill(
        layout.rect([
            inner[0],
            inner[1] + inner[3] * 0.62,
            inner[2],
            inner[3] * 0.38,
        ]),
        0xFF1B_3326,
    );
    draw.fill(
        layout.rect([
            inner[0],
            inner[1] + inner[3] * 0.58,
            inner[2],
            inner[3] * 0.05,
        ]),
        TEAL_LINE,
    );
    draw.quad(
        [
            layout.point(inner[0] + 24.0, inner[1] + inner[3] * 0.58),
            layout.point(inner[0] + 96.0, inner[1] + inner[3] * 0.42),
            layout.point(inner[0] + 168.0, inner[1] + inner[3] * 0.58),
            layout.point(inner[0] + 24.0, inner[1] + inner[3] * 0.58),
        ],
        TEAL_LIGHT,
    );
    draw.quad(
        [
            layout.point(inner[0] + 190.0, inner[1] + inner[3] * 0.58),
            layout.point(inner[0] + 270.0, inner[1] + inner[3] * 0.38),
            layout.point(inner[0] + 360.0, inner[1] + inner[3] * 0.58),
            layout.point(inner[0] + 190.0, inner[1] + inner[3] * 0.58),
        ],
        TEAL_LIGHT,
    );
    draw.fill(
        layout.rect([inner[0] + 310.0, inner[1] + 18.0, 10.0, 10.0]),
        0xFFEC_E8DD,
    );
    for (tree_x, tree_h) in [(64.0, 22.0), (316.0, 26.0), (360.0, 18.0)] {
        let base = inner[1] + inner[3] * 0.72;
        draw.fill(
            layout.rect([inner[0] + tree_x, base - tree_h, 8.0, tree_h]),
            0xFF25_494B,
        );
        draw.fill(
            layout.rect([inner[0] + tree_x - 6.0, base - tree_h - 8.0, 20.0, 12.0]),
            0xFF1B_3B43,
        );
    }
    let cx = inner[0] + inner[2] / 2.0;
    let cy = inner[1] + inner[3] / 2.0;
    draw.fill(layout.rect([cx - 1.0, cy - 6.0, 2.0, 12.0]), TEXT);
    draw.fill(layout.rect([cx - 6.0, cy - 1.0, 12.0, 2.0]), TEXT);

    if state.notify {
        draw_preview_notice(draw, layout, state, inner);
    }
    let caption = if state.notify {
        let duration = format_duration(strict_duration(&state.duration_text).unwrap_or(0));
        match state.notify_style {
            NotifyStyle::Toast => format!("A toast shows for {duration} after each change."),
            NotifyStyle::Hud => format!("A HUD notice shows for {duration} after each change."),
            NotifyStyle::Chat => "Chat adds a line to the chat after each change.".to_owned(),
        }
    } else {
        "Notifications are off. The preset still changes.".to_owned()
    };
    text(draw, layout, &caption, preview[0], 310.0, 0.75, MUTED);
}

fn draw_preview_notice(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    inner: [f32; 4],
) {
    let value = if state.presets.contains(&state.live_distance) {
        state.live_distance
    } else {
        state.presets.first().copied().unwrap_or(0)
    };
    let step = state
        .presets
        .iter()
        .position(|preset| *preset == value)
        .map_or(1, |index| index + 1);
    let total = state.presets.len().max(1);
    let enabled = state.notify;
    let color = if enabled { GREEN } else { MUTED };
    match state.notify_style {
        NotifyStyle::Toast => {
            let rect = [inner[0] + inner[2] - 160.0, inner[1] + 12.0, 146.0, 38.0];
            draw.fill(layout.rect(rect), 0xEE0D0F12);
            border(draw, layout, rect, BORDER);
            draw.fill(
                layout.rect([rect[0] + 9.0, rect[1] + 9.0, 18.0, 18.0]),
                color,
            );
            text(
                draw,
                layout,
                "Preset changed",
                rect[0] + 34.0,
                rect[1] + 7.0,
                0.78,
                TEXT,
            );
            text(
                draw,
                layout,
                &format!("Step {step} of {total}"),
                rect[0] + 34.0,
                rect[1] + 22.0,
                0.68,
                MUTED_LIGHT,
            );
        }
        NotifyStyle::Hud => {
            let rect = [
                inner[0] + inner[2] / 2.0 - 80.0,
                inner[1] + inner[3] - 44.0,
                160.0,
                18.0,
            ];
            draw.fill(layout.rect(rect), 0xCC0D0F12);
            text_center(
                draw,
                layout,
                &format!("Preset changed to {value}"),
                rect[0] + rect[2] / 2.0,
                rect[1] + 6.0,
                0.68,
                TEXT,
            );
        }
        NotifyStyle::Chat => {
            let rect = [inner[0] + 12.0, inner[1] + inner[3] - 46.0, 214.0, 18.0];
            draw.fill(layout.rect(rect), 0xCC0D0F12);
            text(
                draw,
                layout,
                &format!("Preset changed to {value}"),
                rect[0] + 7.0,
                rect[1] + 6.0,
                0.68,
                TEXT,
            );
        }
    }
}

fn draw_cycle(draw: &mut dyn DrawContext, layout: &Layout, state: &State) {
    let panel_rect = layout.cycle();
    panel(draw, layout, panel_rect);
    let px = panel_rect[0];
    let py = panel_rect[1];
    text(draw, layout, "Cycle order", px + 20.0, py + 14.0, 1.3, TEXT);
    let key = display_key(&state.key_text);
    text(
        draw,
        layout,
        &format!("Press {key}"),
        px + 20.0,
        py + 42.0,
        0.8,
        MUTED_LIGHT,
    );
    draw_sequence(draw, layout, state, px + 102.0, py + 42.0, true);
    if let Some(modifier) = modifier_name(state.reverse_modifier) {
        text(
            draw,
            layout,
            &format!("{modifier} + {key}"),
            px + 20.0,
            py + 70.0,
            0.8,
            MUTED_LIGHT,
        );
        draw_sequence(draw, layout, state, px + 102.0, py + 70.0, false);
    } else {
        text(
            draw,
            layout,
            "Reverse off",
            px + 20.0,
            py + 70.0,
            0.8,
            MUTED,
        );
    }
}

fn draw_sequence(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    state: &State,
    mut x: f32,
    y: f32,
    forward: bool,
) {
    if state.presets.is_empty() {
        text(draw, layout, "No presets", x, y, 0.8, MUTED);
        return;
    }
    let start = if state.presets.contains(&state.live_distance) {
        state.live_distance
    } else {
        state.presets[0]
    };
    let mut value = start;
    for index in 0..4 {
        let label = value.to_string();
        text(
            draw,
            layout,
            &label,
            x,
            y,
            1.25,
            if index == 0 { GOLD } else { GREEN },
        );
        x += text_width(draw, &label, 1.25) + 5.0;
        if index < 3 {
            text(draw, layout, ">", x, y + 1.0, 0.8, MUTED);
            x += text_width(draw, ">", 0.8) + 5.0;
        }
        value = crate::cycle::next_preset(value, &state.presets, forward);
    }
}

fn draw_saved(draw: &mut dyn DrawContext, layout: &Layout, state: &State) {
    let panel_rect = layout.saved();
    panel(draw, layout, panel_rect);
    let px = panel_rect[0];
    let py = panel_rect[1];
    let pw = panel_rect[2];
    text(
        draw,
        layout,
        "Saved values",
        px + 20.0,
        py + 14.0,
        1.3,
        TEXT,
    );

    let presets = format!(
        "presets = [{}]",
        state
            .presets
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let modifier = modifier_name(state.reverse_modifier).unwrap_or("");
    let notify = state.notify;
    let duration = state.duration_text.as_str();
    let lines = [
        (presets, state.presets_ok()),
        (format!("key = \"{}\"", state.key_text), state.key_ok()),
        (format!("reverse_modifier = \"{modifier}\""), true),
        (format!("notify = {notify}"), true),
        (
            format!("notify_style = \"{}\"", style_name(state.notify_style)),
            true,
        ),
        (
            format!("notify_duration_ms = {duration}"),
            state.duration_ok(),
        ),
    ];

    for (index, (line, ok)) in lines.into_iter().enumerate() {
        let y = py + 42.0 + index as f32 * 25.0;
        let shown = elide(draw, &line, 330.0, 0.82);
        text(
            draw,
            layout,
            &shown,
            px + 20.0,
            y,
            0.82,
            if ok { TEXT } else { RED },
        );
        if ok {
            text(draw, layout, "OK", px + pw - 38.0, y, 0.75, GREEN);
        } else {
            text(draw, layout, "X", px + pw - 32.0, y, 0.8, RED);
        }
    }
    text(
        draw,
        layout,
        "config/render-distance-cycler.txt",
        px + 20.0,
        py + 200.0,
        0.72,
        MUTED,
    );
}

fn draw_footer(draw: &mut dyn DrawContext, layout: &Layout, state: &State, mouse: [f32; 2]) {
    let (text_value, color) = match &state.status {
        Status::Failed(error) => (format!("Could not save: {error}"), RED),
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
            RED,
        ),
        _ if state.dirty() => ("Unsaved changes".to_owned(), GOLD),
        Status::Saved | Status::Idle => ("All changes saved".to_owned(), GREEN),
    };
    dot(draw, layout, 24.0, 692.0, color);
    let status = elide(draw, &text_value, layout.right_x() - 48.0, 0.9);
    text(draw, layout, &status, 36.0, 686.0, 0.9, color);
    button(
        draw,
        layout,
        reset_rect(layout),
        "Reset to defaults",
        false,
        true,
        inside(reset_rect(layout), mouse),
    );
    button(
        draw,
        layout,
        save_rect(layout),
        "Save changes",
        true,
        state.valid(),
        inside(save_rect(layout), mouse),
    );
}

fn preset_card_rect(layout: &Layout, slot: usize) -> [f32; 4] {
    let panel = layout.presets();
    let pad = 20.0;
    let gap = 12.0;
    let width = (panel[2] - pad * 2.0 - gap * 3.0) / 4.0;
    [
        panel[0] + pad + slot as f32 * (width + gap),
        panel[1] + 58.0,
        width,
        92.0,
    ]
}

fn add_card_rect(layout: &Layout) -> [f32; 4] {
    preset_card_rect(layout, 3)
}

fn add_field_rect(layout: &Layout) -> [f32; 4] {
    let card = add_card_rect(layout);
    [card[0] + 12.0, card[1] + 30.0, card[2] - 24.0, 26.0]
}

fn add_button_rect(layout: &Layout) -> [f32; 4] {
    let card = add_card_rect(layout);
    [card[0] + 12.0, card[1] + 62.0, card[2] - 24.0, 22.0]
}

fn remove_rect(card: [f32; 4]) -> [f32; 4] {
    [card[0] + card[2] - 22.0, card[1] + 6.0, 16.0, 16.0]
}

fn card_left_rect(card: [f32; 4]) -> [f32; 4] {
    [card[0] + 8.0, card[1] + card[3] - 24.0, 18.0, 18.0]
}

fn card_right_rect(card: [f32; 4]) -> [f32; 4] {
    [
        card[0] + card[2] - 26.0,
        card[1] + card[3] - 24.0,
        18.0,
        18.0,
    ]
}

fn scroll_left_rect(layout: &Layout) -> [f32; 4] {
    let panel = layout.presets();
    [panel[0] + panel[2] - 54.0, panel[1] + 14.0, 18.0, 18.0]
}

fn scroll_right_rect(layout: &Layout) -> [f32; 4] {
    let panel = layout.presets();
    [panel[0] + panel[2] - 30.0, panel[1] + 14.0, 18.0, 18.0]
}

fn key_field_rect(layout: &Layout) -> [f32; 4] {
    let panel = layout.shortcut();
    [panel[0] + panel[2] - 500.0, panel[1] + 64.0, 220.0, 28.0]
}

fn key_capture_rect(layout: &Layout) -> [f32; 4] {
    let panel = layout.shortcut();
    [panel[0] + panel[2] - 270.0, panel[1] + 64.0, 200.0, 28.0]
}

fn modifier_rect(layout: &Layout, index: usize) -> [f32; 4] {
    let widths = [64.0, 80.0, 48.0, 64.0, 56.0];
    let panel = layout.shortcut();
    let x = panel[0] + panel[2] - 500.0 + widths[..index].iter().sum::<f32>() + index as f32 * 6.0;
    [x, panel[1] + 126.0, widths[index], 24.0]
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

fn notify_toggle_rect(layout: &Layout) -> [f32; 4] {
    let panel = layout.notify();
    [panel[0] + panel[2] - 64.0, panel[1] + 14.0, 44.0, 22.0]
}

fn style_rect(layout: &Layout, index: usize) -> [f32; 4] {
    let panel = layout.notify();
    let duration_x = panel[0] + panel[2] - 280.0;
    let cards_w = duration_x - 20.0 - (panel[0] + 20.0);
    let gap = 12.0;
    let width = (cards_w - gap * 2.0) / 3.0;
    [
        panel[0] + 20.0 + index as f32 * (width + gap),
        panel[1] + 62.0,
        width,
        90.0,
    ]
}

fn slider_rect(layout: &Layout) -> [f32; 4] {
    let panel = layout.notify();
    [panel[0] + panel[2] - 280.0, panel[1] + 110.0, 260.0, 8.0]
}

fn duration_field_rect(layout: &Layout) -> [f32; 4] {
    let panel = layout.notify();
    [panel[0] + panel[2] - 280.0, panel[1] + 136.0, 100.0, 24.0]
}

fn reset_rect(layout: &Layout) -> [f32; 4] {
    [layout.vw - MARGIN - 160.0 - GAP - 160.0, 678.0, 160.0, 36.0]
}

fn save_rect(layout: &Layout) -> [f32; 4] {
    [layout.vw - MARGIN - 160.0, 678.0, 160.0, 36.0]
}

fn panel(draw: &mut dyn DrawContext, layout: &Layout, rect: [f32; 4]) {
    draw.fill(layout.rect(rect), PANEL);
    border(draw, layout, rect, BORDER);
}

fn border(draw: &mut dyn DrawContext, layout: &Layout, rect: [f32; 4], color: u32) {
    draw.fill(layout.rect([rect[0], rect[1], rect[2], 1.0]), color);
    draw.fill(
        layout.rect([rect[0], rect[1] + rect[3] - 1.0, rect[2], 1.0]),
        color,
    );
    draw.fill(layout.rect([rect[0], rect[1], 1.0, rect[3]]), color);
    draw.fill(
        layout.rect([rect[0] + rect[2] - 1.0, rect[1], 1.0, rect[3]]),
        color,
    );
}

fn inset(rect: [f32; 4], amount: f32) -> [f32; 4] {
    [
        rect[0] + amount,
        rect[1] + amount,
        rect[2] - amount * 2.0,
        rect[3] - amount * 2.0,
    ]
}

fn chip(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    x: f32,
    y: f32,
    label: &str,
    color: u32,
    fill: u32,
) {
    let width = text_width(draw, label, 0.7) + 12.0;
    draw.fill(layout.rect([x, y, width, 15.0]), fill);
    border(draw, layout, [x, y, width, 15.0], BORDER);
    text(draw, layout, label, x + 6.0, y + 3.5, 0.7, color);
}

fn keycap(draw: &mut dyn DrawContext, layout: &Layout, rect: [f32; 4], label: &str, active: bool) {
    draw.fill(layout.rect(rect), CARD);
    border(draw, layout, rect, if active { GOLD } else { BORDER_LIGHT });
    text_center(
        draw,
        layout,
        label,
        rect[0] + rect[2] / 2.0,
        rect[1] + rect[3] / 2.0 - 4.0,
        if label.chars().count() > 2 { 0.7 } else { 1.3 },
        TEXT,
    );
}

fn small_button(
    draw: &mut dyn DrawContext,
    layout: &Layout,
    rect: [f32; 4],
    label: &str,
    mouse: [f32; 2],
    enabled: bool,
) {
    let hover = enabled && inside(rect, mouse);
    draw.fill(layout.rect(rect), if hover { BORDER_LIGHT } else { CARD });
    border(draw, layout, rect, BORDER);
    text_center(
        draw,
        layout,
        label,
        rect[0] + rect[2] / 2.0,
        rect[1] + rect[3] / 2.0 - 4.0,
        0.85,
        if enabled { TEXT } else { MUTED },
    );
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
        PANEL
    } else if primary {
        if hover { GREEN_DARK } else { GREEN }
    } else if hover {
        BORDER_LIGHT
    } else {
        PANEL
    };
    let fg = if !enabled {
        MUTED
    } else if primary {
        BG
    } else {
        TEXT
    };
    draw.fill(layout.rect(rect), fill);
    border(
        draw,
        layout,
        rect,
        if enabled && primary {
            GREEN
        } else {
            BORDER_LIGHT
        },
    );
    text_center(
        draw,
        layout,
        label,
        rect[0] + rect[2] / 2.0,
        rect[1] + rect[3] / 2.0 - 4.0,
        0.9,
        fg,
    );
}

struct FieldSpec<'a> {
    rect: [f32; 4],
    value: &'a str,
    placeholder: &'a str,
    focused: bool,
    invalid: bool,
}

fn field(draw: &mut dyn DrawContext, layout: &Layout, spec: FieldSpec<'_>, millis: u64) {
    let FieldSpec {
        rect,
        value,
        placeholder,
        focused,
        invalid,
    } = spec;
    draw.fill(layout.rect(rect), CARD);
    border(
        draw,
        layout,
        rect,
        if invalid {
            RED
        } else if focused {
            GREEN
        } else {
            BORDER_LIGHT
        },
    );
    let max = rect[2] - 16.0;
    let shown = elide(draw, value, max, 0.82);
    if value.is_empty() && !focused {
        text(
            draw,
            layout,
            placeholder,
            rect[0] + 8.0,
            rect[1] + 8.0,
            0.82,
            MUTED,
        );
    } else {
        text(
            draw,
            layout,
            &shown,
            rect[0] + 8.0,
            rect[1] + 8.0,
            0.82,
            if invalid { RED } else { TEXT },
        );
    }
    if focused && (millis / 500).is_multiple_of(2) {
        let cursor_x = rect[0] + 8.0 + text_width(draw, &shown, 0.82);
        draw.fill(
            layout.rect([cursor_x, rect[1] + 6.0, 1.0, rect[3] - 12.0]),
            GREEN,
        );
    }
}

fn toggle(draw: &mut dyn DrawContext, layout: &Layout, rect: [f32; 4], on: bool, mouse: [f32; 2]) {
    let hover = inside(rect, mouse);
    draw.fill(
        layout.rect(rect),
        if on {
            if hover { GREEN_DARK } else { GREEN }
        } else if hover {
            BORDER_LIGHT
        } else {
            CARD
        },
    );
    border(draw, layout, rect, if on { GREEN } else { BORDER_LIGHT });
    let knob_x = if on {
        rect[0] + rect[2] - 20.0
    } else {
        rect[0] + 2.0
    };
    draw.fill(
        layout.rect([knob_x, rect[1] + 2.0, 18.0, rect[3] - 4.0]),
        if on { BG } else { FAINT },
    );
}

fn dot(draw: &mut dyn DrawContext, layout: &Layout, x: f32, y: f32, color: u32) {
    draw.fill(layout.rect([x, y, 7.0, 7.0]), color);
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

fn display_key(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("key.keyboard.")
        && rest.chars().count() == 1
    {
        return rest.to_ascii_uppercase();
    }
    key.to_owned()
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
    fn wide_layout_fills_height_and_width() {
        let layout = Layout::new([1600.0, 720.0]);
        assert_close(layout.scale, 1.0);
        assert_close(layout.vw, 1600.0);
        assert_close(layout.left_w(), 1120.0);
        assert_close(layout.right_x(), 1160.0);
        let panels = [
            layout.presets(),
            layout.shortcut(),
            layout.notify(),
            layout.preview(),
            layout.cycle(),
            layout.saved(),
        ];
        for rect in panels {
            assert!(rect[0] >= MARGIN);
            assert!(rect[0] + rect[2] <= layout.vw - MARGIN + 0.001);
            assert!(rect[1] + rect[3] <= VH);
        }
    }

    #[test]
    fn base_layout_keeps_the_design_width() {
        let layout = Layout::new([1280.0, 720.0]);
        assert_close(layout.scale, 1.0);
        assert_close(layout.vw, 1280.0);
        assert_close(layout.left_w(), 800.0);
        assert_close(layout.right_x(), 840.0);
        assert_close(layout.oy, 0.0);
    }

    #[test]
    fn narrow_layout_scales_to_width_and_centers() {
        let layout = Layout::new([720.0, 720.0]);
        assert_close(layout.scale, 720.0 / 1280.0);
        assert_close(layout.vw, 1280.0);
        assert_close(layout.left_w(), 800.0);
        assert_close(layout.oy, (720.0 - 720.0 * (720.0 / 1280.0)) / 2.0);
    }

    #[test]
    fn preset_cards_fill_the_panel() {
        for width in [1280.0, 1600.0, 1920.0] {
            let layout = Layout::new([width, 720.0]);
            let panel = layout.presets();
            let first = preset_card_rect(&layout, 0);
            let last = preset_card_rect(&layout, 3);
            assert_close(first[0], panel[0] + 20.0);
            assert_close(last[0] + last[2], panel[0] + panel[2] - 20.0);
            for slot in 1..4 {
                let previous = preset_card_rect(&layout, slot - 1);
                let card = preset_card_rect(&layout, slot);
                assert!(card[0] > previous[0] + previous[2]);
            }
        }
    }

    #[test]
    fn notification_cards_end_before_the_duration_block() {
        for width in [1280.0, 1600.0, 1920.0] {
            let layout = Layout::new([width, 720.0]);
            let last = style_rect(&layout, 2);
            assert!(last[0] + last[2] <= slider_rect(&layout)[0]);
            let field = duration_field_rect(&layout);
            let panel = layout.notify();
            assert!(field[0] + field[2] <= panel[0] + panel[2] - 20.0 + 0.001);
        }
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
