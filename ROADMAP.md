<p align="center"><a href="#english">English</a> · <a href="#russian">Русский</a></p>

<a id="english"></a>
# Lumen Roadmap

> **Goal:** an ultra-light Rust desktop on top of labwc that feels like LXQt,
> but does not drag along the Qt/GTK stack and stays within the memory and CPU budget.

This is a living document. Checkboxes are updated as work progresses. Each phase must
end with a **demonstrable result** and a **resource measurement**.

## Principles

1. **labwc is the compositor, Lumen is the shell.** We do not fork labwc unless absolutely necessary.
2. **One component = one crate = one binary.** A panel crash must not take down the session.
3. **Event-driven rendering.** No constant 60 fps. Timers only when needed.
4. **Zero unnecessary dependencies.** A new dependency only with justification in the PR.
5. **XDG or death.** Configs in `~/.config/lumen` and `~/.config/labwc`, themes in `~/.local/share/themes`.
6. **Everything measurable.** RSS, idle CPU, startup time — before and after each phase.
7. **No root.** The shell runs as the user; the polkit agent comes separately and later.

## Resource budget

| Component | RSS target | Idle CPU | Startup |
|---|---:|---:|---:|
| `lumen-panel` | ≤ 40 MB | ~0% | < 300 ms |
| `lumen-launcher` | ≤ 30 MB | 0% (sleeps until invoked) | < 150 ms |
| `lumen-notifyd` | ≤ 15 MB | ~0% | < 100 ms |
| `lumen-osd` | ≤ 15 MB | 0% | < 100 ms |
| `lumen-session` | ≤ 8 MB | ~0% | < 50 ms |
| **Whole shell** | **≤ 100–150 MB** | **< 0.5%** | — |

The metrics are not confirmed yet — they are a target. Tools: `ps_mem`, `smem`, `heaptrack`,
`cargo bloat`, `hyperfine`.

---

## Phase 0 — Bootstrap (done)

**Motto:** "Skeleton first, meat later."

- [x] Cargo workspace, edition 2024, MSRV 1.85
- [x] Stub crates: `panel`, `launcher`, `notifyd`, `osd`, `settings`, `session`
- [x] `lumen-common`: XDG paths, constants, helpers
- [x] `lumen-ctl`: `doctor`, `version`, `help` commands
- [x] Initial labwc configs: `rc.xml`, `menu.xml`, `autostart`, `environment`
- [x] labwc theme `Lumen` (Catppuccin Mocha palette)
- [x] `configs/lumen/config.toml` — example shell config
- [x] Scripts: `bootstrap.sh`, `check.sh`, `doctor.sh`, `install-session.sh`
- [x] CI: fmt + clippy + test + release build
- [x] Documentation: README, ROADMAP, ARCHITECTURE, STATUS
- [x] `git init`, first commit, remote `origin` on GitHub
- [x] Create repository `mars74da4p/lumen-de` and push `main`

**Definition of Done:** `./scripts/check.sh` is green, `cargo run -p lumen-ctl -- doctor`
prints a clear report, repository initialized.

---

## Phase 1 — A panel you are not ashamed to show (POC done)

**Motto:** "Layer-shell, a clock, and nothing extra."

Status as of 2026-12-29: POC implemented and verified in nested and headless labwc
(screenshots, hot reload, `SIGUSR1`, panel restart, two outputs, fractional scale 1.5,
clicks via virtual pointer). Release build measurements are in `docs/STATUS.md`.
30-minute soak passed on 2026-12-29: RSS stable, idle CPU 0.02%, panel alive.
Phase closed.

Tasks:

- [x] Choose and lock in the UI stack: **Iced 0.14 + `iced_layershell` 0.19 + `tiny-skia`**
      (fallback — GTK4 + Relm4 + `gtk4-layer-shell`, if Iced runs into IME/tray limitations)
- [x] Wire up the Wayland stack: `wayland-client` / `smithay-client-toolkit` / `calloop`
      (arrive transitively via `iced_layershell`, not duplicated directly)
- [x] Create a layer-shell surface: anchor bottom/top + left/right, exclusive zone = panel height
- [x] Render the first panel in the spirit of **Windows 10**: flat dark strip, no
      rounded corners or shadow, "Start" button with the Lumen logo on the left, clock and date tray on the right
- [x] "Clock" widget: update once a minute, aligned to the minute boundary
- [x] "Menu" button → launch `lumen-launcher` (currently `Command::new`, the child process
      is reused by a separate thread to avoid leaving zombies)
- [x] Read `~/.config/lumen/config.toml` (serde + toml), hot reload via inotify and `SIGUSR1`
- [x] Multiple outputs: `daemon` + `StartMode::AllScreens`, panel on each
      output, hot reload on all windows; verified on two headless outputs and fractional scale 1.5
- [x] `lumen-session` v0: start the panel, log to `~/.local/state/lumen/session.log`,
      restart a crashed panel with backoff (1 → 2 → 4 → 8 → 16 → 30 s)
- [x] Release build measurement: RSS ≈ 8.6–8.9 MB, idle CPU 0.00%, first frame ≈ 6 ms
      (target: RSS ≤ 40 MB, idle CPU ~0%, startup < 300 ms)

**Definition of Done POC:** in a labwc session, a panel with a clock and a "Start" button
is displayed on screen, survives `SIGUSR1`/config reload and `kill -9` (restart via `lumen-session`).
Before closing the phase: 30-minute soak test with no memory growth and verification on multiple
outputs / fractional scale (completed: 30 min soak, 2 outputs, scale 1.5 — RSS 5.6–6.5 MB
after plateauing, VmHWM 11.4 MB unchanged, 0.02% CPU).

**Risks:** IME/`text-input-v3` for the launcher, scaling, lack of experience with
`iced_layershell` — hence Phase 1 starts with a minimal POC.

---

## Phase 2 — Windows, batteries, sound, network (done)

**Motto:** "The panel starts knowing what is happening in the system."

Status as of 2026-12-30: all tasks of the phase are closed, including the MPRIS
"now playing" indicator. Phase closed.

- [x] Window list: `wlr-foreign-toplevel-management` (separate Wayland connection
      in a background thread; title, app_id, active/minimized/maximized/fullscreen)
- [x] Click on a task → activate window; indication of active/minimized
      (active — highlight and blue bar, minimized — dimmed text;
      clicking the active one again minimizes the window)
- [x] "Show desktop": blue bar (`accent * 0.85`) on the right edge
      across the full panel height; click minimizes all windows, repeated click restores
      those minimized by this action (in the Windows 10 spirit)
- [x] Application icons in tasks: `.desktop` by `app_id`/`StartupWMClass`,
      icon theme, SVG/PNG (`app_icons.rs`), placeholder when icon is missing;
      task button 200 px, icon 16 px + label
- [x] Workspaces: `ext-workspace-v1` (separate thread, click switches workspace;
      `configs/labwc/rc.xml` has 4 workspaces by default); white bar under
      the active workspace number, background only on hover, separator from tasks
- [x] Tasks only for the active workspace: heuristic in `app.rs`
      (`task_workspaces`, new windows go to the active workspace, the active window after
      a workspace switch is reassigned after 40 ms, since foreign-toplevel does not report the workspace)
- [x] Window context menu on right click in the Windows 10 spirit (`xdg_popup`
      above the panel at the cursor): "Minimize", "Maximize", "Restore", "Close"
      with icons; composition depends on window state, closes on action and click outside
- [x] Pinned applications: "Pin to panel" / "Unpin from panel" in the
      context menu, `pinned.toml` next to the config; at rest a 48 px icon,
      when running expands into a common 200 px button without duplicates (windows
      are grouped, "Close all windows"), launch via `.desktop` (`desktop.rs`);
      dragging icons from the desktop — `lumen-desktop` writes `pinned.toml`,
      the panel picks it up via inotify without restart; dragging pinned and running
      application buttons changes the order (pinned ones
      are saved to `pinned.toml`)
- [x] Common crate `lumen-apps`: `.desktop` (`load_file`, `XDG_DESKTOP_DIR`),
      application icons, `PinnedStore`; used by the panel and desktop
- [x] Own wallpaper service `lumen-wallpaper` on `Layer::Background` of each output:
      PNG/JPEG (fill/fit/stretch) or color, `[wallpaper]` in `config.toml`,
      hot reload + `SIGUSR1`, click-through; `swaybg` is no longer needed
- [x] Desktop service `lumen-desktop`: `.desktop` icons from the desktop
      directory on a transparent `Layer::Bottom` (own ARGB8888 buffers
      via `layershellev`, tiny-skia + resvg/usvg + cosmic-text), icons without
      a permanent frame, blue hover and selection in the Windows 10 spirit, double
      click — launch, dragging icons and groups on a column grid saving
      positions to `desktop.toml`, drag to the panel — pinning, full
      input surface: selection rubber band (LMB), own desktop
      menus ("Refresh", "Arrange icons", "Open terminal") and icon
      menus ("Open", "Pin/Unpin on taskbar", "Open location" — opens the
      containing folder in the file manager, "Delete from desktop" — moves the
      `.desktop` file to the XDG trash) in the ARGB buffer, hot reload of the
      directory/config + `SIGUSR1`
- [x] `lumen-session`: independent supervision of `lumen-panel`, `lumen-wallpaper`
      and `lumen-desktop` with backoff, logging and common `SIGTERM`/`SIGINT`
- [x] Battery: UPower via `zbus` (if power is present; `DisplayDevice`, polling every 2 s),
      green lightning in the center when the charger is connected (`Charging`/`Full`),
      no lightning without power (`Discharging`)
- [x] Sound: PipeWire / WirePlumber (`wpctl` + `pactl subscribe`), mute icon
- [x] Network: NetworkManager D-Bus (Wi-Fi/Ethernet, status, signal strength)
- [x] Widget container: left / center / right zones, configurable order
- [x] MPRIS "now playing" indicator: background thread `lumen-mpris` on `zbus`,
      active player selection (`Playing` > `Paused` > freshness), `Artist — Title` label
      with truncation, dimmed look when paused, hidden when
      `Stopped`/no player, click — `PlayPause`; `mpris` widget in
      `[panel.widgets]` (first on the right by default)
- [x] Resource measurement after adding widgets (RSS ≈ 9.6 MB, idle ≈ 0% CPU);
      after application icons — RSS ≈ 12.7 MB, release ≈ 6.6 MB; after wallpaper and
      desktop — release `lumen-wallpaper` ≈ 5.8 MiB, `lumen-desktop` ≈ 5.0 MiB,
      `lumen-panel` ≈ 6.8 MiB; with the MPRIS thread — RSS ≈ 11.0–13.1 MB (VmHWM ≈ 15.1 MB),
      idle CPU ≈ 0%; tests — 88

**Definition of Done:** the panel has tasks, battery, sound and network; all widgets
disappear correctly if the service is unavailable (no panics and no endless errors in the log).

---

## Phase 3 — Launcher (done)

**Motto:** "Super → letter → application."

Status as of 2027-01-01: launcher implemented in the style of the Windows 10 Start menu (panel
656×639, left rail 48 px, alphabetical application list, 3×6 tile grid with
folders and a folder trash bin, drag&drop, inline renaming, separate
scrollbar and power menu, smooth scrolling, opening without a black stripe and
light animations), opens via Super and the panel "Start" button,
closes via Escape, click outside the panel and after launch. Search over 600 `.desktop` files —
0.46 ms, directory load — 9.4 ms; release launcher process RSS ≈ 21.3 MB.
Shared transitions of the panel, desktop and launcher are disabled via
`[ui] animations`. Phase closed.

- [x] Parse `.desktop` from `XDG_DATA_DIRS` + `~/.local/share/applications`
- [x] Handle `NoDisplay`, `Hidden`, `OnlyShowIn`/`NotShowIn`, localization `Name[ru]`
- [x] Fuzzy search (own or `fuzzy-matcher`), input debounce
- [x] Icons: icon theme, PNG/SVG (`resvg`), render cache
      (the resolver already exists in `lumen-apps/src/app_icons.rs`, reuse it)
- [x] Layer-shell overlay + keyboard-exclusive, close on Escape/click outside
- [x] Launch via `gio launch` or spawn with parsing of `Exec` field codes
- [x] Launch history (frequency × freshness), pinned applications
- [x] Tile folders and `launcher-tiles.toml` layout: drag from the list into a tile and
      folder, reorder tiles (including inside an open folder),
      merge into a folder, extract an application from a folder by dragging it to
      its header, inline folder rename, trash bin for removing a folder from the
      layout (the last entry restores automatic tiles), separate
      scrollbar for the tiles zone
- [x] Right-click context menus for application list rows and tiles:
      "Open", "Open location", and "Delete tile" (folder tiles offer
      "Open folder" and "Delete tile"; inside an open folder the action removes
      the application from the folder); changes are saved in
      `launcher-tiles.toml` and the last tile restores automatic layout
- [x] Built-in power menu (sleep, shutdown, reboot,
      log out) closing on Escape and click outside the card, `systemctl` commands
      and error display in the card
- [x] Smooth scrolling of the list and tiles with viewport clipping (`ScrollClip`
      widget), separate pixel/line wheel events and damage merging,
      smooth tile scrollbar, menu expanding on open by growing the layer-surface height
      without a black stripe and light power menu appearance; animation
      frames only while moving
- [x] Common `[ui] animations` toggle (hot reload) for the panel, desktop
      and launcher; smooth hover transitions and desktop context menu
      appearance
- [x] `lumen-session` protection against a second instance (`flock`) and shortcut
      `~/Desktop/lumen.desktop` to start the session
- [x] `lumen-launcher --dmenu` mode for simple lists (optional)
- [x] CLI: `lumen-launcher`, `lumen-launcher --query foo`

**Definition of Done:** the launcher opens via Super, finds an application in < 100 ms
among 500+ `.desktop` files, launches and closes correctly, RSS ≤ 30 MB.

---

## Phase 4 — Notifications and OSD (planned)

**Motto:** "No notification will go unnoticed."

- [ ] `lumen-notifyd`: implement `org.freedesktop.Notifications` on `zbus`
- [ ] `Notify`, `GetCapabilities`, `GetServerInformation`, `CloseNotification`
- [ ] Popups on layer-shell overlay: timeout, `replaces_id`, urgency, actions
- [ ] Notification history (in memory + optional JSON/SQLite), DND mode
- [ ] D-Bus activation file `org.lumen.Notifications.service`
- [ ] `lumen-osd`: volume / brightness, display for 1.5–2 s, smooth fade out
- [ ] Integration with `lumen-panel` (DND indicator, history on click)
- [ ] Measurement: notifyd ≤ 15 MB, OSD does not consume CPU when hidden

**Definition of Done:** `notify-send "привет"` shows a notification in labwc,
`wpctl set-volume` triggers the OSD, actions from notifications work.

---

## Phase 5 — Tray (planned)

**Motto:** "The biggest pain is at the end, but not at the end of the project."

- [ ] `StatusNotifierWatcher` (D-Bus) — host registration
- [ ] `StatusNotifierItem` — icon, tooltip, activation, `IconPixmap`/`IconName`
- [ ] `com.canonical.dbusmenu` — context menus (popup menu rendering)
- [ ] Icon updates without texture leaks, cache
- [ ] Explicitly document: XEmbed tray is not supported (it is Wayland after all)
- [ ] Tests with real applets: NetworkManager, Blueman, Telegram (SNI), KeePassXC
- [ ] Measurement: tray contribution to panel RSS ≤ 10 MB

**Definition of Done:** SNI applets are displayed in the panel, click and menu work,
an applet crash does not take down the panel.

---

## Phase 6 — Session and settings (planned)

**Motto:** "Let it look like a single desktop, not a collection of scripts."

- [x] `lumen-session`: start components (panel, wallpaper, desktop), restart with backoff, logs, proper shutdown
- [ ] `lumen-session`: D-Bus activation, systemd user units, remaining components
- [ ] Generate D-Bus activation files in `~/.local/share/dbus-1/services/`
- [ ] Systemd user units (optional) + fallback without systemd
- [ ] `XDG_CURRENT_DESKTOP=labwc` / `XDG_SESSION_DESKTOP=Lumen` / portals
      (`xdg-desktop-portal-wlr` + `-gtk`)
- [ ] `lumen-settings`: GUI on Iced: theme, panel, widgets, shortcuts, launcher
- [ ] Smoothness and animation settings: scroll speed, duration and
      amplitude of menu and power menu sliding, "performance" profiles
      (minimum animations) and "beauty" (expressive transitions); the basic
      `[ui] animations` toggle is already implemented
- [ ] labwc `rc.xml`/`menu.xml` editor with validation and backups
- [ ] Theme synchronization: `config.toml` → `themerc` / `themerc-override`, preview
- [ ] `lumen-ctl reload` / `lumen-ctl status` / `lumen-ctl restart panel`
- [ ] Session selection screen (`.desktop` for display manager) — optional

**Definition of Done:** a `Lumen` session can be started from labwc/display manager,
theme and panel layout can be changed from the GUI without manually editing XML.

---

## Phase 7 — Polish and 0.1 release (planned)

**Motto:** "Ultra-light not in words, but in `ps_mem`."

- [ ] Screen lock and idle: `swayidle` / `swaylock` or `waylock` (check
      `ext-session-lock-v1` support in the target labwc version)
- [ ] Portals: screenshots, screen sharing, file picker
- [ ] Polkit agent (separate crate/binary or integration with an existing one)
- [ ] Screenshots: `grim` + `slurp` + `wl-copy`, hotkeys
- [ ] Clipboard: history manager (later)
- [ ] Packaging: PKGBUILD for Arch/AUR, binaries in `~/.local/bin` or `/usr/bin`
- [ ] Benchmarks in CI/docs: RSS, idle CPU, startup time, binary size
- [ ] `cargo bloat` report, profiling, dependency cleanup
- [ ] README demo: screenshots/gif, installation instructions
- [ ] Tag `v0.1.0`, changelog

**Definition of Done:** a fresh Arch machine installs Lumen with one command, the session
starts, the resource budget is met, there is a demo and clear troubleshooting.

---

## Backlog / ideas for later

- Widgets: weather, MPRIS, notes, clipboard, keyboard layout indicator.
- OSD for brightness via `brightnessctl` / `wlr-randr` / DDC.
- `lumen-ctl doctor --json` for scripts and CI.
- UI localization (ru/en), `fluent` or a homemade dictionary.
- Experimental `lumen-shell` single binary for weak machines (later, if
  separate processes turn out to be too expensive).
- Contribution to labwc: missing IPC/protocols for the panel (upstream only, no fork).

## Non-goals

- Own Wayland compositor (labwc, smithay, niri, cosmic exist for this).
- Replacing all applications (file manager, terminal, browser — we take existing ones).
- X11 session.
- Electron/webview in the shell.
- Supporting every distribution from day one (Arch first, then the rest).

## Workflow

1. Before a task, read `ROADMAP.md`, `docs/STATUS.md` and the relevant section of `docs/ARCHITECTURE.md`.
2. One session / one PR = one task from the roadmap.
3. After code: `./scripts/check.sh`, then `cargo run -p lumen-ctl -- doctor`.
4. For UI phases: RSS measurement before/after, screenshot in the PR.
5. Closed an item — update the checkbox in `ROADMAP.md` and the entry in `docs/STATUS.md`.

---

<a id="russian"></a>
# Lumen Roadmap

> **Цель:** ультралёгкий Rust-десктоп поверх labwc, который ощущается как LXQt,
> но не тащит Qt/GTK-комбайн и не превышает бюджет по памяти и CPU.

Это живой документ. Чекбоксы обновляются по мере движения. Каждая фаза должна
заканчиваться **демонстрируемым результатом** и **замером ресурсов**.

## Принципы

1. **labwc — композитор, Lumen — оболочка.** Не форкаем labwc без крайней необходимости.
2. **Один компонент = один крейт = один бинарник.** Падение панели не должно ронять сессию.
3. **Событийный рендер.** Никаких постоянных 60 fps. Таймеры — только по делу.
4. **Ноль лишних зависимостей.** Новая зависимость — только с обоснованием в PR.
5. **XDG или смерть.** Конфиги в `~/.config/lumen` и `~/.config/labwc`, темы в `~/.local/share/themes`.
6. **Всё измеримо.** RSS, idle CPU, время старта — до и после фазы.
7. **Никакого root.** Оболочка работает от пользователя; polkit-агент — отдельно и позже.

## Бюджет ресурсов

| Компонент | RSS target | Idle CPU | Старт |
|---|---:|---:|---:|
| `lumen-panel` | ≤ 40 МБ | ~0% | < 300 мс |
| `lumen-launcher` | ≤ 30 МБ | 0% (спит до вызова) | < 150 мс |
| `lumen-notifyd` | ≤ 15 МБ | ~0% | < 100 мс |
| `lumen-osd` | ≤ 15 МБ | 0% | < 100 мс |
| `lumen-session` | ≤ 8 МБ | ~0% | < 50 мс |
| **Вся оболочка** | **≤ 100–150 МБ** | **< 0.5%** | — |

Метрики пока не подтверждены — это цель. Инструменты: `ps_mem`, `smem`, `heaptrack`,
`cargo bloat`, `hyperfine`.

---

## Phase 0 — Bootstrap (готово)

**Девиз:** «Сначала скелет, потом мясо».

- [x] Cargo workspace, edition 2024, MSRV 1.85
- [x] Крейты-заглушки: `panel`, `launcher`, `notifyd`, `osd`, `settings`, `session`
- [x] `lumen-common`: пути XDG, константы, хелперы
- [x] `lumen-ctl`: команды `doctor`, `version`, `help`
- [x] Стартовые конфиги labwc: `rc.xml`, `menu.xml`, `autostart`, `environment`
- [x] Тема labwc `Lumen` (палитра Catppuccin Mocha)
- [x] `configs/lumen/config.toml` — пример конфига оболочки
- [x] Скрипты: `bootstrap.sh`, `check.sh`, `doctor.sh`, `install-session.sh`
- [x] CI: fmt + clippy + test + release build
- [x] Документация: README, ROADMAP, ARCHITECTURE, STATUS
- [x] `git init`, первый коммит, remote `origin` на GitHub
- [x] Создать репозиторий `mars74da4p/lumen-de` и запушить `main`

**Definition of Done:** `./scripts/check.sh` зелёный, `cargo run -p lumen-ctl -- doctor`
печатает внятный отчёт, репозиторий инициализирован.

---

## Phase 1 — Панель, которая не стыдно показать (POC готов)

**Девиз:** «Layer-shell, часы, и ничего лишнего».

Статус на 2026-12-29: POC реализован и проверен во вложенном и headless labwc
(скриншоты, hot reload, `SIGUSR1`, рестарт панели, два выхода, fractional scale 1.5,
клики через виртуальный указатель). Замеры release-сборки — в `docs/STATUS.md`.
30-минутный soak пройден 2026-12-29: RSS без роста, idle CPU 0.02%, панель жива.
Фаза закрыта.

Задачи:

- [x] Выбрать и зафиксировать UI-стек: **Iced 0.14 + `iced_layershell` 0.19 + `tiny-skia`**
      (запасной вариант — GTK4 + Relm4 + `gtk4-layer-shell`, если Iced упрётся в IME/трей)
- [x] Подключить Wayland-стек: `wayland-client` / `smithay-client-toolkit` / `calloop`
      (приходят транзитивно через `iced_layershell`, напрямую не дублируются)
- [x] Создать layer-shell surface: anchor bottom/top + left/right, exclusive zone = высота панели
- [x] Отрисовать первую панель в духе **Windows 10**: плоская тёмная полоса, без
      скруглений и тени, кнопка «Пуск» с фирменным знаком Lumen слева, трей с часами и датой справа
- [x] Виджет «Часы»: обновление раз в минуту, выравнивание по границе минуты
- [x] Кнопка «Меню» → запуск `lumen-launcher` (пока `Command::new`, дочерний процесс
      переиспользуется отдельным потоком, чтобы не оставлять зомби)
- [x] Чтение `~/.config/lumen/config.toml` (serde + toml), hot reload по inotify и по `SIGUSR1`
- [x] Обработка нескольких выходов: `daemon` + `StartMode::AllScreens`, панель на каждом
      выходе, hot reload на все окна; проверено на двух headless-выходах и fractional scale 1.5
- [x] `lumen-session` v0: запуск панели, лог в `~/.local/state/lumen/session.log`,
      перезапуск упавшей панели с backoff (1 → 2 → 4 → 8 → 16 → 30 с)
- [x] Замер release-сборки: RSS ≈ 8.6–8.9 МБ, idle CPU 0.00%, первый кадр ≈ 6 мс
      (цель: RSS ≤ 40 МБ, idle CPU ~0%, старт < 300 мс)

**Definition of Done POC:** в labwc-сессии на экране висит панель с часами и кнопкой «Пуск»,
переживает `SIGUSR1`/reload конфига и `kill -9` (перезапуск через `lumen-session`).
Перед закрытием фазы: 30-минутный soak-тест без роста памяти и проверка на нескольких
выходах / fractional scale (выполнено: soak 30 мин, 2 выхода, scale 1.5 — RSS 5.6–6.5 МБ
после выхода на плато, VmHWM 11.4 МБ не менялся, 0.02% CPU).

**Риски:** IME/`text-input-v3` для лаунчера, масштабирование, отсутствие опыта с
`iced_layershell` — поэтому Phase 1 начинается с минимального POC.

---

## Phase 2 — Окна, батарейки, звук, сеть (готово)

**Девиз:** «Панель начинает знать, что происходит в системе».

Статус на 2026-12-30: все задачи фазы закрыты, включая MPRIS-индикатор
«сейчас играет». Фаза закрыта.

- [x] Список окон: `wlr-foreign-toplevel-management` (отдельное Wayland-подключение
      в фоновом потоке; заголовок, app_id, active/minimized/maximized/fullscreen)
- [x] Клик по задаче → активация окна; индикация активного/свёрнутого
      (активная — подсветка и синяя полоса, свёрнутая — приглушённый текст;
      повторный клик по активной сворачивает окно)
- [x] «Показать рабочий стол»: синяя полоса (`accent * 0.85`) у правого края
      во всю высоту панели; клик сворачивает все окна, повторный — разворачивает
      ранее свёрнутые этим действием (в духе Windows 10)
- [x] Иконки приложений в задачах: `.desktop` по `app_id`/`StartupWMClass`,
      тема иконок, SVG/PNG (`app_icons.rs`), заглушка при отсутствии иконки;
      кнопка задачи 200 px, иконка 16 px + подпись
- [x] Рабочие столы: `ext-workspace-v1` (отдельный поток, клик переключает стол;
      в `configs/labwc/rc.xml` 4 рабочих стола по умолчанию); белая полоса под
      цифрой активного стола, фон только при наведении, разделитель от задач
- [x] Задачи только активного рабочего стола: эвристика в `app.rs`
      (`task_workspaces`, новые окна — на активный стол, активное окно после
      смены стола переназначается через 40 мс, т.к. foreign-toplevel не сообщает стол)
- [x] Контекстное меню задачи по правому клику в духе Windows 10 (`xdg_popup`
      над панелью у курсора): «Свернуть», «Развернуть», «Восстановить», «Закрыть»
      с иконками; состав зависит от состояния окна, закрытие по действию и клику вне
- [x] Закреплённые приложения: «Закрепить на панели» / «Открепить от панели» в
      контекстном меню, `pinned.toml` рядом с конфигом; в покое значок 48 px,
      при запуске разворачивается в общую кнопку 200 px без дублей (окна
      группируются, «Закрыть все окна»), запуск через `.desktop` (`desktop.rs`);
      перетаскивание иконок с рабочего стола — `lumen-desktop` пишет `pinned.toml`,
      панель подхватывает по inotify без перезапуска; перетаскивание кнопок
      закреплённых и запущенных приложений меняет порядок (закреплённые
      сохраняются в `pinned.toml`)
- [x] Общий крейт `lumen-apps`: `.desktop` (`load_file`, `XDG_DESKTOP_DIR`),
      иконки приложений, `PinnedStore`; используют панель и рабочий стол
- [x] Свой сервис обоев `lumen-wallpaper` на `Layer::Background` каждого выхода:
      PNG/JPEG (fill/fit/stretch) или цвет, `[wallpaper]` в `config.toml`,
      hot reload + `SIGUSR1`, click-through; `swaybg` больше не нужен
- [x] Сервис рабочего стола `lumen-desktop`: иконки `.desktop` из каталога
      рабочего стола на прозрачном `Layer::Bottom` (собственные ARGB8888-буферы
      через `layershellev`, tiny-skia + resvg/usvg + cosmic-text), иконки без
      постоянной рамки, голубой hover и выделение в духе Windows 10, двойной
      клик — запуск, drag иконок и групп по колоночной сетке с сохранением
      позиций в `desktop.toml`, drag на панель — закрепление, полная
      поверхность ввода: резинка выделения (ЛКМ), собственные меню рабочего
      стола («Обновить», «Упорядочить значки», «Открыть терминал») и иконки
      («Открыть», «Закрепить/Открепить на панели задач», «Открыть расположение» —
      открывает папку в файловом менеджере, «Удалить с рабочего стола» —
      переносит `.desktop`-файл в XDG-корзину) в ARGB-буфере, hot reload
      каталога/конфига + `SIGUSR1`
- [x] `lumen-session`: независимая супервизия `lumen-panel`, `lumen-wallpaper`
      и `lumen-desktop` с backoff, логированием и общим `SIGTERM`/`SIGINT`
- [x] Батарея: UPower через `zbus` (если есть питание; `DisplayDevice`, опрос раз в 2 с),
      зелёная молния по центру при подключённом заряднике (`Charging`/`Full`),
      без питания (`Discharging`) молнии нет
- [x] Звук: PipeWire / WirePlumber (`wpctl` + `pactl subscribe`), иконка mute
- [x] Сеть: NetworkManager D-Bus (Wi-Fi/Ethernet, статус, сила сигнала)
- [x] Виджет-контейнер: левая / центральная / правая зоны, настраиваемый порядок
- [x] MPRIS-индикатор «сейчас играет»: фоновый поток `lumen-mpris` на `zbus`,
      выбор активного плеера (`Playing` > `Paused` > свежесть), подпись
      `Artist — Title` с обрезкой, приглушённый вид на паузе, скрытие при
      `Stopped`/отсутствии плеера, клик — `PlayPause`; виджет `mpris` в
      `[panel.widgets]` (по умолчанию первый справа)
- [x] Замер ресурсов после добавления виджетов (RSS ≈ 9.6 МБ, простой ≈ 0% CPU);
      после иконок приложений — RSS ≈ 12.7 МБ, release ≈ 6.6 МБ; после обоев и
      рабочего стола — release `lumen-wallpaper` ≈ 5.8 МиБ, `lumen-desktop` ≈ 5.0 МиБ,
      `lumen-panel` ≈ 6.8 МиБ; с MPRIS-потоком — RSS ≈ 11.0–13.1 МБ (VmHWM ≈ 15.1 МБ),
      простой CPU ≈ 0%; тесты — 88

**Definition of Done:** на панели есть задачи, батарея, звук и сеть; все виджеты
корректно исчезают, если сервис недоступен (никаких паник и вечных ошибок в логе).

---

## Phase 3 — Лаунчер (готово)

**Девиз:** «Super → буква → приложение».

Статус на 2027-01-01: лаунчер реализован в стиле меню «Пуск» Windows 10 (панель
656×639, левая рейка 48 px, список приложений по алфавиту, сетка плиток 3×6 с
папками и корзиной папки, drag&drop, inline-переименованием, отдельным
скроллбаром и меню питания, плавной прокруткой, открытием без чёрной полосы и
лёгкими анимациями), открывается по Super и по кнопке «Пуск» панели,
закрывается по Escape, клику вне панели и после запуска. Поиск на 600 `.desktop` —
0.46 мс, загрузка каталога — 9.4 мс; RSS release-процесса лаунчера ≈ 21.3 МБ.
Общие переходы панели, рабочего стола и лаунчера отключаются через
`[ui] animations`. Фаза закрыта.

- [x] Парсинг `.desktop` из `XDG_DATA_DIRS` + `~/.local/share/applications`
- [x] Учёт `NoDisplay`, `Hidden`, `OnlyShowIn`/`NotShowIn`, локализации `Name[ru]`
- [x] Fuzzy-поиск (свой или `fuzzy-matcher`), debounce ввода
- [x] Иконки: тема иконок, PNG/SVG (`resvg`), кэш рендеров
      (резолвер уже есть в `lumen-apps/src/app_icons.rs`, переиспользовать)
- [x] Layer-shell overlay + keyboard-exclusive, закрытие по Escape/клику вне
- [x] Запуск через `gio launch` или spawn с разбором `Exec` field codes
- [x] История запусков (частота × свежесть), закреплённые приложения
- [x] Плитки-папки и раскладка `launcher-tiles.toml`: drag из списка в плитку и
      папку, перестановка плиток (в том числе внутри открытой папки),
      объединение в папку, извлечение приложения из папки перетаскиванием на
      её шапку, inline-переименование папки, корзина для удаления папки из
      раскладки (последняя запись возвращает автоматические плитки), отдельный
      скроллбар зоны плиток
- [x] Контекстные меню по правому клику на строках списка приложений и плитках:
      «Открыть», «Открыть расположение» и «Удалить плитку» (у плитки-папки —
      «Открыть папку» и «Удалить плитку»; внутри открытой папки пункт удаляет
      приложение из папки); изменения сохраняются в `launcher-tiles.toml`,
      последняя плитка возвращает автоматическую раскладку
- [x] Встроенное меню питания (спящий режим, завершение работы, перезагрузка,
      выход из системы) с закрытием по Escape и клику вне карточки, командами
      `systemctl` и показом ошибки в карточке
- [x] Плавная прокрутка списка и плиток с обрезкой по вьюпорту (виджет
      `ScrollClip`), раздельные pixel/line события колеса и объединение damage,
      плавный скроллбар плиток, раскрытие меню при открытии ростом высоты
      layer-surface без чёрной полосы и лёгкое появление меню питания; кадры
      анимации только во время движения
- [x] Общий переключатель `[ui] animations` (hot reload) для панели, рабочего
      стола и лаунчера; плавные hover-переходы и появление контекстного меню
      рабочего стола
- [x] Защита `lumen-session` от второго экземпляра (`flock`) и ярлык
      `~/Desktop/lumen.desktop` для запуска сессии
- [x] Режим `lumen-launcher --dmenu` для простых списков (опционально)
- [x] CLI: `lumen-launcher`, `lumen-launcher --query foo`

**Definition of Done:** лаунчер открывается по Super, находит приложение за < 100 мс
на 500+ `.desktop`, корректно запускает и закрывается, RSS ≤ 30 МБ.

---

## Phase 4 — Уведомления и OSD (запланировано)

**Девиз:** «Ни одно уведомление не останется незамеченным».

- [ ] `lumen-notifyd`: реализовать `org.freedesktop.Notifications` на `zbus`
- [ ] `Notify`, `GetCapabilities`, `GetServerInformation`, `CloseNotification`
- [ ] Всплывашки на layer-shell overlay: таймаут, `replaces_id`, urgency, actions
- [ ] История уведомлений (в памяти + опционально JSON/SQLite), DND-режим
- [ ] D-Bus activation-файл `org.lumen.Notifications.service`
- [ ] `lumen-osd`: громкость / яркость, показ на 1.5–2 с, плавное исчезновение
- [ ] Интеграция с `lumen-panel` (индикатор DND, история по клику)
- [ ] Замер: notifyd ≤ 15 МБ, OSD не жрёт CPU в скрытом состоянии

**Definition of Done:** `notify-send "привет"` показывает уведомление в labwc,
`wpctl set-volume` вызывает OSD, действия из уведомлений работают.

---

## Phase 5 — Трей (запланировано)

**Девиз:** «Самая большая боль — в конце, но не в конце проекта».

- [ ] `StatusNotifierWatcher` (D-Bus) — регистрация хоста
- [ ] `StatusNotifierItem` — иконка, тултип, активация, `IconPixmap`/`IconName`
- [ ] `com.canonical.dbusmenu` — контекстные меню (рендер всплывающего меню)
- [ ] Обновление иконок без утечек текстур, кэш
- [ ] Явно задокументировать: XEmbed-трей не поддерживается (Wayland же)
- [ ] Тесты с реальными апплетами: NetworkManager, Blueman, Telegram (SNI), KeePassXC
- [ ] Замер: вклад трея в RSS панели ≤ 10 МБ

**Definition of Done:** SNI-апплеты отображаются в панели, клик и меню работают,
падение апплета не роняет панель.

---

## Phase 6 — Сессия и настройки (запланировано)

**Девиз:** «Пусть это выглядит как один десктоп, а не как набор скриптов».

- [x] `lumen-session`: запуск компонентов (панель, обои, рабочий стол), перезапуск с backoff, логи, корректный shutdown
- [ ] `lumen-session`: D-Bus activation, systemd user units, остальные компоненты
- [ ] Генерация D-Bus activation-файлов в `~/.local/share/dbus-1/services/`
- [ ] Systemd user units (опционально) + fallback без systemd
- [ ] `XDG_CURRENT_DESKTOP=labwc` / `XDG_SESSION_DESKTOP=Lumen` / порталы
      (`xdg-desktop-portal-wlr` + `-gtk`)
- [ ] `lumen-settings`: GUI на Iced: тема, панель, виджеты, шорткаты, launcher
- [ ] Настройки плавности и анимаций: скорость прокрутки, длительность и
      амплитуда выдвижения меню и меню питания, профили «производительность»
      (минимум анимаций) и «красота» (выразительные переходы); базовый
      переключатель `[ui] animations` уже реализован
- [ ] Редактор labwc `rc.xml`/`menu.xml` с валидацией и бэкапами
- [ ] Синхронизация темы: `config.toml` → `themerc` / `themerc-override`, превью
- [ ] `lumen-ctl reload` / `lumen-ctl status` / `lumen-ctl restart panel`
- [ ] Экран выбора сессии (`.desktop` для display manager) — опционально

**Definition of Done:** можно запустить сессию `Lumen` из labwc/display manager,
поменять тему и раскладку панели из GUI без ручного редактирования XML.

---

## Phase 7 — Полировка и релиз 0.1 (запланировано)

**Девиз:** «Ultra-light не на словах, а в `ps_mem`».

- [ ] Блокировка экрана и idle: `swayidle` / `swaylock` или `waylock` (проверить
      поддержку `ext-session-lock-v1` в целевой версии labwc)
- [ ] Порталы: скриншоты, шаринг экрана, file picker
- [ ] Polkit-агент (отдельный крейт/бинарник или интеграция с существующим)
- [ ] Скриншоты: `grim` + `slurp` + `wl-copy`, хоткеи
- [ ] Буфер обмена: менеджер истории (позже)
- [ ] Упаковка: PKGBUILD для Arch/AUR, бинарники в `~/.local/bin` или `/usr/bin`
- [ ] Бенчмарки в CI/доке: RSS, idle CPU, время старта, размер бинарников
- [ ] `cargo bloat` отчёт, профилирование, вычистка зависимостей
- [ ] README-демо: скриншоты/гифка, инструкция по установке
- [ ] Тег `v0.1.0`, changelog

**Definition of Done:** свежая Arch-машина ставит Lumen одной командой, сессия
запускается, бюджет ресурсов выполнен, есть демо и понятный troubleshooting.

---

## Backlog / идеи на потом

- Виджеты: погода, MPRIS, заметки, буфер обмена, индикатор раскладки.
- OSD для яркости через `brightnessctl` / `wlr-randr` / DDC.
- `lumen-ctl doctor --json` для скриптов и CI.
- Локализация UI (ru/en), `fluent` или самодельный словарь.
- Экспериментальный `lumen-shell` единым бинарником для слабых машин (позже, если
  раздельные процессы окажутся слишком дорогими).
- Вклад в labwc: недостающие IPC/протоколы для панели (только апстримом, не форком).

## Non-goals

- Свой Wayland-композитор (для этого есть labwc, smithay, niri, cosmic).
- Замена всех приложений (файловый менеджер, терминал, браузер — берём готовые).
- X11-сессия.
- Electron/webview в оболочке.
- Поддержка каждого дистрибутива с первого дня (сначала Arch, потом остальные).

## Рабочий процесс

1. Перед задачей прочитать `ROADMAP.md`, `docs/STATUS.md` и нужный раздел `docs/ARCHITECTURE.md`.
2. Одна сессия / один PR = одна задача из роадмапа.
3. После кода: `./scripts/check.sh`, затем `cargo run -p lumen-ctl -- doctor`.
4. Для UI-фаз: замер RSS до/после, скриншот в PR.
5. Закрыл пункт — обнови чекбокс в `ROADMAP.md` и запись в `docs/STATUS.md`.
