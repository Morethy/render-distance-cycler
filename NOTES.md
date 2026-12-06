# NOTES

Recon for Render Distance Cycler against Starling preview `2026.12.05`, commit
`7a34d592d5da792abe8a003eaab564f2711a83fb`. Facts below were read from that source unless marked
**[assumed]**.

## Project layout and the `.smod` package

A native mod is a Rust crate laid out by the build:

- `sunrise-mod.toml` at the package root: `id`, `name`, `version`, `api`, `side`, and `[native]`.
- Sources under `src/`, with the entry `impl Hooks` marked `#[mod_api::sunrise_mod]`.
- `Cargo.toml` with `sunrise-mod-api` as a path dependency on
  `.sunrise/sdk/api/crates/sunrise-mod-api`.

The package is a zip whose root holds `sunrise-mod.toml`, `Cargo.toml` and `src/**`. The compile
service builds it against the staged game for the pinned build.

Manifest fields used here:

| Key | Value | Why |
|---|---|---|
| `id` | `render_distance_cycler` | Must be a crate name. |
| `api` | `"0.2"` | Current API major. |
| `side` | `"client"` | The mod only reads client input and draws. |
| `[native] game` | `"26.3"` | Minecraft version. |
| `[native] sunrise` | `7a34d592...` | Pins the source the package is checked against. |

This version has no `[[native.mixin]]`, `[[native.bridge]]` or `[[native.module]]` rows.

## The split game crate

The new source splits gameplay into `sunrise-gameplay-common`, `sunrise-gameplay` and
`sunrise-client-gameplay`. In a split SDK the game crate is `sunrise-client-gameplay`, with crate
key `sunrise_client_gameplay` (`crates/sunrise-mod-api-gen/src/gameplay.rs`). Old targets such as
`sunrise_client::game::Game<'_>::tick` are no longer the right path, and `CommonGame::tick` sits
below the game crate without a replacement marker. This version avoids that problem by using the
new API instead of mixins.

## Lifecycle hooks

- `client_setup`: fires once per process with a `ClientSetupContext`; `config_dir()` names the
  shared `config/` folder. Loads the config file.
- `input_key`: after a window key event, including repeats and consumed shortcuts. It does not
  swallow the event. `InputKeyEvent` exposes `key`, `layout_key`, `raw_code`, `action` and
  `modifiers`.
- `render_gui_post`: after the in-world HUD layer. `event.draw` is a `DrawContext`.
- `register`: startup registration. Registers the config screen factory with
  `Registrar::register_config_screen`.
- `screen_init_post`: mounts the editor widgets when `event.screen.mod_screen == Some(MOD_ID)`.
- `screen_render_background` / `screen_render_foreground`: draw the editor's dim, panel, labels and
  error around the mounted widgets.

The generated trait takes event structs even though the vocab declarations show flat arguments.
This was verified in the 1.0.1 build.

## Reading and writing the render distance

`ClientGraphicsOptions` still exposes `render_distance: i32` as a read-only snapshot.
`ClientHost::graphics_options().render_distance` reads the live value.

The 2026.12.05 API adds `ClientOptionsClientHost::apply_vanilla_video_options`, which writes
persistent vanilla video options through validation, live effects and `options.txt` persistence:

```rust
let mut change = VanillaVideoOptionsChange::default();
change.render_distance = Some(target as u8);
host.apply_vanilla_video_options(&change);
```

`VanillaVideoOptionsChange` is `#[non_exhaustive]`, so it must be built with `Default` and then
mutated. A struct literal fails with `E0639` even when it spells `..Default::default()`; that was
the first 1.2.0 compile-service error.

The game clamps to `2..=128` when extended render overrides are active, otherwise to `2..=32`
(`game/native_hooks/client_options_client.rs`). The mod's config accepts 2 to 128, matching
Starling's extended cap. The value is persisted by the API, unlike the old mixin path, which only
called `apply_settings`.

## Config screen

`Registrar::register_config_screen` marks the mod as having its own screen. The Mods page builds each
row with `own_screen: mod_api::__private::has_config_screen(&row.id)`
(`game/native_hooks/mod_client.rs`). The Config action then emits `Event::ModConfigScreen(i)`, and
the game calls `create_config_screen` and `mod_screen_open_child` itself
(`game/interface/options.rs`). No game-crate mixin is needed for the button or the screen
transition.

The old 1.1.0 Android workaround is removed. That workaround added a Config button on
`Page::NativeGame` with a `HEAD` on `Game::render` and filtered `NativeGameAct::BuildServer` in
`options_mouse`. The new Mods page gives the mod's own screen a Config button directly, so the
mixins, `CONFIG_REQUESTED`, `request_config`, `take_config_request` and the pending-distance state
are gone.

The editor mounts six fields and Save/Cancel in `screen_init_post`, validates with the same rules as
the file parser, writes the file, updates `CONFIG`, and closes. `ButtonState.label` was renamed to
`ButtonState.message` in this build; the old field name no longer compiles.

## Notifications and drawing

`render_gui_post` hands a `DrawContext` with `size`, `fill`, `text`, `text_scaled`, `text_width` and
related primitives. The panel uses `fill` for the box, border, icon and timer bar, and
`text`/`text_scaled` for the rows.

The host also offers `add_toast`, `chat_line` and `set_overlay_message`, but those need
`&mut dyn ClientHost`. The notice is drawn from `render_gui_post`, so the mod keeps its own panel.
The timer uses `std::time::Instant`.

## Config storage

`Host::config_dir()` is the game's shared `config/` folder beside `options.txt`. The mod writes
`render-distance-cycler.txt` there on first launch. Parsing is a small hand written `key = value`
reader with `#` comments. The in-game editor is the Mods page's Config screen.

## Toolchain and the build

- Rust is pinned by `tools/ci/rust-version` (1.99.1); edition 2024.
- The workflow checks out Starling at the pinned commit, symlinks `.sunrise/sdk/api` to it, runs
  `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`, then
  packages and submits the `.smod` to
  `https://starling-compile.starling-client.workers.dev/v2/mod?build=<commit>&abi=arm64-v8a`.
- The only crate dependency is `sunrise-mod-api`.
- The local developer machine does not compile or test the mod. A direct compile-service submission
  preflighted the source; the tagged GitHub Actions run then built and published the release.

## 1.2.0 build outcome

Tag `v1.2.0` points to `30eec7e`. GitHub Actions run `47597426784` is green: check, clippy
(`-D warnings`), tests, package, submit, poll, upload and release.

- Version: `1.2.0`
- Build: `7a34d592d5da792abe8a003eaab564f2711a83fb`
- ABI: `arm64-v8a`
- State: `done`
- CI job: `7a98f12960535457c65b5853f1bb47d2.arm64-v8a`
- Package: `render-distance-cycler-1.2.0.smod`, 10651 bytes, SHA-256
  `7a98f12960535457c65b5853f1bb47d2341dbc04856c9cf4db5afc0adffa6b93`
- Library: `librender_distance_cycler.so`, 235720 bytes, SHA-256
  `c998dcc788177f0a3919c2f978e3f59a2f275d02d9cff671fd3080910df8f709`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.2.0 1.99.1
  c8b64937e2967d89dde8e811f0fa04d0273027ec79e120131df87fa7494cb14d none unwind`
- Release: `https://github.com/Morethy/render-distance-cycler/releases/tag/v1.2.0`

The preflight direct submission used job `8f9422114937abbac711c5505a4bd322.arm64-v8a` and package
`8f9422114937abbac711c5505a4bd3226d6063f6d0d481d8cac3e3e199e64852` at 10638 bytes. The package
hash differs from CI because the Python zip wrote different metadata; the library hash is identical,
so the compiled mod is the same.

The library is ELF64 AArch64 DYN. Its symbols include `register`, `client_setup`, `input_key`,
`render_gui_post`, `screen_init_post`, `screen_render_background`, `screen_render_foreground` and
`report_applied`. There is no patched `Game::tick`, which is expected after removing the mixins.

## Historical outcomes

- 1.0.0: first release, build `6b88e52b`, package 7703 bytes, library 138176 bytes. Used a `Game::tick`
  mixin to set `settings.render_distance`.
- 1.0.1: added the custom config screen, package 11116 bytes, library 180056 bytes.
- 1.0.2: temporary F8 editor key, removed.
- 1.1.0: Android Config button through `Game::render` and `options_mouse` mixins, package 12285
  bytes, library 2702160 bytes. Runtime was never device-tested.
- 1.2.0 removes every mixin and uses `apply_vanilla_video_options`.

## Assumptions and risks

- Runtime behavior on a device is not tested. The compile service only proves that the package
  builds against the pinned game.
- The mod crate's statics are one instance shared by all hooks. The built library is one
  `render_distance_cycler` crate, structurally supporting this; only a device run can confirm the
  runtime behavior.
- The mod API may clamp a preset above 32 when extended render overrides are off. The config still
  accepts 2 to 128 and lets the game enforce its current cap.
