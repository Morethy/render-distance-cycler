mod config;
mod cycle;
mod notify;
mod screen;

use crate::config::{
    Config, DEFAULT_DURATION_MS, DEFAULT_PRESETS, MAX_RENDER_DISTANCE, MIN_RENDER_DISTANCE,
    NotifyStyle,
};
use crate::notify::Notice;
use mod_api::{
    ClientHost, ClientSetupContext, ClientSetupEvent, Hooks, InputKeyEvent, KeyAction, Registrar,
    RegistrationContext, RenderGuiPostEvent, ScreenClosingEvent, ScreenInitPostEvent, Text,
    VanillaVideoOptionsChange,
};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const DEBOUNCE_MS: u64 = 250;
pub(crate) const MOD_ID: &str = "render_distance_cycler";

pub(crate) static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
static PREVIOUS: AtomicI32 = AtomicI32::new(0);
static LAST_PRESS_MS: AtomicU64 = AtomicU64::new(0);
static NOTICE: Mutex<Option<Notice>> = Mutex::new(None);

#[derive(Default)]
struct RenderDistanceCycler;

#[mod_api::sunrise_mod]
impl Hooks for RenderDistanceCycler {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        if let Err(error) = registrar.register_config_screen(Arc::new(|_: &dyn ClientHost| true)) {
            eprintln!("[render_distance_cycler] cannot register the config screen: {error}");
        }
    }

    fn client_setup(&self, host: &mut dyn ClientSetupContext, _event: &mut ClientSetupEvent) {
        let loaded = Config::load(host.config_dir());
        if let Ok(mut slot) = CONFIG.lock() {
            *slot = Some(loaded);
        }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press {
            return;
        }
        let config = config(&*host);
        if event.key != config.key || !host.playing() {
            return;
        }
        let now = host.millis();
        let last = LAST_PRESS_MS.load(Ordering::Relaxed);
        if now.saturating_sub(last) < DEBOUNCE_MS {
            return;
        }
        let forward = match config.reverse_modifier {
            Some(bits) => event.modifiers & bits == 0,
            None => true,
        };
        let current = host.graphics_options().render_distance;
        let target = cycle::next_preset(current, &config.presets, forward);
        if target == current {
            return;
        }
        LAST_PRESS_MS.store(now, Ordering::Relaxed);
        PREVIOUS.store(current, Ordering::Relaxed);
        let applied = target.clamp(MIN_RENDER_DISTANCE, MAX_RENDER_DISTANCE);
        let mut change = VanillaVideoOptionsChange::default();
        change.render_distance = Some(applied as u8);
        host.apply_vanilla_video_options(&change);
        report_applied(host, applied);
    }

    fn render_gui_post(&self, _host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        let Ok(mut slot) = NOTICE.lock() else {
            return;
        };
        let elapsed = match slot.as_ref() {
            Some(notice) => notice.started.elapsed().as_millis() as u64,
            None => return,
        };
        let expired = slot
            .as_ref()
            .is_none_or(|notice| elapsed >= notice.duration_ms);
        if expired {
            *slot = None;
            return;
        }
        if let Some(notice) = slot.as_ref() {
            notify::draw(event.draw, notice, elapsed);
        }
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        screen::init(host, event.screen, event.widgets);
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        screen::closing(event.screen);
    }
}

pub(crate) fn config(host: &dyn ClientHost) -> Config {
    if let Ok(slot) = CONFIG.lock()
        && let Some(config) = slot.as_ref()
    {
        return config.clone();
    }
    let loaded = Config::load(host.config_dir());
    if let Ok(mut slot) = CONFIG.lock() {
        *slot = Some(loaded.clone());
    }
    loaded
}

/// The value the keystroke applied, for the notification.
pub fn report_applied(host: &mut dyn ClientHost, applied: i32) {
    let (notify, style, duration, presets) = match CONFIG.lock() {
        Ok(slot) => match slot.as_ref() {
            Some(config) => (
                config.notify,
                config.notify_style,
                config.notify_duration_ms,
                config.presets.clone(),
            ),
            None => (
                true,
                NotifyStyle::Toast,
                DEFAULT_DURATION_MS,
                DEFAULT_PRESETS.to_vec(),
            ),
        },
        Err(_) => (
            true,
            NotifyStyle::Toast,
            DEFAULT_DURATION_MS,
            DEFAULT_PRESETS.to_vec(),
        ),
    };
    if !notify {
        if let Ok(mut slot) = NOTICE.lock() {
            *slot = None;
        }
        return;
    }
    let previous = PREVIOUS.load(Ordering::Relaxed);
    if style == NotifyStyle::Chat {
        if let Ok(mut slot) = NOTICE.lock() {
            *slot = None;
        }
        let line = format!("Render distance: {applied} (was {previous})");
        if let Err(error) = host.chat_line(Text::literal(line)) {
            eprintln!("[render_distance_cycler] cannot add the chat line: {error}");
        }
        return;
    }
    let Ok(mut slot) = NOTICE.lock() else {
        return;
    };
    *slot = Some(Notice {
        value: applied,
        previous,
        tier: cycle::tier(applied, &presets),
        started: Instant::now(),
        duration_ms: duration,
        style,
    });
}
