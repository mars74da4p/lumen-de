<p align="center"><a href="#english">English</a> · <a href="#russian">Русский</a></p>

<a id="english"></a>

<div align="center">

<img src="assets/logo/lumen-mark.svg" alt="Lumen logo" width="72" height="72">

```text
██╗     ██╗   ██╗███╗   ███╗███████╗███╗   ██╗
██║     ██║   ██║████╗ ████║██╔════╝████╗  ██║
██║     ██║   ██║██╔████╔██║█████╗  ██╔██╗ ██║
██║     ██║   ██║██║╚██╔╝██║██╔══╝  ██║╚██╗██║
███████╗╚██████╔╝██║ ╚═╝ ██║███████╗██║ ╚████║
╚══════╝ ╚═════╝ ╚═╝     ╚═╝╚══════╝╚═╝  ╚═══╝
```

# Lumen

**A lightweight, native Wayland desktop environment built on the labwc compositor**

[![Rust](https://img.shields.io/badge/Rust-2024_edition-000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Wayland](https://img.shields.io/badge/Wayland-native-ffbc00?style=for-the-badge&logo=wayland&logoColor=black)](https://wayland.freedesktop.org/)
[![labwc](https://img.shields.io/badge/compositor-labwc-1793d1?style=for-the-badge&logo=linux&logoColor=white)](https://labwc.github.io/)
[![License](https://img.shields.io/badge/license-MIT-22c55e?style=for-the-badge)](LICENSE)
[![Status](https://img.shields.io/badge/status-phase_3_complete-22c55e?style=for-the-badge)](ROADMAP.md)

</div>

## Overview

**Lumen** is a lightweight desktop environment for Wayland that runs on top of
the **labwc** compositor. Rather than replacing the compositor, it turns a bare
labwc session into a complete, coherent desktop: labwc keeps responsibility for
wlroots, layer-shell, XWayland, window management and compositor theming, while
Lumen provides the user-facing shell and session services — taskbar, wallpaper,
desktop icons, Start menu and launcher, notifications, on-screen display,
settings, session supervision and diagnostics.

It is written in Rust, stays event-driven, redraws only when needed and keeps
idle CPU usage near zero. There is no webview or Electron runtime. Lumen is
designed to sit on top of an existing labwc setup: the compositor and an active
labwc session stay in place, and Lumen services can be enabled alongside the
current configuration or introduced through the starter configs.

- **Panel** (`lumen-panel`) — a Windows 10-inspired taskbar: a flat dark strip
  with the Start button, workspaces, windows of the active workspace only with
  application icons and a right-click context menu (minimize, maximize, restore,
  close, pin to taskbar), and pinned applications (icon only at rest, expanding
  into a shared task button when running without duplicates). Pinned and running
  task buttons can be dragged to reorder them (pinned order is stored in
  `pinned.toml`). Hover transitions are smooth. Network, volume and battery
  (with a green charging bolt), an MPRIS "now playing" indicator (click to
  pause/resume), clock with date and a Show Desktop strip at the right edge are
  included. The panel appears on every output and widget zones are configured
  through `[panel.widgets]`; a system tray is planned next.
- **Wallpaper** (`lumen-wallpaper`) — a dedicated `Layer::Background` service:
  PNG/JPEG (fill/fit/stretch) or a solid colour, on every output, with hot
  reload and click-through.
- **Desktop** (`lumen-desktop`) — Windows 10-inspired `.desktop` icons from
  `~/Desktop` (XDG `user-dirs.dirs`) on a transparent `Layer::Bottom`: no
  permanent frame, a blue hover and selection state with a smooth fade, double
  click launches an application, dragging moves icons (and groups) across the
  grid with positions saved in `desktop.toml`, dragging onto the panel pins an
  application in `pinned.toml`, left-drag rubber-band selection is supported,
  the icon context menu can open the launcher's folder in the file manager
  ("Open location") or move the launcher to the trash ("Delete from desktop"),
  and the desktop and icon context menus have a light reveal animation.
- **Launcher** (`lumen-launcher`) — a Windows 10-style Start menu: an
  alphabetical `.desktop` application list, a tile grid (pinned, desktop
  favourites, recent), folders made of tiles, fuzzy search with debounce,
  application icons, launch history, `--dmenu` and `--query`. Tiles and folders
  can be dragged (from the list into a tile or folder to add, onto a tile to
  merge into a folder, onto a gap or the left edge to reorder). Inside an open
  folder, apps can be reordered by dragging, and an app moved onto the folder
  header becomes a separate tile. The layout is saved in `launcher-tiles.toml`.
  The open folder's name is edited inline from its header (Enter or clicking
  outside saves the name while keeping the menu open; Escape cancels), and a
  trash button next to the name deletes the folder from the layout while keeping
  its applications in the catalog (deleting the last saved record restores the
  automatic tile layout). Right-click context menus on list rows and tiles offer
  "Open", "Open location" and tile actions "Delete tile" (folder tiles offer
  "Open folder" and "Delete tile"; inside an open folder the tile action removes
  the application from the folder). The list and tiles scroll smoothly with the
  mouse wheel or a dedicated scrollbar in the right gutter (the last list row is
  fully visible at maximum scroll). The menu opens by smoothly growing its
  layer-surface upward without a black strip. The built-in power menu
  (suspend, power off, reboot, log out) appears smoothly, closes on Escape or a
  click outside, and shows command errors directly in the card. The launcher
  opens with Super (a key binding in `rc.xml`) and from the panel Start button,
  leaves no separate process behind (single instance), and closes on Escape, a
  click outside the panel or after launching an app. The base
  `[ui] animations = false` switch disables panel, desktop and launcher
  transitions instantly; finer motion settings and "performance" / "beauty"
  profiles will arrive in `lumen-settings` in Phase 6.
- **Notifications** (`lumen-notifyd`) — `org.freedesktop.Notifications`, history
  and DND.
- **OSD** (`lumen-osd`) — volume and brightness.
- **Settings** (`lumen-settings`) — editor for labwc and Lumen configuration.
- **Session** (`lumen-session`) — supervisor for the panel, wallpaper and
  desktop services, autostart, restart with backoff, single-instance protection
  (`flock`), a `~/Desktop/lumen.desktop` shortcut for launching the whole
  session, and later D-Bus activation.
- **`lumen-ctl`** — diagnostic CLI (`doctor`).

Components communicate through Wayland protocols and D-Bus. There is no webview
and no Electron.

## Repository layout

| Component | Status | Notes |
|---|---|---|
| `lumen-common` | ready | shared paths, constants, helpers, `motion` (`Fade`, easing) |
| `lumen-config` | ready | `config.toml` loading and validation (serde + toml), including `[ui]` and `[wallpaper]` |
| `lumen-apps` | ready | shared `.desktop`, application icon and `pinned.toml` code |
| `lumen-ctl` | ready | `doctor`: checks the environment, binaries and configs |
| `configs/labwc/*` | ready | starter `rc.xml`, `menu.xml`, `autostart`, `environment` |
| `themes/Lumen` | ready | labwc theme in the Catppuccin Mocha palette |
| `lumen-panel` | Phase 2 complete | layer-shell Windows 10-style panel: Start, workspaces, active-workspace tasks (foreign-toplevel) with app icons and a context menu, pinned apps (`pinned.toml`, no window duplicates, hot reload), drag-to-reorder task and pinned buttons, smooth hover transitions, network/volume/battery, MPRIS "now playing", clock/date, multi-output, fractional scale, hot reload |
| `lumen-wallpaper` | ready | wallpaper on each output's `Layer::Background`: PNG/JPEG or colour, fill/fit/stretch, hot reload, `SIGUSR1`, click-through |
| `lumen-desktop` | ready | `.desktop` icons from the desktop directory on a transparent `Layer::Bottom`: blue hover/selection with fade, double click to launch, grid drag with `desktop.toml`, drag to the panel to pin, rubber-band selection, removing an icon moves its launcher to the trash, own desktop and icon menus with a smooth reveal, hot reload, `SIGUSR1` |
| `lumen-session` | v0 | supervisor for panel, wallpaper and desktop: logging, independent restart with backoff, SIGTERM/SIGINT |
| `lumen-launcher` | ready | Windows 10 Start menu (656×639 panel, rail, alphabetical list, tiles with folders, right-click context menus for list rows and tiles with removing tiles/folder apps, rename, intra-folder reordering, pulling out and folder trash, drag&drop, dedicated scrollbar, smooth scrolling and black-strip-free opening, search, history, power menu, `--dmenu`), transparent backdrop for outside clicks and single-instance socket |
| `lumen-notifyd` | stub | Phase 4 |
| `lumen-osd` | stub | Phase 4 |
| `lumen-settings` | stub | Phase 6 |

See [`ROADMAP.md`](ROADMAP.md) for the current status and checklists.

## Installing Lumen over an existing labwc session

Lumen does not replace labwc: it runs as layer-shell clients and session
services inside the labwc session you already use. Until ready-to-install
packages and a dedicated Lumen session image exist, install it from source and
enable it on top of your current labwc configuration.

### 1. Prerequisites

You need an existing labwc session, Git, a Rust toolchain (Rust 1.85 or newer;
`rustup` is the simplest way to get it) and the Wayland build dependencies. On
Arch Linux:

```bash
sudo pacman -S --needed base-devel git rust pkgconf wayland libxkbcommon labwc foot
```

On Debian/Ubuntu:

```bash
sudo apt install build-essential git curl pkg-config libwayland-dev libxkbcommon-dev labwc foot
```

Install Rust through [rustup](https://rustup.rs/) if your distribution's Rust is
older than 1.85. Deleting a desktop icon moves its `.desktop` file to the XDG
trash with `gio trash`; `gio` is part of `glib2` on Arch Linux and
`libglib2.0-bin` on Debian/Ubuntu. If `gio` is not installed, the file is
removed directly.

### 2. Build and install the binaries

```bash
git clone https://github.com/mars74da4p/lumen-de.git ~/lumen-de
cd ~/lumen-de
source "$HOME/.cargo/env"   # only needed when Rust came from rustup

./scripts/check.sh
cargo build --release --workspace -j 1

install -d "$HOME/.local/bin"
for bin in lumen-panel lumen-wallpaper lumen-desktop lumen-launcher lumen-session lumen-ctl; do
    install -m 0755 "target/release/$bin" "$HOME/.local/bin/$bin"
done
```

`lumen-session` first looks for its sibling services next to itself, so keeping
all binaries together in `~/.local/bin` is sufficient. Make sure that directory
is in your login `PATH` as well:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

You can verify the installation without touching the running session:

```bash
"$HOME/.local/bin/lumen-ctl" doctor
"$HOME/.local/bin/lumen-ctl" version
```

### 3. Enable Lumen in labwc

There are two ways to connect Lumen to your labwc session.

**Option A — keep your current labwc configuration (recommended for an existing
desktop).** Add the supervisor startup to `~/.config/labwc/autostart`, for
example:

```sh
if [ -x "$HOME/.local/bin/lumen-session" ]; then
    "$HOME/.local/bin/lumen-session" >/dev/null 2>&1 &
fi
```

`lumen-session` starts the panel, wallpaper and desktop icon services and
restarts them with backoff if one exits. If you want the Super key to open the
Lumen launcher, merge the `Super_L` and `W-space` key bindings from
[`configs/labwc/rc.xml`](configs/labwc/rc.xml) into your `~/.config/labwc/rc.xml`.
Lumen-specific settings live in
`${XDG_CONFIG_HOME:-~/.config}/lumen/config.toml`; copy
[`configs/lumen/config.toml`](configs/lumen/config.toml) there if you want to
edit them. If you would also like the Lumen window theme, copy
`themes/Lumen/labwc/themerc` to
`~/.local/share/themes/Lumen/labwc/themerc` and select `<theme><name>Lumen</name></theme>`
in `rc.xml`.

**Option B — install the full starter configuration.** This puts the ready-made
`rc.xml`, `menu.xml`, `autostart`, `environment`, theme and example
`config.toml` into their XDG locations:

```bash
./scripts/install-session.sh
```

The script backs up every existing file it replaces as
`<file>.bak.<timestamp>`, does not start labwc and does not touch the currently
running session. Use this option if you are happy to build on the Lumen starter
configuration; use Option A if you have a heavily customized labwc setup.

### 4. Start and verify

Log out of labwc and log back in so that the updated `autostart` runs. To try
Lumen in the current session without restarting the compositor, start it
manually once and inspect the report:

```bash
"$HOME/.local/bin/lumen-session" >/dev/null 2>&1 &
"$HOME/.local/bin/lumen-ctl" doctor
tail -n 20 "${XDG_STATE_HOME:-$HOME/.local/state}/lumen/session.log"
```

You should see the panel on each output, the wallpaper colour or image, desktop
icons from `~/Desktop` (or your XDG desktop directory), and the launcher when
pressing Super or clicking Start. Reload `rc.xml` with `labwc --reconfigure`
after adding key bindings or the theme; `autostart` changes take effect on the
next labwc login.

To roll back, stop the supervisor (`pkill -x lumen-session`), restore any
`.bak.<timestamp>` files that `install-session.sh` replaced, and remove the
Lumen startup lines from `autostart`. The binaries can simply be deleted from
`~/.local/bin`.

## Development quick start

```bash
cd ~/lumen-de

# 1. Build the workspace and run tests
./scripts/bootstrap.sh

# 2. Check that the environment is ready for labwc
cargo run -p lumen-ctl -- doctor

# 3. Validate configs without starting a graphical session
./target/debug/lumen-panel --check-config --config configs/lumen/config.toml
./target/debug/lumen-wallpaper --check-config --config configs/lumen/config.toml
./target/debug/lumen-desktop --check-config --config configs/lumen/config.toml

# 4. Run the session (in labwc or a nested labwc — see GUIDE.txt)
lumen-session

# 5. Optionally install starter configs into XDG directories (with backups)
./scripts/install-session.sh
```

> **Note:** `install-session.sh` writes to `~/.config/labwc/`,
> `~/.config/lumen/` and `~/.local/share/themes/Lumen/labwc/`.
> Existing files are preserved next to them with a `.bak.<timestamp>` suffix.
> The script does not start labwc and does not touch the running session.

Useful commands:

```bash
./scripts/check.sh                          # fmt + clippy + test
cargo run -p lumen-ctl -- doctor            # diagnostics
cargo run -p lumen-ctl -- version           # version
./scripts/install-session.sh                # install configs (with backups)
```

## Architecture

```text
                    ┌──────────────────────────────┐
                    │   labwc (wlroots, C)         │
                    │   windows · input · layer-shell │
                    └──────────────┬───────────────┘
                                   │ Wayland
        ┌──────────────┬───────────┼───────────┬──────────────┐
        ▼              ▼           ▼           ▼              ▼
  lumen-panel   lumen-launcher  lumen-osd  lumen-notifyd  lumen-settings
        │              │           │           │              │
        └──────────────┴───────────┴───────────┴──────────────┘
                                   │ D-Bus (zbus)
                    UPower · NetworkManager · PipeWire
                    StatusNotifierItem · org.freedesktop.Notifications
```

Wallpaper and desktop icons are separate layer-shell services
(`lumen-wallpaper`, `lumen-desktop`) supervised together with the panel by
`lumen-session`.

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for details.

## Roadmap (summary)

| Phase | Name | Status |
|---|---|---|
| 0 | **Bootstrap** — workspace, documentation, configs, `lumen-ctl`, CI | complete |
| 1 | **Panel** — layer-shell Windows 10-style panel, clock, hot reload, multi-output | complete (30-minute soak passed) |
| 2 | **Window ops** — tasks, workspaces, battery, volume, network, MPRIS | complete (tasks with icons, active-workspace filter, context menu, pinned apps, workspaces, battery, volume, network, MPRIS "now playing", zones, wallpaper and desktop with icon dragging) |
| 3 | **Launcher** — `.desktop`, fuzzy search, icons | complete (Windows 10 Start menu, tiles with folders and trash, drag&drop, smooth scrolling, scrollbar, black-strip-free opening, power menu and transitions configurable through `[ui] animations`; search 0.46 ms for 600 `.desktop` files, RSS ≈ 21 MB) |
| 4 | **Notifyd + OSD** — notifications, history, DND, OSD | planned |
| 5 | **Tray** — SNI + DBusMenu | planned |
| 6 | **Session + Settings** — supervisor, settings GUI, themes | planned |
| 7 | **Polish** — lock/idle, portals, polkit, packaging, 0.1 release | planned |

Full version with acceptance criteria and tasks: [`ROADMAP.md`](ROADMAP.md).

## Resource budget

| Metric | Target |
|---|---|
| `lumen-panel` RSS | ≤ 40 MB |
| `lumen-launcher` RSS | ≤ 30 MB |
| `lumen-notifyd` RSS | ≤ 15 MB |
| `lumen-session` RSS | ≤ 8 MB |
| Whole shell at idle | ≤ 100–150 MB |
| Idle CPU | ~0% (< 0.5%) |
| Panel cold start | < 300 ms |
| Redraw policy | event-driven, not 60 fps |

These figures are targets; each phase ends with a measurement using `ps_mem` /
`smem` / `heaptrack`.

## Documentation

- [`ROADMAP.md`](ROADMAP.md) — step-by-step plan to v0.1
- [`GUIDE.txt`](GUIDE.txt) — practical guide to coding and testing Lumen
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — components, protocols, D-Bus, configs
- [`docs/STATUS.md`](docs/STATUS.md) — current status, change log and next steps
- [`assets/logo`](assets/logo/README.md) — Lumen brand mark (SVG/PNG, geometry)

## Stack

| Layer | Choice |
|---|---|
| Compositor | **labwc** (not ours; unchanged) |
| Language | **Rust 2024 edition**, MSRV 1.85 |
| Wayland | `wayland-client` / `smithay-client-toolkit` / `calloop`; desktop uses `layershellev` with custom ARGB8888 buffers |
| UI | **Iced 0.14** + `iced_layershell` 0.19 + `tiny-skia` (panel, wallpaper); `tiny-skia` + `resvg`/`usvg` + `cosmic-text` (desktop icons) |
| D-Bus | `zbus` (planned) |
| Configs | `serde` + `toml` (used in `lumen-config`) |
| Build | release: `lto = "fat"`, `panic = "abort"`, `strip = true`, `opt-level = "s"` |

## License

MIT. See [`LICENSE`](LICENSE).

---

<a id="russian"></a>

<div align="center">

<img src="assets/logo/lumen-mark.svg" alt="Логотип Lumen" width="72" height="72">

```text
██╗     ██╗   ██╗███╗   ███╗███████╗███╗   ██╗
██║     ██║   ██║████╗ ████║██╔════╝████╗  ██║
██║     ██║   ██║██╔████╔██║█████╗  ██╔██╗ ██║
██║     ██║   ██║██║╚██╔╝██║██╔══╝  ██║╚██╗██║
███████╗╚██████╔╝██║ ╚═╝ ██║███████╗██║ ╚████║
╚══════╝ ╚═════╝ ╚═╝     ╚═╝╚══════╝╚═╝  ╚═══╝
```

# Lumen

**Лёгкое нативное десктоп-окружение для Wayland на базе композитора labwc**

[![Rust](https://img.shields.io/badge/Rust-2024_edition-000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Wayland](https://img.shields.io/badge/Wayland-native-ffbc00?style=for-the-badge&logo=wayland&logoColor=black)](https://wayland.freedesktop.org/)
[![labwc](https://img.shields.io/badge/compositor-labwc-1793d1?style=for-the-badge&logo=linux&logoColor=white)](https://labwc.github.io/)
[![License](https://img.shields.io/badge/license-MIT-22c55e?style=for-the-badge)](LICENSE)
[![Status](https://img.shields.io/badge/status-phase_3_complete-22c55e?style=for-the-badge)](ROADMAP.md)

</div>

## О проекте

**Lumen** — лёгкое десктоп-окружение для Wayland, которое работает поверх
композитора **labwc**. Оно не заменяет композитор, а превращает базовую сессию
labwc в цельное рабочее окружение: labwc по-прежнему отвечает за wlroots,
layer-shell, XWayland, управление окнами и темы композитора, а Lumen добавляет
пользовательскую оболочку и сервисы сессии — панель задач, обои, иконки рабочего
стола, меню «Пуск» и лаунчер, уведомления, экранный OSD, настройки, супервизор
сессии и диагностику.

Проект написан на Rust, работает событийно, перерисовывается только по
необходимости и держит простой CPU около нуля. Здесь нет webview и Electron.
Lumen рассчитан на установку поверх уже существующей сессии labwc:
композитор и текущая сессия остаются на месте, а сервисы Lumen подключаются
рядом с вашей конфигурацией или через стартовые конфиги проекта.

- **панель** (`lumen-panel`) — в духе панели задач Windows 10: плоская тёмная полоса,
  кнопка «Пуск», рабочие столы, задачи запущенных окон только активного рабочего
  стола с иконками приложений и контекстным меню по правому клику (свернуть,
  развернуть, восстановить, закрыть, закрепить на панели), закреплённые приложения
  (в покое только значок, при запуске разворачивается в общую кнопку без дубля);
  кнопки закреплённых и запущенных приложений перетаскиваются для смены порядка
  (порядок закреплённых сохраняется в `pinned.toml`); плавные hover-переходы;
  сеть, звук, батарея (с зелёной молнией при зарядке), индикатор MPRIS «сейчас
  играет» (клик — пауза/продолжить), часы с датой и полоса «Показать рабочий стол»
  у правого края; панель на каждом выходе; раскладка по зонам `[panel.widgets]`;
  дальше — трей;
- **обои** (`lumen-wallpaper`) — собственный слой `Layer::Background`: PNG/JPEG
  (fill/fit/stretch) или цвет, на каждом выходе, hot reload и click-through;
- **рабочий стол** (`lumen-desktop`) — иконки `.desktop` из `~/Desktop`
  (XDG `user-dirs.dirs`) на прозрачном `Layer::Bottom` в духе Windows 10: без
  постоянной рамки, голубой hover и выделение с плавным fade, двойной клик
  запускает приложение, перетаскивание перемещает иконки (и группы) по сетке с
  сохранением позиций в `desktop.toml`, перетаскивание на панель закрепляет
  приложение в `pinned.toml`; резинка выделения по ЛКМ, контекстное меню иконки
  открывает её папку в файловом менеджере («Открыть расположение») и переносит
  ярлык в корзину («Удалить с рабочего стола»), а собственные контекстные меню
  рабочего стола и иконок появляются легко;
- **лаунчер** (`lumen-launcher`) — меню «Пуск» в стиле Windows 10: алфавитный
  список `.desktop`-приложений, сетка плиток (закреплённые, избранные на
  рабочем столе, недавние), папки из плиток, fuzzy-поиск с debounce, иконки,
  история запусков, `--dmenu` и `--query`; плитки и папки перетаскиваются
  (из списка в плитку или папку — добавление, на плитку — объединение в папку,
  на промежуток или левый край — перестановка), внутри открытой папки порядок
  меняется перетаскиванием, а приложение, вынесенное на шапку папки, становится
  отдельной плиткой; раскладка сохраняется в `launcher-tiles.toml`,
  название открытой папки редактируется по клику в её шапке (Enter или клик вне
  сохраняют имя, меню остаётся открытым; Escape отменяет правку), а кнопка-корзина
  рядом с названием удаляет папку из раскладки (приложения остаются в каталоге;
  после удаления последней записи возвращается автоматическая раскладка);
  контекстные меню по правому клику на строках списка и плитках предлагают
  «Открыть», «Открыть расположение» и для плиток «Удалить плитку» (у плитки-папки —
  «Открыть папку» и «Удалить плитку»; внутри открытой папки пункт удаляет
  приложение из папки);
  плитки прокручиваются колесом, отдельным скроллбаром в правом желобе и плавно
  (последняя строка списка полностью видна при максимальной прокрутке), само
  меню при открытии плавно раскрывается снизу ростом layer-surface без чёрной
  полосы; встроенное меню питания (спящий режим, завершение работы,
  перезагрузка, выход из системы) плавно появляется, закрывается по Escape и
  клику вне карточки, а ошибка команды показывается прямо в карточке;
  открывается по Super (клавиша в `rc.xml`) и по кнопке «Пуск» панели,
  закрывается по Escape, клику вне панели и после запуска, повторный запуск
  закрывает открытое меню (single-instance); базовый переключатель
  `[ui] animations = false` мгновенно отключает переходы панели, рабочего стола и
  лаунчера, а тонкие параметры плавности и профили
  «производительность» / «красота» появятся в `lumen-settings` в Phase 6;
- **уведомления** (`lumen-notifyd`) — `org.freedesktop.Notifications`, история, DND;
- **OSD** (`lumen-osd`) — громкость и яркость;
- **настройки** (`lumen-settings`) — редактор конфигов labwc и Lumen;
- **сессия** (`lumen-session`) — супервизор панели, обоев и рабочего стола,
  автозапуск, перезапуск с backoff, защита от второго экземпляра (`flock`),
  ярлык `~/Desktop/lumen.desktop` для запуска всей сессии, позже D-Bus activation;
- **`lumen-ctl`** — CLI для диагностики (`doctor`).

Компоненты общаются через Wayland-протоколы и D-Bus. Никаких webview и Electron.

## Состав репозитория

| Компонент | Статус | Комментарий |
|---|---|---|
| `lumen-common` | готово | общие пути, константы, хелперы, `motion` (`Fade`, easing) |
| `lumen-config` | готово | загрузка и проверка `config.toml` (serde + toml), включая `[ui]` и `[wallpaper]` |
| `lumen-apps` | готово | общий код `.desktop`, иконок приложений и `pinned.toml` |
| `lumen-ctl` | готово | `doctor`: проверяет окружение, бинарники и конфиги |
| `configs/labwc/*` | готово | стартовые `rc.xml`, `menu.xml`, `autostart`, `environment` |
| `themes/Lumen` | готово | тема labwc в палитре Catppuccin Mocha |
| `lumen-panel` | Phase 2 завершена | layer-shell панель в стиле Windows 10: «Пуск», рабочие столы, задачи активного стола (foreign-toplevel) с иконками приложений и контекстным меню, закреплённые приложения (`pinned.toml`, без дублей окон, hot reload), перетаскивание кнопок задач и закреплённых для смены порядка, плавные hover-переходы, сеть/звук/батарея, индикатор MPRIS «сейчас играет», часы/дата, мульти-выход, fractional scale, hot reload |
| `lumen-wallpaper` | готово | обои на `Layer::Background` каждого выхода: PNG/JPEG или цвет, fill/fit/stretch, hot reload, `SIGUSR1`, click-through |
| `lumen-desktop` | готово | иконки `.desktop` из каталога рабочего стола на прозрачном `Layer::Bottom`: голубой hover/выделение с fade, двойной клик — запуск, drag по сетке с `desktop.toml`, drag на панель — закрепление, резинка выделения, удаление иконки в корзину через меню, собственные меню рабочего стола и иконок с плавным появлением, hot reload, `SIGUSR1` |
| `lumen-session` | v0 | супервизор панели, обоев и рабочего стола: лог, независимый перезапуск с backoff, SIGTERM/SIGINT |
| `lumen-launcher` | готово | меню «Пуск» Windows 10 (панель 656×639, рейка, список по алфавиту, плитки с папками, контекстные меню строк списка и плиток с удалением плиток/приложений папки, переименованием, перестановкой внутри папки, извлечением и корзиной папки, drag&drop, отдельный скроллбар, плавная прокрутка и открытие без чёрной полосы, поиск, история, меню питания, `--dmenu`), прозрачный backdrop для клика вне и single-instance сокет |
| `lumen-notifyd` | заглушка | Phase 4 |
| `lumen-osd` | заглушка | Phase 4 |
| `lumen-settings` | заглушка | Phase 6 |

Актуальный статус и чекбоксы — в [`ROADMAP.md`](ROADMAP.md).

## Установка Lumen поверх существующей сессии labwc

Lumen не заменяет labwc: он работает как layer-shell-клиенты и сервисы сессии
внутри уже используемой вами сессии labwc. Пока готовых пакетов и отдельного
образа сессии Lumen нет, окружение ставится из исходников и подключается поверх
текущей конфигурации labwc.

### 1. Что понадобится

Нужны уже работающая сессия labwc, Git, Rust (версия 1.85 или новее; проще
всего поставить через `rustup`) и зависимости сборки Wayland. В Arch Linux:

```bash
sudo pacman -S --needed base-devel git rust pkgconf wayland libxkbcommon labwc foot
```

В Debian/Ubuntu:

```bash
sudo apt install build-essential git curl pkg-config libwayland-dev libxkbcommon-dev labwc foot
```

Если в дистрибутиве Rust старше 1.85, установите его через
[rustup](https://rustup.rs/). Удаление иконки с рабочего стола отправляет
`.desktop`-файл в XDG-корзину через `gio trash`; `gio` входит в пакет
`glib2` в Arch Linux и `libglib2.0-bin` в Debian/Ubuntu. Если `gio` не
установлен, файл удаляется напрямую.

### 2. Собрать и установить бинарники

```bash
git clone https://github.com/mars74da4p/lumen-de.git ~/lumen-de
cd ~/lumen-de
source "$HOME/.cargo/env"   # нужно только при установке Rust через rustup

./scripts/check.sh
cargo build --release --workspace -j 1

install -d "$HOME/.local/bin"
for bin in lumen-panel lumen-wallpaper lumen-desktop lumen-launcher lumen-session lumen-ctl; do
    install -m 0755 "target/release/$bin" "$HOME/.local/bin/$bin"
done
```

`lumen-session` сначала ищет сервисы рядом с собой, поэтому достаточно держать
все бинарники вместе в `~/.local/bin`. Убедитесь, что эта директория есть и в
`PATH` вашей сессии:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

Проверить установку можно без запуска графики:

```bash
"$HOME/.local/bin/lumen-ctl" doctor
"$HOME/.local/bin/lumen-ctl" version
```

### 3. Подключить Lumen к labwc

Есть два способа.

**Вариант A — сохранить текущую конфигурацию labwc (рекомендуется для уже
настроенного рабочего стола).** Добавьте запуск супервизора в
`~/.config/labwc/autostart`, например:

```sh
if [ -x "$HOME/.local/bin/lumen-session" ]; then
    "$HOME/.local/bin/lumen-session" >/dev/null 2>&1 &
fi
```

`lumen-session` запускает панель, обои и иконки рабочего стола и перезапускает
их с backoff при завершении. Чтобы клавиша Super открывала лаунчер Lumen,
перенесите привязки `Super_L` и `W-space` из
[`configs/labwc/rc.xml`](configs/labwc/rc.xml) в свой `~/.config/labwc/rc.xml`.
Настройки Lumen лежат в `${XDG_CONFIG_HOME:-~/.config}/lumen/config.toml`:
скопируйте туда [`configs/lumen/config.toml`](configs/lumen/config.toml), если
хотите их редактировать. Для темы окон Lumen скопируйте
`themes/Lumen/labwc/themerc` в `~/.local/share/themes/Lumen/labwc/themerc` и
выберите `<theme><name>Lumen</name></theme>` в `rc.xml`.

**Вариант B — установить полную стартовую конфигурацию.** Скрипт кладёт
готовые `rc.xml`, `menu.xml`, `autostart`, `environment`, тему и пример
`config.toml` в XDG-директории:

```bash
./scripts/install-session.sh
```

Каждый существующий файл, который заменяется, сохраняется рядом с суффиксом
`.bak.<timestamp>`. Скрипт не запускает labwc и не трогает текущую сессию.
Выбирайте этот вариант, если готовы отталкиваться от стартовой конфигурации
Lumen; если конфигурация labwc сильно переработана — используйте вариант A.

### 4. Запуск и проверка

Выйдите из сессии labwc и войдите снова, чтобы сработал обновлённый
`autostart`. Чтобы попробовать Lumen в текущей сессии без перезапуска
композитора, запустите супервизор вручную и посмотрите отчёт:

```bash
"$HOME/.local/bin/lumen-session" >/dev/null 2>&1 &
"$HOME/.local/bin/lumen-ctl" doctor
tail -n 20 "${XDG_STATE_HOME:-$HOME/.local/state}/lumen/session.log"
```

Должны появиться панель на каждом выходе, обои (цвет или изображение), иконки
из `~/Desktop` (или каталога рабочего стола XDG), а по Super или клику на
«Пуск» — лаунчер. После добавления привязок клавиш или темы перечитайте
`rc.xml` командой `labwc --reconfigure`; изменения `autostart` применяются при
следующем входе в labwc.

Чтобы вернуться назад, остановите супервизор (`pkill -x lumen-session`),
восстановите файлы `*.bak.<timestamp>`, которые заменил `install-session.sh`, и
уберите строки запуска Lumen из `autostart`. Бинарники можно просто удалить из
`~/.local/bin`.

## Быстрый старт для разработки

```bash
cd ~/lumen-de

# 1. Собрать workspace и прогнать тесты
./scripts/bootstrap.sh

# 2. Проверить, что окружение готово к labwc
cargo run -p lumen-ctl -- doctor

# 3. Проверить конфиги без запуска графики
./target/debug/lumen-panel --check-config --config configs/lumen/config.toml
./target/debug/lumen-wallpaper --check-config --config configs/lumen/config.toml
./target/debug/lumen-desktop --check-config --config configs/lumen/config.toml

# 4. Запустить сессию (в labwc или вложенном labwc — см. GUIDE.txt)
lumen-session

# 5. Опционально: поставить стартовые конфиги в XDG-директории (с бэкапом)
./scripts/install-session.sh
```

> **Внимание:** `install-session.sh` кладёт файлы в `~/.config/labwc/`,
> `~/.config/lumen/` и `~/.local/share/themes/Lumen/labwc/`.
> Существующие файлы сохраняются рядом с суффиксом `.bak.<timestamp>`.
> Скрипт не запускает labwc и не трогает текущую сессию.

Полезные команды:

```bash
./scripts/check.sh                          # fmt + clippy + test
cargo run -p lumen-ctl -- doctor            # диагностика
cargo run -p lumen-ctl -- version           # версия
./scripts/install-session.sh                # установить конфиги (с бэкапом)
```

## Архитектура

```text
                    ┌──────────────────────────────┐
                    │   labwc (wlroots, C)         │
                    │   окна · ввод · layer-shell  │
                    └──────────────┬───────────────┘
                                   │ Wayland
        ┌──────────────┬───────────┼───────────┬──────────────┐
        ▼              ▼           ▼           ▼              ▼
  lumen-panel   lumen-launcher  lumen-osd  lumen-notifyd  lumen-settings
        │              │           │           │              │
        └──────────────┴───────────┴───────────┴──────────────┘
                                   │ D-Bus (zbus)
                    UPower · NetworkManager · PipeWire
                    StatusNotifierItem · org.freedesktop.Notifications
```

Обои и иконки рабочего стола — отдельные layer-shell сервисы (`lumen-wallpaper`,
`lumen-desktop`), которыми вместе с панелью управляет `lumen-session`.

Подробнее: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

## Roadmap (кратко)

| Фаза | Название | Статус |
|---|---|---|
| 0 | **Bootstrap** — workspace, документация, конфиги, `lumen-ctl`, CI | готово |
| 1 | **Panel** — layer-shell панель в стиле Windows 10, часы, hot reload, мульти-выход | готово (30-мин soak пройден) |
| 2 | **Window ops** — задачи, рабочие столы, батарея, звук, сеть, MPRIS | готово (задачи с иконками, фильтр по активному столу, контекстное меню, закреплённые приложения, столы, батарея, звук, сеть, MPRIS «сейчас играет», зоны, обои и рабочий стол с перетаскиванием иконок) |
| 3 | **Launcher** — `.desktop`, fuzzy-поиск, иконки | готово (меню «Пуск» Windows 10, плитки с папками и корзиной, drag&drop, плавная прокрутка, скроллбар, открытие без чёрной полосы, меню питания и настраиваемые через `[ui] animations` переходы; поиск 0.46 мс на 600 `.desktop`, RSS ≈ 21 МБ) |
| 4 | **Notifyd + OSD** — уведомления, история, DND, OSD | запланировано |
| 5 | **Tray** — SNI + DBusMenu | запланировано |
| 6 | **Session + Settings** — супервизор, GUI настроек, темы | запланировано |
| 7 | **Polish** — lock/idle, порталы, polkit, пакет, релиз 0.1 | запланировано |

Полная версия с критериями приёмки и задачами: [`ROADMAP.md`](ROADMAP.md).

## Бюджет ресурсов

| Метрика | Цель |
|---|---|
| `lumen-panel` RSS | ≤ 40 МБ |
| `lumen-launcher` RSS | ≤ 30 МБ |
| `lumen-notifyd` RSS | ≤ 15 МБ |
| `lumen-session` RSS | ≤ 8 МБ |
| Вся оболочка в простое | ≤ 100–150 МБ |
| Idle CPU | ~0% (< 0.5%) |
| Холодный старт панели | < 300 мс |
| Перерисовка | только по событиям, не 60 fps |

Цифры пока не измерены — это цель. Каждая фаза заканчивается замером
`ps_mem` / `smem` / `heaptrack`.

## Документация

- [`ROADMAP.md`](ROADMAP.md) — пошаговый план до v0.1
- [`GUIDE.txt`](GUIDE.txt) — практический гайд: как кодить и тестировать Lumen
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — компоненты, протоколы, D-Bus, конфиги
- [`docs/STATUS.md`](docs/STATUS.md) — текущий статус, журнал изменений и следующие шаги
- [`assets/logo`](assets/logo/README.md) — фирменный знак Lumen (SVG/PNG, геометрия)

## Стек

| Слой | Выбор |
|---|---|
| Композитор | **labwc** (не наш, не трогаем) |
| Язык | **Rust 2024 edition**, MSRV 1.85 |
| Wayland | `wayland-client` / `smithay-client-toolkit` / `calloop`; для рабочего стола — `layershellev` с собственными ARGB8888-буферами |
| UI | **Iced 0.14** + `iced_layershell` 0.19 + `tiny-skia` (панель, обои); `tiny-skia` + `resvg`/`usvg` + `cosmic-text` (иконки рабочего стола) |
| D-Bus | `zbus` (план) |
| Конфиги | `serde` + `toml` (используется в `lumen-config`) |
| Сборка | release: `lto = "fat"`, `panic = "abort"`, `strip = true`, `opt-level = "s"` |

## Лицензия

MIT. См. [`LICENSE`](LICENSE).
