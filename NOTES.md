# NOTES

Recon for Render Distance Cycler against Starling preview 7. Commit
`6b88e52b2be956e32007f632923a1cdabd07679b`, tag `preview-2026.12.01`. Every fact below was read from
the preview 7 source unless marked **[assumed]**.

## Project layout and the `.smod` package

A native mod is a Rust crate in a workspace the build lays out for it:

- `sunrise-mod.toml` at the package root: `id`, `name`, `version`, `api`, `side`, and a `[native]`
  table.
- The crate sources under `src/`, the entry `impl Hooks` marked `#[mod_api::sunrise_mod]`.
- `Cargo.toml` with `sunrise-mod-api` as a path dependency on `.sunrise/sdk/api/crates/sunrise-mod-api`.

The package is a zip whose root holds `sunrise-mod.toml`, `Cargo.toml` and `src/**`
(`crates/sunrise-mod-source/src/package.rs` builds the file list; `target/`, the manifest itself for a
nested copy, assets, data and page files are skipped). `crates/sunrise-mod-package/src/manifest.rs`
holds the pack and read logic.

Manifest fields used here:

| Key | Value | Why |
|---|---|---|
| `id` | `render_distance_cycler` | Must be a crate name: `tools/android_native_sdk.py` checks it against the crate-name pattern. |
| `api` | `"0.2"` | Current API major. |
| `side` | `"client"` | The mod only draws and reads client input. |
| `[native] game` | `"26.3"` | The Minecraft version the build targets. |
| `[native] sunrise` | the build commit | Pins the source the rows are checked against. |

The `mixins` pin is deliberately left out. On the Android build path
`MixinsIdentity::resolve(&bundles, None)` runs with no SDK, so it uses the patch tool's own revision
(`e59da9094f0c2fdda6c627fe9eff22dec6a906f0`, `crates/sunrise-mod-package/src/mixins_tool.rs:19`).
A `mixins` pin that differed from it would fail with `E_MIXINS_IDENTITY`.

## Lifecycle hooks

`crates/sunrise-mod-vocab/src/hooks/` holds every hook the API exposes. The ones this mod implements:

- `client_setup` (version 2): fires once per game process, on the render thread, after the first
  client load and before the title frame. Its `ClientSetupContext` exposes `config_dir()`
  (`world/phase.rs`), where the config file is written.
- `input_key` (version 2): after a window key event is handled, including repeats and consumed
  shortcuts. Listen contract, it does not swallow the event.
- `render_gui_post` (version 4): after the in-world HUD layer, before screens and toasts. Its
  `event.draw` is a `DrawContext`.
- `register`: startup registration. It registers the config screen factory with
  `Registrar::register_config_screen`; the game's Mods screen then shows a Config button for the mod.
- `screen_init_post` (version 4): the mod's own screen initialized. It mounts the editor's text
  fields and buttons when `event.screen.mod_screen == Some("render_distance_cycler")`.
- `screen_render_background` / `screen_render_foreground`: draw the editor's dim, panel, labels and
  error line around the mounted widgets.

The generated trait wraps these hook arguments in event structs: `ScreenInitPostEvent` has
`screen` and `widgets`, and `ScreenRenderBackgroundEvent` / `ScreenRenderForegroundEvent` have
`draw` and `screen`. The vocab declarations show the same arguments flat; the wrapper is what the
`#[mod_api::sunrise_mod]` expansion expects. **Verified**: the first 1.0.1 CI check failed on the
flat signatures, and the event form compiled and exported the hooks.

## Registering a key and reading key events

Two routes exist.

1. **Registered mappings** (`Registrar::register_key_mapping`, `client/key_mapping.rs`): the key shows
   on Options > Controls under the mod's name, the player can rebind it, and the choice is saved in
   `sunrise-mods.txt`. Resolved once with `ClientHost::mod_key_mapping(owner, id)`.
2. **Raw key events** (`input_key`, `client_input.rs:19`): the physical key name such as
   `key.keyboard.r`, its layout key, the scan code, the `KeyAction`, and the modifier bits.

This mod reads raw events, so the config file can name any key without a registration step.

### R and the existing bindings

`key.keyboard.r` is not a default binding in vanilla (`crates/sunrise-client-input/src/keybinds.rs`
does not map it). The only Sunrise mapping of `R` is the debug `SUNRISE_ACTIONS` `RecordSession`
entry (`crates/sunrise-client/src/debug_keys.rs`), which is off unless the AI Agent page turns it on.
Because `input_key` is a listen contract, the mod never consumes the event, so any other action bound
to `R` still runs.

## Reading and writing the render distance

The client graphics options (`ClientGraphicsOptions`, `client/types.rs`) expose `render_distance: i32`
as a read-only snapshot. There is no API call that sets it: `set_session_vsync`,
`set_session_clouds` and `set_session_view_bobbing` are the only session video writes, and none touch
the render distance.

The value lives in `Game::settings.render_distance` (`Settings.render_distance`, an `i32`, in
`crates/sunrise-client-render/src/settings.rs`). The game's own control command changes it in
`crates/sunrise-client/src/game/runtime/control.rs`:

```
"render-distance" => {
    let n: i32 = arg(1)?.parse()?;
    let max = sunrise_client::options_file::MAX_RENDER_DISTANCE;
    if !(2..=max).contains(&n) { return Err(...); }
    self.settings.render_distance = n;
    self.apply_settings();
    ...
}
```

`MAX_RENDER_DISTANCE` is 128 (`crates/sunrise-client-render/src/options_file.rs:92`); vanilla stops
at 32. `apply_settings` (`game/interface/render_settings.rs`) reconfigures streaming and the renderer
for the new distance.

This mod does the same through a mixin helper. The target is the start of `Game::tick`
(`crates/sunrise-client/src/game.rs`), which runs every tick on both the client and the integrated
server, so the helper returns at once when `game.is_logical_server()` is true. The value is clamped
to 2 to 128, the same range the control command enforces.

## Notifications and drawing

`render_gui_post` hands a `DrawContext` (`host/draw.rs`): `size`, `fill`, `fill_gradient`, `quad`,
`text`, `text_scaled`, `text_width`, `draw_gui` and more. The panel uses `fill` for the box, border,
icon and timer bar, and `text`/`text_scaled` for the two rows.

The host also offers `add_toast(ModToast)`, `chat_line(Text)` and `set_overlay_message(Text, bool)`.
All three need `&mut dyn ClientHost`, and they add game styled items (a toast slot, a chat line, the
action bar). Because the change is applied inside `Game::tick`, which has no host, and because the
notification must show the value the tick actually applied, this mod draws its own panel in
`render_gui_post` and does not use those three calls.

Deviations from the design, all recorded here:

- **`toast`**: drawn exactly as specified (104 x 29 panel, notched corners, concentric tier icon,
  timer bar, fade in the last 150 ms), from the API's `fill`/`text`/`text_scaled` primitives rather
  than a sprite. There is no custom font, so the game's default font is used, scaled 1.5x for the
  value.
- **`hud`**: the same two text rows, centred near the top, no panel and no icon.
- **`chat`**: one centred line, `Render distance: <value> (was <previous>)`. This is drawn in the HUD
  rather than pushing a line into the chat log, because `chat_line` needs `&mut dyn ClientHost` and
  the mod has only the read-only host at draw time.
- **Styles it cannot draw**: none. All three styles are implemented.

The timer uses the standard library `Instant` because the helper (inside `Game::tick`) has no host
clock; `render_gui_post` reads it back to compute the elapsed time.

## Config storage

`Host::config_dir()` is the game's shared `config/` folder beside `options.txt`. The mod writes
`render-distance-cycler.txt` there on first launch. Parsing is a small hand written `key = value`
reader with `#` comments, kept free of third party crates so nothing needs vendoring.

The in-game editor is the Mods screen's Config button: `register_config_screen` marks the mod as
having its own screen, and `screen_init_post` mounts a text field per string option, a toggle button
for `notify`, a cycling button for `notify_style`, and Save/Cancel. Save validates with the same
rules as the file parser, writes the file, updates the live config and closes back to the Mods
screen. The file stays the source of truth across launches; the editor is a front end for it.

## Toolchain and the build

- Rust is pinned in `tools/ci/rust-version` (1.99.1). The crate uses edition 2024.
- The mod builds through `starling-client/mod-builds`. Pushing the tag makes this repo run
  `cargo check` and `cargo test` against the pinned Starling source (via a `.sunrise/sdk/api`
  symlink), zip the `.smod`, and submit it to the compile service at
  `https://starling-compile.starling-client.workers.dev/v2/mod?build=<commit>&abi=arm64-v8a`. The
  service builds it against the prebuilt, staged game for that commit with the patch tool.
- The only crate dependency is `sunrise-mod-api`. The service only allows plain version specs from
  the game's own lock or the API crate, so no other crates are used.

## Assumptions

- The mixin helper can read `game.settings` and call `game.apply_settings()` and
  `game.is_logical_server()`. These are a private field and `pub(super)` methods of sibling modules;
  a helper inlined into the `sunrise_client::game` copy sees them. **Verified**: the compile service
  built the package against preview 7 (`state: done`), and the resulting library exports the patched
  `Game::tick` copy.
- **[assumed]** The mod crate's statics are one instance shared by the hooks and the helper. The
  helper and both crates link into one library, so a `Mutex`/`AtomicI32` in the crate root is the
  same memory in both. The built library's symbols confirm the hooks and the helper call into the one
  `render_distance_cycler` crate; only a device run can confirm the runtime behavior.
- `InputKeyEvent` carries `modifiers`. The API docs and example show `key` and `action`; `modifiers`
  is named in the hook declaration (`client_input.rs`). **Verified**: the crate compiled against the
  generated event.
- The new mixin targets exist and are mixable. `Game::render` and `Game::options::options_mouse`
  are cross-platform game-crate methods, unlike the Android-only `native_game_for` and
  `native_game_act` that the service rejected with `E_MIXIN_NOT_REPLACEABLE`. **Verified by source**;
  the compile-service build is the check.

## Build outcome

Tag `v1.0.0` ran `.github/workflows/build.yml` green: check, clippy (`-D warnings`), tests, package,
submit, poll, upload and release. The compile service answered `state: done` for
`render_distance_cycler` 1.0.0, ABI `arm64-v8a`, build `6b88e52b2be956e32007f632923a1cdabd07679b`,
library `librender_distance_cycler.so` (138176 bytes), identity
`... 1.99.1 ... none unwind`.

Packaging is deterministic (fixed mtimes, sorted file list, `zip -X`). The final package is
`render-distance-cycler-1.0.0.smod` (7703 bytes, SHA-256
`769e4aa161b8cec566e0c43a37c660dc0ff59b0441af20eb8b996a814557ca81`). Its answer sits in the mod-builds
release `mods-6b88e52b2be956e32007f632923a1cdabd07679b` as
`769e4aa161b8cec566e0c43a37c660dc.arm64-v8a.json` and `.so`. The library SHA-256 is
`46c4f923ba4c14171a38571cc31e7f2f8b4b2460f777e3dc5aa75cfa818f1e89`, the same as the first
(non-deterministic) package, so the packaging change did not alter the mod.

The tag run was the first run on that ref, so it could only save a cache. Run 47561748939, the first
dispatch on `master`, found none under that ref and saved one. Run 47562362469, the second dispatch
on `master`, restored it and logged `Cache hit for:
v0-rust-render-distance-cycler-6b88e52b2be956e32007f632923a1cdabd07679b-Linux-x64-33033577-c76386cc`,
`Cache restored successfully`, and `Restored from cache key
"v0-rust-render-distance-cycler-...-c76386cc" full match: true.` It rebuilt the same job hash and the
service answered from the existing result.

This NOTES text is after the tag, so the tagged source has the earlier text; the build result above
is the outcome.

## 1.0.1 outcome

Version 1.0.1 adds the in-game Config screen after feedback that the Mods section had no config
button. The Mods screen shows Config when a mod registered a config screen factory
(`Registrar::register_config_screen`) or has settings. This mod has neither built-in settings (the
setting kinds are toggle, choice, range and color, with no text fields) nor a file-only editor that
the Mods screen can open, so the factory prepares a draft and returns `true`; the game then opens the
mod screen (`game/interface/options.rs`, `Event::ModConfigScreen`). `screen_init_post` mounts four
text fields and two buttons, the render hooks draw the panel, and Save validates, writes the file,
updates the live config and closes.

Run 47571934962 is green: check, clippy (`-D warnings`), tests, package, submit, poll, upload and
release. The compile service answered `state: done` for `render_distance_cycler` 1.0.1, ABI
`arm64-v8a`, build `6b88e52b2be956e32007f632923a1cdabd07679b`, library `librender_distance_cycler.so`
(180056 bytes), identity `... 1.99.1 ... none unwind`.

The package is `render-distance-cycler-1.0.1.smod` (11116 bytes, SHA-256
`9148a38bc6e4a81f923ee12476ac4885643c6b1f8416199cc0b1b9bf36c2ff6c`), attached to release `v1.0.1`.
Its answer sits in the mod-builds release `mods-6b88e52b2be956e32007f632923a1cdabd07679b` as
`9148a38bc6e4a81f923ee12476ac4885.arm64-v8a.json` and `.so`. The library SHA-256 is
`1298c9150a27d0594fc2d3e22d4dde1cd3f63312e3a744098c763bbc8c44bb04`. The library is ELF64 AArch64
DYN; its symbols include `register`, `screen_init_post`, `screen_render_background`,
`screen_render_foreground`, `client_setup`, `input_key`, `render_gui_post`, and the patched
`Game::tick`, and its strings include the editor labels. The config screen is in the built library;
runtime behavior on a device is still untested.

## 1.1.0: the Android Config button

The Android Mods page is Starling's `Page::NativeGame` (`options_ui/starling.rs`): a switch per mod
and a side button only when the mod registers settings. It never shows the upstream `Page::Mods`
Config button for a mod whose only config is a custom screen, and `Page::Mods` has no route in on
Android. Registering a dummy setting would add a Settings button, but `Page::NativeMod` shows only
settings, so the custom screen would still be unreachable.

The render crate's `native_game_page_rows` is below the game crate and not marked
`#[sunrise_mod_api_macros::replaceable]`, so it cannot be mixed in directly. The first attempt
targeted `native_game_for` and `native_game_act` in the game crate, but both are
`#[cfg(target_os = "android")]` and the service's function index has no replacement slot for them
(`E_MIXIN_NOT_REPLACEABLE`). The working route uses cross-platform game-crate functions:

- `Game::render` (`sunrise_client::game::Game<'_>::render`) runs every frame, including menus. A
  `HEAD` mixin adds `("Config", NativeGameAct::BuildServer)` to `game.settings.mods.native_game`
  while `game.ui.options.stack.last()` is `Page::NativeGame`. `BuildServer` is handled by the game
  but never put on this page's buttons by the preview 7 source, so it is free for this use. The
  same helper consumes the pending request and opens the config screen through
  `create_config_screen(&*game, "render_distance_cycler")` and `mod_screen_open`, setting
  `native_mod_screen_parent` the way `Event::ModConfigScreen` does.
- `Game::options::options_mouse` (`sunrise_client::game::options::Game<'_>::options_mouse`) handles
  the click. A `MODIFY_ARG` mixin on its second `self.handle_option_events` call (`require = 2`,
  `ordinal = 1`, `argument = 0`) filters `Event::NativeGame(NativeGameAct::BuildServer)` from the
  event vector and sets the mod's `CONFIG_REQUESTED` flag. The original handler still runs for every
  other event, and the next `Game::render` opens the config screen.

`handle_option_events` itself is not body-hookable: `WRAP_OPERATION` is refused with
`E_UNSUPPORTED_MACRO` because its body uses `log::warn!`, and a cancellable `HEAD` helper returning
`ControlFlow<Result<()>>` compiles only with `Break(Ok(()))`; the tool's generated code rejects
`Continue(Ok(()))` with `E0308`. Filtering the argument in `options_mouse` avoids both. Both helpers
reach the private `ui`, `settings.mods` and `native_mod_screen_parent` fields because they are
inlined into the `game` module or its child.

The desktop `Options > Mods > ... > Config` button is unchanged. The rejected 1.0.2 F8 approach and
its release/tag were removed; 1.1.0 is the config-button build. Run 47587970712 is green: check,
clippy (`-D warnings`), tests, package, submit, poll, upload and release. The compile service
answered `state: done` for `render_distance_cycler` 1.1.0, ABI `arm64-v8a`, build
`6b88e52b2be956e32007f632923a1cdabd07679b`, job `cb81ceeff2704b1218b0e01b79545b4e.arm64-v8a`,
library `librender_distance_cycler.so` (2702160 bytes, SHA-256
`1620ad27a125b5ef298ee6cf948ae119495faf34430c66e3022f2908269f65e4`), identity
`... 1.99.1 a5da27fc... none unwind`. The package is `render-distance-cycler-1.1.0.smod` (12285
bytes, SHA-256 `cb81ceeff2704b1218b0e01b79545b4e61bbb4f346b437a1021c1f9c6bbf967a`), attached to
release `v1.1.0`. Runtime behavior on a device is still untested.

## Optional extras

Five optional extras are skipped, each for the reason it gives; the config screen is implemented:

- **Hold-to-peek**: needs a second key held across frames and a "return to previous" on release; the
  raw `input_key` hook gives press and release, but there is no reliable per-frame "still held" for an
  unregistered key, so it was skipped. Registered mappings could do it, but that changes the config
  model beyond the task's option table.
- **Direct keys**: one binding per preset would need a registration and a bind UI per preset; skipped
  to keep the config to the listed options.
- **Frame-time guard**: the host exposes no stable average frame time to a client mod hook; skipped.
- **Restore on exit**: the game keeps no "mod unloaded" callback for a client mod that would fire
  before the settings are saved; skipped.
- **Config screen** (implemented, without hot reload): the desktop Mods screen's Config button and
  the Android Mods page's Config button open an editor for all six options. Save applies them at
  once. Hot reload of an external file edit is still not included; the file is read at
  `client_setup` and by the editor.
- **Last-used preset remembered**: skipped; the current distance is read from the live settings each
  press, which already tracks manual changes, so persistence was not needed.
