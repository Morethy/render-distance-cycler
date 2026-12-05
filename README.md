# Render Distance Cycler

A client mod for Starling that cycles the render distance through configurable presets from one key.

## What it does

Press `R` in game to step through the presets in order (default `8` then `2` then `120`, wrapping).
Hold `Shift` to step backward. Press `F8` to open the settings editor. A press is ignored when the same key fired less than 250 ms ago, and
while a text field, chat or a menu screen has input. A small panel confirms the new distance.

When the current render distance is not one of the presets (for example, the player set 12 by hand),
the next press goes to the first preset.

## Install

1. Build or download `render-distance-cycler-1.0.2.smod` from the releases page.
2. Drop it in the game's `sunrise-mods` folder.
3. Start the game. A `render-distance-cycler.txt` config file appears in the game's `config` folder.

## Config

`config/render-distance-cycler.txt`, written on first launch with a comment above each option.
Restart the game after editing the file, or use the in-game editor.

**Options > Mods > Render Distance Cycler > Config** opens an editor for all six options on desktop.
On Android the Mods page is Starling's native list: it shows a switch per mod and only offers
Settings for mods that register settings, so a custom Config screen has no button there. Press
**F8** in a world to open the editor on either platform. **Save** writes the file and applies the
new values at once; **Cancel** or Escape leaves the file alone.

| Option | Default | Meaning |
|---|---|---|
| `presets` | `[8, 2, 120]` | Distances the key cycles through, in order. Two or more, distinct, each 2 to 128. |
| `key` | `"R"` | Trigger key. A single letter or digit, or a full name such as `key.keyboard.j`. |
| `reverse_modifier` | `"Shift"` | Held with `key` to step backward. `""` disables reverse. |
| `notify` | `true` | Show the notification after each change. |
| `notify_style` | `"toast"` | `toast`, `hud` or `chat`. |
| `notify_duration_ms` | `2000` | How long the notification stays visible. |

An invalid value falls back to its default and logs one warning naming the option. A preset list that
is too short, has duplicates, or holds an out of range entry falls back to `[8, 2, 120]`. A bad file
never crashes the mod.

## How it works

The mod API has no call that changes a client's render distance, so the mod changes the game's own
setting from a native mixin. It hooks the start of `Game::tick`, and when a press is waiting it sets
`settings.render_distance` and runs `apply_settings`, the same path the game's own `render-distance`
control command uses. The value is clamped to 2 to 128, Sunrise's cap (vanilla stops at 32; the
server protocol's view distance tops out at 127).

The key and drawing side lives in the normal mod hooks: `input_key` reads the press, and
`render_gui_post` draws the panel. See `src/mixins/apply.rs` for the mixin helper and `src/lib.rs`
for the hooks.

## Layout

| Path | What it holds |
|---|---|
| `sunrise-mod.toml` | Manifest: id, version, pins, and the one mixin row. |
| `Cargo.toml` | Crate manifest. Its only dependency is the mod API. |
| `src/lib.rs` | Hooks, shared state, and the helper's entry points. |
| `src/cycle.rs` | The pure preset cycle and the notification tier. |
| `src/config.rs` | Config parsing, defaults and validation. |
| `src/notify.rs` | The toast, HUD and chat notification drawing. |
| `src/screen.rs` | The in-game Config screen: fields, buttons and drawing. |
| `src/mixins/apply.rs` | The mixin helper that applies a waiting distance. |
| `NOTES.md` | Recon: what the build path, API and limits are, verified against the preview 7 source. |

## Build

Nothing is built on the developer machine. Pushing a tag runs `.github/workflows/build.yml`, which
checks and tests the crate against the pinned Starling source, packages the `.smod`, submits it to the
compile service, and attaches the result to a release.
