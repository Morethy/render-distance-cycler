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

- `register`: registers the config screen factory through
  `Registrar::register_config_screen(Arc::new(|_host| true))`. The factory only returns `true`; the
  game opens the screen after the factory returns.
- `client_setup`: fires once per process with a `ClientSetupContext`; `config_dir()` names the
  shared `config/` folder. Loads the config file.
- `input_key`: after a window key event, including repeats and consumed shortcuts. It does not
  swallow the event. `InputKeyEvent` exposes `key`, `layout_key`, `raw_code`, `action` and
  `modifiers`.
- `render_gui_post`: after the in-world HUD layer. `event.draw` is a `DrawContext`.
- `screen_init_post`: after the mod screen is created. `event.screen` is a `ScreenView` and
  `event.widgets` is a `ScreenWidgets`. Mounts the settings widget when
  `screen.mod_screen == Some(MOD_ID)`.
- `screen_closing`: before the screen closes. Drops the cached draft state when the mod screen is
  closing.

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

## Config UI

1.3.1 registers a full-screen settings screen through `Registrar::register_config_screen`, but that
did not make it reachable on Android. Android's Mods page is `Page::NativeGame`; `native_game_rows`
only adds a `Settings` button when `page.settings` is non-empty and otherwise ignores `own_screen`.
The upstream `own_screen` / `Event::ModConfigScreen` route is on `Page::Mods`, which Android does not
show. 1.3.2 mounts a `Config` button with `ScreenWidgets::add_button` in `screen_init_post` when
`ScreenView.id == "options"`; its press callback calls `mod_screen_open_child(MOD_ID)`. The factory
must return `true` and must not call `screen::open` or `mod_screen_open` itself, because the engine
opens the screen after the factory.

The UI is one `ScreenWidget` implemented in `src/screen.rs`:

- Centered 920 by 655 modal in a 1280 by 720 virtual canvas. The canvas scales to fit the window and
  stays centered on wide and narrow screens.
- `ClientHost::apply_screen_blur` blurs the game behind the modal, then a translucent dark scrim is
  drawn on top. The old `draw_menu_background` path is gone.
- Draft `State` held in a static `Mutex<Option<Arc<Mutex<State>>>>` across screen rebuilds.
- Five preset chips per page with drag reorder and an insertion marker, a remove button on each
  chip, scroll arrows, mouse wheel scrolling, an add popover anchored under `+`, and validation.
  Chips use the concept's dark surface and border, with no separate active mark.
- Click the cycle key field to capture a non-modifier key. The reverse modifier is a five-way
  segmented control: Shift, Control, Alt, Super, None.
- Notification toggle, Toast/HUD/Chat segmented style, duration slider and millisecond field.
- No footer. Valid edits save automatically. Invalid values stay in the editor and are not written
  until fixed. A failed write is shown in red at the bottom of the window.
- The close button closes the window. Escape clears focus, then closes the window when no field has
  focus. Fields set `captures_input` so game keys do not fire while editing.
- Tab moves from the cycle key field to the duration field when notifications are on. Expanded hit
  rectangles cover small controls. Widget narration summarizes the draft for accessibility.
- The 1.5.0 footer, Reset and Save changes controls are gone. The current layout follows the dark
  concept: 31 unit padding, 70 unit header, right-aligned chip and control groups, a one-unit header
  rule, section dividers, and a three-unit window border.

`ButtonState.label` became `ButtonState.message` in this Starling build. The current screen draws its
own controls and does not use native buttons.

Settings are read from `render-distance-cycler.txt` at startup and written automatically after each
valid edit.

## Notifications and drawing

`render_gui_post` hands a `DrawContext` with `size`, `fill`, `text`, `text_scaled`, `text_width` and
related primitives. The panel uses `fill` for the box, border, icon and timer bar, and
`text`/`text_scaled` for the rows.

The host also offers `add_toast`, `chat_line` and `set_overlay_message`. `add_toast` takes `&self`;
`chat_line` and `set_overlay_message` take `&mut self`. The Chat style adds the change with
`ClientHost::chat_line` from `input_key`, so it enters the chat feed and history. Toast and HUD are
drawn from `render_gui_post`: the toast sits in the top right, and HUD sits in a dark panel near the
bottom center above the hotbar. The timer uses `std::time::Instant` and applies to Toast and HUD.
The chat line follows the chat's own fade and history.

## Config storage

`Host::config_dir()` is the game's shared `config/` folder beside `options.txt`. The mod writes
`render-distance-cycler.txt` there on first launch. Parsing is a small hand written `key = value`
reader with `#` comments. The in-game screen is the supported editor; the file remains a plain text
fallback and is read at startup.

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

The release library is ELF64 AArch64 DYN. Its symbols include `register`, `client_setup`,
`input_key`, `render_gui_post`, the three screen hooks and `report_applied`, because tag `v1.2.0` still
contained the config screen. There is no patched `Game::tick`, which is expected after removing the
mixins. The post-release cleanup removes the screen registration and hooks; it is not part of the
`v1.2.0` release.

## 1.3.x build outcomes

### v1.3.0 failure

Commit `0e86e62` added the settings screen and was tagged `v1.3.0`. GitHub Actions run
`47652199831` failed at Check with `E0308`: `reverse_modifier: &modifier` passed `&Option<&str>`
where `ConfigFields` expects `&str`. The screen helper had changed `modifier_name` to return
`Option<&str>`, but `State::save` still called `.to_owned()` on the option. The direct
compile-service preflight job `0fd517017204e25047cbca9773287cd3.arm64-v8a` had incorrectly reported
`done` for the same package, so the compile service is not a substitute for CI Check.

### v1.3.1 release

Fix commit `c184198` changed the save path to
`modifier_name(self.reverse_modifier).unwrap_or("").to_owned()`. Clippy then found two
`manual_is_multiple_of` cases; commit `74bb762` changed them to `is_multiple_of`.

GitHub Actions run `47652829120` on `master` is green: check, clippy (`-D warnings`), tests, package,
submit, poll, upload and release. The dispatch created the GitHub release, so the `v1.3.1` tag is
lightweight and points at `74bb762`.

- Version: `1.3.1`
- Build: `7a34d592d5da792abe8a003eaab564f2711a83fb`
- ABI: `arm64-v8a`
- State: `done`
- CI job: `78a56b49b5854811d8c14bde4aa78fc7.arm64-v8a`
- Package: `render-distance-cycler-1.3.1.smod`, 20430 bytes, SHA-256
  `78a56b49b5854811d8c14bde4aa78fc7dd05fd274d0bbff50c6b08d64dbc442b`
- Library: `librender_distance_cycler.so`, 338080 bytes, SHA-256
  `799f15917e530060bdef9ce89ca6218f0c114fc268106e333929d54c56f51c37`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.3.1 1.99.1
  666b2b9086722d0c76095ea1cea2743a65b014060be64894ac1dcdf7859cd900 none unwind`
- Release: `https://github.com/Morethy/render-distance-cycler/releases/tag/v1.3.1`

The screen, key capture, save path and drawing are still not device-tested. The failed `v1.3.0` tag
still exists at `0e86e62`; it has no release. The release had no visible entry point on Android; see
1.3.2.

### v1.3.2 release

Commit `991c61e` mounts a `Config` button on the Options screen and opens the settings through
`mod_screen_open_child`. GitHub Actions run `47658217491` on `master` is green: check, clippy
(`-D warnings`), tests, package, submit, poll, upload and release. The dispatch created the GitHub
release, so the `v1.3.2` tag is lightweight and points at `991c61e`.

- Version: `1.3.2`
- Build: `7a34d592d5da792abe8a003eaab564f2711a83fb`
- ABI: `arm64-v8a`
- State: `done`
- CI job: `e7702c391c1473532168d37b746ac14a.arm64-v8a`
- Package: `render-distance-cycler-1.3.2.smod`, 20540 bytes, SHA-256
  `e7702c391c1473532168d37b746ac14ac995e608cf5d18c8d819919966bf71f9`
- Library: `librender_distance_cycler.so`, 346208 bytes, SHA-256
  `bec5e5b802f51f28a80f7d76bba24e7578b351a186c171e4c60a598f8337f1be`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.3.2 1.99.1
  d4e22c15bf1ef4e88a5131e7865bad47f725884f1eecb38b73f1193abc62a859 none unwind`
- Release: `https://github.com/Morethy/render-distance-cycler/releases/tag/v1.3.2`

The `Config` button is mounted on the Options screen, so it shows on every Options sub-page and stays
mounted while navigating to Mods. This avoids a native mixin. The screen itself is still not
device-tested.

### v1.4.0 release

Commit `20f2f5b` draws the vanilla menu background behind the settings screen and replaces the fixed
layout with the responsive 1280 by 720 canvas. CI run `47669967732` passed Check and failed Lint on 21
`needless_borrow` errors where the draw helpers passed `&layout` inside functions that already
borrowed the layout. Commit `bf8a53a` removes those borrows. GitHub Actions run `47670539189` on
`master` is green: check, clippy (`-D warnings`), 24 tests, package, submit, poll, upload and release.
The dispatch created the GitHub release, so the `v1.4.0` tag is lightweight and points at `bf8a53a`.

- Version: `1.4.0`
- Build: `7a34d592d5da792abe8a003eaab564f2711a83fb`
- ABI: `arm64-v8a`
- State: `done`
- CI job: `19c3e360c031ce3189ff02d3e1928ef5.arm64-v8a`
- Package: `render-distance-cycler-1.4.0.smod`, 21414 bytes, SHA-256
  `19c3e360c031ce3189ff02d3e1928ef5e155a2ef6af60d4a64005c2de9786299`
- Library: `librender_distance_cycler.so`, 348864 bytes, SHA-256
  `7233135407e1d227ad365ed151046a2a56ad3d95f45d8198bb6ba2beb1df14fd`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.4.0 1.99.1
  6c0907529c1cba1ad0ea1b049db9694ae9f33f282876d2ab009744207c4122c8 none unwind`
- Release: `https://github.com/Morethy/render-distance-cycler/releases/tag/v1.4.0`
- Asset copied to `/sdcard/Download/render-distance-cycler-1.4.0.smod`; its hash matches the release.

The background split, window fill, left panel widening and right column pinning are still not
device-tested.

### v1.4.1 release

Fixes the notification styles after device feedback. Chat adds the change through
`ClientHost::chat_line` from `input_key`, so the line appears in the chat feed and history. HUD now
draws a dark panel near the bottom center above the hotbar, with the timer bar, instead of bare rows
at the top. GitHub Actions run `47679539538` on `master` is green: check, clippy (`-D warnings`), 24
tests, package, submit, poll, upload and release. The dispatch created the GitHub release, so the
`v1.4.1` tag is lightweight and points at `2c07b32`.

- Version: `1.4.1`
- Build: `7a34d592d5da792abe8a003eaab564f2711a83fb`
- ABI: `arm64-v8a`
- State: `done`
- CI job: `c38f02a88768b56b490d6458905af667.arm64-v8a`
- Package: `render-distance-cycler-1.4.1.smod`, 21582 bytes, SHA-256
  `c38f02a88768b56b490d6458905af6676af7968c1865e03b61025a519a107a1e`
- Library: `librender_distance_cycler.so`, 350528 bytes, SHA-256
  `95855164c978bf08260d2ff2b9bfed982b7b795cf7228af316480c4d43bdb759`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.4.1 1.99.1
  aa30c59fc7ade9361277d62e26097e62a4ebc5c11b13209add272ba8f591fa40 none unwind`
- Release: `https://github.com/Morethy/render-distance-cycler/releases/tag/v1.4.1`
- Asset copied to `/sdcard/Download/render-distance-cycler-1.4.1.smod`; its hash matches the release.

The chat and HUD notification changes are still not device-tested.

### v1.5.0 release

Refactors the settings editor into a centered 1000 by 600 modal. Presets are chips with a check
mark on the active distance, always-visible remove buttons, drag reorder, scroll arrows and an add
popover. The shortcut, notification, style and duration controls keep the 1.4.1 behavior. The footer
shows saved, changed or invalid status and holds Reset and Save changes. The close button discards
the draft; Save changes writes it. GitHub Actions run `47693893366` on `master` is green: check,
clippy (`-D warnings`), 26 tests, package, submit, poll, upload and release. The dispatch created the
GitHub release, so the `v1.5.0` tag is lightweight and points at `0bcb16f`.

- Version: `1.5.0`
- Build: `7a34d592d5da792abe8a003eaab564f2711a83fb`
- ABI: `arm64-v8a`
- State: `done`
- CI job: `a6148ba1583597f4aae3efe251bf9947.arm64-v8a`
- Package: `render-distance-cycler-1.5.0.smod`, 21457 bytes, SHA-256
  `a6148ba1583597f4aae3efe251bf9947cf9cafac95f0198c3094e387d00e7813`
- Library: `librender_distance_cycler.so`, 339368 bytes, SHA-256
  `ea942f70985b9ce58392810bc938afd99dbeade5ba227a96d4ba8d7d98e3ca7e`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.5.0 1.99.1
  42b30409d6fc130c7e6ae36b2f71ff45036e939086657213da03027369683b90 none unwind`
- Release: `https://github.com/Morethy/render-distance-cycler/releases/tag/v1.5.0`
- Asset copied to `/sdcard/Download/render-distance-cycler-1.5.0.smod`; its hash matches the release.

The modal layout and interactions have no device render or screenshot. The concept image was deleted
before the release, so the layout tests, not a visual comparison, are the only UI proof.

### v1.6.0 release

Rebuilds the settings editor against the dark concept image: a 920 by 655 modal in the 1280 by 720
virtual canvas, `#14171B` window, `#434D58` border, `#252A30` surface, `#0D0F12` field and `#86C06A`
accent. Preset chips, the key field, the modifier and style groups, the toggle, the slider and the
duration field follow the measured concept geometry. Chips keep the dark surface and border with no
separate active mark. The footer, Reset and Save changes controls are gone; valid edits save
automatically and a failed write is shown in red at the bottom. GitHub Actions run `47715517045` on
`master` is green: check, clippy (`-D warnings`), 28 tests, package, submit, poll, upload and
release. The dispatch created the GitHub release, so the `v1.6.0` tag is lightweight and points at
`18cabeb`.

- Version: `1.6.0`
- Build: `7a34d592d5da792abe8a003eaab564f2711a83fb`
- ABI: `arm64-v8a`
- State: `done`
- CI job: `3adf8a1606c4cdef72ff450706d738ca.arm64-v8a`
- Package: `render-distance-cycler-1.6.0.smod`, 21236 bytes, SHA-256
  `3adf8a1606c4cdef72ff450706d738ca671875407b65c50f946e35cf585d783e`
- Library: `librender_distance_cycler.so`, 336120 bytes, SHA-256
  `51e6196ff8538877edd3f11687671402b1f190acf1583b7fe97c8437155524c8`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.6.0 1.99.1
  50baa2f3843d51c294d9dbd7619422f3a3fd56623f91f9639e2a98b67a91788f none unwind`
- Release: `https://github.com/Morethy/render-distance-cycler/releases/tag/v1.6.0`
- Asset copied to `/sdcard/Download/render-distance-cycler-1.6.0.smod`; its hash matches the release.

The dark concept layout has no device render or screenshot. The layout tests are the only UI proof.

## Earlier cleanup build

This build is historical and is not in the current tree. The working tree after `v1.2.0` removed
`src/screen.rs`, `mod screen`, `MOD_ID`, `register` and the screen hooks. A direct submit of that tree
succeeded, but it was not committed, tagged or released. 1.3.1 re-adds the screen.

- Source package: 8192 bytes, SHA-256 `aed001d9ec5e99da209ff88cc57111b6d0625d845e00b6f0d02f1a666d3952ce`
- Job: `aed001d9ec5e99da209ff88cc57111b6.arm64-v8a`
- State: `done`
- Library: `librender_distance_cycler.so`, 172552 bytes, SHA-256
  `abb24bf2c1239f291e2fac275252da818051a5c48d9bbb4a584faba5752ed690`
- Identity: `7a34d592d5da792abe8a003eaab564f2711a83fb render_distance_cycler 1.2.0 1.99.1
  f28273a620c9972758de87a2253d4ac912531d9cbd05de912f690bc5d2ca902a none unwind`

The library shrinks from 235720 to 172552 bytes, consistent with removing the editor code. The
release asset is still the `v1.2.0` build that contains the broken UI.

## Historical outcomes

- 1.0.0: first release, build `6b88e52b`, package 7703 bytes, library 138176 bytes. Used a `Game::tick`
  mixin to set `settings.render_distance`.
- 1.0.1: added the custom config screen, package 11116 bytes, library 180056 bytes.
- 1.0.2: temporary F8 editor key, removed.
- 1.1.0: Android Config button through `Game::render` and `options_mouse` mixins, package 12285
  bytes, library 2702160 bytes. Runtime was never device-tested.
- 1.2.0 removes every mixin and uses `apply_vanilla_video_options`.
- 1.3.0 added the full-screen settings screen but failed CI Check.
- 1.3.1 fixes the save path and clippy errors, then releases the settings screen.
- 1.3.2 adds the Options-screen Config button after 1.3.1 shipped without a visible Android entry.
- 1.4.0 adds the vanilla menu background and the responsive 1280 by 720 layout.
- 1.4.1 sends Chat through the chat feed and moves HUD to a dark panel above the hotbar.
- 1.5.0 refactors the settings screen into a centered modal with draggable preset chips.

## Assumptions and risks

- Runtime behavior on a device is not tested. The compile service only proves that the package
  builds against the pinned game. The 1.3.1 settings screen, hit targets, narration, key capture and
  Save changes route have no runtime test. The 1.3.2 Config button is mounted on every Options
  sub-page, not only Mods, because `ScreenView` carries no page number. The 1.4.0 background and
  responsive layout have no device render or screenshot. The 1.4.1 chat and HUD notification
  changes also have no device run. The 1.5.0 modal, chip drag, popover and close/discard route have
  no device run or screenshot.
- The mod crate's statics are one instance shared by all hooks. The built library is one
  `render_distance_cycler` crate, structurally supporting this; only a device run can confirm the
  runtime behavior.
- The mod API may clamp a preset above 32 when extended render overrides are off. The config still
  accepts 2 to 128 and lets the game enforce its current cap.
