# Render Distance Cycler

A client mod for Starling that cycles the render distance through configurable presets from one key.

## What it does

Press `R` in game to step through the presets in order (default `8` then `2` then `120`, wrapping).
Hold `Shift` to step backward. A press is ignored when the same key fired less than 250 ms ago, and
while a text field, chat or a menu screen has input. The new distance is applied at once, written to
`options.txt`, and a small panel confirms it.

When the current render distance is not one of the presets (for example, the player set 12 by hand),
the next press goes to the first preset.

## Install

1. Download `render-distance-cycler-1.2.0.smod` from the releases page.
2. Drop it in the game's `sunrise-mods` folder.
3. Start the game. A `render-distance-cycler.txt` config file appears in the game's `config` folder.

## Config

`config/render-distance-cycler.txt`, written on first launch with a comment above each option.
Restart the game after editing the file, or use the in-game editor.

**Options > Mods > Render Distance Cycler > Config** opens an editor for all six options. The Mods
page shows Config because the mod registers its own screen with `Registrar::register_config_screen`.
**Save** writes the file and updates the live values at once; **Cancel** or Escape leaves the file
alone.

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

Starling 26.3 exposes the vanilla video options as a typed write:
`ClientHost::apply_vanilla_video_options(&VanillaVideoOptionsChange { render_distance: ... })`. The
`input_key` hook calls it, so the mod needs no native mixins. The API validates and clamps the value,
applies live renderer effects, and persists it to `options.txt`. The configured presets allow 2 to
128, Starling's extended render cap; without extended render overrides the game clamps to 32.

The key and drawing side lives in the normal mod hooks: `input_key` reads the press, and
`render_gui_post` draws the panel. See `src/lib.rs` for the hooks.

## Layout

| Path | What it holds |
|---|---|
| `sunrise-mod.toml` | Manifest: id, version, and the pinned Starling build. |
| `Cargo.toml` | Crate manifest. Its only dependency is the mod API. |
| `src/lib.rs` | Hooks, shared state, and the render-distance write. |
| `src/cycle.rs` | The pure preset cycle and the notification tier. |
| `src/config.rs` | Config parsing, defaults and validation. |
| `src/notify.rs` | The toast, HUD and chat notification drawing. |
| `src/screen.rs` | The in-game Config screen: fields, buttons and drawing. |
| `NOTES.md` | Recon: what the build path, API and limits are, verified against the pinned source. |

## Build

Nothing is built on the developer machine. Pushing a tag runs `.github/workflows/build.yml`, which
checks and tests the crate against the pinned Starling source, packages the `.smod`, submits it to the
compile service, and attaches the result to a release.
