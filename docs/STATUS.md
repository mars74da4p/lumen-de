<p align="center"><a href="#english">English</a> · <a href="#russian">Русский</a></p>

<a id="english"></a>
# Project Status

Last updated: 2027-01-01.

## Summary

| Area | Status |
|---|---|
| Phase 0 — Bootstrap | complete |
| Phase 1 — Panel POC | complete: POC, multi-output, fractional scale, 30-minute soak passed |
| Phase 2 — Window ops | complete: tasks, pinned apps, workspaces, battery, sound, network, MPRIS "now playing", widget zones, wallpaper and desktop ready |
| Phase 3 — Launcher | complete: Windows 10 "Start" menu, `.desktop` catalog, fuzzy search, history, tiles with folders and trash, drag&drop, renaming, scrollbar, power menu, opening without a black bar, backdrop and single-instance |
| Workspace | 12 crates build, 169 tests pass |
| CI | `.github/workflows/ci.yml` (fmt + clippy + test + release), green (run `53184429743` on `7bcaec9`) |
| Public repository | https://github.com/mars74da4p/lumen-de |

## What Already Works

- `cargo fmt --all -- --check` — no issues.
- `cargo clippy --workspace --all-targets -- -D warnings` — no warnings.
- `cargo test --workspace` — 169 tests: `lumen-apps` (16), `lumen-common` (7),
  `lumen-config` (9), `lumen-desktop` (21), `lumen-launcher` (64),
  `lumen-panel` (36), `lumen-session` (9), `lumen-wallpaper` (7).
- `cargo build --release --workspace` — builds; release binaries:
  `lumen-panel` ≈ 6.9 MiB, `lumen-wallpaper` ≈ 5.9 MiB, `lumen-desktop` ≈ 5.3 MiB
  (with `tiny-skia`, `resvg`, `cosmic-text`), `lumen-launcher` ≈ 6.3 MiB
  (Iced + tiny-skia + `layershellev`), `lumen-session` ≈ 443 KB, `lumen-ctl` ≈ 292 KB,
  stubs ≈ 279 KB.
- `lumen-ctl doctor` prints a report on the environment, binaries and configs
  (including `lumen-wallpaper` and `lumen-desktop`, without `swaybg`).
- Configs `configs/labwc/*.xml` and `configs/lumen/config.toml` parse cleanly;
  `lumen-panel`, `lumen-wallpaper` and `lumen-desktop` with `--check-config` report `config ok`.
- Scripts `scripts/*.sh` and `configs/labwc/autostart` pass `bash -n`.
- The panel was verified in a nested labwc (`WLR_BACKENDS=x11`, `WLR_RENDERER=pixman`,
  isolated `XDG_RUNTIME_DIR`): Windows 10 look, color hot reload, `SIGUSR1`,
  `kill -9` → restart via `lumen-session`, session `SIGTERM` → panel stops.
- Headless labwc (`WLR_HEADLESS_OUTPUTS=2`, two 1280×720 outputs): the panel creates a
  layer-surface on each output, height hot reload applies to both panels.
- Fractional scale 1.5 via `zwlr_output_manager_v1` (test helper outside the repo):
  a 40 logical px panel occupies 59 physical px, after reload 48 logical → 71 px,
  the Lumen mark scales (bbox 24×27 physical px), both panels redraw.
- Tasks via `wlr-foreign-toplevel-management` verified in headless labwc: a
  `qterminal` window appears in the panel, a second window adds a second button,
  closing removes the button; the virtual pointer (`wlr-virtual-pointer`) clicks to minimize
  the active task and restores it again; clicking "Start" launches
  `lumen-launcher` (stub) without zombie processes.
- Application icons in tasks: `app_icons.rs` finds `.desktop` by `app_id`
  (also by `StartupWMClass`), takes `Icon=` and looks up SVG/PNG in the icon theme
  (`Papirus-Dark` from GTK settings, `Inherits`, XDG directory fallback);
  a task button shows a 16 px icon + label, and a window outline when no icon is found.
- Workspaces are separated from tasks by a 1×18 px vertical divider; the active
  workspace is underlined by a 2 px white bar, the number is centered in the cell, the
  background is highlighted only on hover.
- Workspaces via `ext-workspace-v1` verified in headless labwc with 4 workspaces
  (`configs/labwc/rc.xml`): the panel shows buttons 1–4, the active workspace
  is underlined by a white bar, a click switches workspaces (activity confirmed by
  a separate `ext-workspace-v1` client).
- Only windows on the active workspace are shown in the taskbar:
  `wlr-foreign-toplevel-management` does not report a window's workspace, so the panel
  assigns new windows to the current active workspace and 40 ms after a workspace
  change reassigns the active window to the new workspace (`task_workspaces` in `app.rs`).
- Right-clicking a task button opens a Windows 10-style context menu
  (`xdg_popup` above the panel at the cursor): "Minimize", "Maximize",
  "Restore", "Close" with icons; the set of items depends on the window
  state, the menu closes after an action and on a click outside it.
- Pinning applications to the taskbar: the task context menu offers
  "Pin to taskbar" (for a pinned button — "Unpin from taskbar"),
  the list is stored in `pinned.toml` next to the active `config.toml` and survives
  a panel restart. At rest a pinned app shows only an icon
  in a 48 px button; when launched it is not duplicated but expands into a shared
  200 px button with an icon and window label. Multiple windows of one app are
  grouped: a click activates/minimizes the group, the menu has "Close all
  windows". Launching goes through `.desktop` (`desktop.rs`: `Exec=`, field codes,
  `Terminal=true`, `Path=`) with a fallback to `app_id` as the program. Right-clicking
  an icon with no windows opens a "Launch" / "Unpin from taskbar" menu.
- Wallpaper (`lumen-wallpaper`): its own `Layer::Background` on each output
  (Iced + `iced_layershell`, `daemon` + `AllScreens`, `exclusive_zone = -1`,
  `events_transparent = true`), PNG/JPEG in `fill`/`fit`/`stretch` modes or a
  solid color from `[wallpaper]`; hot reload of `config.toml` + `SIGUSR1`; if
  image loading fails, the color is drawn and an error is logged; verified in a live
  labwc session (wallpaper visible through the transparent `Bottom` desktop layer).
- Desktop (`lumen-desktop`): a transparent `Layer::Bottom` on `layershellev`
  with its own `wl_shm` `Argb8888` buffers (Iced/softbuffer only provides
  XRGB8888 and covered the wallpaper with black), rendering with `tiny-skia` + `resvg`/`usvg` + `cosmic-text`;
  a column grid of `.desktop` icons from `XDG_DESKTOP_DIR` (fallback `~/Desktop`),
  icons without a permanent frame, blue hover and selection, labels truncated to
  24 characters, icon and label caches per scale. Input region — the whole layer
  surface: left click on an empty area starts a rubber-band selection (intersected icons
  are highlighted while dragging), Ctrl+click adds/removes an icon; right click
  opens its own desktop and icon menus in the ARGB buffer (light background,
  hover, separators). Double click (`< 400 ms`) launches an application via
  `lumen-apps::desktop`; dragging (8 px threshold) moves individual icons
  and groups on the grid, saving positions in `desktop.toml`; dropping over the panel
  (6 px) adds a `PinnedApp` to `pinned.toml` without duplicates; the panel picks up
  the pin via inotify (`PinnedChanged`) without a restart. Hot reload of
  the catalog and config + `SIGUSR1`; verified in a live labwc session (9 icons,
  dragging `btop++` onto the panel → `btop` appeared in the panel, moving icons,
  rubber-band selection, menu and unpin/hot reload). The icon context menu also
  offers "Open location", which runs `xdg-open` with the `.desktop` directory
  as its argument (and working directory), and "Delete from desktop": it moves
  the `.desktop` file to the XDG trash with `gio trash` (or removes it directly
  if `gio` is unavailable), drops the icon, its saved position and selection,
  closes the menu and persists `desktop.toml`; both verified in nested headless
  labwc.
- Launcher scrolling: the app list and tile grid are rendered via a
  custom `ScrollClip` widget with real viewport clipping
  (`renderer.with_layer`), so the last list item at maximum scroll is fully
  visible and does not go under the panel; the tile area scrolls
  pixel by pixel. The wheel and keyboard smoothly move the position toward the target
  (exponential smoothing, `SCROLL_STIFFNESS = 18`); continuous pixel events
  and discrete line events are separated (`WheelPixels`/`WheelLines`), paired events
  from a single notch are deduplicated, and the scrollbar thumb and track also smoothly
  move the tile position. During scrolling `ScrollClip` merges damage
  into a single viewport rectangle; rail icons are drawn via `canvas::Cache`,
  the scrollbar and frame are quads. A 16 ms frame subscription is enabled only
  during animation and disabled at rest (idle CPU stays low).
  On opening, the menu smoothly grows from the bottom: the surface starts at 615 px
  height and grows to 639 px via `SizeChange` (`ease_out_cubic`, 180 ms), while
  the full 700 px content is clipped by `ScrollClip`, so no black bar is visible
  under the menu. In an open folder, the trash button next to the name removes
  the folder from the layout (apps remain in the catalog); deleting the last record
  resets `launcher-tiles.toml` and returns to automatic tiles.
  The `[ui] animations = false` switch disables launcher, panel and
  desktop animations instantly, including on hot reload.
- Launcher context menus: right-clicking an application list row or tile opens
  an in-panel menu over a transparent click-catcher (`Stack`): list rows offer
  "Open" and "Open location" (launching `xdg-open` with the `.desktop`
  directory), single tiles add "Delete tile", folder tiles offer "Open folder"
  and "Delete tile", and inside an open folder the tile menu removes that
  application from the folder. The menu closes on an outside click, Escape or
  another right click; removal persists `launcher-tiles.toml`, closes or
  reindexes the open folder, and the last record restores automatic tiles.
  Verified in nested headless labwc with isolated XDG (tile and list menus,
  deleting a tile, removing a folder app).
- Launcher power menu: "Sleep", "Shut down" and "Restart"
  are executed via `systemctl --no-block --no-ask-password suspend|poweroff|reboot`
  (`loginctl` lacks these verbs), "Sign out" — `labwc --exit`. The command
  runs off the UI thread, a launch error or non-zero exit code
  is shown in the menu card and the menu stays open; the card appears with
  a light slide and fade (`ease_out_cubic`, 140 ms) on the same conditional tick.
- `lumen-session` holds a `flock` on `$XDG_STATE_HOME/lumen/session.lock`:
  a second launch (for example, from a shortcut while the shell is already running) exits
  quietly without starting a second panel; the lock is released by the kernel on exit.
- A desktop shortcut `~/Desktop/lumen.desktop` was created for the user
  ("Lumen", icon `assets/logo/lumen-mark.png`) launching
  `~/lumen-de/target/release/lumen-session`; verified in a nested headless
  labwc: a double click starts the session (panel/wallpaper/desktop), a second
  launch is blocked by `flock`.
- System widgets verified in headless labwc with real services: UPower
  (`DisplayDevice`: 97%, charging), NetworkManager (Wi-Fi, signal strength) and
  PipeWire (`wpctl`, 43%, updates via `pactl subscribe`) — the tray on the right
  shows Wi-Fi, volume with percentage and battery with percentage icons; while charging
  on battery, a green bolt is centered, slightly extending beyond the outline. The
  `[panel.widgets]` zones work: by default the clock is on the right (Windows 10 look), hot reload
  with `center = ["clock"]` moves the clock to the center, widget order comes from
  the config, unknown names are skipped.
- MPRIS "now playing" indicator: a background `lumen-mpris` thread on `zbus`
  listens for `NameOwnerChanged` and `PropertiesChanged` (`org.mpris.MediaPlayer2.Player`),
  reads `PlaybackStatus`, `Metadata`, `Identity`; the active player is selected
  by the rule `Playing` > `Paused`, then by update freshness, then by bus
  name. The `mpris` widget (by default the first on the right) shows a note icon and
  the label `Artist — Title` (truncated to 24 characters, fixed width 170 px),
  dimmed when paused, hidden when `Stopped` or no player is present; a click sends
  `PlayPause` to the active player. Verified in a live labwc session with a fake
  MPRIS player: appearance, status change via `PropertiesChanged` and via click,
  pause, hiding on `Stopped`, disappearance when the player exits.

## Phase 1 Measurements (release, nested/headless labwc)

| Metric | Value | Target |
|---|---:|---:|
| Panel RSS (idle) | 8.6–8.9 MB (VmHWM 11.6–11.8 MB) | ≤ 40 MB |
| Panel idle CPU (5 s) | 0.00% | ~0% |
| First frame (`first view after`) | 5.8–6.1 ms | < 300 ms |
| Panel RSS with tasks (idle, 2 outputs, scale 1.5) | ≈ 8.8 MB | ≤ 40 MB |
| `lumen-panel` release binary size | ≈ 5.2 MB (with widgets and `zbus`; was 4.1 MB) | — |
| `lumen-session` release binary size | ≈ 436 KB | — |

30-minute soak (2 outputs, scale 1.5, headless labwc, polling once per minute):
1803 s, panel alive; RSS start 9.0 MB, peak 9.3 MB, after ~6 min plateau 5.6–6.5 MB
with no growth until the end, VmHWM 11.4 MB unchanged, CPU 35 ticks over 1803 s ≈ 0.02%.
Details are in `HANDOFF.local.md` and the journal below.

Measurements after adding widgets (release, headless 1 output, real services):
RSS ≈ 9.6 MB (VmHWM 12.8 MB), idle ≈ 0% CPU; release `lumen-panel` ≈ 5.2 MB
(growth due to `zbus`).

Measurements after adding application icons and the green bolt (2026-12-30,
release in a real labwc session): RSS ≈ 12.7 MB, release `lumen-panel` ≈ 6.6 MB
(`svg`/`image-without-codecs` and `image` with PNG support were added for application icons);
tests — 42.

Measurements after the MPRIS indicator (2026-12-30, release in a real labwc session):
RSS ≈ 11.0 MB at idle (≈ 12.9 MB with an active test player), VmHWM ≈ 15.1 MB,
the `lumen-mpris` thread sleeps in D-Bus await, idle CPU ≈ 0% (1 tick per 10 s);
release `lumen-panel` ≈ 6.8 MiB; tests — 88.

Phase 3 measurements (2026-12-31, release):
- `lumen-launcher` in headless labwc (1280×720): VmRSS ≈ 21.3 MB (VmHWM ≈ 24.6 MB),
  transparent `--backdrop` helper ≈ 6.7 MB; total ≈ 28.0 MB. At 1920×1080
  the backdrop buffer is ≈ 4.6 MB larger, the launcher RSS itself does not change.
- 600 `.desktop` files: catalog load 9.36 ms, average search time 0.46 ms
  (`search::rank` with fuzzy), so results fit in < 10 ms (target < 100 ms).
- `lumen-launcher` release binary size ≈ 5.9 MiB; tests — 119.

## Current Component State

| Component | State |
|---|---|
| `lumen-common` | XDG paths (`LumenPaths`), including `state_home`/`state_dir`/`session_log()`, constants, `banner()`, helpers; shared `motion` module (`FRAME_INTERVAL`, `ease_out_cubic`, `Fade`) |
| `lumen-config` | `Config`, `PanelConfig`, `PanelPosition`, `WidgetsConfig`, `ClockConfig`, `UiConfig` (`[ui] animations`), `WallpaperConfig`/`WallpaperMode`, `Rgb`; TOML loading with a 256 KiB limit, errors without panics |
| `lumen-apps` | shared application code: `.desktop` (`load_file`, `XDG_DESKTOP_DIR`, launching), theme icons, `PinnedStore` (`pinned.toml`) |
| `lumen-ctl` | `doctor`, `version`, `help`; output in `[ok]` / `[--]` / `[!!]` style |
| `lumen-panel` | Windows 10-style layer-shell panel (Lumen mark, clock/date, tasks with application icons for the active workspace only, task context menu "Minimize/Maximize/Restore/Close" and app pinning in `pinned.toml` with hot reload, dragging pinned and running buttons to reorder, workspaces, network/volume/battery with a green bolt while charging, MPRIS "now playing" indicator with `PlayPause` on click, `[panel.widgets]` zones, smooth hover transitions with a conditional 16 ms tick and disabling via `[ui] animations`), a panel on each output (`daemon` + `StartMode::AllScreens`), fractional scale, `--config`/`--check-config`, inotify hot reload + `SIGUSR1`, `lumen-launcher` on click with a reaper thread, `wlr-foreign-toplevel-management` tasks (click — activate/minimize), `ext-workspace-v1` workspaces (click — switch), status via UPower/NetworkManager/PipeWire (`zbus`, `wpctl`/`pactl`), MPRIS via `zbus` |
| `lumen-wallpaper` | wallpaper on `Layer::Background` of each output: PNG/JPEG (fill/fit/stretch) or color from `[wallpaper]`, hot reload + `SIGUSR1`, click-through, fallback to color on image error |
| `lumen-desktop` | `.desktop` icons from `XDG_DESKTOP_DIR` on a transparent `Layer::Bottom` (ARGB8888 via `layershellev`), column grid, hover/selection with smooth fade, double click — launch, dragging icons and groups with `desktop.toml`, drag to panel — pinning in `pinned.toml`, rubber-band selection with live preview, own desktop and icon menus appearing over 120 ms (4 px slide and fade) with a conditional condvar ticker, remove-from-desktop icon action moves the `.desktop` file to the XDG trash, hot reload + `SIGUSR1`, animation disable via `[ui] animations` |
| `lumen-launcher` | Windows 10 "Start" menu (656×639, 48 px rail, search, alphabetical list with sections, 3×6 medium tile grid from pinned/favorites/recent with an 8 px gap to the right of the third column, folders and `launcher-tiles.toml`, drag&drop from list and tiles, reordering and extracting apps in an open folder, inline folder renaming, trash button to delete the open folder with a return to automatic tiles after deleting the last record, separate scrollbar and wheel over tiles with line/pixel event deduplication, smooth list and tile scrolling with real viewport clipping and merged damage, opening by growing the layer-surface without a black bar, built-in power menu with a light appearance animation, `systemctl` commands and error display, hover/selection), `.desktop` catalog from XDG with `NoDisplay`/`Hidden`/`OnlyShowIn`/`NotShowIn` and localization, fuzzy search with 55 ms debounce, launch history, `--dmenu`/`--query`/`--check-config`, `KeyboardInteractivity::Exclusive`, transparent ARGB8888 backdrop on `Layer::Top` for outside clicks, single-instance socket toggle at `$XDG_RUNTIME_DIR/lumen-launcher.sock` |
| `lumen-notifyd` | stub, Phase 4 |
| `lumen-osd` | stub, Phase 4 |
| `lumen-settings` | stub, Phase 6 |
| `lumen-session` | launches `lumen-panel`, `lumen-wallpaper` and `lumen-desktop` (optional missing ones are skipped), log in `~/.local/state/lumen/session.log`, independent backoff 1→30 s per component, shared `SIGTERM`/`SIGINT`, second-instance protection via `flock` (`$XDG_STATE_HOME/lumen/session.lock`), `--panel`/`--wallpaper`/`--desktop`/`--log` |

## Verification on the Development Machine

- Distribution: Arch Linux.
- `labwc 0.20.3` is installed (built with `+xwayland`, `+nls`, `+rsvg`, `+libsfdo`, wlroots 0.20.3).
- The user is currently working in a clean labwc session (`labwc` without LXQt);
  panel tests were run in a **nested/headless** labwc with isolated
  `XDG_RUNTIME_DIR`/`XDG_CONFIG_HOME`/`XDG_STATE_HOME`; at the user's request
  the panel was also run in their session (`/tmp/opencode/lumen-live/config.toml`)
  and checked via a `grim` screenshot. In `~/.config/labwc/rc.xml`, at the user's explicit
  request, the `W` binding was changed to `lumen-launcher` and `W-space` was added
  (backup `rc.xml.bak-lumen`); the config was reloaded by labwc via SIGHUP/`--reconfigure`;
  other user configs were not changed, and `scripts/install-session.sh`
  was not run.
- `~/.config/labwc/` contains user configs (`rc.xml`, `menu.xml`,
  `autostart`, `environment`, `themerc`, `themerc-override`).
- `~/.config/lumen/` contains `desktop.toml` and `pinned.toml` (not modified).
- The release launcher binary is installed at `~/.local/bin/lumen-launcher`.

## Next Steps

1. Phase 4: `lumen-notifyd` (`org.freedesktop.Notifications`) and `lumen-osd`.
2. The user should check in a live session: typing in the search field (IME has not
   been tested yet); opening via Super/"Start" click, folder trash, deleting an icon
   from its context menu, smooth panel/desktop transitions and
   `[ui] animations = false`; bindings have been reloaded by labwc.
3. `lumen-session`: add the remaining components (notifyd, etc.) as they become ready,
   D-Bus activation and systemd units — in Phase 6.

## Accepted Decisions

- **labwc remains the compositor.** We are not writing our own compositor; when IPC is
  insufficient — standard protocols/actions first, then upstream discussion.
- **One crate = one binary.** Shared code — in `lumen-common`, `lumen-config`,
  `lumen-apps`; later `lumen-theme` / `lumen-ipc`.
- **Wallpaper and desktop are dedicated layer-shell services.** `lumen-wallpaper`
  on Iced (`Layer::Background`), `lumen-desktop` on `layershellev` with its own
  ARGB8888 buffers (Iced/softbuffer only provides XRGB8888). `swaybg` is not needed.
- **UI stack is fixed:** Iced 0.14 + `iced_layershell` 0.19.1 + `tiny-skia`
  (features `tiny-skia`, `crisp`, `smol`, `wayland`; `smol` executor; clipboard disabled).
  GTK4 + Relm4 + `gtk4-layer-shell` remains a fallback for the launcher/settings
  if Iced hits IME or tray limitations.
- **UI animations are a shared `lumen_common::motion` layer:** `Fade` and
  `ease_out_cubic` are used by the panel, desktop and launcher; frames
  are requested only during a transition, and `[ui] animations = false` instantly
  disables transitions and does not start tickers.
- **Panel appearance is the Windows 10 taskbar:** a flat dark `#202020` bar
  40 px high without rounding or shadow, a "Start" button with the Lumen mark
  (a stylized `L` in `accent` color) on the left,
  two-line clock and date (12 px) in the tray on the right. Configurable via `[panel]`.
- **Configs:** `~/.config/lumen/config.toml` for Lumen (serde + toml, unknown keys
  ignored, 256 KiB limit, hot reload via inotify + `SIGUSR1`), `~/.config/labwc/*`
  for labwc, theme — `~/.local/share/themes/Lumen/labwc/themerc`.
- **Public documentation:** Russian, restrained technical style;
  local notes and machine-dependent context — in gitignored files
  (`*.local.md`).

## Changelog

### 2026-12-29 — Phase 0 complete

- Created Cargo workspace (edition 2024, MSRV 1.85), 8 crates.
- Added `lumen-common` and `lumen-ctl` (`doctor`/`version`/`help`).
- Added starter labwc configs, Lumen theme (Catppuccin Mocha),
  example `config.toml`.
- Added scripts `bootstrap.sh`, `check.sh`, `doctor.sh`, `install-session.sh`.
- Configured CI (fmt + clippy + test + release build), MIT license, `.gitignore`.
- Initialized git, created public repository `mars74da4p/lumen-de`.

### 2026-12-29 — documentation cleanup

- Removed draft notes and extra documents from the public repository.
- Rewrote README and ROADMAP in a restrained technical style.
- `lumen-ctl doctor` switched to `[ok]` / `[--]` / `[!!]` statuses.
- Rewrote git history into a single clean commit `08df91f`
  (`chore: initialize Lumen workspace`).

### 2026-12-29 — status journal added

- Added `docs/STATUS.md` (this file) and the rule to update it after each phase.
- Moved local assistant context to `HANDOFF.local.md` (in `.gitignore`).

### 2026-12-29 — GUIDE.txt added

- Added `GUIDE.txt` to the project root — a practical guide to developing
  and testing Lumen (build, workflow, nested labwc, debugging, checklists).
- Added a link to the guide in `README.md`.

### 2026-12-29 — Phase 1: Panel POC (Windows 10 style)

- Added library crate `lumen-config` (serde + toml): `Config`, `PanelConfig`,
  `PanelPosition`, `WidgetsConfig`, `ClockConfig` (`format`, `date_format`,
  `tooltip_format`), `Rgb` (`#rrggbb`/`#rgb`), errors without panics, 256 KiB limit,
  6 unit tests.
- `lumen-common`: `LumenPaths` gained `state_home`, `state_dir`, `session_log()`.
- `lumen-panel` implemented on Iced 0.14 + `iced_layershell` 0.19.1 + `tiny-skia` + `smol`:
  - layer-shell surface: anchor bottom/top + left/right, `size=(0,height)`,
    `exclusive_zone=height`, `KeyboardInteractivity::None`, `StartMode::Active`;
  - Windows 10-style appearance: flat dark 40 px bar, "Start" button with the
    Lumen mark on the left, two-line clock and date on the right; hover/pressed highlight;
  - clock: updates on the minute boundary (`smol::Timer`), fallback to `%H:%M`/`%d.%m.%Y`
    for an empty/invalid format;
  - config hot reload: inotify watcher in a separate thread (150 ms debounce, watches
    the directory or the nearest existing ancestor) + `SIGUSR1`; parse errors
    are logged and the previous config is kept; height/position/margin changes are applied
    via `AnchorSizeChange`/`MarginChange`/`ExclusiveZoneChange`;
  - the "Start" button launches `lumen-launcher` via `Command::new`; the child process
    is reaped by a separate thread (`child.wait()`) so no zombies are left;
  - CLI: `--version`, `--help`, `--config <PATH>`, `--check-config`; first-frame log
    `[lumen-panel] first view after … ms`.
- `lumen-session` v0: CLI `--panel`/`--log`/`--version`/`--help`; launches the panel
  (sibling of `current_exe`, then `PATH`), log in `~/.local/state/lumen/session.log`
  (panel stdout/stderr goes there too), backoff 1→2→4→8→16→30 s with reset after 30 s
  of stable operation, `SIGTERM`/`SIGINT` with graceful panel shutdown (2 s, then
  `SIGKILL`).
- Updated the example `configs/lumen/config.toml` for the Windows 10 palette and `date_format`.
- Tests: 24 (2 + 6 + 10 + 6); `./scripts/check.sh` and release build are green.
- Verified in nested labwc (X11 backend, pixman, isolated XDG directories):
  - release panel: RSS 8.6–8.9 MB, VmHWM 11.6–11.8 MB, idle CPU 0.00% over 5 s,
    first frame 5.8–6.1 ms;
  - color hot reload (`#202020` → `#7a1f9e`) and `SIGUSR1` — work, appearance confirmed
    by screenshots; an invalid color is logged and the old config is kept;
  - `kill -9` of the panel → `lumen-session` restarts it after 1 s (new PID);
  - session `SIGTERM` → panel stopped, session exited;
  - backoff on a script failing with exit code 3: 1, 2, 4, 8 s.
- Open: multi-output/fractional scale, 30-minute soak, checking the "Start" button
  with a real click.

### 2026-12-29 — Lumen mark in the "Start" button

- Added a custom Lumen mark: a stylized `L` with a diagonal cut
  (light ray), a single closed contour, `viewBox="0 0 24 24"`.
  Files: `assets/logo/lumen-mark.svg` (accent `#0078d7`),
  `assets/logo/lumen-mark-white.svg`, `assets/logo/lumen-mark.png` (512×512),
  geometry description — `assets/logo/README.md`.
- In the panel the mark is drawn via `iced` canvas (`crates/lumen-panel/src/logo.rs`,
  `LumenMark`, 24 px, color `[panel] accent`) instead of a 2×2 grid.
  Added the `canvas` feature to `crates/lumen-panel/Cargo.toml`.
- The logo is aligned to the vertical center of the button and panel: in a 1920×1080
  screenshot the panel occupies y 1008–1047 (center 1027.5), the mark — y 1019–1036
  (center 1027.5), with 11 px padding top and bottom.
- Tests: 25 (2 + 6 + 11 + 6); `./scripts/check.sh` and release build are green.
- Added the Lumen mark to `README.md`, updated `GUIDE.txt`, `ROADMAP.md`,
  `docs/ARCHITECTURE.md`.

### 2026-12-29 — CI after Phase 1

- Added installation of `libwayland-dev` and `libxkbcommon-dev` to
  `.github/workflows/ci.yml`: without them `smithay-client-toolkit` cannot find
  `xkbcommon.pc` on `ubuntu-latest`.
- Run `52548970926` (`80d336d`) — success; run `52549730903` (`6d9b9d8`) — success;
  run `52552272727` (`5d9809f`, Lumen mark) — success.

### 2026-12-29 — multi-output, fractional scale and Phase 2 tasks

- Switched `lumen-panel` from `iced_layershell::application` to `daemon` +
  `StartMode::AllScreens`: a layer-surface is created on each output (and on new
  ones when connected). `Message` is marked `#[to_layer_message(multi)]`, window ids
  are collected via `iced::event::listen_with` (`Opened`/`Closed`), and
  `AnchorSizeChange`/`MarginChange`/`ExclusiveZoneChange` are sent to every window
  on hot reload.
- Added `crates/lumen-panel/src/tasks.rs`: a separate Wayland connection in a
  background thread (calloop + `calloop-wayland-source`), `wlr-foreign-toplevel-management`
  (title, app_id, state active/minimized/maximized/fullscreen, close).
  Task click: an active task is minimized (`set_minimized`), a minimized or
  inactive one is restored and activated (`unset_minimized` + `activate`).
  If the protocol is unavailable, the panel runs without tasks and writes one line to the log.
- In the panel, tasks are drawn Windows 10 style: a 180 px button, label truncated
  to 22 characters with an ellipsis, active — highlight and blue underline,
  minimized — dimmed text. Removed the duplicate `.on_press` on "Start".
- Direct `lumen-panel` dependencies: `wayland-client 0.31`,
  `wayland-protocols-wlr 0.3` (feature `client`), `calloop 0.14`,
  `calloop-wayland-source 0.4` — all were already in the tree via `iced_layershell`.
- Checks in headless labwc (isolated XDG directories):
  - 2 outputs (`WLR_HEADLESS_OUTPUTS=2`): two layer-surfaces, height hot reload
    40 → 48 changes both panels (48 px each);
  - fractional scaling 1.5 (helper via `zwlr_output_manager_v1` outside the repo):
    a 40 logical px panel → 59 physical px, after reload 48 logical → 71 px,
    the Lumen mark scales with the panel;
  - tasks: `qterminal` appears in the panel, a second window adds a second button,
    closing removes the button; the virtual pointer (`wlr-virtual-pointer`) clicks to
    minimize the active task (the bar disappears) and restore it;
    clicking "Start" launches `lumen-launcher` without zombie processes.
- Tests: 29 (3 + 6 + 14 + 6); `./scripts/check.sh` and release build are green.
- Started a 30-minute soak (2 outputs, scale 1.5, RSS/CPU polling once per minute);
  start: RSS 9.0 MB, VmHWM 11.4 MB. The result is recorded after completion.
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`.

### 2026-12-29 — workspaces (ext-workspace-v1)

- Added `crates/lumen-panel/src/workspaces.rs`: a separate background thread with its own
  Wayland connection (calloop), `ext_workspace_manager_v1` (wayland-protocols 0.32,
  features `client`, `staging` — added to `Cargo.toml`); tracks id/name/state/
  capabilities/removed, a `Vec<WorkspaceInfo>` snapshot goes to the UI via `smol::channel`,
  a click sends `Command::Activate(id)` → `handle.activate()` + `manager.commit()`.
- In the panel (on the left, after "Start") — workspace buttons 28 px wide: number
  (1–4) or short name (≤ 3 characters), active workspace highlighted and underlined
  with a blue bar, urgent — accent text color, hidden — dimmed.
  If the protocol is unavailable, the panel runs without a pager.
- Added 4 workspaces to `configs/labwc/rc.xml` (`<desktops number="4" />`).
- Verified in headless labwc: 4 buttons 1–4, clicking button 2 switches workspace
  (confirmed by an `ext-workspace-v1` client: state=active on "Workspace 2",
  the underline moves to x 84–111).
- Tests: 32 (3 + 6 + 17 + 6); `./scripts/check.sh` is green.
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.
- 2026-12-30 (later): fixed slots for battery/volume percentages and
  transparent fill of the full canvas for correct damage when icons shift;
  verified via a `grim` screenshot (97% — no stray pixels near Wi-Fi).

### 2026-12-29 — battery, sound, network and widget zones

- Added `crates/lumen-panel/src/status.rs`: three background threads — battery
  (UPower `DisplayDevice`: `IsPresent`, `Percentage`, `State`, `PropertiesChanged`
  events via `zbus` system bus), network (NetworkManager: `State`,
  `GetDevices`, device type and Wi-Fi signal strength via `Device.Wireless` /
  `AccessPoint.Strength`), sound (`wpctl get-volume @DEFAULT_AUDIO_SINK@` +
  `pactl subscribe` for events; the child `pactl` receives `PR_SET_PDEATHSIG`
  and does not remain after the panel exits). Snapshots go to the UI over a single channel
  `StatusUpdate`; when a service is unavailable, the corresponding widget is hidden
  and one `unavailable` line is written to the log.
- Added `crates/lumen-panel/src/icons.rs`: 16×16 canvas icons —
  a battery filled by percentage, a speaker (waves or a cross when muted),
  Wi-Fi (three constant-size arcs, outer ones dimmed by signal strength) /
  Ethernet monitor.
- In `app.rs` the panel layout switched to `[panel.widgets]` zones
  `left`/`center`/`right`: widgets `launcher`, `workspaces`, `tasks`, `network`,
  `volume`, `battery`, `clock`; unknown names are skipped. Defaults in
  `lumen-config` and `configs/lumen/config.toml` match Windows 10:
  `left = ["launcher", "workspaces", "tasks"]`, `center = []`,
  `right = ["network", "volume", "battery", "clock"]`.
- `lumen-panel` dependencies: `zbus ~5.13` (5.13.x branch — MSRV Rust 1.85,
  same as the workspace; 6.x requires 1.89), `libc 0.2`.
- Verified in headless labwc: the tray shows Wi-Fi, volume 43% and battery
  97% (charging); hot reload `center = ["clock"]`, `right = ["battery", "volume"]`
  rebuilds the panel without a restart. Release `lumen-panel` ≈ 5.2 MB.
- Resources: RSS ≈ 9.6 MB, HWM ≈ 12.8 MB, idle ≈ 0% CPU; degradation without
  services verified (widgets hidden, one `unavailable` line in the log).
- Fixed a hot reload loop in `watch.rs` (ignore `EventKind::Access`, filter by
  `config.toml`/the `lumen` directory), +2 tests.
- Tests: 38 (3 + 6 + 23 + 6); `./scripts/check.sh` is green.
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-29 — 30-minute soak result (Phase 1)

- Run: `/tmp/opencode/soak.sh 1800`, headless labwc, 2 outputs, fractional scale 1.5,
  RSS/CPU polling once per minute; duration 1803 s, `panel_alive=yes`.
- RSS: start 9020 KB, peak 9284 KB (VmHWM 11428 KB), dropped to 5584 KB by ~minute 6,
  then plateau 5584–6492 KB until the end; no memory growth.
- CPU: 35 ticks (utime+stime) over 1803 s ≈ 0.02% of one core.
- Result: Phase 1 closed; soak checkboxes marked in `ROADMAP.md`/`GUIDE.txt`/`README.md`.

### 2026-12-30 — application icons, divider, battery bolt and workspaces

- Added `crates/lumen-panel/src/app_icons.rs`: task icon resolver by
  `app_id` → `.desktop` (`Icon=`, `StartupWMClass`) → icon theme (`Papirus-Dark`
  from `~/.config/gtk-3.0/settings.ini`, `Inherits`, fallback), SVG and PNG; paths
  cached in `Panel.app_icons`. Added `iced` features `svg` and `image-without-codecs`
  and dependency `image 0.25` (PNG only) to `Cargo.toml`.
- Task button: 200 px, 16 px icon + label up to 20 characters with `…`; if the icon
  is not found — canvas placeholder `AppPlaceholder` (window outline).
- Workspaces are separated from tasks by a 1×18 px vertical line (alpha 0.18);
  a workspace button no longer has a permanent background — background only on hover,
  the active workspace is underlined by a 2 px white bar, the number is centered in the cell.
- The battery shows a green bolt in the center, slightly beyond the outline, while
  a charger is connected (`BatteryState::Charging | Full`; no bolt on `Discharging`,
  including at 100% without power), with a dark outline for readability over
  the white fill; `StatusIcon` receives the panel background color, added test
  `plugged_in_states_show_bolt`.
- Fixed battery updates: UPower `DisplayDevice` does not always send
  `PropertiesChanged` on state changes (the panel could get stuck on an old
  `Full`/`Discharging`), so `battery_loop` re-reads `IsPresent`,
  `Percentage`, `State` every 2 s; on error the widget is hidden and
  `battery unavailable` is logged (once until recovery).
- Removed tray jitter when the number of digits changes: battery percentage occupies
  a fixed-width slot (`BATTERY_LABEL_WIDTH = 32`, fits `100%`), volume percentage —
  `VOLUME_LABEL_WIDTH = 25` (fits `99%`). Wi-Fi, volume and battery icons
  no longer shift on transitions `100%` ↔ `99%` and `28%` ↔ `9%`.
- Eliminated stray pixels and icon clipping when canvases shift: added a transparent
  fill of the full canvas rectangle to `StatusIcon::draw` and `AppPlaceholder::draw`.
  Iced damage tracking for strokes uses path bounds without stroke width, so when an
  icon shifted, an arc edge remained at the old position; now damage includes both
  old and new bounds in full.
- Redrew the Wi-Fi icon: always three constant-size arcs (2.5/4.55/6.6 in a 16×16 grid,
  center `(8, 11.2)`), on weak signal the outer arcs are dimmed (alpha 0.35) rather than
  disappearing. The icon became wider (11 px instead of 9) and is vertically aligned
  with volume and battery (y 1056–1064 vs 1055–1064 for neighbors in the `grim` screenshot).
- Added a "Show desktop" button in Windows 10 style:
  a 12 px vertical bar across the full panel height at the right edge. Initially
  it was 12% darker than the background, then became the Lumen mark color (`accent`),
  and at the user's request — slimmer and slightly darker: `accent * 0.85` (`#0066b7`;
  in the `grim` screenshot the bar pixel is `(0, 102, 183)` while the logo is `(0, 120, 215)`);
  hover/pressed lighten by 0.06/0.12. The right tray zone is extended to the edge
  (`padding [0, 0]` on `right_slot`, the clock keeps its own 12 px padding). A click minimizes
  all visible windows (`set_minimized`), a second click restores only those minimized
  by this action (`show_desktop_saved` in `tasks.rs`); selecting a task in the panel
  ends the mode, closed windows are removed from the list. Verified in a live session:
  the virtual pointer clicks the bar at (1908, 1060) — qterminal minimizes (the desktop
  is black), a second click brings the window back.
- Verified in a real labwc session via `grim` screenshots (the panel was run with
  `/tmp/opencode/lumen-live/config.toml`): the qterminal icon in the task, the
  divider, the white bar under active workspace "1" centered in the cell, the green
  bolt on the battery are visible; at 100% charging (`Full`, power connected)
  the bolt is present, without power (`Discharging`) — not. At 97% (`Discharging`)
  verified: Wi-Fi without artifacts, "97%" is not clipped and does not shift the tray. Log —
  `/tmp/opencode/lumen-live/panel.log`.
- Tests: 42 (3 + 6 + 27 + 6); `./scripts/check.sh` is green; release
  `lumen-panel` ≈ 6.6 MB, RSS in a live session ≈ 12.7 MB.
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — task filtering by workspace and context menu

- **Workspace filtering.** `wlr-foreign-toplevel-management` does not pass the window
  workspace, and `ext-workspace-v1` reports only the active workspace
  (checked against labwc 0.20.3 sources). Added a map
  `task_workspaces: HashMap<u64, u64>` (task id → workspace id) to `Panel`: new tasks
  are assigned to the current active workspace, on workspace change the active window is
  reassigned after a 40 ms delay to the new active workspace (`ReconcileWorkspaces`,
  the `workspace_sync_scheduled` flag prevents duplicate timers). Only windows of the
  active workspace remain in the tasks zone (`task_on_active_workspace`); while there is no
  workspace snapshot or assignment, tasks are not hidden. Heuristic limitation:
  windows opened on other workspaces before the panel started, and windows moved
  between workspaces without activation, may be identified incorrectly; omnipresent windows
  are not tracked separately.
- **Task context menu.** Right-clicking a task button opens an
  `xdg_popup` via `iced_layershell` (`Message::OpenTaskMenu` +
  `IcedNewPopupSettings`) anchored to the cursor position above the panel: for a
  bottom panel `TopLeft`/`TopRight`, for a top panel — `BottomLeft`/`BottomRight`.
  Items in Windows 10 style: "Minimize", "Maximize", "Restore",
  "Close"; the set depends on window state (`task_menu_actions`: normal —
  minimize/maximize/close, maximized — minimize/restore/close,
  minimized — restore/maximize/close, minimized maximized —
  restore/close). Item icons — canvas `MenuIcon` 12×12
  (`icons.rs`); actions send `tasks.rs` commands `Minimize`, `Maximize`,
  `Unmaximize`, `Close` (`unset_minimized`/`set_maximized`/`unset_maximized`/
  `close`). The menu closes after an action, on a click on the panel outside the popup
  (`PanelPointerPressed`), on a click outside the panel (compositor sends `popup_done`),
  and when the task disappears.
- Verified in a live labwc session (1920×1080, virtual pointer): the menu
  opens above the task button at the cursor (anchor_rect `x=275` with cursor
  `x=285`, popup 190×110), "Minimize" hides qterminal, "Restore"
  brings it back, "Maximize" maximizes the window, "Restore" returns
  it to normal size, "Close" sends `xdg_toplevel.close`; clicking the empty
  panel and clicking a window close the menu. Switching to workspace 2 hides the
  task from workspace 1; a new window on workspace 2 shows only there, returning to
  workspace 1 again shows only the original window.
- Tests: 45 (3 + 6 + 30 + 6); `./scripts/check.sh` is green.
- Commit `6779ebc` (`feat(panel): filter tasks by workspace and add context menu`),
  CI run `52728110193` — success (2m38s).
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — pinning applications to the taskbar

- **Storage and `.desktop`.** Added `crates/lumen-panel/src/desktop.rs`
  (reading `[Desktop Entry]` from XDG directories: `Type`, `Name`, `Exec`, `Icon`,
  `StartupWMClass`, `Terminal`, `Path`, `Hidden`, `NoDisplay`; parsing `Exec=` with
  quoting/escaping and field codes `%c`, `%k`, `%i`, `%f/%u/...`;
  launching with `Terminal=true` via `$TERMINAL -e` or `qterminal`; a reaper thread
  for the child process) and `crates/lumen-panel/src/pinned.rs` (`PinnedApp`
  `{app_id, desktop_id, name}`, `PinnedStore` with `pinned.toml` next to the active
  `config.toml`, atomic write via a temporary file, case-insensitive deduplication).
  Added `serde` and `toml` to `lumen-panel/Cargo.toml`;
  `app_icons.rs` switched to the shared `desktop.rs` (`resolve_with(app_id,
  desktop_id)`).
- **Pinned app UI.** The task context menu gained a "Pin to taskbar" item
  (`MenuIconKind::Pin`); a pinned button has "Unpin from taskbar"
  (`Unpin`), and an icon without windows has "Launch" (`Launch`) and
  "Unpin from taskbar". Pinned apps are shown in the `tasks` zone
  before regular tasks and remain visible on all workspaces. At rest
  it is a 48 px icon-only button; when the app has windows on the active
  workspace, it expands into a 200 px button with the icon and label of the active
  (or first) window and a bottom bar (blue — active, dimmed — merely
  running). Windows with the same `app_id`/`desktop_id` do not create separate buttons
  (no duplicates). Multiple windows are grouped: clicking a group activates a window
  or minimizes all windows in the group (`Command::ActivateGroup` in `tasks.rs`),
  right click gives window items + "Close all windows" with multiple windows.
- **Persistence and verification.** Verified in a live labwc session (release):
  "Pin to taskbar" in the task menu (4 items, popup 190×144), `pinned.toml`
  written; after minimizing the window the button keeps its label; when
  switching to workspace 2 the pinned qterminal is shown only as a 48 px icon;
  clicking the icon launches qterminal via `.desktop`, the button expands into
  a 200 px button with a label without a duplicate; "Close" from the menu closes the window, the icon
  returns to 48 px; the icon menu without windows — "Launch" / "Unpin from
  taskbar"; after a panel restart the pin persists (`pinned.toml`
  is read at startup); "Unpin from taskbar" returns the regular task button.
  Test pins were removed after verification, `pinned.toml` in the test directory
  deleted, the original qterminal window restored.
- **Dragging from the desktop** will come later together with a dedicated wallpaper/desktop
  service; the `PinnedStore` storage and `PinnedApp` format
  are already designed for adding an app by `desktop_id`.
- Tests: 55 (3 + 6 + 40 + 6); `./scripts/check.sh` is green. Release
  `lumen-panel` ≈ 6.6 MB (6,968,520 bytes), RSS in a live session ≈ 12.9 MB.
- Commit `4335214` (`feat(panel): pin applications to the taskbar`),
  CI run `52731849644` — success (2m0s). The release panel was rebuilt and
  restarted in the live session (`/tmp/opencode/lumen-live/panel.pid`, PID 21198
  at the time of verification).
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — wallpaper, desktop, drag-to-pin and session supervisor

- **Wallpaper (`lumen-wallpaper`).** New crate: Iced + `iced_layershell` (`daemon`,
  `StartMode::AllScreens`), `Layer::Background`, full-anchor, `size = Some((0, 0))`,
  `exclusive_zone = -1`, `keyboard_interactivity = None`, `events_transparent = true`.
  `[wallpaper]` config in `lumen-config`: `WallpaperConfig { image, color, mode }`,
  `WallpaperMode` (`fill`/`fit`/`stretch`); `image` supports `~` and a path
  relative to the config directory; PNG/JPEG via `image`; on load failure
  the color remains and an error is written to the log. Config hot reload (inotify,
  `watch.rs`) + `SIGUSR1`. Tests: 7.
- **Shared crate `lumen-apps`.** `desktop.rs`, `app_icons.rs`, `pinned.rs`
  moved from `lumen-panel` and are used by the panel and desktop; added
  `desktop::load_file(path)` and `desktop::user_desktop_dir()` (`XDG_DESKTOP_DIR` from
  `user-dirs.dirs`, fallback `~/Desktop`), `app_icons::resolve_entry`. Tests: 14.
- **Desktop (`lumen-desktop`).** New crate on `layershellev 0.19.1`:
  `Layer::Bottom`, full-anchor, `size = Some((0, 0))`, `exclusive_zone = -1`,
  `KeyboardInteractivity::None`, its own `wl_shm::Format::Argb8888` buffers
  (`RequestBuffer` → `shm.create_pool`/`create_buffer`, pixel writes
  via `write_all_at` BGRA). Rendering: `tiny-skia` (88×92 cells, hover, ghost,
  blue bar when over the panel), `resvg`/`usvg` for SVG icons, `image` for
  PNG, `cosmic-text` for labels (12 px, shadow, truncated to 24 characters) and
  initials; icon and label caches per scale 1×/2×/3×. Input region via
  `wl_compositor.create_region` only on cells, so clicks and right clicks
  on empty space reach labwc. Double click (`< 400 ms`) launches
  an app, drag (8 px threshold) when released over the panel (`panel.position`/
  `height`/`margin` + 6 px) writes a `PinnedApp` to `pinned.toml` without duplicates.
  Config and catalog hot reload + `SIGUSR1`. Tests: 7.
- **Panel.** Watches `pinned.toml` via inotify (`Message::PinnedChanged` →
  `reload_pinned`), pins from the desktop appear without a restart.
  Tests: 28.
- **`lumen-session`.** Supervisor extended to `lumen-panel`, `lumen-wallpaper`
  and `lumen-desktop`; each component has its own failure counter and backoff
  1→2→4→8→16→30 s (reset after 30 s of stable operation), missing
  optional binaries are skipped with a log entry, children's stdout/stderr are
  written to the same log; on `SIGTERM`/`SIGINT` all children receive `SIGTERM`,
  and after 2 s the remaining ones are killed with `SIGKILL`. Flags `--panel`, `--wallpaper`,
  `--desktop`, `--log`. Verified on stub scripts: kill -9 of the panel →
  only it restarts after 1 s, the rest stay alive; SIGTERM to the supervisor
  stops all. Tests: 8.
- **Configs and utilities.** `configs/lumen/config.toml` — `[wallpaper]` section;
  `configs/labwc/autostart` no longer uses `swaybg`, launches
  `lumen-session`, fallback — `lumen-notifyd`/`lumen-wallpaper`/`lumen-desktop`/
  `lumen-panel`; `lumen-ctl doctor` checks `lumen-wallpaper` and `lumen-desktop`,
  `swaybg` removed.
- **Live verification in a labwc session:** wallpaper visible through the transparent desktop
  layer; 9 icons from `~/Desktop` with labels; right click on empty space
  opens the labwc menu; dragging `btop++` onto the panel added `btop` to `pinned.toml`,
  the release panel showed it among pinned apps; deleting the entry from
  `pinned.toml` removed the button without a restart; double click and inotify addition
  of a file verified in an isolated `XDG_CONFIG_HOME`. First-frame debug logs
  removed.
- Tests: 74 (14 + 3 + 7 + 7 + 28 + 8 + 7); `./scripts/check.sh` is green,
  workspace release build is green.
- Commits: `9c94080` (`feat(desktop): add wallpaper and desktop icon services`),
  `171b156` (`feat(session): supervise panel, wallpaper and desktop`),
  `d489a6c` (`docs: record wallpaper, desktop and session status`);
  CI run `52739829722` — success.
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — Windows 10-style desktop polish

- **Icons without a permanent frame.** At rest icons have no background or frame;
  on hover — a translucent blue fill (`#0078d7`, alpha 45) and
  a light blue frame, selected ones — a denser fill and bright frame
  (`#82cdff`), dragged ones — a dimmed original and ghost icon.
- **Moving icons.** The grid became column-based (as in Windows 10); positions
  are stored in `desktop.toml` next to the active `config.toml`
  (`[[icon]] desktop_id/column/row`, atomic write via `.desktop.toml.tmp`).
  Drag with an 8 px threshold moves one or a group of selected icons with grid
  snapping and displacement of an occupied cell; dropping on the panel still pins
  the app in `pinned.toml`. "Sort icons" sorts by name and resets
  saved positions. Loading is resilient to new files, duplicates and the cursor leaving
  the grid.
- **Full input surface and custom menus.** `lumen-desktop` no longer
  hands the empty desktop to labwc: the input region is the whole layer surface,
  clicks are handled in the service. Left click on empty space — rubber-band selection
  (blue translucent frame), intersected icons are selected; a simple click
  clears the selection; Ctrl+click adds/removes an icon when the compositor
  delivers modifiers. Right click on empty space opens a custom Windows 10-style desktop
  menu ("Refresh", "Sort icons", separator, "Open terminal"), right click on an icon — the app menu
  ("Open" in bold, "Pin to taskbar" / "Unpin from taskbar",
  "Open file location"). The menu is drawn directly into the layer's ARGB buffer: light background
  `#f3f3f3`, frame, shadow, hover `#99d1ff`, separators; closed on item selection,
  click outside the menu or a second right click. Added `serde` and `toml`
  dependencies to `lumen-desktop` (for `desktop.toml`).
- **Live verification in a labwc session (release, 1920×1080):** with the test config
  `/tmp/opencode/lumen-live/config.toml` verified hover without a permanent frame,
  both context menus and item hover, pinning Obsidian from the icon menu
  (written to `pinned.toml`, the icon appeared on the panel), "Unpin from
  taskbar" in the pinned icon menu, dragging `btop++` into a neighboring cell with a `desktop.toml`
  entry, positions preserved after a `lumen-desktop` restart, rubber-band selection
  of four icons. After verification test processes were stopped, the regular
  `lumen-session` (panel, wallpaper, desktop) was restarted in the live
  session with defaults; the user's terminal window was restored.
- Tests: 81 (14 + 3 + 7 + 14 + 28 + 8 + 7); `./scripts/check.sh` is green,
  `lumen-desktop` release build is green (≈ 4.0 MiB).
- Commit `c537926` (`feat(desktop): polish icon selection, dragging and context menus`),
  CI run `52744254649` — success (2m16s).
- Updated `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — cursor reset when entering the desktop

- **Bug:** after hovering a window edge, labwc set a resize cursor
  (`↔`/`↕`), and when the pointer moved to the empty desktop it remained
  resize arrows: the `lumen-desktop` layer did not request a cursor shape.
- **Fix:** in `event_handler` on `DispatchMessage::MouseEnter`
  return `ReturnData::RequestSetCursorShape(("default", pointer.clone()))`;
  layershellev sends `wp_cursor_shape_device_v1.set_shape(default)` (or
  a `wl_cursor` fallback) with the enter serial. Other events are handled
  as before.
- **Live verification:** `grim -c` at the terminal window edge — `↔` cursor
  (`/tmp/opencode/cursor-edge2.png`), after moving the pointer to the desktop —
  the normal arrow (`/tmp/opencode/cursor-desktop2.png`). The release binary
  was rebuilt, `lumen-desktop` restarted by the supervisor (PID 57113), the user's
  terminal window restored in maximized state.
- Tests: 81; `./scripts/check.sh` is green.
- Commit `ea8a71f` (`fix(desktop): reset pointer cursor on surface enter`),
  CI run `52745181128` — success (2m16s).

### 2026-12-30 — MPRIS indicator and live rubber-band selection

- **MPRIS module (`crates/lumen-panel/src/mpris.rs`).** A separate background thread
  `lumen-mpris` on `smol::block_on` and `zbus::Connection::session()`: subscription to
  `NameOwnerChanged` (`DBusProxy::receive_name_owner_changed`) and a global
  `MessageStream::for_match_rule` on `PropertiesChanged`
  (`org.mpris.MediaPlayer2.Player`, path `/org/mpris/MediaPlayer2`), plus a panel command
  channel; the three sources are combined via `smol::future::race`.
  Player state is read via `GetAll`/`Get` (`PlaybackStatus`, `Metadata`
  with `xesam:title`/`xesam:artist`, `Identity`). The active player is selected by the
  rule `Playing` > `Paused`, then by freshness (`generation`), then
  deterministically by `bus_name`; `Stopped` and empty metadata are hidden.
  A click on the widget sends `PlayPause` to the active player via
  `org.mpris.MediaPlayer2.Player`. An unavailable session bus or player only
  disables the widget, the panel does not crash. No new dependencies.
- **`mpris` widget.** Added first by default to `WidgetsConfig::right`
  (before `network`), in `configs/lumen/config.toml` and in the defaults test; the note icon —
  `IconKind::Media` (canvas 16×16). Label `Artist — Title` (fallback
  to `Identity`), truncated by characters to 24 with an ellipsis, 170 px slot; during
  playback the icon is accent-colored, when paused the label and icon are
  dimmed; on `Stopped`/no player the widget takes no space.
- **Live verification in labwc (release, 1920×1080).** A fake MPRIS player on
  python-dbus (`org.mpris.MediaPlayer2.lumen_test`): the widget appeared with the label
  "Lumen Test — Тестовая песня" (`/tmp/opencode/mpris-playing.png`), a click on the
  widget switched the player to `Paused` and dimmed the label
  (`/tmp/opencode/mpris-paused.png`), a second click returned to `Playing`;
  an external `Pause` via D-Bus updated the panel via `PropertiesChanged`, `Stop`
  hid the widget, restarting the player in `Paused` showed a dimmed widget,
  the player exiting removed it. The `lumen-mpris` thread is visible in `/proc/<pid>/task`.
- **Desktop.** `EmptyPress` stores `base_selection`; on pointer movement
  `update_selection_preview` merges the base selection (accounting for Ctrl) with
  the current frame and updates `selection_box` every frame, so icons
  are selected while dragging the rubber band, not only on release
  (test `live_selection_preview_merges_base_and_current_band`, 15 tests).
  Verified in a live session with screenshots.
- **Resources.** Release `lumen-panel` ≈ 6.8 MiB; panel RSS with `lumen-mpris`
  ≈ 11.0 MB idle (≈ 12.9 MB with an active test player), VmHWM ≈ 15.1 MB,
  idle CPU ≈ 0% (1 tick per 10 s), first frame 17.3 ms.
- Tests: 88 (14 + 3 + 7 + 15 + 34 + 8 + 7); `./scripts/check.sh` is green.
- Commits: `e07e7b2` (`feat(panel): add MPRIS now-playing indicator`),
  `c3d4322` (`feat(desktop): preview rubber-band selection while dragging`).
- Updated `ROADMAP.md` (Phase 2 closed), `docs/ARCHITECTURE.md`, `README.md`,
  `GUIDE.txt`.

### 2026-12-31 — Phase 3: Windows 10 "Start" menu-style launcher

- **Catalog (`catalog.rs`).** Collection of `.desktop` from `$XDG_DATA_HOME/applications` and
  each `$XDG_DATA_DIRS/applications` (depth up to 8, first directory priority preserves
  shadowing `Hidden=true`), checks for `Type=Application`,
  `NoDisplay`, `Hidden`, `OnlyShowIn`/`NotShowIn` against `XDG_CURRENT_DESKTOP` and
  `XDG_SESSION_DESKTOP`, localization of `Name[locale]` via `LC_ALL`/`LC_MESSAGES`/
  `LANG`/`LANGUAGE` (ru_RU → ru), deduplication by desktop id.
- **Search and history (`search.rs`, `history.rs`).** Custom ranker:
  prefix > substring > fuzzy subsequence, word boundaries and
  contiguity, case-insensitive (including Cyrillic), a no-fuzzy mode from
  config, `max_results` limit; empty query — pinned, then
  recent/frequent, then alphabetical. History stores frequency, last launch
  and a smoothed score in `launcher-history.toml` next to the active config
  (atomic write), recorded after a successful launch.
- **UI (`app.rs`, `icons.rs`).** Windows 10 20H2 "Start" menu: a
  648×639 panel, dark background `#242424`, a 48 px left rail with canvas icons
  (menu, account, documents, pictures, settings, power), a 296 px app column
  with a 32 px search field and alphabetical sections `#`, A–Z, a 3×6 medium 96×96 tile
  area (5×6 when the list is hidden); tile order —
  pinned to taskbar → favorites on desktop (`desktop.toml`) →
  recent/history → others. Hover/selection `#3c3c3c`/accent `#0078d4`,
  Inter font, a manual visible-rows window with wheel scrolling and auto-scroll
  to the selected item, selection shown only after navigation/query input.
- **Opening, focus and closing.** `Layer::Overlay`, anchor bottom+left,
  `size` 648×639, `margin.bottom = panel.height + panel.margin` (40 px above
  the taskbar), `KeyboardInteractivity::Exclusive` — input works above
  any window. Since iced/softbuffer only provides XRGB8888, for clicking outside
  the panel an internal `--backdrop` mode was added: a transparent ARGB8888 `Layer::Top`
  covering the whole output on `layershellev`, which on press sends
  `dismiss` and exits when stdin closes together with the parent. Escape, a click outside
  the panel, focus loss and a launch close the menu; a click on the panel does not
  fall through into the backdrop. Single-instance socket `$XDG_RUNTIME_DIR/lumen-launcher.sock`:
  a second launch (Super with the menu open) sends `toggle` and closes
  the current menu without opening a duplicate; the socket is removed on exit.
- **Launching and CLI.** `desktop::launch_with_terminal` (parsing `Exec`, field codes,
  `Terminal=true`, `Path`, terminal from config / `$TERMINAL` / `qterminal`),
  `--query <TEXT>`, `--dmenu` (lines from stdin), `--config`, `--check-config`,
  `--version`, `--help`. `app_icons.rs`/`desktop.rs`/`lumen-config` extended
  for the launcher (`LauncherConfig`, icon resolver, shared launching).
- **Verification in nested headless labwc (isolated XDG, `vkbd`/`vptr`).**
  The panel is at 648×639 at the bottom left above the 40 px taskbar; typing `f i r e`
  filters the list and shows selection; Escape closes; a click outside the panel
  closes the launcher and backdrop; a click on an empty panel area does not close;
  clicking a tile launches an app and closes the menu; a second launch
  closes the open menu; the socket and helper are removed after exit.
- **Measurements (release).** Launcher VmRSS ≈ 21.3 MB (VmHWM ≈ 24.6 MB), backdrop
  ≈ 6.7 MB; 600 `.desktop` files: load 9.36 ms, search 0.46 ms; release binary
  ≈ 5.9 MiB; tests — 119; `./scripts/check.sh` is green.
- **Delivery to the user.** Release installed to `~/.local/bin/lumen-launcher`;
  in `~/.config/labwc/rc.xml` (backup `rc.xml.bak-lumen`) the `W` binding was changed from
  LXQt fancymenu to `lumen-launcher`, `W-space` added; config reloaded by
  labwc via `SIGHUP`. The panel "Start" button launches `lumen-launcher` from PATH.
- **Commits:** `886f025` (`feat(launcher): add Windows 10 style Start menu`),
  `f4e1785` (`docs: record Phase 3 completion and launcher status`); CI run
  `52908227578` — success (fmt + clippy + test + release build).

### 2026-12-31 — Phase 1–3 polish based on scenario UI tests

- **Scenario UI tests (nested headless labwc, isolated XDG,
  `vkbd`/`vptr` from `/tmp/opencode/lumen-tools`, outside the repo).**
  - Panel and supervisor: `lumen-session` started `panel`/`wallpaper`/`desktop`
    (panel first frame 5.5 ms); the `qterminal` window appeared in tasks,
    the task context menu opened and "Pin to taskbar" wrote
    `pinned.toml`, the pinned button launches/minimizes the app;
    workspace switching via `ext-workspace-v1` works; hot reload of
    `[panel]` (height/color) and `[wallpaper]` (image/color) applies without
    a restart; `kill -9`/`SIGTERM` of a child restarts it after 1 s;
    `SIGTERM` of the supervisor stops all components and exits without leftovers.
  - Desktop: context menus for empty space and an icon, dragging
    an icon to another column with `desktop.toml` saved, adding and removing
    `.desktop` files is picked up by hot reload.
  - Launcher: opening via `Super`, search and selection, Enter launches exactly one
    process and writes one entry to `launcher-history.toml` (fixed double
    Enter), Escape/outside click/Super toggle close the menu and remove
    the backdrop, the collapsed tile list toggles on click, `--dmenu` selects
    a line, the "Documents"/"Pictures" rail opens the XDG folder, and when it is
    missing — `$HOME` (no `xdg-open` errors), a custom
    `user-dirs.dirs` is respected.
- **Fixes and improvements.**
  - `lumen-launcher`: removed the duplicate `.on_submit` on the search field (Enter
    is handled once in `window_event`); rail: "Home" opens the
    home folder, "Power" launches `wlogout`/`lxqt-leave` with a fallback to
    `labwc --exit` (previously no-ops), settings search expanded by id and
    localized names (`Настройки`, `Параметры`, `Settings`, …).
  - `lumen-apps`: XDG order `XDG_DATA_HOME` → `XDG_DATA_DIRS`, recursive
    traversal of `.desktop` subdirectories and shadowing by the first directory (including
    `Hidden=true`); shared `user-dirs.dirs` parser for Documents/Pictures.
  - `lumen-config`: a missing `config.toml` no longer writes noise to the log.
  - Removed emoji from public files (`banner()`, config and script comments,
    `docs/ARCHITECTURE.md` heading), script output — `[ok]`/`[--]`.
- **Checks.** `cargo fmt --all -- --check`, clippy, 122 tests and release build
  (`-j 1` due to memory shortage during LTO) — green. Release binaries: `panel`
  ≈ 7.1 MiB, `wallpaper` ≈ 5.9 MiB, `desktop` ≈ 5.3 MiB, `launcher` ≈ 6.2 MiB,
  `session` ≈ 442 KB.
- **Commits:** `77be0b4` (`fix(launcher): handle Enter once and wire rail actions`),
  `31849b9` (`fix(apps): follow XDG precedence when scanning desktop files`),
  `627e31b` (`fix(config): keep missing config quiet`),
  `bb4f898` (`chore: drop emoji from public text and scripts`),
  `c18a1fe` (`docs: record Phase 1-3 scenario tests and fixes`); CI run
  `52927030988` — success.

### 2026-12-31 — tile folders, drag&drop, power menu and taskbar button order

- **Panel: reordering buttons by dragging.** Tasks and pinned apps
  in the tasks zone can be dragged (6 px threshold): `PanelSlot::slot_at`/`drop_target`
  find the target by coordinate, `PinnedStore::move_app` saves the new order of pinned
  apps in `pinned.toml`, the order of running tasks is stored in
  `Panel.task_order`; after a drag a false click is suppressed (`suppress_click`), and
  presses are handled via `PointerPressed`/`PointerReleased` so a drag
  does not turn into window activation. Verified in headless labwc: rearranging
  pinned apps persists in `pinned.toml`, running tasks change order
  (repeated drag after closing the labwc root menu).
- **Launcher: tile folders and layout.** Added `TileStore`
  (`launcher-tiles.toml` next to `config.toml`, `[[tile]] apps = [...]` and
  optional `name`): a record with multiple apps is a folder; when the file is absent,
  auto-layout applies (pinned → favorites → recent → others), the first change saves
  the file. A folder opens in the tile area with a "Back" button; Escape first closes the folder,
  then the menu. Drag&drop: from the list to a tile/folder or empty space, tiles onto a tile
  (merge into a folder) and onto a gap/edge (reorder); after a drag
  `Activate`/`OpenFolder` is suppressed. Tiles scroll separately from the list:
  the wheel over the tile area, the thumb and a track click in the right 8-px gutter
  (`TILE_GUTTER`, `SCROLLBAR_WIDTH`); with the list hidden — 5 columns.
- **Renaming an open folder.** Clicking the name in the header of an open folder
  turns it into a `text_input` with the current `record.name`; Enter or a click outside the field
  saves the trimmed name (empty restores the placeholder "Folder") via
  `after_tile_change()` and writes `launcher-tiles.toml`; Escape cancels editing.
  Enter in the rename field no longer closes the menu: `ActivateSelected`
  is ignored while editing is active or a folder is open. Verified in headless
  labwc (`vkbd type` + Enter): the menu stays open, the name in
  `launcher-tiles.toml` updates; Escape cancellation does not change the name.
- **Power menu.** In the rail — a custom flyout over the launcher: an opaque
  `#181818` scrim and a 300 px `#2b2b2b` card at the bottom left ("Sleep",
  "Shut down", "Restart", "Sign out"; `loginctl` with
  a fallback to `systemctl`, sign out — `labwc --exit`). Fixed two rendering/input
  bugs: `opaque()` now wraps only the card, so a click
  on the scrim outside it closes the menu (previously a full-screen `opaque` intercepted
  the press); the card's blur shadow is disabled because `iced_tiny_skia` draws
  the shadow without damage-area clipping and on hover redraws repeatedly darkened
  the flyout. Verified in headless labwc: hover over rows does not change the card color,
  clicking the header inside the card does not close the menu, a click on the scrim
  closes it, Escape closes it.
- **Super with a minimal PATH.** `configs/labwc/rc.xml` launches the launcher via
  `sh -c` looking up `$HOME/.local/bin/lumen-launcher`, then `PATH`; bindings
  `Super_L` (`onRelease`) and `W-space` work with the stripped labwc environment
  (backup of the user's `rc.xml` — `rc.xml.bak-lumen`).
- **Checks.** `./scripts/check.sh` green (fmt, clippy `-D warnings`, 133
  tests: apps 16, common 3, config 8, desktop 15, launcher 42, panel 34,
  session 8, wallpaper 7). UI tests — in nested headless labwc with
  isolated XDG and `vkbd`/`vptr`; the live labwc session was not switched.
- **Delivery and cleanup.** Release build `cargo build --release --workspace -j 1`
  passed (exit code 0), the updated `~/.local/bin/lumen-launcher` installed (6.2 MiB);
  test processes of the nested headless labwc (launcher, panel, `mousepad`,
  `file-roller`, nested labwc) stopped, the live labwc session PID 1601 was not
  affected.
- **Commits:** `059dc03` (`feat(panel): reorder taskbar items by dragging`),
  `e08d5c5` (`feat(launcher): add tile folders, drag and power flyout`),
  `17dd732` (`fix(labwc): find launcher with a minimal PATH`), `418d210`
  (`feat(launcher): rename tile folders and repair power flyout`), `5c25b68`
  (`docs: describe tile folders, power flyout and taskbar reordering`); CI run
  `52966635454` — success.

### 2026-12-31 — 656 px geometry, dragging within folders and Super verification

- **Tile geometry.** Launcher panel width increased from 648 to 656 px
  (`PANEL_WIDTH`), added `TILE_TRAILING_GAP = 8`: to the right of the third tile
  column there is now the same free gap as between columns, followed by
  the 8-px scrollbar gutter. Tile area 320 px, the 304 px grid is centered in
  `tile_area_width() - TILE_TRAILING_GAP - TILE_GUTTER`; with the list hidden
  still 5 columns.
- **Launcher drag&drop.** Added `DragSource::FolderApp(String)`: inside an
  open folder apps are reordered by dragging (including to the end of the list when dropped
  below the grid), and an app dragged onto the folder header is extracted as a separate
  tile right after it and the folder closes (`extract_folder_app`); the folder name is
  cleared if only one tile remains in it. The left 8-px edge of the first column acts
  as an insertion zone at the beginning, so a tile can be dragged to the very first
  position without merging with the first tile. `DragSource` stores its own `String`;
  all drag/drop paths are covered by tests (`lumen-launcher` — 45 tests).
- **Panel.** Drag logic extracted into `drag_group` and `reorder_task_ids`,
  added tests for group membership and reordering with index clamping
  (`lumen-panel` — 36 tests). Confirmed in headless labwc: dragging pinned
  apps saves the new order in `pinned.toml`, dragging two unpinned windows
  changes their order on the panel; after a drag the click is suppressed.
- **Super and the live session.** Nested headless labwc (`vkbd key Super`) opens
  `lumen-launcher` via the wrapper from `rc.xml`, Escape closes it. The live labwc
  PID 1601 reloaded the config via `labwc --reconfigure` (PID unchanged),
  the updated release installed to `~/.local/bin/lumen-launcher`, the panel in the
  live session restarted via `lumen-session` without stopping labwc
  (PID 1601 untouched). In the live session `vkbd key Super` opened the "Start" menu
  656×639, Escape closed it; screenshot — `/tmp/opencode/lumen-test/live-super2.png`.
- **Checks.** `./scripts/check.sh` green (fmt, clippy `-D warnings`, 138
  tests: apps 16, common 3, config 8, desktop 15, launcher 45, panel 36,
  session 8, wallpaper 7). Release build `cargo build --release --workspace -j 1`
  passed; 656×639 screenshots and drag UI scenarios verified in nested headless
  labwc with isolated XDG; test processes stopped, test layout
  restored from backup.
- **Commits:** `c4fdecd` (`fix(launcher): widen tile gap and refine folder drag`),
  `159cccd` (`docs: record 656 px launcher and folder drag`),
  `083850b` (`docs: note green CI for tile gap and folder drag`),
  `6e32ad7` (`docs: mark current CI run and final launcher fix commit`); CI run
  `52972105035` on `159cccd` and final run `52973824824` on `6e32ad7` — success.

### 2027-01-01 — launcher scrolling and smoothness, power menu, second session instance and shortcut

- **List and tile scrolling.** Added a custom `ScrollClip` widget
  (`crates/lumen-launcher/src/app.rs`): content is laid out at full height,
  shifted by `-offset` and drawn via `renderer.with_layer` with
  viewport clipping. Previously `container::clip(true)` in Iced did not clip drawing,
  so the last list item hid behind the bottom panel and scrolling did not reach
  the end; now the last list row is fully visible at maximum scroll (test
  `bottom_list_row_is_fully_visible_at_max_scroll`). The tile grid uses
  `TileWindow` with fractional offset, so tiles scroll pixel by pixel and the bottom
  row is reachable (`tile_scroll_is_pixel_smooth_and_bottom_row_is_reachable`);
  approximate `leading` spacers were removed.
- **Smooth scrolling and light animations.** The list and tiles now have
  current and target positions (`list_scroll`/`list_scroll_target`,
  `tile_scroll`/`tile_scroll_target`): the wheel and `ScrollBy` change the target,
  `AnimationTick` frames (16 ms) exponentially move the current position
  (`approach`, `SCROLL_STIFFNESS = 18`, threshold 0.35 px), the keyboard also smoothly
  brings the selected row into view; the scrollbar thumb moves position directly.
  Frame subscription is conditional (`animation_running()`), at rest the timer
  does not run. On the same tick the power menu appearance is animated
  (8 px slide and fade, `POWER_REVEAL_DURATION = 0.14` s,
  `ease_out_cubic`); tests `smooth_scroll_advances_gradually_and_stops_at_rest`,
  `power_flyout_slide_animates_and_stops_at_rest`.
- **Power menu.** The cause of non-working buttons — `loginctl` does not support the verbs
  `suspend`/`poweroff`/`reboot` (`Unknown command verb 'poweroff'.`).
  Now `system_power_verb`/`system_power_command` invoke
  `systemctl --no-block --no-ask-password <verb>`, "Sign out" —
  `labwc --exit`; `run_power_command` checks spawning and the exit code, an error
  is logged and shown in the menu card (`power_error`), the menu stays
  open. Tests: `power_actions_use_systemctl_for_system_verbs`,
  `power_command_reports_success_and_failure`,
  `power_failure_keeps_flyout_open_and_shows_error`. In nested headless
  labwc with a substituted `systemctl` (exit 1) the error display in the menu was confirmed;
  real suspend/poweroff/reboot were not executed.
- **Second session instance.** New module `crates/lumen-session/src/instance.rs`:
  `SessionLock::acquire` takes a non-blocking `flock` on
  `$XDG_STATE_HOME/lumen/session.lock`; a second `lumen-session` exits with
  `Ok(())` without launching components, the lock lives until process exit
  (`second_acquire_is_rejected_until_first_is_dropped`).
- **Desktop shortcut.** Created `~/Desktop/lumen.desktop` (Name=Lumen,
  Exec=`/home/marsel/lumen-de/target/release/lumen-session`,
  Icon=`/home/marsel/lumen-de/assets/logo/lumen-mark.png`, 0644). In headless
  labwc a double click on the icon started the session (panel/wallpaper/desktop),
  a second launch did not create a second instance.
- **UI verification (nested headless labwc, isolated XDG).** Confirmed:
  scrolling the list to the last app (the last row fully visible),
  scrolling tiles to the bottom row, smooth motion, power menu appearance,
  power error on `systemctl` failure, session launch from the desktop shortcut,
  absence of a second instance.
- **Checks.** `./scripts/check.sh` green (fmt, clippy `-D warnings`, 146
  tests: apps 16, common 3, config 8, desktop 15, launcher 52, panel 36,
  session 9, wallpaper 7); `cargo build --release --workspace -j 1` passed.
  Release binaries in `target/release` rebuilt, the fresh
  `lumen-launcher` installed to `~/.local/bin/lumen-launcher` (6.2 MiB);
  user configs were not changed.
- **Commits:** `b68fc70` (`fix(launcher): clip scroll views and animate power
  flyout`), `788ec78` (`fix(session): ignore duplicate session launches`),
  `6f87255` (`docs: describe smooth launcher and session lock`); CI run
  `53144739267` — success.

### 2027-01-01 — tile smoothness, menu reveal and future settings

- **Tiles.** Scrolling the tile grid uses the same exponential
  smoothing as the list (`tile_scroll`/`tile_scroll_target`, `approach`,
  `SCROLL_STIFFNESS = 18`); this is now covered by a separate test
  `tile_smooth_scroll_advances_gradually_and_stops_at_rest`. The thumb and track clicks
  on the scrollbar also smoothly move the position (`scroll_from_thumb` changes
  the target, not the current value); test
  `scrollbar_track_jumps_and_drag_moves_tile_scroll` verifies convergence to the target.
- **Menu reveal.** On opening, the launcher smoothly slides up from behind the
  taskbar: `open_reveal` (0→1, `OPEN_REVEAL_DURATION = 0.18` s,
  `OPEN_SLIDE = 24` px, `ease_out_cubic`) shifts the panel down via
  `ScrollClip` with a negative offset, the surface clips the bottom edge.
  The animation starts on `WindowOpened` (after surface mapping) on the same
  conditional 16 ms `AnimationTick` and is disabled at rest; the tick computes `dt` from
  processing time, so a queued tick after a stall does not fast-forward the animation
  at once; test `open_slide_animates_and_stops_at_rest`.
- **Future settings.** In `ROADMAP.md` (Phase 6), `README.md`,
  `docs/ARCHITECTURE.md` and `GUIDE.txt` it is recorded that smooth scrolling speed,
  menu reveal duration and amplitude, and the power menu will become
  configurable in `lumen-settings` — with a "performance" profile (fewer
  animations) and a "beauty" profile (more expressive transitions). Currently these are constants
  in `crates/lumen-launcher/src/app.rs`.
- **Checks.** `./scripts/check.sh` green (fmt, clippy `-D warnings`, 148
  tests: apps 16, common 3, config 8, desktop 15, launcher 54, panel 36,
  session 9, wallpaper 7). `cargo build --release --workspace -j 1` passed;
  after the final animation change `cargo build --release -p
  lumen-launcher -j 1` was rerun, the fresh `lumen-launcher` installed to
  `~/.local/bin/lumen-launcher` (≈5.9 MiB). In nested headless labwc on the
  release binary the menu reveal was confirmed (offset 24→13→5→0 px frame by frame)
  and smooth tile scrolling with a smooth scrollbar; the test labwc was stopped,
  the live session and user configs were not touched.
- **Commits:** `51bbca6` (`feat(launcher): smooth tile scrolling and animate menu
  opening`); CI run `53150260036` — success.

### 2027-01-01 — launcher opening without a black bar, folder trash and shared animations

- **Launcher opening without a black rectangle.** The previous reveal via a
  negative `ScrollClip` offset exposed an unpainted strip under the bottom
  edge of the surface. Now the layer-surface starts at height `PANEL_START_HEIGHT =
  PANEL_HEIGHT - OPEN_SLIDE` (615 px) and grows to 639 px via
  `Message::SizeChange((PANEL_WIDTH, height))` on the conditional `AnimationTick`
  (`open_surface_height`, `ease_out_cubic`, 180 ms). Content keeps the full
  `PANEL_HEIGHT` in `ScrollClip` without offset, so the bottom-anchored
  surface reveals the menu from bottom to top without a black bar; with
  `[ui] animations = false` the height is full immediately. Tests:
  `open_slide_animates_surface_height_and_stops_at_rest`,
  `disabled_animations_open_scroll_and_power_instantly`.
- **Trash in an open folder.** In the folder header, right after the name, a
  trash icon button appeared (`RailIconKind::Trash`); `Message::DeleteFolder`
  removes the `tile_records[index]` record from the layout, closes the folder, resets
  scrolling and saves `launcher-tiles.toml` via `after_tile_change`.
  Apps from the folder remain in the catalog and are available in the list. If the
  last layout record is deleted, `TileStore::reset()` deletes `launcher-tiles.toml`
  and returns automatic tiles, which are saved immediately. Tests:
  `deleting_open_folder_removes_record_closes_view_and_persists`,
  `deleting_the_only_folder_returns_to_individual_tiles`,
  `reset_removes_saved_layout`. In headless labwc verified deletion of a folder with
  the remaining record saved and a reset to automatic tiles after
  deleting the only folder.
- **Wheel and launcher rendering cost.** Continuous pixel events and
  discrete line events are separated into `Message::WheelPixels(f32)` and
  `Message::WheelLines(f32)`; zero deltas are dropped, pixel deltas
  are applied continuously, and a line notch is converted to `lines * WHEEL_LINE_PIXELS`
  (102 px) with subtraction of the paired pixel delta in the `WHEEL_PAIR_WINDOW = 15 ms` window
  and deduplication of trailing pixel events against a recent line event. During
  scrolling `ScrollClip::draw` slightly changes layer width by
  `0.001 * offset.abs().fract()` so Iced reports a single viewport damage rectangle
  instead of dozens of fragments: frame cost dropped from 15–38 ms and
  many layers to ~6–11 ms and 4 layers. Rail icons switched to
  `canvas::Cache` (key `RailIconKey`), tile scrollbar and panel frame
  are drawn as quads, app background — `#242424` without rail/panel background layers;
  idle CPU stays around 1–2% in headless verification. Tests:
  `wheel_notch_deduplicates_paired_pixel_and_line_events`,
  `wheel_over_tiles_scrolls_tiles_independently_of_the_list`,
  `touchpad_pixel_scrolling_and_expanded_columns_stay_smooth`.
- **Shared motion layer and setting.** Added `lumen_common::motion`:
  `FRAME_INTERVAL = 16 ms`, `ease_out_cubic`, `Fade<K>` with target/level/advance
  for hover transitions and immediate switching when animations are off.
  Added `[ui] animations = true` section to `lumen-config` (`UiConfig`,
  documented in `configs/lumen/config.toml`); panel, desktop and
  launcher apply it at startup and hot reload. Tests:
  `ease_out_cubic_clamps_and_hits_endpoints`,
  `fade_animates_between_targets_and_stops`, `clear_drops_all_levels_and_target`,
  `disabled_fade_switches_immediately`, `parses_ui_animations_toggle`.
- **Smooth panel transitions.** Hover on "Start", workspaces,
  pinned/running tasks and the power menu goes through `Fade<HoverId>` with
  `CursorLeft` and `AnimationTick`; the `iced::time::every(FRAME_INTERVAL)` subscription
  is active only while `hover_fade.animating()`, at rest there is no timer.
  `pointer_window` and `bar_hover_at`/`menu_hover_at` recompute hover on
  movement and surface change; zone divider width unified to
  `ZONE_DIVIDER_WIDTH = 17.0` in drawing and hit-testing. In headless labwc
  confirmed smooth highlight growth `32 → 44 → 51 → 53 → 55` and no
  CPU growth at rest.
- **Smooth desktop transitions.** Hover on icons and context menu rows
  is animated via `Fade`, the menu itself appears over 120 ms with `ease_out_cubic`,
  a 4 px shift and transparency. For frames added a condvar ticker
  `AnimationWake`/`spawn_animation_ticker` in `watch.rs`: at rest the thread sleeps on
  a condition variable, a tick is requested only during an active transition.
  Tests: `animations_advance_hover_and_menu_then_stop`,
  `disabled_animations_snap_hover_and_menu`. In headless labwc confirmed
  smooth hover fade and menu appearance frame by frame, and with
  `[ui] animations = false` — instant switching without intermediate frames.
- **Checks.** `./scripts/check.sh` green (fmt, clippy `-D warnings`, 161
  tests: apps 16, common 7, config 9, desktop 17, launcher 60, panel 36,
  session 9, wallpaper 7); `git diff --check` clean;
  `cargo build --release --workspace -j 1` passed, release binaries
  rebuilt, the fresh `lumen-launcher` installed to
  `~/.local/bin/lumen-launcher` (≈ 6.3 MiB). UI scenarios verified in nested
  headless labwc with isolated XDG: no black bar on opening
  (height frames 615→639), smooth scrolling of the regular and expanded tile grid,
  deleting a folder with the trash button and resetting the last record, panel and
  desktop hover transitions, context menu appearance, disabling animations via
  `[ui] animations = false`, and low idle CPU. The live session and user
  configs were not touched, temporary test layout files were deleted.
- **Commit:** `6e952b7` (`feat(ui): add configurable motion and polish launcher`);
  CI run `53164242057` — success.

### 2027-01-01 — remove desktop icon from its context menu

- **Icon context menu.** The desktop icon right-click menu now has a
  "Delete from desktop" entry after "Open location", separated by the same
  light divider. `MenuAction::Delete` calls `trash_desktop_file`: `gio trash --`
  moves the `.desktop` file to the XDG trash; if `gio` is unavailable, the file
  is removed directly and a warning is logged. On success the icon is removed
  from `items`, its entry is dropped from `positions` (saved to `desktop.toml`),
  the label cache, hover, drag, selection and menu state are cleared, and the
  context menu closes. On failure the icon stays in place and the error is
  logged.
- **Tests.** `icon_menu_offers_delete_from_desktop` checks the menu entry and
  action; `deleting_desktop_icon_trashes_file_and_updates_state` verifies icon
  removal, saved positions and menu/selection reset;
  `failed_desktop_icon_delete_keeps_item` checks that a failed delete leaves
  the desktop unchanged. In nested headless labwc with isolated XDG the icon
  context menu showed the new item, clicking it moved `alpha.desktop` to
  `Trash/files/alpha.desktop` with `Trash/info/alpha.desktop.trashinfo`, left
  the second icon in place and closed the menu. `./scripts/check.sh` is green
  (fmt, clippy `-D warnings`, 164 tests: apps 16, common 7, config 9, desktop
  20, launcher 60, panel 36, session 9, wallpaper 7).
- **Live session.** The running labwc session was updated immediately after
  the change: `lumen-session` and its panel/wallpaper/desktop children were
  restarted on the new release binaries without stopping `labwc` or the open
  terminal. The workflow in `GUIDE.txt` and `docs/STATUS.md` now records that
  code and config changes must be applied to the live session right away;
  `HANDOFF.local.md` has the same rule.
- **Commit:** `4b5d51e` (`feat(desktop): add remove-from-desktop context action`);
  CI run `53179468177` — success (attempt 2).

### 2027-01-01 — launcher context menus and desktop open-location fix

- **Desktop open location.** "Open location" previously called `xdg-open`
  without arguments, so it only printed usage. `location_command()` now passes
  the `.desktop` directory as the `xdg-open` argument (and working directory),
  so the file manager opens the containing folder. Test:
  `open_location_passes_directory_to_xdg_open`.
- **Launcher context menus.** Right-clicking an application list row or tile
  opens a positioned in-panel menu (`ContextMenu` + `ContextAction`) rendered
  in a `Stack` above a transparent click-catcher; the menu closes on an outside
  click, Escape, another right click, scrolling, search changes, folder changes
  and opening the power menu. List rows offer "Open" and "Open location"
  (`xdg-open` with the `.desktop` directory); a single tile adds "Delete tile";
  a folder tile offers "Open folder" and "Delete tile"; inside an open folder
  the menu removes that application from the folder. Deletion removes the tile
  record or folder app, updates/closes `folder_open`, resets
  `launcher-tiles.toml` after the last record and persists changes via
  `after_tile_change`. Tests:
  `right_click_list_app_opens_context_menu_and_escape_closes_it`,
  `right_click_tile_offers_delete_and_removes_tile_from_layout`,
  `right_click_folder_tile_offers_open_and_delete`,
  `right_click_folder_app_offers_delete_and_collapses_folder`.
- **Verification.** `./scripts/check.sh` is green (fmt, clippy `-D warnings`,
  169 tests: apps 16, common 7, config 9, desktop 21, launcher 64, panel 36,
  session 9, wallpaper 7). In nested headless labwc with isolated XDG and a fake
  `xdg-open`, clicking desktop "Open location" logged the Desktop directory as
  the argument; the launcher list menu opened and "Open location" passed the
  applications directory; the tile context menu showed "Delete tile" and removed
  `alpha` from `launcher-tiles.toml`. The nested test labwc was stopped.
- **Live session.** Release binaries were rebuilt; the fresh
  `lumen-launcher` was installed to `~/.local/bin/lumen-launcher` and
  `lumen-session` was restarted (new session 144201, panel 144203, wallpaper
  144204, desktop 144205) without touching `labwc` 2245 or `qterminal` 118236.
- **Commit:** `7bcaec9` (`feat(ui): add launcher context menus and fix desktop
  open location`); CI run `53184429743` — success.

## How to Continue

1. Read `README.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`, and this file.
2. Take the first open task from `ROADMAP.md` (currently — Phase 4, notifications and OSD).
3. After changes, run `./scripts/check.sh` and `cargo run -p lumen-ctl -- doctor`;
   after a green build, immediately apply the changes to the live labwc session
   (rebuild release and restart `lumen-session` or the affected service) without
   stopping labwc, unless the user asks otherwise.
4. Update checkboxes in `ROADMAP.md` and the journal entry in this file.
5. Commit changes in Conventional Commits style and push to `main`
   (before pushing, make sure CI and local checks are green).

---

<a id="russian"></a>

# Статус проекта

Последнее обновление: 2027-01-01.

## Кратко

| Область | Статус |
|---|---|
| Phase 0 — Bootstrap | завершена |
| Phase 1 — Panel POC | завершена: POC, multi-output, fractional scale, 30-мин soak пройден |
| Phase 2 — Window ops | завершена: задачи, закреплённые приложения, столы, батарея, звук, сеть, MPRIS «сейчас играет», зоны виджетов, обои и рабочий стол готовы |
| Phase 3 — Launcher | завершена: меню «Пуск» Windows 10, `.desktop`-каталог, fuzzy-поиск, история, плитки с папками и корзиной, drag&drop, переименование, скроллбар, меню питания, открытие без чёрной полосы, backdrop и single-instance |
| Workspace | 12 крейтов собираются, 169 тестов проходит |
| CI | `.github/workflows/ci.yml` (fmt + clippy + test + release), зелёный (run `53184429743` на `7bcaec9`) |
| Публичный репозиторий | https://github.com/mars74da4p/lumen-de |

## Что уже работает

- `cargo fmt --all -- --check` — без замечаний.
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений.
- `cargo test --workspace` — 169 тестов: `lumen-apps` (16), `lumen-common` (7),
  `lumen-config` (9), `lumen-desktop` (21), `lumen-launcher` (64),
  `lumen-panel` (36), `lumen-session` (9), `lumen-wallpaper` (7).
- `cargo build --release --workspace` — собирается; release-бинарники:
  `lumen-panel` ≈ 6.9 МиБ, `lumen-wallpaper` ≈ 5.9 МиБ, `lumen-desktop` ≈ 5.3 МиБ
  (с `tiny-skia`, `resvg`, `cosmic-text`), `lumen-launcher` ≈ 6.3 МиБ
  (Iced + tiny-skia + `layershellev`), `lumen-session` ≈ 443 КБ, `lumen-ctl` ≈ 292 КБ,
  заглушки ≈ 279 КБ.
- `lumen-ctl doctor` печатает отчёт об окружении, бинарниках и конфигах
  (включая `lumen-wallpaper` и `lumen-desktop`, без `swaybg`).
- Конфиги `configs/labwc/*.xml` и `configs/lumen/config.toml` проходят парсинг;
  `lumen-panel`, `lumen-wallpaper` и `lumen-desktop` с `--check-config` — `config ok`.
- Скрипты `scripts/*.sh` и `configs/labwc/autostart` проходят `bash -n`.
- Панель проверена во вложенном labwc (`WLR_BACKENDS=x11`, `WLR_RENDERER=pixman`,
  изолированный `XDG_RUNTIME_DIR`): Win10-вид, hot reload цвета, `SIGUSR1`,
  `kill -9` → перезапуск через `lumen-session`, `SIGTERM` сессии → остановка панели.
- Headless labwc (`WLR_HEADLESS_OUTPUTS=2`, два выхода 1280×720): панель создаёт
  layer-surface на каждом выходе, hot reload высоты применяется к обеим панелям.
- Fractional scale 1.5 через `zwlr_output_manager_v1` (тестовый helper вне репо):
  панель 40 logical px занимает 59 физических px, после reload 48 logical → 71 px,
  знак Lumen масштабируется (bbox 24×27 физических px), обе панели перерисовываются.
- Задачи `wlr-foreign-toplevel-management` проверены в headless labwc: окно
  `qterminal` появляется в панели, второе окно добавляет вторую кнопку, закрытие
  убирает кнопку; виртуальный указатель (`wlr-virtual-pointer`) кликом сворачивает
  активную задачу и разворачивает её обратно; клик по «Пуск» запускает
  `lumen-launcher` (заглушка) без зомби-процессов.
- Иконки приложений в задачах: `app_icons.rs` находит `.desktop` по `app_id`
  (также по `StartupWMClass`), берёт `Icon=` и ищет SVG/PNG в теме иконок
  (`Papirus-Dark` из GTK-настроек, `Inherits`, fallback по XDG-каталогам);
  в кнопке задачи 16 px иконка + подпись, при отсутствии иконки — контур окна.
- Рабочие столы отделены от задач вертикальным разделителем 1×18 px; активный
  стол подчёркнут белой полосой 2 px, цифра выровнена по центру ячейки, фон
  подсвечивается только при наведении.
- Рабочие столы `ext-workspace-v1` проверены в headless labwc с 4 столами
  (`configs/labwc/rc.xml`): панель показывает кнопки 1–4, активный стол
  подчёркнут белой полосой, клик переключает стол (активность подтверждена
  отдельным клиентом `ext-workspace-v1`).
- В панели задач показываются только окна активного рабочего стола:
  `wlr-foreign-toplevel-management` не сообщает стол окна, поэтому панель
  назначает новые окна текущему активному столу и через 40 мс после смены
  стола переназначает активному окну новый стол (`task_workspaces` в `app.rs`).
- По правому клику на кнопке задачи открывается контекстное меню в духе
  Windows 10 (`xdg_popup` над панелью у курсора): «Свернуть», «Развернуть»,
  «Восстановить», «Закрыть» с иконками; состав пунктов зависит от состояния
  окна, меню закрывается после действия и при клике вне него.
- Закрепление приложений на панели: контекстное меню задачи предлагает
  «Закрепить на панели» (для закреплённой кнопки — «Открепить от панели»),
  список хранится в `pinned.toml` рядом с активным `config.toml` и переживает
  перезапуск панели. В покое закреплённое приложение показывает только значок
  на кнопке 48 px; при запуске оно не дублируется, а разворачивается в общую
  кнопку 200 px с иконкой и подписью окна. Несколько окон одного приложения
  группируются: клик активирует/сворачивает группу, в меню есть «Закрыть все
  окна». Запуск идёт через `.desktop` (`desktop.rs`: `Exec=`, field codes,
  `Terminal=true`, `Path=`) с fallback на `app_id` как программу. Правый клик
  по значку без окон открывает меню «Запустить» / «Открепить от панели».
- Обои (`lumen-wallpaper`): собственный слой `Layer::Background` на каждом выходе
  (Iced + `iced_layershell`, `daemon` + `AllScreens`, `exclusive_zone = -1`,
  `events_transparent = true`), PNG/JPEG в режимах `fill`/`fit`/`stretch` или
  сплошной цвет из `[wallpaper]`; hot reload `config.toml` + `SIGUSR1`; при
  ошибке загрузки картинки рисуется цвет и пишется лог; проверено в живой
  сессии labwc (обои видны сквозь прозрачный `Bottom`-слой рабочего стола).
- Рабочий стол (`lumen-desktop`): прозрачный `Layer::Bottom` на `layershellev`
  с собственными `wl_shm`-буферами `Argb8888` (Iced/softbuffer даёт только
  XRGB8888 и закрывал обои чёрным), рендер `tiny-skia` + `resvg`/`usvg` + `cosmic-text`;
  колоночная сетка иконок `.desktop` из `XDG_DESKTOP_DIR` (fallback `~/Desktop`),
  иконки без постоянной рамки, голубой hover и выделение, подписи с обрезкой до
  24 символов, кэш иконок и подписей по масштабу. Input region — вся поверхность
  слоя: ЛКМ по пустому месту запускает резинку выделения (пересечённые иконки
  выделяются уже при протягивании), Ctrl+клик добавляет/убирает иконку; ПКМ
  открывает собственные меню рабочего стола и иконок в ARGB-буфере (светлый фон,
  hover, разделители). Двойной клик (`< 400 мс`) запускает приложение через
  `lumen-apps::desktop`; перетаскивание (порог 8 px) переносит одиночные иконки
  и группы по сетке с сохранением позиций в `desktop.toml`, drop над панелью
  (6 px) добавляет `PinnedApp` в `pinned.toml` без дублей; панель подхватывает
  закрепление через inotify (`PinnedChanged`) без перезапуска. Hot reload
  каталога и конфига + `SIGUSR1`; проверено в живой сессии labwc (9 иконок,
  drag `btop++` на панель → `btop` появился в панели, перемещение иконок,
  резинка выделения, меню и открепление/hot reload). В меню иконки также есть
  пункт «Открыть расположение», который запускает `xdg-open` с каталогом
  `.desktop`-файла в качестве аргумента (и рабочего каталога), и «Удалить с
  рабочего стола»: он переносит `.desktop`-файл в XDG-корзину через `gio trash`
  (или удаляет напрямую, если `gio` недоступна), убирает иконку, её позицию и
  выделение, закрывает меню и сохраняет `desktop.toml`; оба проверены во
  вложенном headless labwc.
- Прокрутка лаунчера: список приложений и сетка плиток рисуются через
  собственный виджет `ScrollClip` с настоящей обрезкой по вьюпорту
  (`renderer.with_layer`), поэтому последний элемент списка при максимальной
  прокрутке виден целиком и не уходит под панель; зона плиток прокручивается
  попиксельно. Колесо и клавиатура плавно подводят позицию к цели
  (экспоненциальное сглаживание, `SCROLL_STIFFNESS = 18`); непрерывные pixel-события
  и дискретные line-события разведены (`WheelPixels`/`WheelLines`), парные события
  одного щелчка дедуплицируются, а ползунок и трек скроллбара тоже плавно
  подводят позицию плиток. На время прокрутки `ScrollClip` объединяет damage
  в один прямоугольник вьюпорта; иконки рейки рисуются через `canvas::Cache`,
  скроллбар и рамка — квадами. Подписка на кадры 16 мс включается только на
  время анимации и отключается в покое (idle CPU остаётся низким).
  Меню при открытии плавно вырастает снизу: поверхность стартует высотой 615 px
  и увеличивается до 639 px через `SizeChange` (`ease_out_cubic`, 180 мс), а
  содержимое полной высоты 700 px обрезается `ScrollClip`, поэтому чёрной полосы
  под меню не видно. В открытой папке кнопка-корзина рядом с названием удаляет
  папку из раскладки (приложения остаются в каталоге); удаление последней записи
  сбрасывает `launcher-tiles.toml` и возвращает автоматические плитки.
  Переключатель `[ui] animations = false` отключает анимации лаунчера, панели и
  рабочего стола мгновенно, в том числе при hot reload.
- Контекстные меню лаунчера: правый клик по строке списка приложений или плитке
  открывает меню внутри панели поверх прозрачного перехватчика кликов (`Stack`):
  строки списка предлагают «Открыть» и «Открыть расположение» (запускает
  `xdg-open` с каталогом `.desktop`), одиночные плитки добавляют «Удалить
  плитку», плитки-папки предлагают «Открыть папку» и «Удалить плитку», а внутри
  открытой папки пункт меню удаляет приложение из папки. Меню закрывается по
  клику вне, Escape и повторному правому клику; удаление сохраняет
  `launcher-tiles.toml`, закрывает или переиндексирует открытую папку, а
  последняя запись возвращает автоматические плитки. Проверено во вложенном
  headless labwc с изолированными XDG (меню плитки и строки списка, удаление
  плитки, удаление приложения папки).
- Меню питания лаунчера: «Спящий режим», «Завершение работы» и «Перезагрузка»
  выполняются через `systemctl --no-block --no-ask-password suspend|poweroff|reboot`
  (у `loginctl` нет этих глаголов), «Выход из системы» — `labwc --exit`. Команда
  запускается вне UI-потока, ошибка запуска или ненулевой код возврата
  показываются в карточке меню, меню остаётся открытым; карточка появляется с
  лёгким слайдом и fade (`ease_out_cubic`, 140 мс) на том же условном тике.
- `lumen-session` держит `flock` на `$XDG_STATE_HOME/lumen/session.lock`:
  повторный запуск (например, по ярлыку при уже работающей оболочке) тихо
  завершается, не поднимая вторую панель; блокировка снимается ядром при выходе.
- На рабочем столе пользователя создан ярлык `~/Desktop/lumen.desktop`
  («Lumen», иконка `assets/logo/lumen-mark.png`), запускающий
  `~/lumen-de/target/release/lumen-session`; проверено во вложенном headless
  labwc: двойной клик поднимает сессию (panel/wallpaper/desktop), повторный
  запуск блокируется `flock`.
- Системные виджеты проверены в headless labwc с реальными сервисами: UPower
  (`DisplayDevice`: 97%, charging), NetworkManager (Wi-Fi, сила сигнала) и
  PipeWire (`wpctl`, 43%, обновления через `pactl subscribe`) — в трее справа
  видны иконки Wi-Fi, громкости с процентом и батареи с процентом; при зарядке
  на батарее зелёная молния по центру, чуть выходящая за контур. Зоны
  `[panel.widgets]` работают: по умолчанию часы справа (Win10-вид), hot reload
  с `center = ["clock"]` переносит часы в центр, порядок виджетов берётся из
  конфига, неизвестные имена пропускаются.
- MPRIS-индикатор «сейчас играет»: фоновый поток `lumen-mpris` на `zbus`
  слушает `NameOwnerChanged` и `PropertiesChanged` (`org.mpris.MediaPlayer2.Player`),
  читает `PlaybackStatus`, `Metadata`, `Identity`; активный плеер выбирается
  по правилу `Playing` > `Paused`, затем по свежести изменения, затем по имени
  шины. Виджет `mpris` (по умолчанию первый справа) показывает иконку ноты и
  подпись `Artist — Title` (обрезка до 24 символов, фиксированная ширина 170 px),
  на паузе приглушён, при `Stopped` или отсутствии плеера скрыт; клик отправляет
  `PlayPause` активному плееру. Проверено в живой сессии labwc с фейковым
  MPRIS-плеером: появление, смена статуса через `PropertiesChanged` и через клик,
  пауза, сокрытие при `Stopped`, исчезновение при завершении плеера.

## Замеры Phase 1 (release, вложенный/headless labwc)

| Метрика | Значение | Цель |
|---|---:|---:|
| RSS панели (idle) | 8.6–8.9 МБ (VmHWM 11.6–11.8 МБ) | ≤ 40 МБ |
| Idle CPU панели (5 с) | 0.00% | ~0% |
| Первый кадр (`first view after`) | 5.8–6.1 мс | < 300 мс |
| RSS панели с задачами (idle, 2 выхода, scale 1.5) | ≈ 8.8 МБ | ≤ 40 МБ |
| Размер release-бинарника `lumen-panel` | ≈ 5.2 МБ (с виджетами и `zbus`; было 4.1 МБ) | — |
| Размер release-бинарника `lumen-session` | ≈ 436 КБ | — |

30-минутный soak (2 выхода, scale 1.5, headless labwc, опрос раз в минуту):
1803 с, панель жива; RSS старт 9.0 МБ, пик 9.3 МБ, после ~6 мин плато 5.6–6.5 МБ
без роста до конца, VmHWM 11.4 МБ неизменен, CPU 35 тиков за 1803 с ≈ 0.02%.
Подробности — в `HANDOFF.local.md` и журнале ниже.

Замеры после добавления виджетов (release, headless 1 выход, реальные сервисы):
RSS ≈ 9.6 МБ (VmHWM 12.8 МБ), idle ≈ 0% CPU; release `lumen-panel` ≈ 5.2 МБ
(рост из-за `zbus`).

Замеры после добавления иконок приложений и зелёной молнии (2026-12-30,
release в реальной labwc-сессии): RSS ≈ 12.7 МБ, release `lumen-panel` ≈ 6.6 МБ
(добавлены `svg`/`image-without-codecs` и `image` с PNG для иконок приложений);
тесты — 42.

Замеры после MPRIS-индикатора (2026-12-30, release в реальной labwc-сессии):
RSS ≈ 11.0 МБ в простое (≈ 12.9 МБ при активном тестовом плеере), VmHWM ≈ 15.1 МБ,
поток `lumen-mpris` спит в D-Bus-await, idle CPU ≈ 0% (1 тик за 10 с);
release `lumen-panel` ≈ 6.8 МиБ; тесты — 88.

Замеры Phase 3 (2026-12-31, release):
- `lumen-launcher` в headless labwc (1280×720): VmRSS ≈ 21.3 МБ (VmHWM ≈ 24.6 МБ),
  прозрачный `--backdrop` helper ≈ 6.7 МБ; суммарно ≈ 28.0 МБ. На 1920×1080
  буфер backdrop больше на ≈ 4.6 МБ, RSS самого лаунчера не меняется.
- 600 `.desktop`: загрузка каталога 9.36 мс, среднее время поиска 0.46 мс
  (`search::rank` с fuzzy), то есть выдача укладывается в < 10 мс (цель < 100 мс).
- Размер release-бинарника `lumen-launcher` ≈ 5.9 МиБ; тесты — 119.

## Текущее состояние компонентов

| Компонент | Состояние |
|---|---|
| `lumen-common` | XDG-пути (`LumenPaths`), включая `state_home`/`state_dir`/`session_log()`, константы, `banner()`, хелперы; общий модуль `motion` (`FRAME_INTERVAL`, `ease_out_cubic`, `Fade`) |
| `lumen-config` | `Config`, `PanelConfig`, `PanelPosition`, `WidgetsConfig`, `ClockConfig`, `UiConfig` (`[ui] animations`), `WallpaperConfig`/`WallpaperMode`, `Rgb`; загрузка TOML с лимитом 256 КиБ, ошибки без паник |
| `lumen-apps` | общий код приложений: `.desktop` (`load_file`, `XDG_DESKTOP_DIR`, запуск), иконки тем, `PinnedStore` (`pinned.toml`) |
| `lumen-ctl` | `doctor`, `version`, `help`; вывод в стиле `[ok]` / `[--]` / `[!!]` |
| `lumen-panel` | layer-shell панель в стиле Windows 10 (знак Lumen, часы/дата, задачи с иконками приложений только активного рабочего стола, контекстное меню задачи «Свернуть/Развернуть/Восстановить/Закрыть» и закрепление приложений в `pinned.toml` с hot reload, перетаскивание закреплённых и запущенных кнопок для смены порядка, рабочие столы, сеть/звук/батарея с зелёной молнией при зарядке, MPRIS-индикатор «сейчас играет» с `PlayPause` по клику, зоны `[panel.widgets]`, плавные hover-переходы с условным тиком 16 мс и отключением через `[ui] animations`), панель на каждом выходе (`daemon` + `StartMode::AllScreens`), fractional scale, `--config`/`--check-config`, inotify hot reload + `SIGUSR1`, `lumen-launcher` по клику с reaper-потоком, задачи `wlr-foreign-toplevel-management` (клик — активация/сворачивание), столы `ext-workspace-v1` (клик — переключение), статус через UPower/NetworkManager/PipeWire (`zbus`, `wpctl`/`pactl`), MPRIS через `zbus` |
| `lumen-wallpaper` | обои на `Layer::Background` каждого выхода: PNG/JPEG (fill/fit/stretch) или цвет из `[wallpaper]`, hot reload + `SIGUSR1`, click-through, fallback на цвет при ошибке картинки |
| `lumen-desktop` | иконки `.desktop` из `XDG_DESKTOP_DIR` на прозрачном `Layer::Bottom` (ARGB8888 через `layershellev`), колоночная сетка, hover/выделение с плавным fade, двойной клик — запуск, drag иконок и групп с `desktop.toml`, drag на панель — закрепление в `pinned.toml`, резинка выделения с живым предпросмотром, собственные меню рабочего стола и иконок с появлением 120 мс (слайд 4 px и fade) и условным condvar-тикером, удаление иконки с рабочего стола переносит `.desktop`-файл в XDG-корзину, hot reload + `SIGUSR1`, отключение анимаций через `[ui] animations` |
| `lumen-launcher` | меню «Пуск» в стиле Windows 10 (656×639, рейка 48 px, поиск, алфавитный список с секциями, сетка medium-плиток 3×6 из закреплённых/избранных/недавних с промежутком 8 px справа от третьей колонки, папки и `launcher-tiles.toml`, drag&drop из списка и плиток, перестановка и извлечение приложений в открытой папке, inline-переименование папки, кнопка-корзина для удаления открытой папки с возвратом к автоматическим плиткам после удаления последней записи, отдельный скроллбар и колесо над плитками с дедупликацией line/pixel-событий, плавная прокрутка списка и плиток с настоящей обрезкой по вьюпорту и объединением damage, открытие ростом высоты layer-surface без чёрной полосы, встроенное меню питания с лёгкой анимацией появления, командами `systemctl` и показом ошибки, hover/выделение), каталог `.desktop` из XDG с `NoDisplay`/`Hidden`/`OnlyShowIn`/`NotShowIn` и локализацией, fuzzy-поиск с debounce 55 мс, история запусков, `--dmenu`/`--query`/`--check-config`, `KeyboardInteractivity::Exclusive`, прозрачный ARGB8888 backdrop на `Layer::Top` для клика вне, single-instance сокет-переключатель по `$XDG_RUNTIME_DIR/lumen-launcher.sock` |
| `lumen-notifyd` | заглушка, Phase 4 |
| `lumen-osd` | заглушка, Phase 4 |
| `lumen-settings` | заглушка, Phase 6 |
| `lumen-session` | запуск `lumen-panel`, `lumen-wallpaper` и `lumen-desktop` (опциональные отсутствующие пропускаются), лог в `~/.local/state/lumen/session.log`, независимый backoff 1→30 с на компонент, общий `SIGTERM`/`SIGINT`, защита от второго экземпляра через `flock` (`$XDG_STATE_HOME/lumen/session.lock`), `--panel`/`--wallpaper`/`--desktop`/`--log` |

## Проверка на машине разработки

- Дистрибутив: Arch Linux.
- `labwc 0.20.3` установлен (собраны `+xwayland`, `+nls`, `+rsvg`, `+libsfdo`, wlroots 0.20.3).
- Сейчас пользователь работает в чистой сессии labwc (`labwc` без LXQt);
  тесты панели проводились во **вложенном/headless** labwc с изолированными
  `XDG_RUNTIME_DIR`/`XDG_CONFIG_HOME`/`XDG_STATE_HOME`; по просьбе пользователя
  панель также запускалась в его сессии (`/tmp/opencode/lumen-live/config.toml`)
  и проверялась по скриншоту `grim`. В `~/.config/labwc/rc.xml` по явной просьбе
  пользователя бинд `W` переведён на `lumen-launcher`, добавлен `W-space`
  (бэкап `rc.xml.bak-lumen`); конфиг перечитан labwc через SIGHUP/`--reconfigure`;
  остальные пользовательские конфиги не менялись, `scripts/install-session.sh`
  не запускался.
- В `~/.config/labwc/` есть пользовательские конфиги (`rc.xml`, `menu.xml`,
  `autostart`, `environment`, `themerc`, `themerc-override`).
- `~/.config/lumen/` содержит `desktop.toml` и `pinned.toml` (не изменялись).
- Release-бинарник лаунчера установлен в `~/.local/bin/lumen-launcher`.

## Следующие шаги

1. Phase 4: `lumen-notifyd` (`org.freedesktop.Notifications`) и `lumen-osd`.
2. Пользователю проверить в живой сессии ввод в поле поиска (IME пока не
   проверялся); открытие по Super/клику «Пуск», корзину папки, удаление иконки
   через контекстное меню, плавные переходы панели/рабочего стола и
   `[ui] animations = false`; бинды перечитаны labwc.
3. `lumen-session`: добавить остальные компоненты (notifyd и т.д.) по мере их готовности,
   D-Bus activation и systemd units — в Phase 6.

## Принятые решения

- **labwc остаётся композитором.** Свой композитор не пишем; при нехватке IPC —
  сначала штатные протоколы/действия, потом обсуждение апстрима.
- **Один крейт = один бинарник.** Общий код — в `lumen-common`, `lumen-config`,
  `lumen-apps`; позже `lumen-theme` / `lumen-ipc`.
- **Обои и рабочий стол — собственные layer-shell сервисы.** `lumen-wallpaper`
  на Iced (`Layer::Background`), `lumen-desktop` на `layershellev` с собственными
  ARGB8888-буферами (Iced/softbuffer даёт только XRGB8888). `swaybg` не нужен.
- **UI-стек зафиксирован:** Iced 0.14 + `iced_layershell` 0.19.1 + `tiny-skia`
  (фичи `tiny-skia`, `crisp`, `smol`, `wayland`; `smol` executor; clipboard отключён).
  GTK4 + Relm4 + `gtk4-layer-shell` остаётся запасным вариантом для лаунчера/настроек,
  если Iced упрётся в IME или трей.
- **Анимации интерфейса — общий слой `lumen_common::motion`:** `Fade` и
  `ease_out_cubic` используются панелью, рабочим столом и лаунчером; кадры
  запрашиваются только на время перехода, а `[ui] animations = false` мгновенно
  отключает переходы и не запускает тикеры.
- **Внешний вид панели — Windows 10 taskbar:** плоская тёмная полоса `#202020`
  высотой 40 px без скруглений и тени, кнопка «Пуск» с фирменным знаком Lumen
  (стилизованная `L` в цвете `accent`) слева,
  часы и дата в две строки (12 px) в трее справа. Настраивается через `[panel]`.
- **Конфиги:** `~/.config/lumen/config.toml` для Lumen (serde + toml, неизвестные ключи
  игнорируются, лимит 256 КиБ, hot reload по inotify + `SIGUSR1`), `~/.config/labwc/*`
  для labwc, тема — `~/.local/share/themes/Lumen/labwc/themerc`.
- **Публичная документация:** русский язык, сдержанный технический стиль;
  локальные заметки и машинно-зависимый контекст — в gitignored-файлах
  (`*.local.md`).

## Журнал изменений

### 2026-12-29 — Phase 0 завершена

- Создан Cargo workspace (edition 2024, MSRV 1.85), 8 крейтов.
- Добавлены `lumen-common` и `lumen-ctl` (`doctor`/`version`/`help`).
- Добавлены стартовые конфиги labwc, тема Lumen (Catppuccin Mocha),
  пример `config.toml`.
- Добавлены скрипты `bootstrap.sh`, `check.sh`, `doctor.sh`, `install-session.sh`.
- Настроены CI (fmt + clippy + test + release build), MIT-лицензия, `.gitignore`.
- Инициализирован git, создан публичный репозиторий `mars74da4p/lumen-de`.

### 2026-12-29 — очистка документации

- Убраны черновые AI-заметки и лишние документы из публичного репозитория.
- README и ROADMAP переписаны в сдержанном техническом стиле.
- `lumen-ctl doctor` переведён на статусы `[ok]` / `[--]` / `[!!]`.
- История git переписана в один чистый коммит `08df91f`
  (`chore: initialize Lumen workspace`).

### 2026-12-29 — добавлен журнал статуса

- Добавлен `docs/STATUS.md` (этот файл) и правило обновлять его после каждого этапа.
- Локальный контекст для ассистентов вынесен в `HANDOFF.local.md` (в `.gitignore`).

### 2026-12-29 — добавлен GUIDE.txt

- В корень проекта добавлен `GUIDE.txt` — практический гайд по разработке
  и тестированию Lumen (сборка, workflow, вложенный labwc, отладка, чеклисты).
- Ссылка на гайд добавлена в `README.md`.

### 2026-12-29 — Phase 1: Panel POC (Windows 10 style)

- Добавлен библиотечный крейт `lumen-config` (serde + toml): `Config`, `PanelConfig`,
  `PanelPosition`, `WidgetsConfig`, `ClockConfig` (`format`, `date_format`,
  `tooltip_format`), `Rgb` (`#rrggbb`/`#rgb`), ошибки без паник, лимит 256 КиБ,
  6 юнит-тестов.
- `lumen-common`: `LumenPaths` получил `state_home`, `state_dir`, `session_log()`.
- `lumen-panel` реализован на Iced 0.14 + `iced_layershell` 0.19.1 + `tiny-skia` + `smol`:
  - layer-shell surface: anchor bottom/top + left/right, `size=(0,height)`,
    `exclusive_zone=height`, `KeyboardInteractivity::None`, `StartMode::Active`;
  - внешний вид в духе Windows 10: плоская тёмная полоса 40 px, кнопка «Пуск» с
    фирменным знаком Lumen слева, часы и дата в две строки справа; hover/pressed подсветка;
  - часы: обновление на границе минуты (`smol::Timer`), fallback на `%H:%M`/`%d.%m.%Y`
    при пустом/невалидном формате;
  - hot reload конфига: inotify-watcher в отдельном потоке (debounce 150 мс, следит
    за каталогом или ближайшим существующим предком) + `SIGUSR1`; ошибки парсинга
    логируются, прошлый конфиг сохраняется; смена высоты/позиции/margin применяется
    через `AnchorSizeChange`/`MarginChange`/`ExclusiveZoneChange`;
  - кнопка «Пуск» запускает `lumen-launcher` через `Command::new`; дочерний процесс
    переиспользуется отдельным потоком (`child.wait()`), чтобы не оставлять зомби;
  - CLI: `--version`, `--help`, `--config <PATH>`, `--check-config`; лог первого кадра
    `[lumen-panel] first view after … ms`.
- `lumen-session` v0: CLI `--panel`/`--log`/`--version`/`--help`; запуск панели
  (сосед по `current_exe`, затем `PATH`), лог в `~/.local/state/lumen/session.log`
  (stdout/stderr панели тоже туда), backoff 1→2→4→8→16→30 с со сбросом после 30 с
  стабильной работы, `SIGTERM`/`SIGINT` с graceful-остановкой панели (2 с, затем
  `SIGKILL`).
- Обновлён пример `configs/lumen/config.toml` под Windows 10-палитру и `date_format`.
- Тесты: 24 (2 + 6 + 10 + 6); `./scripts/check.sh` и release-сборка зелёные.
- Проверено во вложенном labwc (X11 backend, pixman, изолированные XDG-каталоги):
  - release-панель: RSS 8.6–8.9 МБ, VmHWM 11.6–11.8 МБ, idle CPU 0.00% за 5 с,
    первый кадр 5.8–6.1 мс;
  - hot reload цвета (`#202020` → `#7a1f9e`) и `SIGUSR1` — работают, вид подтверждён
    скриншотами; невалидный цвет логируется, старый конфиг сохраняется;
  - `kill -9` панели → `lumen-session` перезапускает её через 1 с (новый PID);
  - `SIGTERM` сессии → панель остановлена, сессия завершилась;
  - backoff на скрипте, падающем с кодом 3: 1, 2, 4, 8 с.
- Открыто: multi-output/fractional scale, 30-минутный soak, проверка клика по кнопке
  «Пуск» живым кликом.

### 2026-12-29 — фирменный знак Lumen в кнопке «Пуск»

- Добавлен собственный знак Lumen: стилизованная `L` с диагональным срезом
  (луч света), один замкнутый контур, `viewBox="0 0 24 24"`.
  Файлы: `assets/logo/lumen-mark.svg` (акцентный `#0078d7`),
  `assets/logo/lumen-mark-white.svg`, `assets/logo/lumen-mark.png` (512×512),
  описание геометрии — `assets/logo/README.md`.
- В панели знак рисуется через `iced` canvas (`crates/lumen-panel/src/logo.rs`,
  `LumenMark`, размер 24 px, цвет `[panel] accent`) вместо сетки 2×2.
  Для canvas добавлена фича `canvas` в `crates/lumen-panel/Cargo.toml`.
- Логотип выровнен по вертикальному центру кнопки и панели: в скриншоте 1920×1080
  панель занимает y 1008–1047 (центр 1027.5), знак — y 1019–1036 (центр 1027.5),
  отступы сверху и снизу по 11 px.
- Тесты: 25 (2 + 6 + 11 + 6); `./scripts/check.sh` и release-сборка зелёные.
- В `README.md` добавлен знак Lumen, обновлены `GUIDE.txt`, `ROADMAP.md`,
  `docs/ARCHITECTURE.md`.

### 2026-12-29 — CI после Phase 1

- В `.github/workflows/ci.yml` добавлена установка `libwayland-dev` и `libxkbcommon-dev`:
  без них `smithay-client-toolkit` не находит `xkbcommon.pc` на `ubuntu-latest`.
- Run `52548970926` (`80d336d`) — success; run `52549730903` (`6d9b9d8`) — success;
  run `52552272727` (`5d9809f`, знак Lumen) — success.

### 2026-12-29 — multi-output, fractional scale и задачи Phase 2

- `lumen-panel` переведён с `iced_layershell::application` на `daemon` +
  `StartMode::AllScreens`: layer-surface создаётся на каждый выход (и на новые
  при подключении). `Message` помечен `#[to_layer_message(multi)]`, id окон
  собираются через `iced::event::listen_with` (`Opened`/`Closed`), а
  `AnchorSizeChange`/`MarginChange`/`ExclusiveZoneChange` при hot reload
  отправляются каждому окну.
- Добавлен `crates/lumen-panel/src/tasks.rs`: отдельное Wayland-подключение в
  фоновом потоке (calloop + `calloop-wayland-source`), `wlr-foreign-toplevel-management`
  (заголовок, app_id, state active/minimized/maximized/fullscreen, закрытие).
  Клик по задаче: активная сворачивается (`set_minimized`), свёрнутая или
  неактивная — разворачивается и активируется (`unset_minimized` + `activate`).
  Если протокол недоступен, панель работает без задач и пишет одну строку в лог.
- В панели задачи рисуются в стиле Windows 10: кнопка 180 px, обрезка подписи
  до 22 символов с многоточием, активная — подсветка и синяя полоса снизу,
  свёрнутая — приглушённый текст. Убран дублирующий `.on_press` у «Пуск».
- Прямые зависимости `lumen-panel`: `wayland-client 0.31`,
  `wayland-protocols-wlr 0.3` (feature `client`), `calloop 0.14`,
  `calloop-wayland-source 0.4` — все уже были в дереве через `iced_layershell`.
- Проверки в headless labwc (изолированные XDG-каталоги):
  - 2 выхода (`WLR_HEADLESS_OUTPUTS=2`): две layer-surface, hot reload высоты
    40 → 48 меняет обе панели (48 px на каждой);
  - дробное масштабирование 1.5 (helper через `zwlr_output_manager_v1` вне репо):
    панель 40 logical px → 59 физических px, после reload 48 logical → 71 px,
    знак Lumen масштабируется вместе с панелью;
  - задачи: `qterminal` появляется в панели, второе окно добавляет вторую кнопку,
    закрытие убирает кнопку; виртуальный указатель (`wlr-virtual-pointer`) кликом
    сворачивает активную задачу (полоса исчезает) и разворачивает обратно;
    клик по «Пуск» запускает `lumen-launcher` без зомби-процессов.
- Тесты: 29 (3 + 6 + 14 + 6); `./scripts/check.sh` и release-сборка зелёные.
- Запущен 30-минутный soak (2 выхода, scale 1.5, опрос RSS/CPU раз в минуту);
  старт: RSS 9.0 МБ, VmHWM 11.4 МБ. Итог фиксируется после завершения.
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`.

### 2026-12-29 — рабочие столы (ext-workspace-v1)

- Добавлен `crates/lumen-panel/src/workspaces.rs`: отдельный фоновый поток со своим
  Wayland-подключением (calloop), `ext_workspace_manager_v1` (wayland-protocols 0.32,
  фичи `client`, `staging` — добавлены в `Cargo.toml`); отслеживаются id/name/state/
  capabilities/removed, снимок `Vec<WorkspaceInfo>` уходит в UI через `smol::channel`,
  клик отправляет `Command::Activate(id)` → `handle.activate()` + `manager.commit()`.
- В панели (слева, после «Пуск») — кнопки рабочих столов шириной 28 px: номер
  (1–4) или короткое имя (≤ 3 символов), активный стол подсвечен и подчёркнут
  синей полосой, urgent — акцентным цветом текста, hidden — приглушён.
  При недоступном протоколе панель работает без пейджера.
- В `configs/labwc/rc.xml` добавлены 4 рабочих стола (`<desktops number="4" />`).
- Проверено в headless labwc: 4 кнопки 1–4, клик по кнопке 2 переключает стол
  (подтверждено `ext-workspace-v1`-клиентом: state=active у «Рабочее пространство 2»,
  подчёркивание сдвигается на x 84–111).
- Тесты: 32 (3 + 6 + 17 + 6); `./scripts/check.sh` зелёный.
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.
- 2026-12-30 (позже): фиксированные слоты процентов батареи/громкости и
  прозрачная заливка полного канваса для корректного damage при сдвиге иконок;
  проверено по скриншоту `grim` (97% — без лишних пикселей у Wi-Fi).

### 2026-12-29 — батарея, звук, сеть и зоны виджетов

- Добавлен `crates/lumen-panel/src/status.rs`: три фоновых потока — батарея
  (UPower `DisplayDevice`: `IsPresent`, `Percentage`, `State`, события
  `PropertiesChanged` через `zbus` system bus), сеть (NetworkManager: `State`,
  `GetDevices`, тип устройства и сила сигнала Wi-Fi через `Device.Wireless` /
  `AccessPoint.Strength`), звук (`wpctl get-volume @DEFAULT_AUDIO_SINK@` +
  `pactl subscribe` для событий; дочерний `pactl` получает `PR_SET_PDEATHSIG`
  и не остаётся после выхода панели). Снимки идут в UI одним каналом
  `StatusUpdate`; при недоступном сервисе соответствующий виджет скрывается,
  в лог пишется одна строка `unavailable`.
- Добавлен `crates/lumen-panel/src/icons.rs`: иконки 16×16 на canvas —
  батарея с заполнением по проценту, динамик (волны или крест при mute),
  Wi-Fi (три дуги постоянного размера, внешние приглушаются по силе сигнала) /
  Ethernet-монитор.
- В `app.rs` раскладка панели переведена на зоны `[panel.widgets]`
  `left`/`center`/`right`: виджеты `launcher`, `workspaces`, `tasks`, `network`,
  `volume`, `battery`, `clock`; неизвестные имена пропускаются. Значения по
  умолчанию в `lumen-config` и `configs/lumen/config.toml` приведены к Win10:
  `left = ["launcher", "workspaces", "tasks"]`, `center = []`,
  `right = ["network", "volume", "battery", "clock"]`.
- Зависимости `lumen-panel`: `zbus ~5.13` (ветка 5.13.x — MSRV Rust 1.85,
  как у workspace; 6.x требует 1.89), `libc 0.2`.
- Проверено в headless labwc: трей показывает Wi-Fi, громкость 43% и батарею
  97% (charging); hot reload `center = ["clock"]`, `right = ["battery", "volume"]`
  перестраивает панель без перезапуска. `lumen-panel` в Release ≈ 5.2 МБ.
- Ресурсы: RSS ≈ 9.6 МБ, HWM ≈ 12.8 МБ, простой ≈ 0% CPU; деградация без
  сервисов проверена (виджеты скрыты, по одной строке `unavailable` в логе).
- Исправлен цикл hot reload в `watch.rs` (игнор `EventKind::Access`, фильтр по
  `config.toml`/каталогу `lumen`), +2 теста.
- Тесты: 38 (3 + 6 + 23 + 6); `./scripts/check.sh` зелёный.
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-29 — итог 30-минутного soak (Phase 1)

- Прогон: `/tmp/opencode/soak.sh 1800`, headless labwc, 2 выхода, fractional scale 1.5,
  опрос RSS/CPU раз в минуту; длительность 1803 с, `panel_alive=yes`.
- RSS: старт 9020 КБ, пик 9284 КБ (VmHWM 11428 КБ), к ~6-й минуте опустился до
  5584 КБ, затем плато 5584–6492 КБ до конца; роста памяти нет.
- CPU: 35 тиков (utime+stime) за 1803 с ≈ 0.02% одного ядра.
- Итог: Phase 1 закрыта; soak-чекбоксы отмечены в `ROADMAP.md`/`GUIDE.txt`/`README.md`.

### 2026-12-30 — иконки приложений, разделитель, молния батареи и воркспейсы

- Добавлен `crates/lumen-panel/src/app_icons.rs`: резолвер иконок задач по
  `app_id` → `.desktop` (`Icon=`, `StartupWMClass`) → тема иконок (`Papirus-Dark`
  из `~/.config/gtk-3.0/settings.ini`, `Inherits`, fallback), SVG и PNG; пути
  кэшируются в `Panel.app_icons`. В `Cargo.toml` добавлены `iced` features
  `svg` и `image-without-codecs`, зависимость `image 0.25` (только PNG).
- Кнопка задачи: 200 px, иконка 16 px + подпись до 20 символов с `…`; если иконка
  не найдена — canvas-заглушка `AppPlaceholder` (контур окна).
- Рабочие столы отделены от задач вертикальной чертой 1×18 px (alpha 0.18);
  кнопка стола больше не имеет постоянной подложки — фон только при наведении,
  активный стол подчёркнут белой полосой 2 px, цифра выровнена по центру ячейки.
- Батарея показывает зелёную молнию по центру, чуть выходящую за контур, пока
  подключён зарядник (`BatteryState::Charging | Full`; на `Discharging` молнии
  нет, в т.ч. при 100% без питания), с тёмным контуром для читаемости поверх
  белой заливки; `StatusIcon` получает цвет фона панели, добавлен тест
  `plugged_in_states_show_bolt`.
- Исправлено обновление батареи: UPower `DisplayDevice` не всегда присылает
  `PropertiesChanged` при смене состояния (панель могла залипнуть на старом
  `Full`/`Discharging`), поэтому `battery_loop` перечитывает `IsPresent`,
  `Percentage`, `State` раз в 2 с; при ошибке виджет скрывается и логируется
  `battery unavailable` (один раз до восстановления).
- Убрано дёрганье трея при смене числа цифр: процент батареи занимает слот
  фиксированной ширины (`BATTERY_LABEL_WIDTH = 32`, вмещает `100%`), процент
  громкости — `VOLUME_LABEL_WIDTH = 25` (вмещает `99%`). Иконки Wi-Fi, звука и
  батареи больше не сдвигаются при переходе `100%` ↔ `99%` и `28%` ↔ `9%`.
- Устранены «лишние пиксели» и обрезание иконок при сдвиге канвасов: в
  `StatusIcon::draw` и `AppPlaceholder::draw` добавлена прозрачная заливка
  полного прямоугольника канваса. Damage-трекинг iced для штрихов использует
  bounds пути без ширины штриха, поэтому при сдвиге иконки на прежнем месте
  оставался край дуги; теперь в damage входят старые и новые границы целиком.
- Иконка Wi-Fi перерисована: всегда три дуги постоянного размера (2.5/4.55/6.6
  в сетке 16×16, центр `(8, 11.2)`), при слабом сигнале внешние дуги
  приглушаются (alpha 0.35), а не исчезают. Иконка стала шире (11 px вместо
  9) и выровнена по вертикали со звуком и батареей (y 1056–1064 против
  1055–1064 у соседей на скриншоте `grim`).
- Добавлена кнопка «Показать рабочий стол» (Show desktop) в духе Windows 10:
  вертикальная полоса 12 px во всю высоту панели у правого края. Изначально
  была на 12% темнее фона, затем стала цвета знака Lumen (`accent`), а по
  просьбе пользователя — уже и чуть темнее: `accent * 0.85` (`#0066b7`; на
  скриншоте `grim` пиксель полосы `(0, 102, 183)` при логотипе `(0, 120, 215)`);
  hover/pressed светлеют на 0.06/0.12. Правая
  зона трея расширена до края (`padding [0, 0]` у `right_slot`, у часов остаётся
  свой padding 12 px). Клик сворачивает все видимые окна (`set_minimized`),
  повторный клик разворачивает только свёрнутые этим действием
  (`show_desktop_saved` в `tasks.rs`); выбор задачи в панели завершает режим,
  закрытые окна убираются из списка. Проверено в живой сессии: виртуальный
  указатель кликает полосу (1908, 1060) — qterminal сворачивается (рабочий стол
  чёрный), второй клик возвращает окно.
- Проверено в реальной сессии labwc по скриншотам `grim` (панель запускалась с
  `/tmp/opencode/lumen-live/config.toml`): видны иконка qterminal в задаче,
  разделитель, белая полоса под активным столом «1» по центру ячейки, зелёная
  молния на батарее; при 100% на зарядке (`Full`, питание подключено)
  молния есть, без питания (`Discharging`) — нет. При 97% (`Discharging`)
  проверено: Wi-Fi без артефактов, «97%» не обрезается и не сдвигает трей. Лог —
  `/tmp/opencode/lumen-live/panel.log`.
- Тесты: 42 (3 + 6 + 27 + 6); `./scripts/check.sh` зелёный; release
  `lumen-panel` ≈ 6.6 МБ, RSS в живой сессии ≈ 12.7 МБ.
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — фильтр задач по рабочему столу и контекстное меню

- **Фильтр по рабочему столу.** `wlr-foreign-toplevel-management` не передаёт
  рабочий стол окна, а `ext-workspace-v1` сообщает только активный стол
  (проверено по исходнику labwc 0.20.3). В `Panel` добавлена карта
  `task_workspaces: HashMap<u64, u64>` (id задачи → id стола): новые задачи
  назначаются текущему активному столу, при смене стола активное окно после
  задержки 40 мс переназначается новому активному столу (`ReconcileWorkspaces`,
  флаг `workspace_sync_scheduled` защищает от дублей таймеров). В зоне задач
  остаются только окна активного стола (`task_on_active_workspace`); пока нет
  снимка столов или назначения, задачи не скрываются. Ограничение эвристики:
  окна, открытые до запуска панели на других столах, и окна, перенесённые
  между столами без активации, могут определяться неверно; омнипрезентные окна
  отдельно не отслеживаются.
- **Контекстное меню задачи.** Правый клик по кнопке задачи открывает
  `xdg_popup` через `iced_layershell` (`Message::OpenTaskMenu` +
  `IcedNewPopupSettings`), привязанный к позиции курсора над панелью: для
  нижней панели `TopLeft`/`TopRight`, для верхней — `BottomLeft`/`BottomRight`.
  Пункты в стиле Windows 10: «Свернуть», «Развернуть», «Восстановить»,
  «Закрыть»; состав зависит от состояния окна (`task_menu_actions`: обычное —
  свернуть/развернуть/закрыть, развёрнутое — свернуть/восстановить/закрыть,
  свёрнутое — восстановить/развернуть/закрыть, свёрнутое развёрнутое —
  восстановить/закрыть). Иконки пунктов — canvas `MenuIcon` 12×12
  (`icons.rs`); действия отправляют команды `tasks.rs` `Minimize`, `Maximize`,
  `Unmaximize`, `Close` (`unset_minimized`/`set_maximized`/`unset_maximized`/
  `close`). Меню закрывается после действия, при клике по панели вне popup
  (`PanelPointerPressed`), при клике вне панели (compositor шлёт `popup_done`)
  и при исчезновении задачи.
- Проверено в живой сессии labwc (1920×1080, виртуальный указатель): меню
  открывается над кнопкой задачи у курсора (anchor_rect `x=275` при курсоре
  `x=285`, popup 190×110), «Свернуть» скрывает qterminal, «Восстановить»
  возвращает, «Развернуть» разворачивает окно, «Восстановить» возвращает
  обычный размер, «Закрыть» отправляет `xdg_toplevel.close`; клик по пустой
  панели и клик по окну закрывают меню. Переключение на стол 2 скрывает
  задачу стола 1; новое окно на столе 2 показывается только там, возврат на
  стол 1 снова показывает только исходное окно.
- Тесты: 45 (3 + 6 + 30 + 6); `./scripts/check.sh` зелёный.
- Коммит `6779ebc` (`feat(panel): filter tasks by workspace and add context menu`),
  CI run `52728110193` — success (2m38s).
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — закрепление приложений на панели

- **Хранилище и `.desktop`.** Добавлены `crates/lumen-panel/src/desktop.rs`
  (чтение `[Desktop Entry]` из XDG-каталогов: `Type`, `Name`, `Exec`, `Icon`,
  `StartupWMClass`, `Terminal`, `Path`, `Hidden`, `NoDisplay`; разбор `Exec=` с
  кавычками/экранированием и field codes `%c`, `%k`, `%i`, `%f/%u/...`;
  запуск с `Terminal=true` через `$TERMINAL -e` или `qterminal`; reaper-поток
  для дочернего процесса) и `crates/lumen-panel/src/pinned.rs` (`PinnedApp`
  `{app_id, desktop_id, name}`, `PinnedStore` с `pinned.toml` рядом с активным
  `config.toml`, атомарная запись через временный файл, дедупликация без учёта
  регистра). В `lumen-panel/Cargo.toml` добавлены `serde` и `toml`;
  `app_icons.rs` переведён на общий `desktop.rs` (`resolve_with(app_id,
  desktop_id)`).
- **UI закреплённых приложений.** В контекстном меню задачи появился пункт
  «Закрепить на панели» (`MenuIconKind::Pin`); у закреплённой кнопки —
  «Открепить от панели» (`Unpin`), у значка без окон — «Запустить» (`Launch`) и
  «Открепить от панели». Закреплённые приложения показываются в зоне `tasks`
  перед обычными задачами и остаются видимыми на всех рабочих столах. В покое
  это кнопка 48 px только с иконкой; при наличии окон приложения на активном
  столе она разворачивается в кнопку 200 px с иконкой и подписью активного
  (или первого) окна и нижней полоской (синяя — активна, приглушённая — просто
  запущено). Окна с тем же `app_id`/`desktop_id` не создают отдельных кнопок
  (нет дублей). Несколько окон группируются: клик по группе активирует окно
  или сворачивает все окна группы (`Command::ActivateGroup` в `tasks.rs`),
  правый клик даёт пункты окна + «Закрыть все окна» при нескольких окнах.
- **Персистентность и проверка.** Проверено в живой сессии labwc (release):
  «Закрепить на панели» в меню задачи (4 пункта, popup 190×144), запись
  `pinned.toml`; после сворачивания окна кнопка остаётся с подписью; при
  переходе на стол 2 закреплённый qterminal показывается только значком 48 px;
  клик по значку запускает qterminal через `.desktop`, кнопка разворачивается в
  кнопку 200 px с подписью без дубликата; «Закрыть» из меню закрывает окно, значок
  возвращается к 48 px; меню значка без окон — «Запустить» / «Открепить от
  панели»; после перезапуска панели закрепление сохраняется (`pinned.toml`
  читается при старте); «Открепить от панели» возвращает обычную кнопку задачи.
  Тестовые закрепления после проверки сняты, `pinned.toml` в тестовом каталоге
  удалён, исходное окно qterminal восстановлено.
- **Перетаскивание с рабочего стола** появится позже вместе с собственным
  сервисом обоев/рабочего стола; хранилище `PinnedStore` и формат `PinnedApp`
  уже рассчитаны на добавление приложения по `desktop_id`.
- Тесты: 55 (3 + 6 + 40 + 6); `./scripts/check.sh` зелёный. Release
  `lumen-panel` ≈ 6.6 МБ (6 968 520 байт), RSS в живой сессии ≈ 12.9 МБ.
- Коммит `4335214` (`feat(panel): pin applications to the taskbar`),
  CI run `52731849644` — success (2m0s). Release-панель пересобрана и
  перезапущена в живой сессии (`/tmp/opencode/lumen-live/panel.pid`, PID 21198
  на момент проверки).
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — обои, рабочий стол, drag-to-pin и супервизор сессии

- **Обои (`lumen-wallpaper`).** Новый крейт: Iced + `iced_layershell` (`daemon`,
  `StartMode::AllScreens`), `Layer::Background`, full-anchor, `size = Some((0, 0))`,
  `exclusive_zone = -1`, `keyboard_interactivity = None`, `events_transparent = true`.
  Конфиг `[wallpaper]` в `lumen-config`: `WallpaperConfig { image, color, mode }`,
  `WallpaperMode` (`fill`/`fit`/`stretch`); `image` поддерживает `~` и
  относительный путь от каталога конфига; PNG/JPEG через `image`; при ошибке
  загрузки остаётся цвет и пишется ошибка в лог. Hot reload конфига (inotify,
  `watch.rs`) + `SIGUSR1`. Тесты: 7.
- **Общий крейт `lumen-apps`.** `desktop.rs`, `app_icons.rs`, `pinned.rs`
  перенесены из `lumen-panel` и используются панелью и рабочим столом; добавлены
  `desktop::load_file(path)` и `desktop::user_desktop_dir()` (`XDG_DESKTOP_DIR` из
  `user-dirs.dirs`, fallback `~/Desktop`), `app_icons::resolve_entry`. Тесты: 14.
- **Рабочий стол (`lumen-desktop`).** Новый крейт на `layershellev 0.19.1`:
  `Layer::Bottom`, full-anchor, `size = Some((0, 0))`, `exclusive_zone = -1`,
  `KeyboardInteractivity::None`, собственные `wl_shm::Format::Argb8888`-буферы
  (`RequestBuffer` → `shm.create_pool`/`create_buffer`, запись пикселей
  `write_all_at` BGRA). Рендер: `tiny-skia` (ячейки 88×92, hover, ghost,
  синяя полоса попадания в панель), `resvg`/`usvg` для SVG-иконок, `image` для
  PNG, `cosmic-text` для подписей (12 px, тень, обрезка до 24 символов) и
  инициалов; кэш иконок и подписей по масштабу 1×/2×/3×. Input region через
  `wl_compositor.create_region` только на ячейки, поэтому клики и правый клик
  по пустому месту доходят до labwc. Двойной клик (`< 400 мс`) запускает
  приложение, drag (порог 8 px) при отпускании над панелью (`panel.position`/
  `height`/`margin` + 6 px) пишет `PinnedApp` в `pinned.toml` без дублей.
  Hot reload конфига и каталога + `SIGUSR1`. Тесты: 7.
- **Панель.** Следит за `pinned.toml` через inotify (`Message::PinnedChanged` →
  `reload_pinned`), закрепление с рабочего стола появляется без перезапуска.
  Тесты: 28.
- **`lumen-session`.** Супервизор расширен на `lumen-panel`, `lumen-wallpaper`
  и `lumen-desktop`; у каждого компонента свой счётчик сбоев и backoff
  1→2→4→8→16→30 с (сброс после 30 с стабильной работы), отсутствующие
  опциональные бинарники пропускаются с записью в лог, stdout/stderr детей
  пишутся в тот же лог; по `SIGTERM`/`SIGINT` всем детям шлётся `SIGTERM`,
  через 2 с оставшиеся добиваются `SIGKILL`. Флаги `--panel`, `--wallpaper`,
  `--desktop`, `--log`. Проверено на скриптах-заглушках: kill -9 панели →
  перезапуск только её через 1 с, остальные живы; SIGTERM супервизора
  останавливает всех. Тесты: 8.
- **Конфиги и утилиты.** `configs/lumen/config.toml` — секция `[wallpaper]`;
  `configs/labwc/autostart` больше не использует `swaybg`, запускает
  `lumen-session`, fallback — `lumen-notifyd`/`lumen-wallpaper`/`lumen-desktop`/
  `lumen-panel`; `lumen-ctl doctor` проверяет `lumen-wallpaper` и `lumen-desktop`,
  `swaybg` убран.
- **Живая проверка в сессии labwc:** обои видны сквозь прозрачный слой рабочего
  стола; 9 иконок из `~/Desktop` с подписями; правый клик по пустому месту
  открывает меню labwc; drag `btop++` на панель добавил `btop` в `pinned.toml`,
  release-панель показала его среди закреплённых; удаление записи из
  `pinned.toml` убрало кнопку без перезапуска; двойной клик и inotify-добавление
  файла проверены в изолированном `XDG_CONFIG_HOME`. Отладочные логи первого
  кадра удалены.
- Тесты: 74 (14 + 3 + 7 + 7 + 28 + 8 + 7); `./scripts/check.sh` зелёный,
  release-сборка workspace зелёная.
- Коммиты: `9c94080` (`feat(desktop): add wallpaper and desktop icon services`),
  `171b156` (`feat(session): supervise panel, wallpaper and desktop`),
  `d489a6c` (`docs: record wallpaper, desktop and session status`);
  CI run `52739829722` — success.
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — полировка рабочего стола в духе Windows 10

- **Иконки без постоянной рамки.** В покое у иконок нет подложки и рамки;
  при наведении — полупрозрачная голубая заливка (`#0078d7`, alpha 45) и
  светло-голубая рамка, у выделенных — более плотная заливка и яркая рамка
  (`#82cdff`), у перетаскиваемых — приглушённые оригинал и ghost-иконка.
- **Перемещение иконок.** Сетка стала колоночной (как в Windows 10); позиции
  хранятся в `desktop.toml` рядом с активным `config.toml`
  (`[[icon]] desktop_id/column/row`, атомарная запись через `.desktop.toml.tmp`).
  Drag с порогом 8 px переносит одну или группу выделенных иконок с привязкой к
  сетке и вытеснением занятой ячейки; drop на панель по-прежнему закрепляет
  приложение в `pinned.toml`. «Упорядочить значки» сортирует по имени и сбрасывает
  сохранённые позиции. Загрузка устойчива к новым файлам, дубликатам и выходам
  курсора за пределы сетки.
- **Полная поверхность ввода и собственные меню.** `lumen-desktop` больше не
  отдаёт пустой рабочий стол labwc: input region — вся поверхность слоя,
  клики обрабатываются в сервисе. ЛКМ по пустому месту — резинка выделения
  (синяя полупрозрачная рамка), пересечённые иконки выделяются; простой клик
  сбрасывает выделение; Ctrl+клик добавляет/убирает иконку, когда композитор
  доставляет модификаторы. ПКМ по пустому месту открывает собственное меню
  рабочего стола в стиле Windows 10 («Обновить», «Упорядочить значки»,
  разделитель, «Открыть терминал»), ПКМ по иконке — меню приложения
  («Открыть» жирным, «Закрепить на панели задач» / «Открепить от панели задач»,
  «Открыть расположение»). Меню рисуется прямо в ARGB-буфере слоя: светлый фон
  `#f3f3f3`, рамка, тень, hover `#99d1ff`, разделители; закрытие по выбору
  пункта, клику вне меню или повторному ПКМ. В `lumen-desktop` добавлены
  зависимости `serde` и `toml` (для `desktop.toml`).
- **Живая проверка в сессии labwc (release, 1920×1080):** на тестовом конфиге
  `/tmp/opencode/lumen-live/config.toml` проверены hover без постоянной рамки,
  оба контекстных меню и hover пунктов, закрепление Obsidian из меню иконки
  (запись в `pinned.toml`, иконка появилась на панели), «Открепить от панели
  задач» в меню закреплённой иконки, drag `btop++` в соседнюю ячейку с записью
  `desktop.toml`, сохранение позиций после перезапуска `lumen-desktop`, выделение
  резинкой четырёх иконок. После проверки тестовые процессы остановлены, в
  живой сессии заново запущен штатный `lumen-session` (панель, обои, рабочий
  стол) на дефолтах; окно терминала пользователя восстановлено.
- Тесты: 81 (14 + 3 + 7 + 14 + 28 + 8 + 7); `./scripts/check.sh` зелёный,
  release-сборка `lumen-desktop` зелёная (≈ 4.0 МиБ).
- Коммит `c537926` (`feat(desktop): polish icon selection, dragging and context menus`),
  CI run `52744254649` — success (2m16s).
- Обновлены `ROADMAP.md`, `docs/ARCHITECTURE.md`, `README.md`, `GUIDE.txt`.

### 2026-12-30 — сброс курсора при входе на рабочий стол

- **Баг:** после наведения на край окна labwc ставил курсор изменения размера
  (`↔`/`↕`), и при переходе указателя на пустой рабочий стол он оставался
  стрелками растягивания: слой `lumen-desktop` не запрашивал форму курсора.
- **Исправление:** в `event_handler` при `DispatchMessage::MouseEnter`
  возвращается `ReturnData::RequestSetCursorShape(("default", pointer.clone()))`;
  layershellev отправляет `wp_cursor_shape_device_v1.set_shape(default)` (или
  fallback через `wl_cursor`) с enter-serial. Остальные события обрабатываются
  как раньше.
- **Живая проверка:** `grim -c` на краю окна терминала — курсор `↔`
  (`/tmp/opencode/cursor-edge2.png`), после перевода указателя на рабочий стол —
  обычная стрелка (`/tmp/opencode/cursor-desktop2.png`). Release-бинарник
  пересобран, `lumen-desktop` перезапущен супервизором (PID 57113), окно
  терминала пользователя восстановлено в максимизированном виде.
- Тесты: 81; `./scripts/check.sh` зелёный.
- Коммит `ea8a71f` (`fix(desktop): reset pointer cursor on surface enter`),
  CI run `52745181128` — success (2m16s).

### 2026-12-30 — MPRIS-индикатор и живое выделение резинкой

- **MPRIS-модуль (`crates/lumen-panel/src/mpris.rs`).** Отдельный фоновый поток
  `lumen-mpris` на `smol::block_on` и `zbus::Connection::session()`: подписка на
  `NameOwnerChanged` (`DBusProxy::receive_name_owner_changed`) и глобальный
  `MessageStream::for_match_rule` на `PropertiesChanged`
  (`org.mpris.MediaPlayer2.Player`, путь `/org/mpris/MediaPlayer2`), плюс канал
  команд панели; три источника объединяются через `smol::future::race`.
  Состояние игроков читается через `GetAll`/`Get` (`PlaybackStatus`, `Metadata`
  с `xesam:title`/`xesam:artist`, `Identity`). Активный плеер выбирается по
  правилу `Playing` > `Paused`, затем по свежести (`generation`), затем
  детерминированно по `bus_name`; `Stopped` и пустые метаданные скрываются.
  Клик по виджету отправляет `PlayPause` активному плееру через
  `org.mpris.MediaPlayer2.Player`. Недоступный session bus или плеер только
  отключают виджет, панель не падает. Новых зависимостей нет.
- **Виджет `mpris`.** Добавлен в `WidgetsConfig::right` по умолчанию первым
  (перед `network`), в `configs/lumen/config.toml` и тест дефолтов; иконка
  ноты — `IconKind::Media` (canvas 16×16). Подпись `Artist — Title` (fallback
  на `Identity`), обрезка по символам до 24 с многоточием, слот 170 px; при
  воспроизведении иконка акцентного цвета, на паузе подпись и иконка
  приглушены; при `Stopped`/отсутствии плеера виджет не занимает место.
- **Живая проверка в labwc (release, 1920×1080).** Фейковый MPRIS-плеер на
  python-dbus (`org.mpris.MediaPlayer2.lumen_test`): виджет появился с подписью
  «Lumen Test — Тестовая песня» (`/tmp/opencode/mpris-playing.png`), клик по
  виджету перевёл плеер в `Paused` и приглушил подпись
  (`/tmp/opencode/mpris-paused.png`), повторный клик вернул `Playing`;
  внешний `Pause` через D-Bus обновил панель по `PropertiesChanged`, `Stop`
  скрыл виджет, перезапуск плеера в `Paused` показал приглушённый виджет,
  завершение плеера убрало его. Поток `lumen-mpris` виден в `/proc/<pid>/task`.
- **Рабочий стол.** `EmptyPress` хранит `base_selection`; при движении указателя
  `update_selection_preview` объединяет базовое выделение (с учётом Ctrl) с
  текущей рамкой и обновляет `selection_box` на каждом кадре, поэтому иконки
  выделяются уже при протягивании резинки, а не только при отпускании
  (тест `live_selection_preview_merges_base_and_current_band`, 15 тестов).
  Проверено в живой сессии скриншотами.
- **Ресурсы.** Release `lumen-panel` ≈ 6.8 МиБ; RSS панели с `lumen-mpris`
  ≈ 11.0 МБ в простое (≈ 12.9 МБ с активным тестовым плеером), VmHWM ≈ 15.1 МБ,
  idle CPU ≈ 0% (1 тик за 10 с), первый кадр 17.3 мс.
- Тесты: 88 (14 + 3 + 7 + 15 + 34 + 8 + 7); `./scripts/check.sh` зелёный.
- Коммиты: `e07e7b2` (`feat(panel): add MPRIS now-playing indicator`),
  `c3d4322` (`feat(desktop): preview rubber-band selection while dragging`).
- Обновлены `ROADMAP.md` (Phase 2 закрыта), `docs/ARCHITECTURE.md`, `README.md`,
  `GUIDE.txt`.

### 2026-12-31 — Phase 3: лаунчер в стиле меню «Пуск» Windows 10

- **Каталог (`catalog.rs`).** Сбор `.desktop` из `$XDG_DATA_HOME/applications` и
  каждого `$XDG_DATA_DIRS/applications` (глубина до 8, приоритет первого
  каталога сохраняет теневые `Hidden=true`), проверка `Type=Application`,
  `NoDisplay`, `Hidden`, `OnlyShowIn`/`NotShowIn` по `XDG_CURRENT_DESKTOP` и
  `XDG_SESSION_DESKTOP`, локализация `Name[locale]` по `LC_ALL`/`LC_MESSAGES`/
  `LANG`/`LANGUAGE` (ru_RU → ru), дедупликация по desktop id.
- **Поиск и история (`search.rs`, `history.rs`).** Собственный ранжировщик:
  префикс > подстрока > fuzzy-подпоследовательность, границы слов и
  непрерывность, регистронезависимость (включая кириллицу), режим без fuzzy из
  конфига, ограничение `max_results`; пустой запрос — закреплённые, затем
  недавние/частые, затем по алфавиту. История хранит частоту, последний запуск
  и сглаженный score в `launcher-history.toml` рядом с активным конфигом
  (атомарная запись), запись после успешного запуска.
- **Интерфейс (`app.rs`, `icons.rs`).** Меню «Пуск» Windows 10 20H2: панель
  648×639, тёмный фон `#242424`, левая рейка 48 px с canvas-иконками
  (меню, учётная запись, документы, изображения, параметры, питание), колонка
  приложений 296 px с поиском 32 px и алфавитными секциями `#`, A–Z, область
  плиток 3×6 medium 96×96 (при скрытом списке 5×6); порядок плиток —
  закреплённые на панели → избранные на рабочем столе (`desktop.toml`) →
  недавние/история → остальные. Hover/выделение `#3c3c3c`/акцент `#0078d4`,
  шрифт Inter, ручное окно видимых строк с прокруткой колесом и автопрокруткой
  к выбранному, выделение показывается только после навигации/ввода запроса.
- **Открытие, фокус и закрытие.** Слой `Layer::Overlay`, anchor bottom+left,
  `size` 648×639, `margin.bottom = panel.height + panel.margin` (40 px над
  панелью задач), `KeyboardInteractivity::Exclusive` — ввод работает поверх
  любого окна. Так как iced/softbuffer отдаёт только XRGB8888, для клика вне
  панели добавлен внутренний режим `--backdrop`: прозрачный ARGB8888-слой
  `Layer::Top` во весь выход на `layershellev`, который при нажатии шлёт
  `dismiss` и выходит по закрытию stdin вместе с родителем. Escape, клик вне
  панели, потеря фокуса и запуск закрывают меню; клик по панели не проваливается
  в backdrop. Single-instance сокет `$XDG_RUNTIME_DIR/lumen-launcher.sock`:
  повторный запуск (Super при открытом меню) отправляет `toggle` и закрывает
  текущее меню, не открывая дубль; при выходе сокет удаляется.
- **Запуск и CLI.** `desktop::launch_with_terminal` (разбор `Exec`, field codes,
  `Terminal=true`, `Path`, терминал из конфига / `$TERMINAL` / `qterminal`),
  `--query <TEXT>`, `--dmenu` (строки из stdin), `--config`, `--check-config`,
  `--version`, `--help`. `app_icons.rs`/`desktop.rs`/`lumen-config` расширены
  под лаунчер (`LauncherConfig`, резолвер иконок, общий запуск).
- **Проверка во вложенном headless labwc (изолированные XDG, `vkbd`/`vptr`).**
  Панель на месте 648×639 внизу слева над 40 px панелью задач; ввод `f i r e`
  фильтрует список и показывает выделение; Escape закрывает; клик вне панели
  закрывает лаунчер и backdrop; клик по пустому месту панели не закрывает;
  клик по плитке запускает приложение и закрывает меню; повторный запуск
  закрывает открытое меню; сокет и helper убираются после выхода.
- **Замеры (release).** VmRSS лаунчера ≈ 21.3 МБ (VmHWM ≈ 24.6 МБ), backdrop
  ≈ 6.7 МБ; 600 `.desktop`: загрузка 9.36 мс, поиск 0.46 мс; release-бинарник
  ≈ 5.9 МиБ; тесты — 119; `./scripts/check.sh` зелёный.
- **Доставка пользователю.** Release установлен в `~/.local/bin/lumen-launcher`;
  в `~/.config/labwc/rc.xml` (бэкап `rc.xml.bak-lumen`) бинд `W` переведён с
  LXQt fancymenu на `lumen-launcher`, добавлен `W-space`; конфиг перечитан
  labwc через `SIGHUP`. Кнопка «Пуск» панели запускает `lumen-launcher` по PATH.
- **Коммиты:** `886f025` (`feat(launcher): add Windows 10 style Start menu`),
  `f4e1785` (`docs: record Phase 3 completion and launcher status`); CI run
  `52908227578` — success (fmt + clippy + test + release build).

### 2026-12-31 — Полировка Phase 1–3 по итогам сценарных UI-тестов

- **Сценарные UI-тесты (вложенный headless labwc, изолированные XDG,
  `vkbd`/`vptr` из `/tmp/opencode/lumen-tools`, вне репо).**
  - Панель и супервизор: `lumen-session` поднял `panel`/`wallpaper`/`desktop`
    (первый кадр панели 5.5 мс); окно `qterminal` появилось в задачах,
    контекстное меню задачи открылось и «Закрепить на панели» записало
    `pinned.toml`, закреплённая кнопка запускает/сворачивает приложение;
    переключение рабочих столов `ext-workspace-v1` работает; hot reload
    `[panel]` (высота/цвет) и `[wallpaper]` (картинка/цвет) применяется без
    перезапуска; `kill -9`/`SIGTERM` потомка перезапускает его через 1 с;
    `SIGTERM` супервизора останавливает все компоненты и выходит без хвостов.
  - Рабочий стол: контекстные меню пустого места и иконки, перетаскивание
    иконки в другую колонку с сохранением `desktop.toml`, добавление и удаление
    `.desktop` подхватываются hot reload.
  - Лаунчер: открытие по `Super`, поиск и выделение, Enter запускает ровно один
    процесс и пишет одну запись в `launcher-history.toml` (исправлен двойной
    Enter), Escape/клик вне/Super-переключатель закрывают меню и убирают
    backdrop, свёрнутый список плиток переключается кликом, `--dmenu` выбирает
    строку, рейка «Документы»/«Изображения» открывает XDG-папку, а при её
    отсутствии — `$HOME` (без ошибок `xdg-open`), пользовательский
    `user-dirs.dirs` учитывается.
- **Исправления и улучшения.**
  - `lumen-launcher`: убран дублирующий `.on_submit` у поля поиска (Enter
    обрабатывается один раз в `window_event`); рейка: «Домой» открывает
    домашнюю папку, «Питание» запускает `wlogout`/`lxqt-leave` с fallback на
    `labwc --exit` (раньше были no-op), поиск настроек расширен по id и
    локализованным названиям (`Настройки`, `Параметры`, `Settings`, …).
  - `lumen-apps`: XDG-порядок `XDG_DATA_HOME` → `XDG_DATA_DIRS`, рекурсивный
    обход подкаталогов `.desktop` и shadowing по первому каталогу (включая
    `Hidden=true`); общий парсер `user-dirs.dirs` для Documents/Pictures.
  - `lumen-config`: отсутствие `config.toml` больше не пишет шум в лог.
  - Из публичных файлов убраны эмодзи (`banner()`, комментарии конфигов и
    скриптов, заголовок `docs/ARCHITECTURE.md`), вывод скриптов — `[ok]`/`[--]`.
- **Проверки.** `cargo fmt --all -- --check`, clippy, 122 теста и release-сборка
  (`-j 1` из-за нехватки памяти при LTO) — зелёные. Release-бинарники: `panel`
  ≈ 7.1 МиБ, `wallpaper` ≈ 5.9 МиБ, `desktop` ≈ 5.3 МиБ, `launcher` ≈ 6.2 МиБ,
  `session` ≈ 442 КБ.
- **Коммиты:** `77be0b4` (`fix(launcher): handle Enter once and wire rail actions`),
  `31849b9` (`fix(apps): follow XDG precedence when scanning desktop files`),
  `627e31b` (`fix(config): keep missing config quiet`),
  `bb4f898` (`chore: drop emoji from public text and scripts`),
  `c18a1fe` (`docs: record Phase 1-3 scenario tests and fixes`); CI run
  `52927030988` — success.

### 2026-12-31 — Плитки-папки, drag&drop, меню питания и порядок кнопок на панели

- **Панель: порядок кнопок перетаскиванием.** Задачи и закреплённые приложения
  в зоне задач можно перетаскивать (порог 6 px): `PanelSlot::slot_at`/`drop_target`
  находят цель по координате, `PinnedStore::move_app` сохраняет новый порядок
  закреплённых в `pinned.toml`, порядок запущенных задач хранится в
  `Panel.task_order`; после drag подавляется ложный клик (`suppress_click`), а
  нажатия обрабатываются через `PointerPressed`/`PointerReleased`, чтобы drag
  не превращался в активацию окна. Проверено в headless labwc: перестановка
  закреплённых сохраняется в `pinned.toml`, запущенные задачи меняют порядок
  (повторный drag после закрытия root-menu labwc).
- **Лаунчер: плитки-папки и раскладка.** Добавлен `TileStore`
  (`launcher-tiles.toml` рядом с `config.toml`, `[[tile]] apps = [...]` и
  необязательное `name`): запись с несколькими приложениями — папка, при
  отсутствии файла действует авто-раскладка (закреплённые → избранные →
  недавние → остальные), первое изменение сохраняет файл. Папка открывается в
  зоне плиток с кнопкой «Назад», Escape сначала закрывает папку, затем меню.
  Drag&drop: из списка на плитку/в папку или пустое место, плитки на плитку
  (объединение в папку) и на промежуток/край (перестановка); после drag
  подавляется `Activate`/`OpenFolder`. Плитки прокручиваются отдельно от списка:
  колесо над зоной плиток, ползунок и клик по треку в правом 8-px желобе
  (`TILE_GUTTER`, `SCROLLBAR_WIDTH`); при скрытом списке — 5 колонок.
- **Переименование открытой папки.** Клик по названию в шапке открытой папки
  превращает его в `text_input` с текущим `record.name`; Enter или клик вне поля
  сохраняют обрезанное имя (пустое возвращает заглушку «Папка») через
  `after_tile_change()` и запись `launcher-tiles.toml`, Escape отменяет правку.
  Enter в поле переименования больше не закрывает меню: `ActivateSelected`
  игнорируется, пока активна правка или открыта папка. Проверено в headless
  labwc (`vkbd type` + Enter): меню остаётся открытым, имя в
  `launcher-tiles.toml` обновляется; отмена по Escape имя не меняет.
- **Меню питания.** В рейке — собственный flyout поверх лаунчера: непрозрачный
  scrim `#181818` и карточка 300 px `#2b2b2b` внизу слева («Спящий режим»,
  «Завершение работы», «Перезагрузка», «Выход из системы»; `loginctl` с
  fallback на `systemctl`, выход — `labwc --exit`). Исправлены два бага
  отрисовки/ввода: `opaque()` теперь оборачивает только карточку, поэтому клик
  по scrim вне неё закрывает меню (раньше полноэкранный `opaque` перехватывал
  нажатие); blur-тень карточки отключена, потому что `iced_tiny_skia` рисует
  тень без обрезки по damage-области и при hover-перерисовке многократно
  затемняла flyout. Проверено в headless labwc: hover по строкам не меняет цвет
  карточки, клик по заголовку внутри карточки не закрывает меню, клик по scrim
  закрывает, Escape закрывает.
- **Super с минимальным PATH.** `configs/labwc/rc.xml` запускает лаунчер через
  `sh -c` с поиском `$HOME/.local/bin/lumen-launcher`, затем `PATH`; бинды
  `Super_L` (`onRelease`) и `W-space` работают при урезанном окружении labwc
  (бэкап пользовательского `rc.xml` — `rc.xml.bak-lumen`).
- **Проверки.** `./scripts/check.sh` зелёный (fmt, clippy `-D warnings`, 133
  теста: apps 16, common 3, config 8, desktop 15, launcher 42, panel 34,
  session 8, wallpaper 7). UI-тесты — во вложенном headless labwc с
  изолированными XDG и `vkbd`/`vptr`; живая сессия labwc не переключалась.
- **Доставка и уборка.** Release-сборка `cargo build --release --workspace -j 1`
  прошла (код 0), обновлённый `~/.local/bin/lumen-launcher` установлен (6.2 МиБ);
  тестовые процессы вложенного headless labwc (лаунчер, панель, `mousepad`,
  `file-roller`, вложенный labwc) остановлены, живая сессия labwc PID 1601 не
  затрагивалась.
- **Коммиты:** `059dc03` (`feat(panel): reorder taskbar items by dragging`),
  `e08d5c5` (`feat(launcher): add tile folders, drag and power flyout`),
  `17dd732` (`fix(labwc): find launcher with a minimal PATH`), `418d210`
  (`feat(launcher): rename tile folders and repair power flyout`), `5c25b68`
  (`docs: describe tile folders, power flyout and taskbar reordering`); CI run
  `52966635454` — success.

### 2026-12-31 — Геометрия 656 px, drag внутри папок и проверка Super

- **Геометрия плиток.** Ширина панели лаунчера увеличена с 648 до 656 px
  (`PANEL_WIDTH`), добавлен `TILE_TRAILING_GAP = 8`: справа от третьей колонки
  плиток теперь такой же свободный промежуток, как между колонками, а за ним
  8-px желоб скроллбара. Зона плиток 320 px, сетка 304 px центрируется в
  `tile_area_width() - TILE_TRAILING_GAP - TILE_GUTTER`; при скрытом списке
  по-прежнему 5 колонок.
- **Drag&drop лаунчера.** Добавлен `DragSource::FolderApp(String)`: внутри
  открытой папки приложения переставляются перетаскиванием (в том числе в
  конец списка при drop ниже сетки), а приложение, вынесенное на шапку папки,
  извлекается отдельной плиткой сразу после неё и папка закрывается
  (`extract_folder_app`); имя папки очищается, если в ней осталась одна плитка.
  Левая 8-px кромка первой колонки работает как зона вставки в начало, поэтому
  плитку можно перетащить на самое первое место, не объединяя с первой плиткой.
  `DragSource` хранит собственный `String`; все пути drag/drop покрыты тестами
  (`lumen-launcher` — 45 тестов).
- **Панель.** Логика drag вынесена в `drag_group` и `reorder_task_ids`,
  добавлены тесты на принадлежность группы и перестановку с зажимом индекса
  (`lumen-panel` — 36 тестов). В headless labwc подтверждено: перетаскивание
  закреплённых сохраняет новый порядок в `pinned.toml`, перетаскивание двух
  незакреплённых окон меняет их порядок на панели; после drag клик подавляется.
- **Super и живая сессия.** Вложенный headless labwc (`vkbd key Super`) открывает
  `lumen-launcher` через обёртку из `rc.xml`, Escape закрывает. Живой labwc
  PID 1601 перечитал конфиг через `labwc --reconfigure` (PID не менялся),
  обновлённый release установлен в `~/.local/bin/lumen-launcher`, панель в
  живой сессии перезапущена через `lumen-session` без остановки labwc
  (PID 1601 не затронут). В живой сессии `vkbd key Super` открыл меню «Пуск»
  656×639, Escape закрыл его; скриншот — `/tmp/opencode/lumen-test/live-super2.png`.
- **Проверки.** `./scripts/check.sh` зелёный (fmt, clippy `-D warnings`, 138
  тестов: apps 16, common 3, config 8, desktop 15, launcher 45, panel 36,
  session 8, wallpaper 7). Release-сборка `cargo build --release --workspace -j 1`
  прошла; скриншоты 656×639 и UI-сценарии drag проверены во вложенном headless
  labwc с изолированными XDG; тестовые процессы остановлены, тестовая раскладка
  восстановлена из бэкапа.
- **Коммиты:** `c4fdecd` (`fix(launcher): widen tile gap and refine folder drag`),
  `159cccd` (`docs: record 656 px launcher and folder drag`),
  `083850b` (`docs: note green CI for tile gap and folder drag`),
  `6e32ad7` (`docs: mark current CI run and final launcher fix commit`); CI run
  `52972105035` на `159cccd` и финальный run `52973824824` на `6e32ad7` — success.

### 2027-01-01 — Прокрутка и плавность лаунчера, меню питания, второй экземпляр сессии и ярлык

- **Прокрутка списка и плиток.** Добавлен собственный виджет `ScrollClip`
  (`crates/lumen-launcher/src/app.rs`): содержимое раскладывается на полную
  высоту, сдвигается на `-offset` и рисуется через `renderer.with_layer` с
  обрезкой по вьюпорту. Раньше `container::clip(true)` в Iced не обрезал
  отрисовку, поэтому последний пункт списка прятался за нижней панелью, а
  прокрутка не доходила до конца; теперь последняя строка списка полностью
  видна при максимальной прокрутке (тест `bottom_list_row_is_fully_visible_at_max_scroll`).
  Сетка плиток использует `TileWindow` с дробным смещением, поэтому плитки
  прокручиваются попиксельно и нижний ряд достижим
  (`tile_scroll_is_pixel_smooth_and_bottom_row_is_reachable`); убраны
  приближённые `leading`-распорки.
- **Плавная прокрутка и лёгкие анимации.** У списка и плиток появились
  текущая и целевая позиции (`list_scroll`/`list_scroll_target`,
  `tile_scroll`/`tile_scroll_target`): колесо и `ScrollBy` меняют цель, кадры
  `AnimationTick` (16 мс) экспоненциально подводят текущую позицию
  (`approach`, `SCROLL_STIFFNESS = 18`, порог 0.35 px), клавиатура также
  плавно доводит выбранную строку в видимую область; ползунок скроллбара
  двигает позицию напрямую. Подписка на кадры условная (`animation_running()`),
  в покое таймер не работает. На том же тике анимируется появление меню
  питания (слайд 8 px и fade, `POWER_REVEAL_DURATION = 0.14` с,
  `ease_out_cubic`); тесты `smooth_scroll_advances_gradually_and_stops_at_rest`,
  `power_flyout_slide_animates_and_stops_at_rest`.
- **Меню питания.** Причина неработающих кнопок — `loginctl` не поддерживает
  глаголы `suspend`/`poweroff`/`reboot` (`Unknown command verb 'poweroff'.`).
  Теперь `system_power_verb`/`system_power_command` вызывают
  `systemctl --no-block --no-ask-password <verb>`, «Выход из системы» —
  `labwc --exit`; `run_power_command` проверяет запуск и код возврата, ошибка
  логируется и показывается в карточке меню (`power_error`), меню остаётся
  открытым. Тесты: `power_actions_use_systemctl_for_system_verbs`,
  `power_command_reports_success_and_failure`,
  `power_failure_keeps_flyout_open_and_shows_error`. Во вложенном headless
  labwc с подменённым `systemctl` (exit 1) подтверждён показ ошибки в меню;
  реальные suspend/poweroff/reboot не запускались.
- **Второй экземпляр сессии.** Новый модуль `crates/lumen-session/src/instance.rs`:
  `SessionLock::acquire` берёт неблокирующий `flock` на
  `$XDG_STATE_HOME/lumen/session.lock`; второй `lumen-session` завершается с
  `Ok(())` без запуска компонентов, блокировка живёт до выхода процесса
  (`second_acquire_is_rejected_until_first_is_dropped`).
- **Ярлык на рабочем столе.** Создан `~/Desktop/lumen.desktop` (Name=Lumen,
  Exec=`/home/marsel/lumen-de/target/release/lumen-session`,
  Icon=`/home/marsel/lumen-de/assets/logo/lumen-mark.png`, 0644). В headless
  labwc двойной клик по иконке запустил сессию (panel/wallpaper/desktop),
  повторный запуск не создал второй экземпляр.
- **Проверка UI (вложенный headless labwc, изолированные XDG).** Подтверждены:
  прокрутка списка до последнего приложения (последняя строка видна целиком),
  прокрутка плиток до нижнего ряда, плавное движение, появление меню питания,
  ошибка питания при сбое `systemctl`, запуск сессии с ярлыка рабочего стола,
  отсутствие второго экземпляра.
- **Проверки.** `./scripts/check.sh` зелёный (fmt, clippy `-D warnings`, 146
  тестов: apps 16, common 3, config 8, desktop 15, launcher 52, panel 36,
  session 9, wallpaper 7); `cargo build --release --workspace -j 1` прошёл.
  Release-бинарники в `target/release` пересобраны, свежий
  `lumen-launcher` установлен в `~/.local/bin/lumen-launcher` (6.2 МиБ);
  пользовательские конфиги не менялись.
- **Коммиты:** `b68fc70` (`fix(launcher): clip scroll views and animate power
  flyout`), `788ec78` (`fix(session): ignore duplicate session launches`),
  `6f87255` (`docs: describe smooth launcher and session lock`); CI run
  `53144739267` — success.

### 2027-01-01 — Плавность плиток, выдвижение меню и будущие настройки

- **Плитки.** Прокрутка сетки плиток использует то же экспоненциальное
  сглаживание, что и список (`tile_scroll`/`tile_scroll_target`, `approach`,
  `SCROLL_STIFFNESS = 18`); теперь это покрыто отдельным тестом
  `tile_smooth_scroll_advances_gradually_and_stops_at_rest`. Ползунок и клик по
  треку скроллбара тоже плавно подводят позицию (`scroll_from_thumb` меняет
  цель, а не текущее значение); тест
  `scrollbar_track_jumps_and_drag_moves_tile_scroll` проверяет доведение до цели.
- **Выдвижение меню.** При открытии лаунчер плавно выезжает снизу из-за панели
  задач: `open_reveal` (0→1, `OPEN_REVEAL_DURATION = 0.18` с,
  `OPEN_SLIDE = 24` px, `ease_out_cubic`) сдвигает панель вниз через
  `ScrollClip` с отрицательным смещением, поверхность обрезает нижний край.
  Анимация стартует по `WindowOpened` (после маппинга поверхности) на том же
  условном `AnimationTick` 16 мс и отключается в покое; тик считает `dt` по
  времени обработки, поэтому очередь тиков после подвисания не перематывает
  анимацию разом; тест `open_slide_animates_and_stops_at_rest`.
- **Будущие настройки.** В `ROADMAP.md` (Phase 6), `README.md`,
  `docs/ARCHITECTURE.md` и `GUIDE.txt` зафиксировано, что скорость плавной
  прокрутки, длительность и амплитуда выдвижения меню и меню питания станут
  настраиваемыми в `lumen-settings` — с профилем «производительность» (меньше
  анимаций) и «красота» (более выразительные переходы). Сейчас это константы
  в `crates/lumen-launcher/src/app.rs`.
- **Проверки.** `./scripts/check.sh` зелёный (fmt, clippy `-D warnings`, 148
  тестов: apps 16, common 3, config 8, desktop 15, launcher 54, panel 36,
  session 9, wallpaper 7). `cargo build --release --workspace -j 1` прошёл;
  после финальной правки анимации пересобран `cargo build --release -p
  lumen-launcher -j 1`, свежий `lumen-launcher` установлен в
  `~/.local/bin/lumen-launcher` (≈5.9 МиБ). Во вложенном headless labwc на
  release-бинарнике подтверждён выезд меню (смещение 24→13→5→0 px по кадрам)
  и плавная прокрутка плиток с плавным скроллбаром; тестовый labwc остановлен,
  живая сессия и пользовательские конфиги не тронуты.
- **Коммиты:** `51bbca6` (`feat(launcher): smooth tile scrolling and animate menu
  opening`); CI run `53150260036` — success.

### 2027-01-01 — Открытие лаунчера без чёрной полосы, корзина папок и общие анимации

- **Открытие лаунчера без чёрного прямоугольника.** Прежний выезд через
  отрицательное смещение `ScrollClip` обнажал неотрисованную полосу под нижним
  краем поверхности. Теперь layer-surface стартует высотой `PANEL_START_HEIGHT =
  PANEL_HEIGHT - OPEN_SLIDE` (615 px) и растёт до 639 px через
  `Message::SizeChange((PANEL_WIDTH, height))` на условном `AnimationTick`
  (`open_surface_height`, `ease_out_cubic`, 180 мс). Содержимое сохраняет полную
  высоту `PANEL_HEIGHT` в `ScrollClip` без смещения, поэтому нижне-привязанная
  поверхность раскрывает меню снизу вверх без чёрной полосы; при
  `[ui] animations = false` высота сразу полная. Тесты:
  `open_slide_animates_surface_height_and_stops_at_rest`,
  `disabled_animations_open_scroll_and_power_instantly`.
- **Корзина открытой папки.** В шапке папки сразу после названия появилась
  кнопка с иконкой корзины (`RailIconKind::Trash`); `Message::DeleteFolder`
  удаляет запись `tile_records[index]` из раскладки, закрывает папку, сбрасывает
  прокрутку и сохраняет `launcher-tiles.toml` через `after_tile_change`.
  Приложения из папки остаются в каталоге и доступны в списке. Если удалена
  последняя запись раскладки, `TileStore::reset()` удаляет `launcher-tiles.toml`
  и возвращает автоматические плитки, которые тут же сохраняются. Тесты:
  `deleting_open_folder_removes_record_closes_view_and_persists`,
  `deleting_the_only_folder_returns_to_individual_tiles`,
  `reset_removes_saved_layout`. В headless labwc проверены удаление папки с
  сохранением оставшейся записи и сброс к автоматическим плиткам после
  удаления единственной папки.
- **Колесо и стоимость отрисовки лаунчера.** Непрерывные pixel-события и
  дискретные line-события разведены в `Message::WheelPixels(f32)` и
  `Message::WheelLines(f32)`; нулевые дельты отбрасываются, pixel-дельты
  применяются непрерывно, а line-щелчок переводится в `lines * WHEEL_LINE_PIXELS`
  (102 px) с вычитанием парной pixel-дельты в окне `WHEEL_PAIR_WINDOW = 15 мс`
  и дедупликацией хвостовых pixel-событий по недавнему line-событию. Во время
  прокрутки `ScrollClip::draw` слегка меняет ширину слоя на
  `0.001 * offset.abs().fract()`, чтобы Iced сообщал один damage-прямоугольник
  вьюпорта вместо десятков фрагментов: стоимость кадра снизилась с 15–38 мс и
  множества слоёв до ~6–11 мс и 4 слоёв. Иконки рейки переведены на
  `canvas::Cache` (ключ `RailIconKey`), скроллбар плиток и рамка панели
  рисуются квадами, фон приложения — `#242424` без фоновых слоёв rail/panel;
  idle CPU остаётся около 1–2% в headless-проверке. Тесты:
  `wheel_notch_deduplicates_paired_pixel_and_line_events`,
  `wheel_over_tiles_scrolls_tiles_independently_of_the_list`,
  `touchpad_pixel_scrolling_and_expanded_columns_stay_smooth`.
- **Общий слой движения и настройка.** Добавлен `lumen_common::motion`:
  `FRAME_INTERVAL = 16 мс`, `ease_out_cubic`, `Fade<K>` с target/level/advance
  для hover-переходов и мгновенным переключением при выключенных анимациях.
  В `lumen-config` добавлена секция `[ui] animations = true` (`UiConfig`,
  документирована в `configs/lumen/config.toml`); панель, рабочий стол и
  лаунчер применяют её при старте и hot reload. Тесты:
  `ease_out_cubic_clamps_and_hits_endpoints`,
  `fade_animates_between_targets_and_stops`, `clear_drops_all_levels_and_target`,
  `disabled_fade_switches_immediately`, `parses_ui_animations_toggle`.
- **Плавные переходы панели.** Hover кнопок «Пуск», рабочих столов,
  закреплённых/запущенных задач и меню питания идёт через `Fade<HoverId>` с
  `CursorLeft` и `AnimationTick`; подписка `iced::time::every(FRAME_INTERVAL)`
  активна только пока `hover_fade.animating()`, в покое таймера нет.
  `pointer_window` и `bar_hover_at`/`menu_hover_at` пересчитывают hover при
  движении и смене поверхности; ширина разделителя зон сведена к
  `ZONE_DIVIDER_WIDTH = 17.0` в отрисовке и hit-test. В headless labwc
  подтверждён плавный рост подсветки `32 → 44 → 51 → 53 → 55` и отсутствие
  роста CPU в покое.
- **Плавные переходы рабочего стола.** Hover иконок и строк контекстного меню
  анимируются через `Fade`, само меню появляется за 120 мс с `ease_out_cubic`,
  сдвигом 4 px и прозрачностью. Для кадров добавлен condvar-тикер
  `AnimationWake`/`spawn_animation_ticker` в `watch.rs`: в покое поток спит на
  condition variable, тик запрашивается только при активном переходе.
  Тесты: `animations_advance_hover_and_menu_then_stop`,
  `disabled_animations_snap_hover_and_menu`. В headless labwc подтверждены
  плавный fade hover и появление меню по кадрам, а при
  `[ui] animations = false` — мгновенное переключение без промежуточных кадров.
- **Проверки.** `./scripts/check.sh` зелёный (fmt, clippy `-D warnings`, 161
  тест: apps 16, common 7, config 9, desktop 17, launcher 60, panel 36,
  session 9, wallpaper 7); `git diff --check` чистый;
  `cargo build --release --workspace -j 1` прошёл, release-бинарники
  пересобраны, свежий `lumen-launcher` установлен в
  `~/.local/bin/lumen-launcher` (≈ 6.3 МиБ). UI-сценарии проверены во вложенном
  headless labwc с изолированными XDG: отсутствие чёрной полосы при открытии
  (кадры высоты 615→639), плавная прокрутка обычной и расширенной сетки плиток,
  удаление папки корзиной и сброс последней записи, hover-переходы панели и
  рабочего стола, появление контекстного меню, отключение анимаций через
  `[ui] animations = false` и низкий idle CPU. Live-сессия и пользовательские
  конфиги не тронуты, временные тестовые файлы раскладки удалены.
- **Коммит:** `6e952b7` (`feat(ui): add configurable motion and polish launcher`);
  CI run `53164242057` — success.

### 2027-01-01 — удаление иконки с рабочего стола через контекстное меню

- **Контекстное меню иконки.** В меню иконки по правому клику появился пункт
  «Удалить с рабочего стола» после «Открыть расположение», отделённый таким же
  светлым разделителем. `MenuAction::Delete` вызывает `trash_desktop_file`:
  `gio trash --` переносит `.desktop`-файл в XDG-корзину; если `gio` недоступна,
  файл удаляется напрямую с предупреждением в лог. При успехе иконка удаляется
  из `items`, её запись убирается из `positions` (сохраняется в `desktop.toml`),
  очищается кэш подписей, сбрасываются hover, drag, выделение и состояние меню,
  закрывается. При ошибке иконка остаётся на месте, ошибка пишется в лог.
- **Тесты.** `icon_menu_offers_delete_from_desktop` проверяет пункт меню и
  действие; `deleting_desktop_icon_trashes_file_and_updates_state` — удаление
  иконки, сохранение позиций и сброс меню/выделения;
  `failed_desktop_icon_delete_keeps_item` — что неудачное удаление не меняет
  рабочий стол. Во вложенном headless labwc с изолированными XDG меню иконки
  показало новый пункт, клик перенёс `alpha.desktop` в
  `Trash/files/alpha.desktop` с `Trash/info/alpha.desktop.trashinfo`, вторая
  иконка осталась на месте, меню закрылось. `./scripts/check.sh` зелёный
  (fmt, clippy `-D warnings`, 164 теста: apps 16, common 7, config 9, desktop
  20, launcher 60, panel 36, session 9, wallpaper 7).
- **Живая сессия.** После изменения работающая сессия labwc сразу обновлена:
  `lumen-session` и его процессы panel/wallpaper/desktop перезапущены на новых
  release-бинарниках без остановки `labwc` и открытого терминала. В рабочем
  процессе в `GUIDE.txt` и `docs/STATUS.md` закреплено правило сразу применять
  изменения кода и конфигов в живой сессии; то же правило добавлено в
  `HANDOFF.local.md`.
- **Коммит:** `4b5d51e` (`feat(desktop): add remove-from-desktop context action`);
  CI run `53179468177` — success (attempt 2).

### 2027-01-01 — контекстные меню лаунчера и исправление «Открыть расположение» на рабочем столе

- **Открытие расположения на рабочем столе.** Пункт «Открыть расположение»
  раньше вызывал `xdg-open` без аргументов, поэтому печатал только справку.
  Теперь `location_command()` передаёт каталог `.desktop`-файла аргументом
  `xdg-open` (и рабочим каталогом), и файловый менеджер открывает нужную
  папку. Тест: `open_location_passes_directory_to_xdg_open`.
- **Контекстные меню лаунчера.** Правый клик по строке списка приложений или
  плитке открывает позиционированное меню внутри панели (`ContextMenu` +
  `ContextAction`) в `Stack` поверх прозрачного перехватчика кликов; меню
  закрывается по клику вне, Escape, повторному правому клику, прокрутке, смене
  поиска, открытию папки и меню питания. Строки списка предлагают «Открыть» и
  «Открыть расположение» (`xdg-open` с каталогом `.desktop`); одиночная плитка
  добавляет «Удалить плитку»; плитка-папка предлагает «Открыть папку» и
  «Удалить плитку»; внутри открытой папки меню удаляет это приложение из папки.
  Удаление убирает запись плитки или приложение папки, обновляет/закрывает
  `folder_open`, сбрасывает `launcher-tiles.toml` после последней записи и
  сохраняет изменения через `after_tile_change`. Тесты:
  `right_click_list_app_opens_context_menu_and_escape_closes_it`,
  `right_click_tile_offers_delete_and_removes_tile_from_layout`,
  `right_click_folder_tile_offers_open_and_delete`,
  `right_click_folder_app_offers_delete_and_collapses_folder`.
- **Проверка.** `./scripts/check.sh` зелёный (fmt, clippy `-D warnings`, 169
  тестов: apps 16, common 7, config 9, desktop 21, launcher 64, panel 36,
  session 9, wallpaper 7). Во вложенном headless labwc с изолированными XDG и
  подменённым `xdg-open` клик по «Открыть расположение» на рабочем столе
  записал в лог каталог Desktop как аргумент; меню строки списка лаунчера
  открылось, «Открыть расположение» передал каталог applications; контекстное
  меню плитки показало «Удалить плитку» и убрало `alpha` из
  `launcher-tiles.toml`. Вложенный тестовый labwc остановлен.
- **Живая сессия.** Release-бинарники пересобраны; свежий `lumen-launcher`
  установлен в `~/.local/bin/lumen-launcher`, а `lumen-session` перезапущен
  (новые session 144201, panel 144203, wallpaper 144204, desktop 144205) без
  остановки `labwc` 2245 и `qterminal` 118236.
- **Коммит:** `7bcaec9` (`feat(ui): add launcher context menus and fix desktop
  open location`); CI run `53184429743` — success.

## Как продолжать работу

1. Прочитать `README.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`, этот файл.
2. Взять первую незакрытую задачу из `ROADMAP.md` (сейчас — Phase 4, уведомления и OSD).
3. После изменений прогнать `./scripts/check.sh` и `cargo run -p lumen-ctl -- doctor`;
   после успешной сборки сразу применить изменения в живой сессии labwc
   (пересобрать release и перезапустить `lumen-session` или затронутый сервис)
   без остановки labwc, если пользователь не попросил иначе.
4. Обновить чекбоксы в `ROADMAP.md` и запись в журнале этого файла.
5. Закоммитить изменения в стиле Conventional Commits и запушить в `main`
   (перед пушем убедиться, что CI и локальные проверки зелёные).
