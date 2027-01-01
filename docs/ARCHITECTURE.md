<p align="center"><a href="#english">English</a> · <a href="#russian">Русский</a></p>

<a id="english"></a>
# Lumen Architecture

> In short: **labwc handles windows and input; Rust daemons do everything else.**
> No single mega-process: each component is a separate binary that can be killed
> and restarted without bringing down the session.

## 1. Diagram

```text
                         ┌──────────────────────────────────────┐
                         │              labwc (C)               │
                         │  wlroots · windows · input ·         │
                         │  layer-shell · XWayland (if built)   │
                         └───────────────┬──────────────────────┘
                                         │ Wayland socket
          ┌──────────────┬───────────────┼───────────────┬─────────────────┐
          ▼              ▼               ▼               ▼                 ▼
   ┌────────────┐ ┌──────────────┐ ┌───────────┐ ┌───────────────┐ ┌──────────────┐
   │lumen-panel │ │lumen-launcher│ │lumen-osd  │ │lumen-notifyd  │ │lumen-settings│
   │ layer-shell│ │ overlay +    │ │ overlay   │ │ D-Bus service │ │  regular     │
   │ top/bottom │ │ keyboard     │ │ 1.5–2s    │ │ + overlay     │ │  toplevel    │
   └─────┬──────┘ └──────┬───────┘ └─────┬─────┘ └──────┬────────┘ └──────┬───────┘
         │               │              │              │                 │
         │      ┌────────┴────────┐     │              │                 │
         │      ▼                 ▼     │              │                 │
         │ ┌───────────────┐ ┌───────────────┐         │                 │
         │ │lumen-wallpaper│ │lumen-desktop  │         │                 │
         │ │Background     │ │Bottom, ARGB   │         │                 │
         │ │wallpaper(Iced)│ │icons + drag   │         │                 │
         │ └───────────────┘ └───────────────┘         │                 │
         │               │              │              │                 │
         └───────────────┴──────────────┴──────────────┴─────────────────┘
                                         │ D-Bus (zbus)
         ┌───────────────────────────────┼─────────────────────────────────┐
         ▼                               ▼                                 ▼
  UPower / NM / PipeWire       StatusNotifierWatcher/Item          org.lumen.*
  MPRIS / logind               com.canonical.dbusmenu              (own services)
                                         ▲
                                         │
                            ┌────────────┴────────────┐
                            │     lumen-session       │
                            │  supervisor · env ·     │
                            │  D-Bus activation ·     │
                            │  logs · restart backoff │
                            └─────────────────────────┘
```

## 2. Components

| Crate / binary | Type | Phase | Responsibility | External interfaces |
|---|---|---|---|---|
| `lumen-common` | lib | 0 | XDG paths (`LumenPaths`), constants, `motion` (`Fade`, `ease_out_cubic`, `FRAME_INTERVAL`), shared config/IPC types (later) | — |
| `lumen-config` | lib | 1–2 | schema and loading of `config.toml` (serde + toml, 256 KiB limit, errors without panics), including `[ui]` and `[wallpaper]` | — |
| `lumen-apps` | lib | 2 | shared application code: `.desktop` (parsing, launching, `XDG_DESKTOP_DIR`), icon themes, `PinnedStore` (`pinned.toml`) | XDG dirs, icon theme |
| `lumen-ctl` | bin | 0 | diagnostics (`doctor`), `version`, later `status/reload` | CLI |
| `lumen-session` | bin | 1–2, 6 | launching components (panel, wallpaper, desktop icons), independent restart with backoff, env, logs, later D-Bus activation | Wayland env, D-Bus |
| `lumen-panel` | bin | 1–2, 5 | Windows 10-style panel: "Start", clock/date, tasks (foreign-toplevel), pinned applications (hot reload of `pinned.toml`), workspaces (ext-workspace), battery/sound/network (UPower, NM, PipeWire), MPRIS "now playing", widget zones, hot reload; later tray | layer-shell on each output, inotify, `SIGUSR1`, `wlr-foreign-toplevel-management`, `ext-workspace-v1`, XDG `.desktop`, `pinned.toml`, SNI, UPower, NM, PipeWire, MPRIS |
| `lumen-wallpaper` | bin | 2 | wallpaper on `Layer::Background` of each output: PNG/JPEG (fill/fit/stretch) or color, hot reload + `SIGUSR1`, click-through | layer-shell `Background`, Iced, inotify |
| `lumen-desktop` | bin | 2 | `.desktop` icons from the desktop directory: column grid, blue hover/selection, double-click launches, drag across the grid with `desktop.toml`, drag to the panel pins to `pinned.toml`, rubber-band selection, custom desktop and icon menus, transparent ARGB8888 layer | layer-shell `Bottom`, `wl_shm` ARGB8888, `layershellev`, tiny-skia, resvg/usvg, cosmic-text, serde/toml |
| `lumen-launcher` | bin | 3 | Windows 10 "Start" menu: `.desktop` catalog, alphabetical list, tiles with folders and trash, right-click context menus for list rows and tiles (including delete tile/folder app), drag&drop, inline rename, scrollbar, power menu, fuzzy search, history, launching; `--dmenu`/`--query`/`--check-config` | `Layer::Overlay` + `KeyboardInteractivity::Exclusive`, transparent ARGB8888 backdrop on `Layer::Top` (click outside), single-instance Unix socket in `$XDG_RUNTIME_DIR`, XDG dirs, `.desktop` |
| `lumen-notifyd` | bin | 4 | notifications, history, DND | `org.freedesktop.Notifications`, layer-shell overlay |
| `lumen-osd` | bin | 4 | volume/brightness OSD | layer-shell overlay + D-Bus/CLI triggers |
| `lumen-settings` | bin | 6 | GUI for labwc/Lumen/theme settings | regular window (XDG shell), reading/writing XDG configs |

## 3. Process Principles

- **Supervisor:** `lumen-session` launches child processes and restarts failed ones
  with exponential backoff (1s → 2s → 4s → max 30s). The panel must not bring down the session.
- **Logs:** `~/.local/state/lumen/session.log` (component stdout/stderr is appended
  there as well); later journald is possible if systemd is present.
- **Supervisor (Phase 1–2):** `lumen-session` launches `lumen-panel`, as well as
  the optional `lumen-wallpaper` and `lumen-desktop` (the binary is looked up next to
  `lumen-session`, then in `PATH`; missing optional components are skipped with a
  log entry). Each component has its own failure counter and backoff 1 → 2 → 4 → 8 → 16 → 30 s (reset after 30 s of stable
  operation); a failure of one does not stop the others. On `SIGTERM`/`SIGINT`
  all children are sent `SIGTERM`, and after 2 s the remaining ones are killed with `SIGKILL`.
  Flags: `--panel <PATH>`, `--wallpaper <PATH>`, `--desktop <PATH>`, `--log <PATH>`.
- **No root:** everything runs as the user. The Polkit agent is a separate component
  and is not part of the shell core.
- **Single instance:** `lumen-session` takes a non-blocking `flock` on
  `$XDG_STATE_HOME/lumen/session.lock` and, if the lock is held, exits quietly
  without starting a second panel; `lumen-launcher` listens on the Unix socket
  `$XDG_RUNTIME_DIR/lumen-launcher.sock`: a repeated launch (for example, a second Super)
  sends `toggle` and the open menu closes instead of a duplicate appearing. The panel,
  notifyd and the other components use a D-Bus name or lock file so they do not
  start twice.
- **One binary = one crate.** Shared logic lives in `lumen-common`, `lumen-config`,
  `lumen-apps` and future `lumen-theme` / `lumen-ipc`.

## 4. Wayland Protocols

| Protocol | Used by | Status in labwc |
|---|---|---|
| `wlr-layer-shell-unstable-v1` | panel, wallpaper (`Background`), desktop icons (`Bottom`), launcher, notifyd, osd | supported, the foundation of everything |
| `wl_shm` ARGB8888 | `lumen-desktop`, `lumen-launcher` backdrop (own buffers via `layershellev`) | supported; softbuffer/iced provides only XRGB8888, so transparent layers draw themselves |
| `wlr-foreign-toplevel-management-unstable-v1` | panel (tasks, focus) | supported, used in `lumen-panel/src/tasks.rs` |
| `ext-workspace-v1` | panel (workspaces) | supported, used in `lumen-panel/src/workspaces.rs` (4 workspaces by default in `configs/labwc/rc.xml`) |
| `zwlr-output-management-unstable-v1` | scaling tests | supported; used only by a test helper outside the repo |
| `wlr-virtual-pointer-unstable-v1` | click tests | supported; used only by a test helper outside the repo |
| `ext-session-lock-v1` | screen locking | verify; fallback — `swayidle` + `swaylock`/`waylock` |
| `wlr-screencopy` / screencopy | screenshots, portals | via `xdg-desktop-portal-wlr` / `grim` |
| `text-input-v3` + `input-method-v2` | input in the launcher (IME) | depends on the UI stack; verify with fcitx5/ibus |
| XWayland | X11 applications | if labwc is built with XWayland; the panel does not depend on it |

> Note: the exact set of protocols depends on the labwc version. Always check:
> `wayland-info | grep -iE 'layer|foreign|workspace|session-lock|text-input'`

## 5. D-Bus

### Own services (planned names)

| Bus name | Object path | Interface | Component |
|---|---|---|---|
| `org.lumen.Notifications` | `/org/lumen/Notifications` | `org.freedesktop.Notifications` | `lumen-notifyd` |
| `org.lumen.Panel` | `/org/lumen/Panel` | `org.lumen.Panel1` | `lumen-panel` |
| `org.lumen.OSD` | `/org/lumen/OSD` | `org.lumen.OSD1` | `lumen-osd` |
| `org.lumen.Session` | `/org/lumen/Session` | `org.lumen.Session1` | `lumen-session` |
| `org.lumen.Launcher` | `/org/lumen/Launcher` | `org.lumen.Launcher1` | `lumen-launcher` |

Activation via `~/.local/share/dbus-1/services/org.lumen.*.service`.
For notifications, `/usr/share/dbus-1/services/` can also be used for a system-wide
installation, but in dev mode only the user directory is used.

### External services

| Service | Interface | Purpose |
|---|---|---|
| UPower | `org.freedesktop.UPower` | battery |
| NetworkManager | `org.freedesktop.NetworkManager` | network |
| PipeWire / WirePlumber | `org.freedesktop.DBus` + `wpctl`/`pactl` | sound |
| MPRIS | `org.mpris.MediaPlayer2.*` | "now playing": metadata, status, `PlayPause` |
| StatusNotifierWatcher / Item | `org.kde.StatusNotifier*` | tray |
| DBusMenu | `com.canonical.dbusmenu` | tray menus |
| logind | `org.freedesktop.login1` | session, power, locking (later) |

## 6. Configuration and XDG Paths

| Item | Path | Owner |
|---|---|---|
| Lumen settings | `${XDG_CONFIG_HOME:-~/.config}/lumen/config.toml` | Lumen |
| labwc config | `${XDG_CONFIG_HOME:-~/.config}/labwc/{rc.xml,menu.xml,autostart,environment}` | labwc (edited by `lumen-settings`) |
| labwc theme `Lumen` | `${XDG_DATA_HOME:-~/.local/share}/themes/Lumen/labwc/themerc` | Lumen + labwc |
| D-Bus activation | `~/.local/share/dbus-1/services/org.lumen.*.service` | `lumen-session` |
| Runtime (sockets, lock) | `$XDG_RUNTIME_DIR/lumen/` | Lumen |
| Logs | `~/.local/state/lumen/` | `lumen-session` |
| Wallpaper | `[wallpaper]` section in `config.toml` (`image`, `color`, `mode`) | `lumen-wallpaper` |
| Pinned applications | `pinned.toml` next to the active `config.toml` | `lumen-panel`, `lumen-desktop` (`lumen-apps`) |
| Desktop icon positions | `desktop.toml` next to the active `config.toml` | `lumen-desktop` |
| Launcher tile layout | `launcher-tiles.toml` next to the active `config.toml` | `lumen-launcher` |
| Desktop directory | `XDG_DESKTOP_DIR` from `user-dirs.dirs` (fallback `~/Desktop`) | `lumen-desktop` (`lumen-apps`) |
| Icons | system icon theme (XDG icon theme) | freedesktop |

### `config.toml` Format (Phase 1)

- `[panel]`: `height` (default 40), `position` (`"bottom"`/`"top"`), `margin`,
  `background` (default `#202020`), `foreground` (`#ffffff`), `accent` (`#0078d7`).
  Colors are specified as `#rrggbb` or `#rgb`; an invalid color is a load error.
- `[panel.clock]`: `format` (`%H:%M`), `date_format` (`%d.%m.%Y`; an empty string hides
  the date), `tooltip_format` (reserved). An invalid `strftime` template is replaced
  with a safe default rather than crashing the panel.
- `[panel.widgets]`: lists `left`/`center`/`right` with widget names `launcher`,
  `workspaces`, `tasks`, `mpris`, `network`, `volume`, `battery`, `clock`; the order
  in the list determines the order on the panel, unknown names are skipped. The `mpris`
  widget shows the active MPRIS player (`Artist — Title`, truncated to 24 characters),
  dimmed when paused, hidden when `Stopped` or no player is present, a click sends
  `PlayPause`. By default the Win10 layout is:
  `left = ["launcher", "workspaces", "tasks"]`, `center = []`,
  `right = ["mpris", "network", "volume", "battery", "clock"]` (clock on the right).
- Unknown keys and sections are ignored; the file size is limited to 256 KiB.
- On startup a config error is logged to stderr, and the panel starts with default
  values. On hot reload (inotify on the directory/file, 150 ms debounce, as well as
  `SIGUSR1`) the error is logged and the previous working config is retained.
  The watcher reacts only to changes to `config.toml` (and the creation of the `lumen`
  directory); `Access` events are ignored so that reading the config does not trigger
  a reload loop.
- Changing `height`, `position` or `margin` is applied live via
  `AnchorSizeChange`/`MarginChange`/`ExclusiveZoneChange` (`iced_layershell`).
- `[wallpaper]`: `image` — path to a PNG/JPEG (`~` and a relative path from the config
  directory are supported; an empty string means color only), `color` (`#rrggbb`, default
  `#1e1e2e`), `mode` (`fill`/`fit`/`stretch`). If the image fails to load, the
  service draws the color and writes an error to the log.
- `[ui]`: `animations` (default `true`) — smooth transitions of the panel, desktop
  and launcher; `false` switches states instantly and does not start tickers.
  The value is applied on startup and hot reload.

### Session Startup Order

1. The display manager / TTY launches `labwc` (with our config-dir or installed configs).
2. labwc reads `rc.xml` and `environment`, sets `WAYLAND_DISPLAY` (and `DISPLAY` with XWayland).
3. labwc runs `autostart`:
   - exports `XDG_CURRENT_DESKTOP=labwc`, `XDG_SESSION_DESKTOP=Lumen`,
     `XDG_SESSION_TYPE=wayland`;
   - launches `lumen-session` (if installed) or fallback components.
4. `lumen-session` brings up `lumen-panel`, `lumen-wallpaper` and `lumen-desktop`.
5. `lumen-wallpaper` takes the `Background` layer, `lumen-desktop` the transparent
   `Bottom` layer with icons, `lumen-panel` the exclusive zone; `lumen-notifyd`
   (Phase 4) registers its D-Bus name.

### Shutdown Order

`lumen-session` receives `SIGTERM`/`SIGINT` → sends `SIGTERM` to the panel, wallpaper and
desktop icons → waits ≤ 2 s → `SIGKILL` → labwc terminates the session.

## 7. UI Stack

**Fixed in Phase 1:** Iced 0.14 + `iced_layershell` 0.19.1 + `tiny-skia` (software
renderer), executor `smol`, `iced` features: `tiny-skia`, `crisp`, `smol`, `wayland`.
The Wayland client (`wayland-client`, `smithay-client-toolkit`, `calloop`) comes
transitively via `iced_layershell`; the clipboard worker is disabled (`disable_clipboard()`).

`lumen-wallpaper` uses the same Iced/`iced_layershell` (`daemon` +
`StartMode::AllScreens`), but with the `Layer::Background` layer, `events_transparent = true`,
`exclusive_zone = -1` and `size = Some((0, 0))`; `image` loads PNG/JPEG, and the scale
is set by `ContentFit` (`fill` → `Cover`, `fit` → `Contain`, `stretch` → `Fill`).
If the image fails to open, the solid background color remains.

`lumen-desktop` deliberately does not use `iced_layershell`: `iced_tiny_skia` →
`softbuffer` creates buffers only in `wl_shm::Format::Xrgb8888` without alpha, which
caused the desktop layer to cover the wallpaper with black. The service works directly via
`layershellev 0.19.1` (`WindowState::new("lumen-desktop")`, `Layer::Bottom`,
`with_size((0, 0))`, `exclusive_zone(-1)`, `KeyboardInteractivity::None`) and writes
pixels itself into an ARGB8888 `wl_shm` buffer via `RequestBuffer`/`ReturnData::WlBuffer`.
Rendering: `tiny-skia` (hover/selection, rubber band, ghost, menus, rounded corners),
`resvg`/`usvg` (SVG icons), `image` (PNG icons) and `cosmic-text` (labels truncated to
24 characters with a shadow, menu items). At rest, icons are drawn without a
border or background; on hover — blue fill and light-blue border, for selected ones —
denser fill and a brighter border. The input region is the entire layer surface: clicks on an
empty desktop do not pass through to labwc. A left click on an empty area
starts rubber-band selection (threshold 4 px), intersected icons are selected;
Ctrl+click adds/removes an icon (if the compositor delivers modifiers).
A right click opens its own menu in the ARGB buffer: for the desktop — "Refresh",
"Arrange Icons", separator, "Open Terminal"; for an icon — "Open"
(bold), "Pin to taskbar" / "Unpin from taskbar" (according to
the `pinned.toml` state), "Open Location", "Delete from desktop". "Open Location"
launches `xdg-open` with the `.desktop` directory as its argument and working
directory, so the containing folder opens in the default file manager. The delete
action moves the `.desktop` file to the XDG trash with `gio trash` (or
removes it directly if `gio` is missing), drops the icon from the list, its saved
position and the selection, closes the menu and persists `desktop.toml`.
The menu is light (`#f3f3f3`),
with a border, shadow, hover `#99d1ff` and separators; it closes on item selection,
a click outside, or a repeated right click. Icon positions are stored in `desktop.toml` next to the
active `config.toml` (`[[icon]] desktop_id/column/row`, atomic write);
the grid is column-based, new icons occupy the first free cell, duplicates and
off-screen positions are resolved to the nearest free one. A double click
(`< 400 ms`) launches the application via `lumen-apps::desktop::launch`;
dragging (threshold 8 px) moves one or a group of selected icons with
snapping to the grid and displacement of the occupied cell, and when released over the
panel strip (`panel.position`/`height`/`margin` + 6 px) writes `PinnedApp` to
`pinned.toml` via `PinnedStore` (duplicates are not added). The panel watches
`pinned.toml` via `notify` (`PinnedChanged`) and picks up the pin without
a restart. Desktop hot reload: config and directory watcher (positions
are re-read from `desktop.toml`) + `SIGUSR1`; icons, labels and
menu texts are cached per scale (integer `buffer_scale` 1×/2×/3×). On
`MouseEnter` the service requests `RequestSetCursorShape("default")` so that after
the window edge a resize cursor is not left on the desktop.

The panel is launched via `iced_layershell::daemon` + `StartMode::AllScreens`: a
separate layer-surface is created for each output, `Message` is tagged with `#[to_layer_message(multi)]`,
the window list (`iced::window::Id`) is tracked via `iced::event::listen_with`, and
geometry changes on hot reload are applied to all windows. `iced_layershell`
supports `wp_fractional_scale_v1` + `wp_viewporter` (verified at 1.5×).

The task list lives in a separate thread `lumen-panel/src/tasks.rs` with its own
Wayland connection (calloop + `calloop-wayland-source`) and the
`wlr-foreign-toplevel-management` protocol: this isolates the panel from crashes/hangs of the
task source and is not mixed with the `iced_layershell` connection. The thread exposes
`Vec<TaskInfo>` snapshots via `smol::channel`, and receives commands (activate/minimize)
via a calloop channel; if the protocol is unavailable, the panel runs without tasks.
System widgets (`lumen-panel/src/status.rs`) are structured the same way: three background
threads (UPower `DisplayDevice`, polling `IsPresent`/`Percentage`/`State` every 2 s;
NetworkManager `State` / `GetDevices` / device type / Wi-Fi signal strength via `AccessPoint`;
sound — `wpctl get-volume @DEFAULT_AUDIO_SINK@` + `pactl subscribe`) send
`StatusUpdate` snapshots to the UI via one `smol::channel`; if the service is unavailable,
the widget is hidden and a single `unavailable` line is written to the log. Icons (`icons.rs`)
are drawn on a 16×16 canvas: battery with fill level (when a charger is connected —
`Charging`/`Full` — a green lightning bolt in the center slightly extending beyond the outline;
on `Discharging` it is absent),
speaker (waves/cross when muted),
Wi-Fi (three arcs of constant size; with a weak signal the outer arcs are dimmed)
or an Ethernet monitor. Application icons for
task buttons (`app_icons.rs`) are resolved by `app_id` → `.desktop` (`Icon=`,
`StartupWMClass`) → icon theme (GTK settings, `Inherits`, fallback) in SVG or
PNG and cached in `Panel`; without an icon, a window outline is drawn (`AppPlaceholder`).
Battery and volume percentage labels occupy fixed-width slots
(32 and 25 px) so that tray icons do not shift when the number of digits changes; every
canvas drawing additionally fills its full rectangle with a transparent
color so that the iced damage region when moving an icon includes the old and
new stroke bounds in full.
The workspace pager `lumen-panel/src/workspaces.rs` follows the same pattern
(`ext-workspace-v1`, its own thread and connection): a `Vec<WorkspaceInfo>` snapshot,
command `Activate(id)` → `activate` + `commit`; if the protocol is absent, the pager
is simply empty.

The `wlr-foreign-toplevel-management` protocol does not report which workspace
a window is on, and `ext-workspace-v1` provides only the list of workspaces and the active one.
Therefore the panel tracks membership with a heuristic in `Panel.task_workspaces`
(task id → workspace id): new tasks are assigned to the currently
active workspace; after a workspace switch, the active window is reassigned after 40 ms
to the new active workspace (`Message::ReconcileWorkspaces`), and the task area
shows only windows of the active workspace. Limitation: windows opened before the panel
started on other workspaces, and windows moved without activation, may be identified
incorrectly; omnipresent windows are not tracked separately.

The task context menu is implemented as an `xdg_popup` (`IcedNewPopupSettings` from
`iced_layershell`) above the panel at the cursor: right-clicking a task button sends
`Message::OpenTaskMenu`, the popup lives in a separate `iced` window (`Panel.menu`), for
which `Panel::view` renders `task_menu_view`. Depending on the window state, the
menu offers "Minimize", "Maximize", "Restore", "Close" with canvas icons
(`MenuIcon` in `icons.rs`); actions are sent as commands
`Minimize`/`Maximize`/`Unmaximize`/`Close` to `tasks.rs`. The position is taken from
the last `CursorMoved` inside the panel; the menu closes after an action, on a click
on the panel outside the popup (`PanelPointerPressed`), and on a click outside the panel (the compositor
sends `popup_done`).

Pinned applications and shared application code are extracted into the `lumen-apps`
crate (`desktop.rs`, `app_icons.rs`, `pinned.rs`), which is used by the panel and the desktop.
`.desktop` entries are read from `~/.local/share/applications`,
`$XDG_DATA_HOME/applications` and `$XDG_DATA_DIRS/applications` (`find_by_id` by
file name, `find_by_app_id` by name and `StartupWMClass`; `Hidden` and non-
`Application` entries are skipped, `NoDisplay` remains launchable); there is also
`load_file` for a specific file and `user_desktop_dir()` (`XDG_DESKTOP_DIR` from
`user-dirs.dirs`, fallback `~/Desktop`). `Exec=`
is parsed with quoting/escaping and field codes (`%c`, `%k`, `%i`;
file codes are empty), `Terminal=true` wraps the command in `$TERMINAL -e`
(fallback `qterminal`), `Path=` sets the working directory; launching uses a reaper
thread for the child process. The pinned list is stored in `pinned.toml`
next to the active `config.toml` (`PinnedApp { app_id, desktop_id, name }`,
atomic write, case-insensitive deduplication) and survives a restart of the
panel. In the `tasks` area, pinned buttons come first and are visible on all
workspaces: without windows this is a 48 px button with only an icon (`MenuIconKind::Pin`
enables the "Pin to panel" item in the task menu, `Unpin` — "Unpin from
panel", `Launch` — "Launch" for a windowless icon); when there are windows of the
application on the active workspace, the button expands into a shared 200 px button with
an icon and the window title, and windows with the same `app_id`/`desktop_id` do not create
separate buttons. A click on the group activates the window or minimizes all windows of the
group (`Command::ActivateGroup`); the group menu with multiple windows has
"Close all windows" (`Message::CloseTasks`). A second way to pin —
dragging an icon from the desktop (`lumen-desktop`) to the panel: the service writes
the same `PinnedStore`, and the panel re-reads `pinned.toml` via inotify without
a restart. The order of buttons in the task area changes by dragging (threshold 6 px):
pinned applications (and running windows of pinned applications)
are persisted via `PinnedStore::move_app` in `pinned.toml`, while the order of running
unpinned tasks lives in `task_order` until the panel restarts; dragging
works within its own group (pinned and unpinned are not mixed);
after a drag, the next click is suppressed so as not to activate the button.

Why:
- one language and one stack for all components;
- `tiny-skia` requires no GPU and has predictable memory usage (important for VMs/low-end machines);
- `iced_layershell` supports layer-shell, anchor, margins, exclusive zone, keyboard exclusivity.

The panel appearance (Phase 1, per customer requirement) is in the spirit of the
**Windows 10** taskbar: a flat dark strip across the full width, 40 px high, without rounded corners or shadow;
on the left, a "Start" button with the Lumen brand mark (a stylized `L` with a diagonal
beam cut, `assets/logo/lumen-mark.svg`, drawn in the panel via `iced` canvas
in the `accent` color);
to the right — 28 px workspace buttons (number 1–4 or a short name ≤ 3 characters;
the digit is centered in the cell, background only on hover, the active workspace is underlined with a white
2 px strip), then a vertical 1×18 px separator and task buttons of the active
workspace: first pinned applications (48 px at rest with only
an icon, when launched — a shared 200 px button with the window title, without duplicates), then
regular 200 px tasks,
a 16 px application icon + a label up to 20 characters with an ellipsis,
the active task is highlighted and has a blue strip along the bottom edge, a minimized one —
dimmed text; a repeated click on the active one minimizes the window; a right click
opens the window context menu at the cursor ("Minimize", "Maximize",
"Restore", "Close", "Pin/Unpin from panel" with icons);
on the right, the system tray: time and date in two lines (12 px), right-aligned,
and at the very right edge — a "Show desktop" strip 12 px wide across the full
panel height in a slightly darkened Lumen mark color (`accent * 0.85`;
hover/pressed lighten); a click
minimizes all visible windows, a repeated click restores those minimized by this
action (tracking is done in `tasks.rs`). Hover/pressed on buttons — a translucent
white highlight.

### Launcher (Phase 3)

`lumen-launcher` shows a 656×639 "Start" panel in Windows 10 style (a 48 px rail,
search and an alphabetical application list, a grid of 96×96 medium tiles: pinned to
the panel, favorites from the desktop, recent and others; the tile area is 320 px —
three columns of 96 px, 8 px gaps, the same free 8 px gap to the right
of the third column and an 8-px scrollbar gutter) on `Layer::Overlay`,
anchor bottom+left, `KeyboardInteractivity::Exclusive`. The `.desktop` catalog
is loaded from `$XDG_DATA_HOME/applications` and `$XDG_DATA_DIRS/applications`, taking into account
`NoDisplay`/`Hidden`/`OnlyShowIn`/`NotShowIn` and localized names;
search is a custom fuzzy/substring ranker with a 55 ms debounce, launch history
is stored in `launcher-history.toml` next to the config.

Tile and folder layout is stored in `launcher-tiles.toml` next to `config.toml`
(`[[tile]] apps = [...]`, `name` for a folder; a record with multiple applications —
a folder). Until the file exists, automatic layout applies (pinned →
favorites → recent → others); the first change saves the file. A folder
opens in the tile area with a "Back" button and the same wheel/scrollbar;
Escape closes the folder first. In the header of an open folder, the name is a button:
a click turns it into a `text_input` with the current `record.name`, Enter or a click outside
the field saves the trimmed name (an empty one returns the placeholder "Folder"), Escape
cancels the edit. Immediately after the name is a trash button: it removes
the open folder from `tile_records` (applications remain in the catalog), closes
the folder and saves the layout; if the last record is deleted, `TileStore::reset()`
deletes `launcher-tiles.toml` and restores automatic layout. While a
folder is open or its rename is active, Enter does not launch the selected list row,
so the menu remains open after confirming the name.

Tile drag&drop (`DragSource::List`/`DragSource::Tile`/`DragSource::FolderApp`,
threshold 6 px): from the list to a tile or into an open folder — adding an application
(a single tile turns into a folder); to an empty space or edge — inserting a
record; tile onto tile — merging into a folder; onto a gap, the bottom edge or
the left 8-px edge of the first column — reordering (including to the beginning of the list).
In an open folder, `FolderApp` is reordered by dragging, and dragging onto the folder
header extracts the application as a separate tile immediately after the folder and closes
the folder; when a folder shrinks to one tile, its name is cleared. After a drag,
a spurious `Activate`/`OpenFolder` is suppressed, as on the panel. When the list is hidden,
tiles occupy 5 columns; scrolling of the tile area is independent of the list: the wheel
over the tiles, the thumb and a click on the track in the right 8-px gutter (`TILE_GUTTER`),
the track begins below the folder header.

Right-clicking an application list row or tile opens an in-panel context menu on
top of a transparent click-catcher in a `Stack`; the menu is clamped to the panel
bounds, closes on an outside click, Escape or another right click, and is opaque
without a blur shadow. List rows offer "Open" and "Open location" (which launches
`xdg-open` with the `.desktop` directory); a single tile adds "Delete tile", a
folder tile offers "Open folder" and "Delete tile", and inside an open folder the
tile menu removes that application from the folder. Deletion updates the tile
records, closes or reindexes the open folder, persists `launcher-tiles.toml`
through `after_tile_change`, and resets the layout with `TileStore::reset()` when
the last record is removed. While the context menu is open, a left press outside
it closes the menu and does not start a tile drag.

Scrolling of the list and tile grid goes through a custom `ScrollClip` widget:
the content is laid out to the full height and shifted by `-offset`, and
drawing is clipped to the viewport via `renderer.with_layer` (the built-in
`container::clip(true)` in Iced does not clip drawing, which caused the last
row to slide under the panel). The grid uses `TileWindow` with fractional offset,
so tiles move pixel by pixel; rail icons are cached via
`canvas::Cache`, the scrollbar and border are drawn with quads. The wheel sends separate
`WheelPixels`/`WheelLines`: continuous pixel deltas are applied immediately,
a line click is converted to `lines * WHEEL_LINE_PIXELS` with deduplication of the paired
pixel event (15 ms window) and trailing repeats. During movement, `ScrollClip`
slightly changes the layer width by `0.001 * offset.abs().fract()` so that Iced
merges the damage into one viewport rectangle rather than dozens of fragments.
The wheel and keyboard change the target position (`list_scroll_target`/
`tile_scroll_target`), and `AnimationTick` frames (16 ms) exponentially approach the
current position (`approach`, `SCROLL_STIFFNESS = 18`, threshold 0.35 px); the thumb and
a click on the scrollbar track also smoothly approach the target.
When the layer-surface opens, it starts at height `PANEL_START_HEIGHT` (615 px) and
grows to `PANEL_HEIGHT` (639 px) via `Message::SizeChange` over 180 ms
(`open_surface_height`, `ease_out_cubic`). The content keeps the full height
`PANEL_HEIGHT` in `ScrollClip` with zero offset, so the bottom-anchored
surface reveals the menu from bottom to top without a black strip; with
`[ui] animations = false` the height is full immediately. The animation starts after
`WindowOpened`, and `AnimationTick` computes `dt` from processing time so that
ticks accumulated during a hang do not skip the animation all at once. Frame subscription
is conditional (`animation_running()`): at rest the timer does not run.
On the same tick, the appearance of the power menu is animated (8 px slide and fade,
`ease_out_cubic`, 140 ms). The smoothness constants (`SCROLL_STIFFNESS`,
`OPEN_REVEAL_DURATION`, `OPEN_SLIDE`, `POWER_REVEAL_DURATION`) are planned to be
moved to `lumen-settings` in Phase 6; the basic switch
`[ui] animations = false` is already available in `config.toml`.

The power menu opens with the rail button and is drawn over the launcher in a `Stack`:
an opaque scrim (`#181818`) covers the panel and closes on a click outside
the card; the card itself is 300 px (`#2b2b2b`), anchored to the bottom left, and contains
"Sleep", "Shutdown", "Reboot", "Log Out".
System actions are performed via `systemctl --no-block --no-ask-password
suspend|poweroff|reboot` (`loginctl` does not have these verbs), logout — `labwc
--exit`; the command is launched outside the UI thread, a launch error or a non-zero exit
code is shown in the card and the menu remains open. `opaque()`
is applied only to the card so that clicks on the scrim reach the close handler;
the blur shadow of the card is disabled because `iced_tiny_skia` draws the shadow without
clipping to the damage region and on hover redraw repeatedly darkens the
content.

Since iced/softbuffer provides only XRGB8888, a click outside the panel is caught by a separate
internal mode `lumen-launcher --backdrop`: a transparent ARGB8888 layer
`Layer::Top` across the full output (via `layershellev`), which on the first press
notifies the parent with `dismiss` and terminates with it when stdin closes.
Keyboard focus is held by the panel itself (`Exclusive`), so input works
over any window; Escape, a click outside the panel, focus loss and application launch
close the launcher.

Risks and fallback plan:
- IME/`text-input-v3` and accessibility in Iced are weaker than in GTK4;
- complex popup menus (tray, DBusMenu) will have to be drawn by us;
- if Phase 3 (launcher) runs into IME — consider GTK4 + Relm4 + `gtk4-layer-shell`
  for the launcher/settings, leaving the panel on Iced (or vice versa).

**Motion and animations.** The panel and desktop use the shared `Fade<K>` from
`lumen_common::motion` for hover highlighting; the desktop menu additionally
appears over 120 ms with `ease_out_cubic`, a 4 px shift and opacity. Frames
are requested only during an active transition: the panel enables a conditional subscription
`iced::time::every(16 ms)`, the desktop wakes a condvar ticker
`AnimationWake`, and the launcher uses a conditional `AnimationTick`. With
`[ui] animations = false` all transitions switch instantly and tickers do not
run. Smooth hover transitions complement the flat Win10 style and do not change
geometry/colors at rest.

**Rendering rules:**
- update only on Wayland/D-Bus/timer events;
- clock — a timer for the next minute boundary, not once per second;
- OSD/notifications — animation only while visible;
- render icons into a texture once and cache;
- fonts — system only (fontconfig), do not bundle into the binary.

## 8. Security and Reliability

- Daemons do not run as root and do not request extra privileges.
- Parsing of `.desktop`, XML, TOML, D-Bus messages — without panics, with error logging.
- No network connections in the shell (except future weather widgets — explicitly and optionally).
- Configs are read with a size limit (protection against huge files).
- If a service is unavailable (UPower, NM, PipeWire), the widget is simply hidden/shows "—".

## 9. Open Questions (resolved as phases progress)

1. **labwc workspaces:** is `ext-workspace-v1` present in the current version? If not —
   an MVP without a switcher or a minimal upstream labwc patch?
2. **IME in the launcher:** is Iced/`iced_layershell` sufficient or is a GTK4 island needed?
3. **`lumen-session` vs systemd user units:** support both or start with a simple
   supervisor and add unit generation in Phase 6?
4. **Theme:** generate `themerc` entirely from `config.toml` or use
   `themerc-override` on top of the `Lumen` theme?
5. **Wallpaper:** decided — a dedicated `lumen-wallpaper` layer on Iced layer-shell
   (`Layer::Background`), `swaybg` is no longer required.
6. **Packaging:** `~/.local/bin` + `cargo install --path` vs PKGBUILD/AUR.

## 10. Links

- labwc: https://labwc.github.io/ (config, theme, actions, menu)
- wlroots protocols: https://gitlab.freedesktop.org/wlroots/wlroots/-/tree/master/protocol
- XDG Desktop Portal wlr: https://github.com/emersion/xdg-desktop-portal-wlr
- Iced: https://iced.rs/ · iced_layershell: https://docs.rs/iced_layershell
- smithay-client-toolkit: https://docs.rs/smithay-client-toolkit
- zbus: https://docs.rs/zbus

---

<a id="russian"></a>
# Архитектура Lumen

> Коротко: **labwc делает окна и ввод, Rust-демоны делают всё остальное.**
> Никакого единого мега-процесса: каждый компонент — отдельный бинарник,
> который можно убить и перезапустить, не уронив сессию.

## 1. Диаграмма

```text
                         ┌─────────────────────────────────────┐
                         │            labwc (C)                │
                         │  wlroots · окна · ввод · layer-shell│
                         │  XWayland (если собран)             │
                         └───────────────┬─────────────────────┘
                                         │ Wayland socket
          ┌──────────────┬───────────────┼───────────────┬─────────────────┐
          ▼              ▼               ▼               ▼                 ▼
   ┌────────────┐ ┌─────────────┐ ┌───────────┐ ┌───────────────┐ ┌──────────────┐
   │lumen-panel │ │lumen-launcher│ │lumen-osd │ │lumen-notifyd  │ │lumen-settings│
   │ layer-shell│ │ overlay +   │ │ overlay   │ │ D-Bus service │ │  обычное     │
   │ top/bottom │ │ keyboard    │ │ 1.5–2s    │ │ + overlay     │ │  toplevel    │
   └─────┬──────┘ └──────┬──────┘ └─────┬─────┘ └──────┬────────┘ └──────┬───────┘
         │               │              │              │                 │
         │      ┌────────┴────────┐     │              │                 │
         │      ▼                 ▼     │              │                 │
         │ ┌──────────────┐ ┌───────────────┐          │                 │
         │ │lumen-wallpaper│ │lumen-desktop │          │                 │
         │ │Background    │ │Bottom, ARGB  │          │                 │
         │ │обои (Iced)   │ │иконки + drag │          │                 │
         │ └──────────────┘ └───────────────┘          │                 │
         │               │              │              │                 │
         └───────────────┴──────────────┴──────────────┴─────────────────┘
                                         │ D-Bus (zbus)
         ┌───────────────────────────────┼─────────────────────────────────┐
         ▼                               ▼                                 ▼
  UPower / NM / PipeWire       StatusNotifierWatcher/Item          org.lumen.*
  MPRIS / logind               com.canonical.dbusmenu              (свои сервисы)
                                         ▲
                                         │
                            ┌────────────┴────────────┐
                            │     lumen-session       │
                            │  супервизор · env ·     │
                            │  D-Bus activation ·     │
                            │  логи · restart backoff │
                            └─────────────────────────┘
```

## 2. Компоненты

| Крейт / бинарник | Тип | Фаза | Ответственность | Внешние интерфейсы |
|---|---|---|---|---|
| `lumen-common` | lib | 0 | XDG-пути (`LumenPaths`), константы, `motion` (`Fade`, `ease_out_cubic`, `FRAME_INTERVAL`), общие типы конфигов/IPC (позже) | — |
| `lumen-config` | lib | 1–2 | схема и загрузка `config.toml` (serde + toml, лимит 256 КиБ, ошибки без паник), включая `[ui]` и `[wallpaper]` | — |
| `lumen-apps` | lib | 2 | общий код приложений: `.desktop` (парсинг, запуск, `XDG_DESKTOP_DIR`), иконки тем, `PinnedStore` (`pinned.toml`) | XDG dirs, тема иконок |
| `lumen-ctl` | bin | 0 | диагностика (`doctor`), `version`, позже `status/reload` | CLI |
| `lumen-session` | bin | 1–2, 6 | запуск компонентов (панель, обои, иконки рабочего стола), независимый restart с backoff, env, логи, позже D-Bus activation | Wayland env, D-Bus |
| `lumen-panel` | bin | 1–2, 5 | панель в стиле Windows 10: «Пуск», часы/дата, задачи (foreign-toplevel), закреплённые приложения (hot reload `pinned.toml`), рабочие столы (ext-workspace), батарея/звук/сеть (UPower, NM, PipeWire), MPRIS «сейчас играет», зоны виджетов, hot reload; позже трей | layer-shell на каждом выходе, inotify, `SIGUSR1`, `wlr-foreign-toplevel-management`, `ext-workspace-v1`, XDG `.desktop`, `pinned.toml`, SNI, UPower, NM, PipeWire, MPRIS |
| `lumen-wallpaper` | bin | 2 | обои на `Layer::Background` каждого выхода: PNG/JPEG (fill/fit/stretch) или цвет, hot reload + `SIGUSR1`, click-through | layer-shell `Background`, Iced, inotify |
| `lumen-desktop` | bin | 2 | иконки `.desktop` из каталога рабочего стола: колоночная сетка, голубой hover/выделение, двойной клик — запуск, drag по сетке с `desktop.toml`, drag на панель — закрепление в `pinned.toml`, резинка выделения, собственные меню рабочего стола и иконок, прозрачный ARGB8888-слой | layer-shell `Bottom`, `wl_shm` ARGB8888, `layershellev`, tiny-skia, resvg/usvg, cosmic-text, serde/toml |
| `lumen-launcher` | bin | 3 | меню «Пуск» Windows 10: каталог `.desktop`, алфавитный список, плитки с папками и корзиной, контекстные меню строк списка и плиток (включая удаление плитки/приложения папки), drag&drop, inline-переименование, скроллбар, меню питания, fuzzy-поиск, история, запуск; `--dmenu`/`--query`/`--check-config` | `Layer::Overlay` + `KeyboardInteractivity::Exclusive`, прозрачный ARGB8888 backdrop на `Layer::Top` (клик вне), single-instance Unix-сокет в `$XDG_RUNTIME_DIR`, XDG dirs, `.desktop` |
| `lumen-notifyd` | bin | 4 | уведомления, история, DND | `org.freedesktop.Notifications`, layer-shell overlay |
| `lumen-osd` | bin | 4 | OSD громкость/яркость | layer-shell overlay + D-Bus/CLI триггеры |
| `lumen-settings` | bin | 6 | GUI настроек labwc/Lumen/темы | обычное окно (XDG shell), чтение/запись XDG-конфигов |

## 3. Принципы процессов

- **Супервизор:** `lumen-session` запускает дочерние процессы и перезапускает упавшие
  с экспоненциальным backoff (1s → 2s → 4s → max 30s). Панель не должна ронять сессию.
- **Логи:** `~/.local/state/lumen/session.log` (stdout/stderr компонентов дописываются
  туда же); позже возможен journald, если есть systemd.
- **Супервизор (Phase 1–2):** `lumen-session` запускает `lumen-panel`, а также
  опциональные `lumen-wallpaper` и `lumen-desktop` (бинарник ищется рядом с
  `lumen-session`, затем в `PATH`; отсутствующие опциональные компоненты
  пропускаются с записью в лог). Каждый компонент имеет собственный счётчик
  сбоев и backoff 1 → 2 → 4 → 8 → 16 → 30 с (сброс после 30 с стабильной
  работы); падение одного не останавливает остальные. По `SIGTERM`/`SIGINT`
  всем детям шлётся `SIGTERM`, через 2 с оставшиеся добиваются `SIGKILL`.
  Флаги: `--panel <PATH>`, `--wallpaper <PATH>`, `--desktop <PATH>`, `--log <PATH>`.
- **Никакого root:** всё работает от пользователя. Polkit-агент — отдельный компонент,
  не входит в ядро оболочки.
- **Single instance:** `lumen-session` берёт неблокирующий `flock` на
  `$XDG_STATE_HOME/lumen/session.lock` и при занятой блокировке тихо
  завершается, не поднимая вторую панель; `lumen-launcher` слушает Unix-сокет
  `$XDG_RUNTIME_DIR/lumen-launcher.sock`: повторный запуск (например, второй Super)
  посылает `toggle` и открытое меню закрывается вместо появления дубля. Панель,
  notifyd и остальные компоненты используют D-Bus name или lock-файл, чтобы не
  запускаться дважды.
- **Один бинарник = один крейт.** Общая логика — в `lumen-common`, `lumen-config`,
  `lumen-apps` и будущих `lumen-theme` / `lumen-ipc`.

## 4. Wayland-протоколы

| Протокол | Кто использует | Статус в labwc |
|---|---|---|
| `wlr-layer-shell-unstable-v1` | панель, обои (`Background`), иконки рабочего стола (`Bottom`), лаунчер, notifyd, osd | поддерживается, основа всего |
| `wl_shm` ARGB8888 | `lumen-desktop`, backdrop `lumen-launcher` (собственные буферы через `layershellev`) | поддерживается; softbuffer/iced даёт только XRGB8888, поэтому прозрачные слои рисуют сами |
| `wlr-foreign-toplevel-management-unstable-v1` | панель (задачи, фокус) | поддерживается, используется в `lumen-panel/src/tasks.rs` |
| `ext-workspace-v1` | панель (рабочие столы) | поддерживается, используется в `lumen-panel/src/workspaces.rs` (4 стола по умолчанию в `configs/labwc/rc.xml`) |
| `zwlr-output-management-unstable-v1` | тесты масштабирования | поддерживается; используется только тестовым helper'ом вне репо |
| `wlr-virtual-pointer-unstable-v1` | тесты кликов | поддерживается; используется только тестовым helper'ом вне репо |
| `ext-session-lock-v1` | блокировка экрана | проверить; fallback — `swayidle` + `swaylock`/`waylock` |
| `wlr-screencopy` / screencopy | скриншоты, порталы | через `xdg-desktop-portal-wlr` / `grim` |
| `text-input-v3` + `input-method-v2` | ввод в лаунчере (IME) | зависит от UI-стека; проверить с fcitx5/ibus |
| XWayland | X11-приложения | если labwc собран с XWayland; панель от него не зависит |

> Примечание: точный набор протоколов зависит от версии labwc. Всегда проверяй:
> `wayland-info | grep -iE 'layer|foreign|workspace|session-lock|text-input'`

## 5. D-Bus

### Свои сервисы (планируемые имена)

| Bus name | Object path | Интерфейс | Компонент |
|---|---|---|---|
| `org.lumen.Notifications` | `/org/lumen/Notifications` | `org.freedesktop.Notifications` | `lumen-notifyd` |
| `org.lumen.Panel` | `/org/lumen/Panel` | `org.lumen.Panel1` | `lumen-panel` |
| `org.lumen.OSD` | `/org/lumen/OSD` | `org.lumen.OSD1` | `lumen-osd` |
| `org.lumen.Session` | `/org/lumen/Session` | `org.lumen.Session1` | `lumen-session` |
| `org.lumen.Launcher` | `/org/lumen/Launcher` | `org.lumen.Launcher1` | `lumen-launcher` |

Активация через `~/.local/share/dbus-1/services/org.lumen.*.service`.
Для уведомлений также можно использовать `/usr/share/dbus-1/services/` при системной
установке, но в dev-режиме — только пользовательская директория.

### Внешние сервисы

| Сервис | Интерфейс | Зачем |
|---|---|---|
| UPower | `org.freedesktop.UPower` | батарея |
| NetworkManager | `org.freedesktop.NetworkManager` | сеть |
| PipeWire / WirePlumber | `org.freedesktop.DBus` + `wpctl`/`pactl` | звук |
| MPRIS | `org.mpris.MediaPlayer2.*` | «сейчас играет»: метаданные, статус, `PlayPause` |
| StatusNotifierWatcher / Item | `org.kde.StatusNotifier*` | трей |
| DBusMenu | `com.canonical.dbusmenu` | меню трея |
| logind | `org.freedesktop.login1` | сессия, питание, блокировка (позже) |

## 6. Конфигурация и XDG-пути

| Что | Путь | Кто владеет |
|---|---|---|
| Настройки Lumen | `${XDG_CONFIG_HOME:-~/.config}/lumen/config.toml` | Lumen |
| Конфиг labwc | `${XDG_CONFIG_HOME:-~/.config}/labwc/{rc.xml,menu.xml,autostart,environment}` | labwc (редактирует `lumen-settings`) |
| Тема labwc `Lumen` | `${XDG_DATA_HOME:-~/.local/share}/themes/Lumen/labwc/themerc` | Lumen + labwc |
| D-Bus activation | `~/.local/share/dbus-1/services/org.lumen.*.service` | `lumen-session` |
| Runtime (сокеты, lock) | `$XDG_RUNTIME_DIR/lumen/` | Lumen |
| Логи | `~/.local/state/lumen/` | `lumen-session` |
| Обои | секция `[wallpaper]` в `config.toml` (`image`, `color`, `mode`) | `lumen-wallpaper` |
| Закреплённые приложения | `pinned.toml` рядом с активным `config.toml` | `lumen-panel`, `lumen-desktop` (`lumen-apps`) |
| Позиции иконок рабочего стола | `desktop.toml` рядом с активным `config.toml` | `lumen-desktop` |
| Раскладка плиток лаунчера | `launcher-tiles.toml` рядом с активным `config.toml` | `lumen-launcher` |
| Каталог рабочего стола | `XDG_DESKTOP_DIR` из `user-dirs.dirs` (fallback `~/Desktop`) | `lumen-desktop` (`lumen-apps`) |
| Иконки | системная тема иконок (XDG icon theme) | freedesktop |

### Формат `config.toml` (Phase 1)

- `[panel]`: `height` (по умолчанию 40), `position` (`"bottom"`/`"top"`), `margin`,
  `background` (по умолчанию `#202020`), `foreground` (`#ffffff`), `accent` (`#0078d7`).
  Цвета задаются как `#rrggbb` или `#rgb`; неверный цвет — ошибка загрузки.
- `[panel.clock]`: `format` (`%H:%M`), `date_format` (`%d.%m.%Y`; пустая строка скрывает
  дату), `tooltip_format` (зарезервировано). Невалидный `strftime`-шаблон заменяется
  безопасным значением по умолчанию, а не роняет панель.
- `[panel.widgets]`: списки `left`/`center`/`right` с именами виджетов `launcher`,
  `workspaces`, `tasks`, `mpris`, `network`, `volume`, `battery`, `clock`; порядок
  в списке задаёт порядок на панели, неизвестные имена пропускаются. Виджет `mpris`
  показывает активного MPRIS-плеера (`Artist — Title`, обрезка до 24 символов),
  на паузе приглушён, при `Stopped` или отсутствии плеера скрыт, клик отправляет
  `PlayPause`. По умолчанию Win10-раскладка:
  `left = ["launcher", "workspaces", "tasks"]`, `center = []`,
  `right = ["mpris", "network", "volume", "battery", "clock"]` (часы справа).
- Неизвестные ключи и секции игнорируются; размер файла ограничен 256 КиБ.
- При старте ошибка конфига логируется в stderr, панель поднимается со значениями по
  умолчанию. При hot reload (inotify по каталогу/файлу, debounce 150 мс, а также
  `SIGUSR1`) ошибка логируется, а предыдущий рабочий конфиг сохраняется.
  Watcher реагирует только на изменения `config.toml` (и создание каталога
  `lumen`), `Access`-события игнорируются, чтобы чтение конфига не вызывало
  цикл перезагрузок.
- Изменение `height`, `position` или `margin` применяется на лету через
  `AnchorSizeChange`/`MarginChange`/`ExclusiveZoneChange` (`iced_layershell`).
- `[wallpaper]`: `image` — путь к PNG/JPEG (поддерживается `~` и относительный путь
  от каталога конфига; пустая строка — только цвет), `color` (`#rrggbb`, по умолчанию
  `#1e1e2e`), `mode` (`fill`/`fit`/`stretch`). При ошибке загрузки изображения
  сервис рисует цвет и пишет ошибку в лог.
- `[ui]`: `animations` (по умолчанию `true`) — плавные переходы панели, рабочего
  стола и лаунчера; `false` мгновенно переключает состояния и не запускает тикеры.
  Значение применяется при старте и hot reload.

### Порядок старта сессии

1. Display manager / TTY запускает `labwc` (с нашим config-dir или установленными конфигами).
2. labwc читает `rc.xml` и `environment`, выставляет `WAYLAND_DISPLAY` (и `DISPLAY` при XWayland).
3. labwc выполняет `autostart`:
   - экспортирует `XDG_CURRENT_DESKTOP=labwc`, `XDG_SESSION_DESKTOP=Lumen`,
     `XDG_SESSION_TYPE=wayland`;
   - запускает `lumen-session` (если установлен) или fallback-компоненты.
4. `lumen-session` поднимает `lumen-panel`, `lumen-wallpaper` и `lumen-desktop`.
5. `lumen-wallpaper` занимает `Background`-слой, `lumen-desktop` — прозрачный
   `Bottom`-слой с иконками, `lumen-panel` — exclusive zone; `lumen-notifyd`
   (Phase 4) зарегистрирует D-Bus name.

### Порядок выключения

`lumen-session` получает `SIGTERM`/`SIGINT` → шлёт `SIGTERM` панели, обоям и
иконкам рабочего стола → ждёт ≤ 2 с → `SIGKILL` → labwc завершает сессию.

## 7. UI-стек

**Зафиксировано в Phase 1:** Iced 0.14 + `iced_layershell` 0.19.1 + `tiny-skia` (software
renderer), executor `smol`, фичи `iced`: `tiny-skia`, `crisp`, `smol`, `wayland`.
Клиент Wayland (`wayland-client`, `smithay-client-toolkit`, `calloop`) приходит
транзитивно через `iced_layershell`; clipboard worker отключён (`disable_clipboard()`).

`lumen-wallpaper` использует тот же Iced/`iced_layershell` (`daemon` +
`StartMode::AllScreens`), но слой `Layer::Background`, `events_transparent = true`,
`exclusive_zone = -1` и `size = Some((0, 0))`; `image` тянет PNG/JPEG, масштаб
задаётся `ContentFit` (`fill` → `Cover`, `fit` → `Contain`, `stretch` → `Fill`).
Если изображение не открылось, остаётся сплошной цвет фона.

`lumen-desktop` намеренно не использует `iced_layershell`: `iced_tiny_skia` →
`softbuffer` создаёт буферы только в `wl_shm::Format::Xrgb8888` без альфы, из-за
чего слой рабочего стола закрывал обои чёрным. Сервис работает напрямую через
`layershellev 0.19.1` (`WindowState::new("lumen-desktop")`, `Layer::Bottom`,
`with_size((0, 0))`, `exclusive_zone(-1)`, `KeyboardInteractivity::None`) и сам
пишет пиксели в ARGB8888 `wl_shm`-буфер через `RequestBuffer`/`ReturnData::WlBuffer`.
Рендер: `tiny-skia` (hover/выделение, резинка, ghost, меню, скругления),
`resvg`/`usvg` (SVG-иконки), `image` (PNG-иконки) и `cosmic-text` (подписи с
обрезкой до 24 символов и тенью, пункты меню). Иконки в покое рисуются без
рамки и подложки; при наведении — голубая заливка и светло-голубая рамка, у
выделенных — более плотная заливка и яркая рамка. Input region — вся поверхность
слоя: клики по пустому рабочему столу не уходят в labwc. ЛКМ по пустому месту
запускает резинку выделения (порог 4 px), пересечённые иконки выделяются;
Ctrl+клик добавляет/убирает иконку (если композитор доставляет модификаторы).
ПКМ открывает собственное меню в ARGB-буфере: для рабочего стола — «Обновить»,
«Упорядочить значки», разделитель, «Открыть терминал»; для иконки — «Открыть»
(жирным), «Закрепить на панели задач» / «Открепить от панели задач» (по
состоянию `pinned.toml`), «Открыть расположение», «Удалить с рабочего стола».
«Открыть расположение» запускает `xdg-open` с каталогом `.desktop`-файла в
качестве аргумента и рабочего каталога, поэтому папка открывается в файловом
менеджере по умолчанию. Удаление переносит `.desktop`-файл в XDG-корзину через
`gio trash` (или удаляет его напрямую, если `gio` не установлен), убирает иконку
из списка, её сохранённую позицию и выделение, закрывает меню и сохраняет
`desktop.toml`. Меню светлое (`#f3f3f3`),
с рамкой, тенью, hover `#99d1ff` и разделителями; закрывается выбором пункта,
кликом вне или повторным ПКМ. Позиции иконок хранятся в `desktop.toml` рядом с
активным `config.toml` (`[[icon]] desktop_id/column/row`, атомарная запись);
сетка колоночная, новые иконки занимают первую свободную ячейку, дубликаты и
выходы за пределы экрана разрешаются в ближайшую свободную. Двойной клик
(`< 400 мс`) запускает приложение через `lumen-apps::desktop::launch`;
перетаскивание (порог 8 px) переносит одну или группу выделенных иконок с
привязкой к сетке и вытеснением занятой ячейки, а при отпускании над полосой
панели (`panel.position`/`height`/`margin` + 6 px) записывает `PinnedApp` в
`pinned.toml` через `PinnedStore` (дубликаты не добавляются). Панель следит за
`pinned.toml` через `notify` (`PinnedChanged`) и подхватывает закрепление без
перезапуска. Hot reload рабочего стола: watcher конфига и каталога (позиции
перечитываются из `desktop.toml`) + `SIGUSR1`; кэшируются иконки, подписи и
тексты меню по масштабу (целочисленный `buffer_scale` 1×/2×/3×). На
`MouseEnter` сервис запрашивает `RequestSetCursorShape("default")`, чтобы после
края окна на рабочем столе не оставался курсор изменения размера.

Панель запускается через `iced_layershell::daemon` + `StartMode::AllScreens`: на каждый
выход создаётся своя layer-surface, `Message` размечен `#[to_layer_message(multi)]`,
список окон (`iced::window::Id`) отслеживается через `iced::event::listen_with`, и
изменения геометрии при hot reload применяются ко всем окнам. `iced_layershell`
поддерживает `wp_fractional_scale_v1` + `wp_viewporter` (проверено на 1.5×).

Список задач живёт в отдельном потоке `lumen-panel/src/tasks.rs` со своим
Wayland-подключением (calloop + `calloop-wayland-source`) и протоколом
`wlr-foreign-toplevel-management`: это изолирует панель от падений/зависаний
источника задач и не смешивается с подключением `iced_layershell`. Наружу поток
отдаёт снимки `Vec<TaskInfo>` через `smol::channel`, команды (активация/сворачивание)
получает через calloop-channel; при недоступном протоколе панель работает без задач.
Системные виджеты (`lumen-panel/src/status.rs`) устроены так же: три фоновых
потока (UPower `DisplayDevice`, опрос `IsPresent`/`Percentage`/`State` раз в 2 с; NetworkManager `State` /
`GetDevices` / тип устройства / сила сигнала Wi-Fi через `AccessPoint`; звук —
`wpctl get-volume @DEFAULT_AUDIO_SINK@` + `pactl subscribe`) шлют снимки
`StatusUpdate` в UI через один `smol::channel`; при недоступном сервисе виджет
скрывается и в лог пишется одна строка `unavailable`. Иконки (`icons.rs`)
рисуются на canvas 16×16: батарея с заполнением (при подключённом заряднике —
`Charging`/`Full` — зелёная молния по центру, чуть выходящая за контур; на
`Discharging` её нет),
динамик (волны/крест при mute),
Wi-Fi (три дуги постоянного размера; при слабом сигнале внешние дуги приглушаются)
или Ethernet-монитор. Иконки приложений для
кнопок задач (`app_icons.rs`) резолвятся по `app_id` → `.desktop` (`Icon=`,
`StartupWMClass`) → тема иконок (GTK-настройки, `Inherits`, fallback) в SVG или
PNG и кэшируются в `Panel`; без иконки рисуется контур окна (`AppPlaceholder`).
Подписи процентов батареи и громкости занимают слоты фиксированной ширины
(32 и 25 px), чтобы иконки трея не сдвигались при смене числа цифр; каждый
canvas-рисунок дополнительно заливает свой полный прямоугольник прозрачным
цветом, чтобы damage-область iced при перемещении иконки включала старые и
новые границы штрихов целиком.
По той же схеме устроен пейджер рабочих столов `lumen-panel/src/workspaces.rs`
(`ext-workspace-v1`, свой поток и подключение): снимок `Vec<WorkspaceInfo>`,
команда `Activate(id)` → `activate` + `commit`; при отсутствии протокола пейджер
просто пуст.

Протокол `wlr-foreign-toplevel-management` не сообщает, на каком рабочем столе
находится окно, а `ext-workspace-v1` отдаёт только список столов и активный стол.
Поэтому панель отслеживает членство эвристикой в `Panel.task_workspaces`
(идентификатор задачи → идентификатор стола): новые задачи назначаются текущему
активному столу, после смены стола активное окно через 40 мс переназначается
новому активному столу (`Message::ReconcileWorkspaces`), а в зоне задач
показываются только окна активного стола. Ограничение: окна, открытые до запуска
панели на других столах, и окна, перенесённые без активации, могут определяться
неверно; омнипрезентные окна отдельно не отслеживаются.

Контекстное меню задачи реализовано как `xdg_popup` (`IcedNewPopupSettings` из
`iced_layershell`) над панелью у курсора: правый клик по кнопке задачи шлёт
`Message::OpenTaskMenu`, popup живёт отдельным `iced`-окном (`Panel.menu`), для
которого `Panel::view` рендерит `task_menu_view`. В зависимости от состояния окна
меню предлагает «Свернуть», «Развернуть», «Восстановить», «Закрыть» с
canvas-иконками (`MenuIcon` в `icons.rs`), действия уходят командами
`Minimize`/`Maximize`/`Unmaximize`/`Close` в `tasks.rs`. Позиция берётся из
последнего `CursorMoved` внутри панели; меню закрывается после действия, по клику
на панель вне popup (`PanelPointerPressed`) и по клику вне панели (compositor
присылает `popup_done`).

Закреплённые приложения и общий код приложений вынесены в крейт `lumen-apps`
(`desktop.rs`, `app_icons.rs`, `pinned.rs`), который используют панель и рабочий
стол. `.desktop`-записи читаются из `~/.local/share/applications`,
`$XDG_DATA_HOME/applications` и `$XDG_DATA_DIRS/applications` (`find_by_id` по
имени файла, `find_by_app_id` по имени и `StartupWMClass`; `Hidden` и не
`Application` пропускаются, `NoDisplay` остаётся запускаемым); отдельно есть
`load_file` для конкретного файла и `user_desktop_dir()` (`XDG_DESKTOP_DIR` из
`user-dirs.dirs`, fallback `~/Desktop`). `Exec=`
разбирается с кавычками/экранированием и field codes (`%c`, `%k`, `%i`;
файловые коды пустые), `Terminal=true` оборачивает команду в `$TERMINAL -e`
(fallback `qterminal`), `Path=` задаёт рабочий каталог; запуск идёт с reaper-
потоком для дочернего процесса. Список закреплённых хранится в `pinned.toml`
рядом с активным `config.toml` (`PinnedApp { app_id, desktop_id, name }`,
атомарная запись, дедупликация без учёта регистра) и переживает перезапуск
панели. В зоне `tasks` закреплённые кнопки идут первыми и видны на всех
рабочих столах: без окон это кнопка 48 px только с иконкой (`MenuIconKind::Pin`
включает пункт «Закрепить на панели» в меню задачи, `Unpin` — «Открепить от
панели», `Launch` — «Запустить» для значка без окон); при наличии окон
приложения на активном столе кнопка разворачивается в общую кнопку 200 px с
иконкой и подписью окна, а окна с тем же `app_id`/`desktop_id` не создают
отдельных кнопок. Клик по группе активирует окно или сворачивает все окна
группы (`Command::ActivateGroup`), в меню группы при нескольких окнах есть
«Закрыть все окна» (`Message::CloseTasks`). Второй способ закрепления —
перетаскивание иконки с рабочего стола (`lumen-desktop`) на панель: сервис пишет
тот же `PinnedStore`, а панель перечитывает `pinned.toml` по inotify без
перезапуска. Порядок кнопок в зоне задач меняется перетаскиванием (порог 6 px):
закреплённые приложения (и запущенные окна закреплённых приложений)
сохраняются через `PinnedStore::move_app` в `pinned.toml`, порядок запущенных
незакреплённых задач живёт в `task_order` до перезапуска панели; перетаскивание
работает внутри своей группы (закреплённые и незакреплённые не смешиваются),
после drag очередной клик подавляется, чтобы не активировать кнопку.

Почему:
- один язык и один стек на все компоненты;
- `tiny-skia` не требует GPU и предсказуем по памяти (важно для VM/слабых машин);
- `iced_layershell` умеет layer-shell, anchor, margins, exclusive zone, keyboard exclusivity.

Внешний вид панели (Phase 1, по требованию заказчика) — в духе панели задач
**Windows 10**: плоская тёмная полоса во всю ширину, высота 40 px, без скруглений и тени;
слева кнопка «Пуск» с фирменным знаком Lumen (стилизованная `L` с диагональным
срезом-лучом, `assets/logo/lumen-mark.svg`, в панели рисуется через `iced` canvas
в цвете `accent`);
правее — кнопки рабочих столов 28 px (номер 1–4 или короткое имя ≤ 3 символов;
цифра по центру ячейки, фон только при наведении, активный стол подчёркнут белой
полосой 2 px), затем вертикальный разделитель 1×18 px и кнопки задач активного
рабочего стола: сначала закреплённые приложения (в покое 48 px только с
иконкой, при запуске — общая кнопка 200 px с подписью окна без дублей), затем
обычные задачи 200 px,
иконка приложения 16 px + подпись до 20 символов с многоточием,
активная задача подсвечена и имеет синюю полосу по нижнему краю, свёрнутая —
приглушённый текст; повторный клик по активной сворачивает окно; правый клик
открывает контекстное меню окна у курсора («Свернуть», «Развернуть»,
«Восстановить», «Закрыть», «Закрепить/Открепить на панели» с иконками);
справа системный трей: время и дата в две строки (12 px), выровнены вправо,
а у самого правого края — полоса «Показать рабочий стол» шириной 12 px во всю
высоту панели в чуть затемнённом цвете знака Lumen (`accent * 0.85`;
hover/pressed светлеют); клик
сворачивает все видимые окна, повторный — разворачивает свёрнутые этим
действием (учёт ведётся в `tasks.rs`). Hover/pressed кнопки — полупрозрачная
белая подсветка.

### Лаунчер (Phase 3)

`lumen-launcher` показывает панель «Пуск» 656×639 в стиле Windows 10 (рейка 48 px,
поиск и алфавитный список приложений, сетка medium-плиток 96×96: закреплённые на
панели, избранные с рабочего стола, недавние и остальные; зона плиток 320 px —
три колонки по 96 px, промежутки 8 px, такой же свободный промежуток 8 px справа
от третьей колонки и 8-px желоб скроллбара) на `Layer::Overlay`,
anchor bottom+left, `KeyboardInteractivity::Exclusive`. Каталог `.desktop`
загружается из `$XDG_DATA_HOME/applications` и `$XDG_DATA_DIRS/applications` с
учётом `NoDisplay`/`Hidden`/`OnlyShowIn`/`NotShowIn` и локализованных имён;
поиск — собственный fuzzy/substring-ранжировщик с debounce 55 мс, история
запусков хранится в `launcher-history.toml` рядом с конфигом.

Раскладка плиток и папок хранится в `launcher-tiles.toml` рядом с `config.toml`
(`[[tile]] apps = [...]`, `name` для папки; запись с несколькими приложениями —
папка). Пока файла нет, действует автоматическая раскладка (закреплённые →
избранные → недавние → остальные), первое изменение сохраняет файл. Папка
открывается в зоне плиток с кнопкой «Назад» и тем же колесом/скроллбаром;
Escape сначала закрывает папку. В шапке открытой папки название — кнопка:
клик превращает его в `text_input` с текущим `record.name`, Enter или клик вне
поля сохраняют обрезанное имя (пустое возвращает заглушку «Папка»), Escape
отменяет правку. Сразу после названия находится кнопка-корзина: она удаляет
открытую папку из `tile_records` (приложения остаются в каталоге), закрывает
папку и сохраняет раскладку; если удалена последняя запись, `TileStore::reset()`
удаляет `launcher-tiles.toml` и возвращает автоматическую раскладку. Пока открыта
папка или активно её переименование, Enter не запускает выбранную строку списка,
поэтому меню остаётся открытым после подтверждения имени.

Drag&drop плиток (`DragSource::List`/`DragSource::Tile`/`DragSource::FolderApp`,
порог 6 px): из списка на плитку или в открытую папку — добавление приложения
(одиночная плитка превращается в папку), на пустое место или край — вставка
записи; плитка на плитку — объединение в папку, на промежуток, нижний край или
левую 8-px кромку первой колонки — перестановка (в том числе в начало списка).
В открытой папке `FolderApp` переставляется перетаскиванием, а вынос на шапку
папки извлекает приложение отдельной плиткой сразу после папки и закрывает
папку; при уменьшении папки до одной плитки её имя очищается. После drag
подавляется ложный `Activate`/`OpenFolder`, как и на панели. При скрытом списке
плитки занимают 5 колонок; прокрутка зоны плиток независима от списка: колесо
над плитками, ползунок и клик по треку в правом 8-px желобе (`TILE_GUTTER`),
трек начинается под шапкой папки.

Правый клик по строке списка приложений или плитке открывает контекстное меню
внутри панели поверх прозрачного перехватчика кликов в `Stack`; меню
прижимается к границам панели, закрывается по клику вне, Escape и повторному
правому клику, непрозрачное и без blur-тени. Строки списка предлагают «Открыть»
и «Открыть расположение» (запускает `xdg-open` с каталогом `.desktop`); одиночная
плитка добавляет «Удалить плитку», плитка-папка предлагает «Открыть папку» и
«Удалить плитку», а внутри открытой папки пункт меню удаляет приложение из
папки. Удаление обновляет записи плиток, закрывает или переиндексирует открытую
папку, сохраняет `launcher-tiles.toml` через `after_tile_change` и сбрасывает
раскладку через `TileStore::reset()`, когда удалена последняя запись. Пока
контекстное меню открыто, нажатие ЛКМ вне него закрывает меню и не начинает
перетаскивание плитки.

Прокрутка списка и сетки плиток идёт через собственный виджет `ScrollClip`:
содержимое раскладывается на полную высоту и сдвигается на `-offset`, а
отрисовка обрезается по вьюпорту через `renderer.with_layer` (встроенный
`container::clip(true)` в Iced не обрезает отрисовку, из-за чего последняя
строка уходила под панель). Сетка использует `TileWindow` с дробным смещением,
поэтому плитки движутся попиксельно; иконки рейки кэшируются через
`canvas::Cache`, скроллбар и рамка рисуются квадами. Колесо присылает раздельные
`WheelPixels`/`WheelLines`: непрерывные pixel-дельты применяются сразу,
line-щелчок переводится в `lines * WHEEL_LINE_PIXELS` с дедупликацией парного
pixel-события (окно 15 мс) и хвостовых повторов. На время движения `ScrollClip`
слегка меняет ширину слоя на `0.001 * offset.abs().fract()`, чтобы Iced
объединял damage в один прямоугольник вьюпорта, а не в десятки фрагментов.
Колесо и клавиатура меняют целевую позицию (`list_scroll_target`/
`tile_scroll_target`), а кадры `AnimationTick` (16 мс) экспоненциально подводят
текущую позицию (`approach`, `SCROLL_STIFFNESS = 18`, порог 0.35 px); ползунок и
клик по треку скроллбара тоже плавно подводят цель.
При открытии layer-surface стартует высотой `PANEL_START_HEIGHT` (615 px) и
растёт до `PANEL_HEIGHT` (639 px) через `Message::SizeChange` за 180 мс
(`open_surface_height`, `ease_out_cubic`). Содержимое сохраняет полную высоту
`PANEL_HEIGHT` в `ScrollClip` с нулевым смещением, поэтому нижне-привязанная
поверхность раскрывает меню снизу вверх без чёрной полосы; при
`[ui] animations = false` высота сразу полная. Анимация стартует после
`WindowOpened`, а `AnimationTick` считает `dt` по времени обработки, чтобы
накопившиеся за время подвисания тики не перематывали её разом. Подписка на
кадры условная (`animation_running()`): в покое таймер не работает.
На том же тике анимируется появление меню питания (слайд 8 px и fade,
`ease_out_cubic`, 140 мс). Константы плавности (`SCROLL_STIFFNESS`,
`OPEN_REVEAL_DURATION`, `OPEN_SLIDE`, `POWER_REVEAL_DURATION`) планируется
вынести в `lumen-settings` в Phase 6; базовый переключатель
`[ui] animations = false` уже доступен в `config.toml`.

Меню питания открывается кнопкой рейки и рисуется поверх лаунчера в `Stack`:
непрозрачный scrim (`#181818`) закрывает панель и закрывается по клику вне
карточки, сама карточка 300 px (`#2b2b2b`) прижата к низу слева и содержит
«Спящий режим», «Завершение работы», «Перезагрузка», «Выход из системы».
Системные действия выполняются через `systemctl --no-block --no-ask-password
suspend|poweroff|reboot` (у `loginctl` нет этих глаголов), выход — `labwc
--exit`; команда запускается вне UI-потока, ошибка запуска или ненулевой код
возврата показываются в карточке, меню остаётся открытым. `opaque()`
навешивается только на карточку, чтобы клики по scrim доходили до закрытия;
blur-тень у карточки отключена, поскольку `iced_tiny_skia` рисует тень без
обрезки по damage-области и при hover-перерисовке многократно затемняет
содержимое.

Так как iced/softbuffer отдаёт только XRGB8888, клик вне панели ловит отдельный
внутренний режим `lumen-launcher --backdrop`: прозрачный ARGB8888-слой
`Layer::Top` во весь выход (через `layershellev`), который при первом нажатии
сообщает родителю `dismiss` и завершается вместе с ним по закрытию stdin.
Клавиатурный фокус удерживает сама панель (`Exclusive`), поэтому ввод работает
поверх любого окна; Escape, клик вне панели, потеря фокуса и запуск приложения
закрывают лаунчер.

Риски и запасной план:
- IME/`text-input-v3` и accessibility в Iced слабее, чем в GTK4;
- сложные всплывающие меню (трей, DBusMenu) придётся рисовать самим;
- если Phase 3 (лаунчер) упрётся в IME — рассмотреть GTK4 + Relm4 + `gtk4-layer-shell`
  для лаунчера/настроек, оставив панель на Iced (или наоборот).

**Движение и анимации.** Панель и рабочий стол используют общий `Fade<K>` из
`lumen_common::motion` для hover-подсветки; меню рабочего стола дополнительно
появляется 120 мс с `ease_out_cubic`, сдвигом 4 px и прозрачностью. Кадры
запрашиваются только при активном переходе: панель включает условную подписку
`iced::time::every(16 мс)`, рабочий стол будит condvar-тикер
`AnimationWake`, а лаунчер — условный `AnimationTick`. При
`[ui] animations = false` все переходы переключаются мгновенно, а тикеры не
запускаются. Плавные hover-переходы дополняют плоский Win10-стиль и не меняют
геометрию/цвета в покое.

**Правила рендера:**
- обновление только по событиям Wayland/D-Bus/таймерам;
- часы — таймер на следующую границу минуты, не раз в секунду;
- OSD/уведомления — анимация только пока видимы;
- иконки рендерить в текстуру один раз и кэшировать;
- шрифты — только системные (fontconfig), не бандлить в бинарник.

## 8. Безопасность и надёжность

- Демоны не запускаются от root и не просят лишних прав.
- Парсинг `.desktop`, XML, TOML, D-Bus-сообщений — без паник, с логированием ошибок.
- Никаких сетевых соединений в оболочке (кроме будущих погодных виджетов — явно и опционально).
- Конфиги читаются с ограничением размера (защита от гигантских файлов).
- При отсутствии сервиса (UPower, NM, PipeWire) виджет просто скрывается/показывает «—».

## 9. Открытые вопросы (решаем по мере фаз)

1. **Рабочие столы labwc:** есть ли `ext-workspace-v1` в текущей версии? Если нет —
   MVP без переключателя или минимальный апстрим-патч labwc?
2. **IME в лаунчере:** достаточно ли Iced/`iced_layershell` или нужен GTK4-остров?
3. **`lumen-session` vs systemd user units:** поддерживать оба или начать с простого
   супервизора и добавить unit-генерацию в Phase 6?
4. **Тема:** генерировать `themerc` целиком из `config.toml` или использовать
   `themerc-override` поверх темы `Lumen`?
5. **Обои:** решено — собственный слой `lumen-wallpaper` на Iced layer-shell
   (`Layer::Background`), `swaybg` больше не требуется.
6. **Пакетирование:** `~/.local/bin` + `cargo install --path` vs PKGBUILD/AUR.

## 10. Ссылки

- labwc: https://labwc.github.io/ (config, theme, actions, menu)
- wlroots protocols: https://gitlab.freedesktop.org/wlroots/wlroots/-/tree/master/protocol
- XDG Desktop Portal wlr: https://github.com/emersion/xdg-desktop-portal-wlr
- Iced: https://iced.rs/ · iced_layershell: https://docs.rs/iced_layershell
- smithay-client-toolkit: https://docs.rs/smithay-client-toolkit
- zbus: https://docs.rs/zbus
