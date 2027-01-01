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

**Ультралёгкая Rust-оболочка для Wayland-композитора labwc**

[![Rust](https://img.shields.io/badge/Rust-2024_edition-000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Wayland](https://img.shields.io/badge/Wayland-native-ffbc00?style=for-the-badge&logo=wayland&logoColor=black)](https://wayland.freedesktop.org/)
[![labwc](https://img.shields.io/badge/compositor-labwc-1793d1?style=for-the-badge&logo=linux&logoColor=white)](https://labwc.github.io/)
[![License](https://img.shields.io/badge/license-MIT-22c55e?style=for-the-badge)](LICENSE)
[![Status](https://img.shields.io/badge/status-phase_3_complete-22c55e?style=for-the-badge)](ROADMAP.md)

</div>

## О проекте

**Lumen** — набор небольших Rust-компонентов, которые работают поверх
Wayland-композитора **labwc**. Композитор остаётся на месте: labwc отвечает за
wlroots, layer-shell, XWayland, темы и управление окнами. Lumen добавляет то,
чего ему не хватает для цельности рабочего окружения:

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
  приложение в `pinned.toml`; резинка выделения по ЛКМ и собственные контекстные
  меню рабочего стола и иконок с лёгким появлением;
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
| `lumen-desktop` | готово | иконки `.desktop` из каталога рабочего стола на прозрачном `Layer::Bottom`: голубой hover/выделение с fade, двойной клик — запуск, drag по сетке с `desktop.toml`, drag на панель — закрепление, резинка выделения, собственные меню рабочего стола и иконок с плавным появлением, hot reload, `SIGUSR1` |
| `lumen-session` | v0 | супервизор панели, обоев и рабочего стола: лог, независимый перезапуск с backoff, SIGTERM/SIGINT |
| `lumen-launcher` | готово | меню «Пуск» Windows 10 (панель 656×639, рейка, список по алфавиту, плитки с папками, переименованием, перестановкой внутри папки, извлечением и корзиной папки, drag&drop, отдельный скроллбар, плавная прокрутка и открытие без чёрной полосы, поиск, история, меню питания, `--dmenu`), прозрачный backdrop для клика вне и single-instance сокет |
| `lumen-notifyd` | заглушка | Phase 4 |
| `lumen-osd` | заглушка | Phase 4 |
| `lumen-settings` | заглушка | Phase 6 |

Актуальный статус и чекбоксы — в [`ROADMAP.md`](ROADMAP.md).

## Быстрый старт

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
