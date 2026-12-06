use crate::config::NotifyStyle;
use mod_api::DrawContext;
use std::time::Instant;

const PANEL: u32 = 0xF5_14_15_17;
const BORDER: u32 = 0xFF_34373D;
const PRIMARY: u32 = 0xFF_F4F5F7;
const MUTED: u32 = 0xFF_A0A4AC;
const ACCENT: u32 = 0xFF_86E08A;
const UNLIT: u32 = 0xFF_62676F;

const PANEL_W: f32 = 104.0;
const PANEL_H: f32 = 29.0;
const MARGIN: f32 = 10.0;
const TEXT_X: f32 = 28.0;
const BAR_Y: f32 = 25.0;
const BAR_MAX_W: f32 = 72.0;
const FADE_MS: f32 = 150.0;

pub struct Notice {
    pub value: i32,
    pub previous: i32,
    pub tier: i32,
    pub started: Instant,
    pub duration_ms: u64,
    pub style: NotifyStyle,
}

pub fn draw(draw: &mut dyn DrawContext, notice: &Notice, elapsed_ms: u64) {
    let remaining = notice.duration_ms.saturating_sub(elapsed_ms);
    let alpha = if (remaining as f32) < FADE_MS {
        remaining as f32 / FADE_MS
    } else {
        1.0
    };
    match notice.style {
        NotifyStyle::Toast => toast(draw, notice, alpha, elapsed_ms),
        NotifyStyle::Hud => hud(draw, notice, alpha, elapsed_ms),
        NotifyStyle::Chat => {}
    }
}

fn toast(draw: &mut dyn DrawContext, notice: &Notice, alpha: f32, elapsed_ms: u64) {
    let size = draw.size();
    let x = (size[0] - PANEL_W - MARGIN).max(0.0);
    let y = MARGIN;
    panel(draw, x, y, alpha);
    icon(draw, x, y, notice.tier, alpha);
    draw.text(
        "Render distance",
        [x + TEXT_X, y + 4.0],
        shade(MUTED, alpha),
        false,
    );
    let previous_value = notice.previous;
    let previous = format!("was {previous_value}");
    let width = draw.text_width(&previous);
    draw.text(
        &previous,
        [x + 100.0 - width, y + 4.0],
        shade(MUTED, alpha),
        false,
    );
    value_row(draw, notice, x + TEXT_X, y + 13.0, alpha);
    let fraction = 1.0 - (elapsed_ms as f32 / notice.duration_ms as f32).clamp(0.0, 1.0);
    let bar_width = BAR_MAX_W * fraction;
    if bar_width > 0.0 {
        draw.fill(
            [x + TEXT_X, y + BAR_Y, bar_width, 1.0],
            shade(ACCENT, alpha),
        );
    }
}

fn hud(draw: &mut dyn DrawContext, notice: &Notice, alpha: f32, elapsed_ms: u64) {
    let size = draw.size();
    let label = "Render distance";
    let previous_value = notice.previous;
    let previous = format!("was {previous_value}");
    let width = (draw.text_width(label) + 8.0 + draw.text_width(&previous)).max(120.0) + 20.0;
    let x = (size[0] - width) / 2.0;
    let y = (size[1] - 68.0 - PANEL_H / 2.0).max(MARGIN);
    panel_sized(draw, x, y, width, alpha);
    draw.text(label, [x + 10.0, y + 4.0], shade(MUTED, alpha), false);
    let prev_width = draw.text_width(&previous);
    draw.text(
        &previous,
        [x + width - 10.0 - prev_width, y + 4.0],
        shade(MUTED, alpha),
        false,
    );
    value_row(draw, notice, x + 10.0, y + 13.0, alpha);
    let fraction = 1.0 - (elapsed_ms as f32 / notice.duration_ms as f32).clamp(0.0, 1.0);
    let bar_width = (width - 20.0) * fraction;
    if bar_width > 0.0 {
        draw.fill([x + 10.0, y + BAR_Y, bar_width, 1.0], shade(ACCENT, alpha));
    }
}

fn value_row(draw: &mut dyn DrawContext, notice: &Notice, x: f32, y: f32, alpha: f32) {
    let value = notice.value.to_string();
    draw.text_scaled(&value, [x, y], 1.5, shade(PRIMARY, alpha), false);
    let value_width = draw.text_width(&value) * 1.5;
    draw.text(
        "chunks",
        [x + value_width + 3.0, y + 4.0],
        shade(MUTED, alpha),
        false,
    );
}

fn panel(draw: &mut dyn DrawContext, x: f32, y: f32, alpha: f32) {
    panel_sized(draw, x, y, PANEL_W, alpha);
}

fn panel_sized(draw: &mut dyn DrawContext, x: f32, y: f32, width: f32, alpha: f32) {
    let fill = shade(PANEL, alpha);
    draw.fill([x + 1.0, y, width - 2.0, PANEL_H], fill);
    draw.fill([x, y + 1.0, width, PANEL_H - 2.0], fill);
    let border = shade(BORDER, alpha);
    draw.fill([x + 1.0, y, width - 2.0, 1.0], border);
    draw.fill([x + 1.0, y + PANEL_H - 1.0, width - 2.0, 1.0], border);
    draw.fill([x, y + 1.0, 1.0, PANEL_H - 2.0], border);
    draw.fill([x + width - 1.0, y + 1.0, 1.0, PANEL_H - 2.0], border);
}

fn icon(draw: &mut dyn DrawContext, x: f32, y: f32, tier: i32, alpha: f32) {
    let cx = x + 13.5;
    let cy = y + 14.5;
    let lit = shade(ACCENT, alpha);
    let unlit = shade(UNLIT, alpha);
    square(draw, cx, cy, 15.0, if tier >= 3 { lit } else { unlit });
    square(draw, cx, cy, 9.0, if tier >= 2 { lit } else { unlit });
    draw.fill(
        [cx - 1.5, cy - 1.5, 3.0, 3.0],
        if tier >= 1 { lit } else { unlit },
    );
}

fn square(draw: &mut dyn DrawContext, cx: f32, cy: f32, size: f32, argb: u32) {
    let x = cx - size / 2.0;
    let y = cy - size / 2.0;
    draw.fill([x, y, size, 1.0], argb);
    draw.fill([x, y + size - 1.0, size, 1.0], argb);
    draw.fill([x, y, 1.0, size], argb);
    draw.fill([x + size - 1.0, y, 1.0, size], argb);
}

fn shade(argb: u32, alpha: f32) -> u32 {
    let base = (argb >> 24) & 0xFF;
    let scaled = (base as f32 * alpha).round().clamp(0.0, 255.0) as u32;
    (scaled << 24) | (argb & 0x00FF_FFFF)
}
