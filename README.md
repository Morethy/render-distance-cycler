# Render Distance Cycler

A client mod for Starling that cycles the render distance through configurable presets from one key.

## What it does

Press `R` in game to step through the presets in order (default `8` then `2` then `120`, wrapping).
Hold `Shift` to step backward. A press is ignored when the same key fired less than 250 ms ago, and
while a text field, chat or a menu screen has input. The new distance is applied at once, written to
`options.txt`, and a small panel confirms it.

When the current render distance is not one of the presets (for example, the player set 12 by hand),
the next press goes to the first preset.

The Options screen has a Config button in its top-left corner, and the Mods page opens inside
Options. It opens a centered settings window for presets, the shortcut, and notifications.

## Install

1. Download `render-distance-cycler-1.5.0.smod` from the releases page.
2. Drop it in the game's `sunrise-mods` folder.
3. Start the game. A `render-distance-cycler.txt` config file appears in the game's `config` folder.
4. Open Options, then the Mods page, and press Config to edit the settings in game.

## Config screen

The editor is a centered 1000 by 600 window in a 1280 by 720 virtual canvas. It scales to fit the
window and stays centered on wide and narrow screens. The game behind it is blurred and dimmed.

### Presets

Each chip shows one preset. Drag a chip to reorder it; the insertion marker shows where it will land.
Each chip has a remove button in its top-right corner. Up to five chips are visible at once. Use the
scroll arrows or the mouse wheel over the row to reach the rest. The chip matching the current render
distance is highlighted with a soft green fill and a check mark.

Click `+`, type a value, then press Enter or Add. Values must be whole numbers from 2 to 128.
Presets must be distinct and there must be at least two.

### Shortcut

Click the cycle key field and press any non-modifier key. Escape cancels capture.

The reverse modifier row sets which held modifier reverses the cycle: None, Shift, Control, Alt or
Super.

### Notifications

Use the toggle to turn notifications on or off. The three style buttons select Toast, HUD or Chat.
Toast draws a panel in the top right and HUD draws a panel near the bottom center. The duration field
and slider control how long those two stay visible. Chat adds the change as a line in the chat feed
and its history. The style and duration controls are disabled while notifications are off.

### Saving

Use Reset to restore the shipped defaults in the draft. Use Save changes to validate and write the
file. The close button closes the window without saving. Escape clears focus, then closes the window
when no field has focus. The footer shows whether the draft is saved, changed, or invalid.

Tab moves from the cycle key field to the duration field when notifications are on.

## Config file

`config/render-distance-cycler.txt` is written on first launch with a comment above each option. The
in-game screen is the supported editor. The file remains a plain text fallback and is read at startup.

| Option | Default | Meaning |
|---|---|---|
| `presets` | `[8, 2, 120]` | Distances the key cycles through, in order. Two or more, distinct, each 2 to 128. |
| `key` | `"R"` | Trigger key. A single letter or digit, or a full name such as `key.keyboard.j`. |
| `reverse_modifier` | `"Shift"` | Held with `key` to step backward. `""` disables reverse. |
| `notify` | `true` | Show the notification after each change. |
| `notify_style` | `"toast"` | `toast`, `hud` or `chat`. |
| `notify_duration_ms` | `2000` | How long the toast or HUD notice stays visible. |

An invalid value falls back to its default and logs one warning naming the option. A preset list that
is too short, has duplicates, or holds an out of range entry falls back to `[8, 2, 120]`. A bad file
never crashes the mod.

## How it works

Starling 26.3 exposes the vanilla video options as a typed write:
`ClientHost::apply_vanilla_video_options(&VanillaVideoOptionsChange { render_distance: ... })`. The
`input_key` hook calls it, so the mod needs no native mixins. The API validates and clamps the value,
applies live renderer effects, and persists it to `options.txt`. The configured presets allow 2 to
128, Starling's extended render cap; without extended render overrides the game clamps to 32.

The settings screen is a custom `ScreenWidget`. It registers a config screen factory in `register`,
mounts a Config `Button` in `screen_init_post` on the Options screen, opens the mod screen through
`mod_screen_open_child`, mounts the widget when the mod screen is open, and drops the draft state in
`screen_closing`. The key and drawing side uses `input_key` and `render_gui_post`. See `src/lib.rs`
and `src/screen.rs`.

## Layout

| Path | What it holds |
|---|---|
| `sunrise-mod.toml` | Manifest: id, version, and the pinned Starling build. |
| `Cargo.toml` | Crate manifest. Its only dependency is the mod API. |
| `src/lib.rs` | Hooks, shared state, and the render-distance write. |
| `src/cycle.rs` | The pure preset cycle and the notification tier. |
| `src/config.rs` | Config parsing, defaults and validation. |
| `src/notify.rs` | The toast, HUD and chat notification drawing. |
| `src/screen.rs` | The in-game settings screen. |
| `NOTES.md` | Recon: what the build path, API and limits are, verified against the pinned source. |

## Build

Nothing is built on the developer machine. Pushing a tag runs `.github/workflows/build.yml`, which
checks and tests the crate against the pinned Starling source, packages the `.smod`, submits it to the
compile service, and attaches the result to a release.
