# Статус проекта

Последнее обновление: 2026-12-29.

## Кратко

| Область | Статус |
|---|---|
| Phase 0 — Bootstrap | завершена |
| Phase 1 — Panel POC | следующая задача |
| Workspace | 8 крейтов собираются, тесты проходят |
| CI | `.github/workflows/ci.yml` (fmt + clippy + test + release), статус — во вкладке Actions |
| Публичный репозиторий | https://github.com/mars74da4p/lumen-de |

## Что уже работает

- `cargo fmt --all -- --check` — без замечаний.
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений.
- `cargo test --workspace` — 2 теста в `lumen-common` проходят.
- `cargo build --release --workspace` — собирается; заглушки ~273 КБ, `lumen-ctl` ~292 КБ.
- `lumen-ctl doctor` печатает отчёт об окружении, бинарниках и конфигах.
- Конфиги `configs/labwc/*.xml` и `configs/lumen/config.toml` проходят парсинг.
- Скрипты `scripts/*.sh` и `configs/labwc/autostart` проходят `bash -n`.

## Текущее состояние компонентов

| Компонент | Состояние |
|---|---|
| `lumen-common` | XDG-пути (`LumenPaths`), константы, `banner()`, хелперы |
| `lumen-ctl` | `doctor`, `version`, `help`; вывод в стиле `[ok]` / `[--]` / `[!!]` |
| `lumen-panel` | заглушка, Phase 1 |
| `lumen-launcher` | заглушка, Phase 3 |
| `lumen-notifyd` | заглушка, Phase 4 |
| `lumen-osd` | заглушка, Phase 4 |
| `lumen-settings` | заглушка, Phase 6 |
| `lumen-session` | заглушка, Phase 1 (v0) / Phase 6 |

## Проверка на машине разработки

- Дистрибутив: Arch Linux.
- `labwc 0.20.3` установлен (собраны `+xwayland`, `+nls`, `+rsvg`, `+libsfdo`, wlroots 0.20.3).
- Текущая сессия разработки — X11/XFCE, поэтому `lumen-ctl doctor` ожидаемо пишет,
  что мы не в labwc.
- В `~/.config/labwc/` уже есть пользовательские конфиги (`rc.xml`, `menu.xml`,
  `autostart`, `environment`, `themerc`, `themerc-override`) — их не трогали.
- `scripts/install-session.sh` не запускался; при запуске он делает бэкапы существующих
  файлов с суффиксом `.bak.<timestamp>`.

## Следующие шаги (Phase 1 — Panel POC)

1. Подключить зависимости Wayland/UI: `iced`, `iced_layershell`, `tiny-skia`
   (решение предварительное; запасной вариант — GTK4 + Relm4 + `gtk4-layer-shell`).
2. Реализовать в `lumen-panel` создание layer-shell surface:
   anchor `bottom`/`top`, exclusive zone = высота панели, фон `#1e1e2e`.
3. Добавить виджет часов (обновление на границе минуты, не раз в секунду)
   и кнопку запуска лаунчера.
4. Чтение `config.toml` через `serde` + `toml`, горячая перезагрузка по inotify.
5. `lumen-session` v0: запуск панели, лог в `~/.local/state/lumen/session.log`,
   перезапуск упавшего процесса с backoff.
6. Замер ресурсов: RSS ≤ 40 МБ, idle CPU ~0%, старт < 300 мс.
7. Проверить протоколы labwc перед реализацией:
   `wayland-info | grep -iE 'layer|foreign|workspace|session-lock|text-input'`.

## Принятые решения

- **labwc остаётся композитором.** Свой композитор не пишем; при нехватке IPC —
  сначала штатные протоколы/действия, потом обсуждение апстрима.
- **Один крейт = один бинарник.** Общий код — в `lumen-common` и будущих
  `lumen-config` / `lumen-theme` / `lumen-ipc`.
- **UI-стек:** Iced + `iced_layershell` + `tiny-skia` как основной вариант;
  GTK4 + Relm4 + `gtk4-layer-shell` — запасной, если Iced упрётся в IME или трей.
- **Конфиги:** `~/.config/lumen/config.toml` для Lumen, `~/.config/labwc/*` для labwc,
  тема — `~/.local/share/themes/Lumen/labwc/themerc`.
- **Публичная документация:** русский язык, профессиональный тон, без следов
  «вайбкодинга»; локальные заметки и машинно-зависимый контекст — в gitignored-файлах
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

## Как продолжать работу

1. Прочитать `README.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`, этот файл.
2. Взять первую незакрытую задачу из `ROADMAP.md` (сейчас — Phase 1).
3. После изменений прогнать `./scripts/check.sh` и `cargo run -p lumen-ctl -- doctor`.
4. Обновить чекбоксы в `ROADMAP.md` и запись в журнале этого файла.
5. Закоммитить изменения в стиле Conventional Commits и запушить в `main`
   (перед пушем убедиться, что CI и локальные проверки зелёные).
