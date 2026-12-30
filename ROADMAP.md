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

## Phase 2 — Окна, батарейки, звук, сеть (в работе)

**Девиз:** «Панель начинает знать, что происходит в системе».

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
      панель подхватывает по inotify без перезапуска
- [x] Общий крейт `lumen-apps`: `.desktop` (`load_file`, `XDG_DESKTOP_DIR`),
      иконки приложений, `PinnedStore`; используют панель и рабочий стол
- [x] Свой сервис обоев `lumen-wallpaper` на `Layer::Background` каждого выхода:
      PNG/JPEG (fill/fit/stretch) или цвет, `[wallpaper]` в `config.toml`,
      hot reload + `SIGUSR1`, click-through; `swaybg` больше не нужен
- [x] Сервис рабочего стола `lumen-desktop`: иконки `.desktop` из каталога
      рабочего стола на прозрачном `Layer::Bottom` (собственные ARGB8888-буферы
      через `layershellev`, tiny-skia + resvg/usvg + cosmic-text), input region
      только под ячейками, двойной клик — запуск, ghost-иконка, drag на панель —
      закрепление, hot reload каталога/конфига + `SIGUSR1`
- [x] `lumen-session`: независимая супервизия `lumen-panel`, `lumen-wallpaper`
      и `lumen-desktop` с backoff, логированием и общим `SIGTERM`/`SIGINT`
- [x] Батарея: UPower через `zbus` (если есть питание; `DisplayDevice`, опрос раз в 2 с),
      зелёная молния по центру при подключённом заряднике (`Charging`/`Full`),
      без питания (`Discharging`) молнии нет
- [x] Звук: PipeWire / WirePlumber (`wpctl` + `pactl subscribe`), иконка mute
- [x] Сеть: NetworkManager D-Bus (Wi-Fi/Ethernet, статус, сила сигнала)
- [x] Виджет-контейнер: левая / центральная / правая зоны, настраиваемый порядок
- [ ] Опционально: MPRIS-индикатор (сейчас играет)
- [x] Замер ресурсов после добавления виджетов (RSS ≈ 9.6 МБ, простой ≈ 0% CPU);
      после иконок приложений — RSS ≈ 12.7 МБ, release ≈ 6.6 МБ; после обоев и
      рабочего стола — release `lumen-wallpaper` ≈ 5.8 МиБ, `lumen-desktop` ≈ 5.2 МиБ,
      `lumen-panel` ≈ 7.0 МиБ, тесты — 74

**Definition of Done:** на панели есть задачи, батарея, звук и сеть; все виджеты
корректно исчезают, если сервис недоступен (никаких паник и вечных ошибок в логе).

---

## Phase 3 — Лаунчер (запланировано)

**Девиз:** «Super → буква → приложение».

- [ ] Парсинг `.desktop` из `XDG_DATA_DIRS` + `~/.local/share/applications`
- [ ] Учёт `NoDisplay`, `Hidden`, `OnlyShowIn`/`NotShowIn`, локализации `Name[ru]`
- [ ] Fuzzy-поиск (свой или `fuzzy-matcher`), debounce ввода
- [ ] Иконки: тема иконок, PNG/SVG (`resvg`), кэш рендеров
      (резолвер уже есть в `lumen-apps/src/app_icons.rs`, переиспользовать)
- [ ] Layer-shell overlay + keyboard-exclusive, закрытие по Escape/клику вне
- [ ] Запуск через `gio launch` или spawn с разбором `Exec` field codes
- [ ] История запусков (частота × свежесть), закреплённые приложения
- [ ] Режим `lumen-launcher --dmenu` для простых списков (опционально)
- [ ] CLI: `lumen-launcher`, `lumen-launcher --query foo`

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
