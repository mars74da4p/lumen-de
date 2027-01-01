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
| `lumen-launcher` | bin | 3 | меню «Пуск» Windows 10: каталог `.desktop`, алфавитный список, плитки с папками и корзиной, drag&drop, inline-переименование, скроллбар, меню питания, fuzzy-поиск, история, запуск; `--dmenu`/`--query`/`--check-config` | `Layer::Overlay` + `KeyboardInteractivity::Exclusive`, прозрачный ARGB8888 backdrop на `Layer::Top` (клик вне), single-instance Unix-сокет в `$XDG_RUNTIME_DIR`, XDG dirs, `.desktop` |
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
состоянию `pinned.toml`), «Открыть расположение». Меню светлое (`#f3f3f3`),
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
