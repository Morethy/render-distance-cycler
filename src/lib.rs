mod config;
mod cycle;
mod notify;
mod screen;

use crate::config::{Config, NotifyStyle, DEFAULT_DURATION_MS, DEFAULT_PRESETS};
use crate::notify::Notice;
use mod_api::{
    ClientHost, ClientSetupContext, ClientSetupEvent, Hooks, InputKeyEvent, KeyAction, Registrar,
    RegistrationContext, RenderGuiPostEvent, ScreenInitPostEvent, ScreenRenderBackgroundEvent,
    ScreenRenderForegroundEvent,
};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

const DEBOUNCE_MS: u64 = 250;
pub(crate) const MOD_ID: &str = "render_distance_cycler";

static CONFIG_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn request_config() {
    CONFIG_REQUESTED.store(true, Ordering::Relaxed);
}

pub fn take_config_request() -> bool {
    CONFIG_REQUESTED.swap(false, Ordering::Relaxed)
}

pub(crate) static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
static PENDING: Mutex<Option<i32>> = Mutex::new(None);
static PREVIOUS: AtomicI32 = AtomicI32::new(0);
static LAST_PRESS_MS: AtomicU64 = AtomicU64::new(0);
static NOTICE: Mutex<Option<Notice>> = Mutex::new(None);

#[derive(Default)]
struct RenderDistanceCycler;

#[mod_api::sunrise_mod]
impl Hooks for RenderDistanceCycler {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        let factory = std::sync::Arc::new(|host: &dyn ClientHost| {
            screen::open(host);
            true
        });
        if let Err(error) = registrar.register_config_screen(factory) {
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
        if let Ok(mut slot) = PENDING.lock() {
            *slot = Some(target);
        }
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

    fn screen_init_post(&self, _host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        screen::init(event.screen, event.widgets);
    }

    fn screen_render_background(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenRenderBackgroundEvent<'_>,
    ) {
        screen::background(event.draw, event.screen);
    }

    fn screen_render_foreground(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenRenderForegroundEvent<'_>,
    ) {
        screen::foreground(event.draw, event.screen);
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

/// The render distance the game tick should apply, if a press is waiting. Called from the mixin helper.
pub fn take_pending() -> Option<i32> {
    PENDING.lock().ok().and_then(|mut slot| slot.take())
}

/// The value the game tick applied, for the notification. Called from the mixin helper.
pub fn report_applied(applied: i32) {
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
    let Ok(mut slot) = NOTICE.lock() else {
        return;
    };
    if !notify {
        *slot = None;
        return;
    }
    *slot = Some(Notice {
        value: applied,
        previous: PREVIOUS.load(Ordering::Relaxed),
        tier: cycle::tier(applied, &presets),
        started: Instant::now(),
        duration_ms: duration,
        style,
    });
}
