# Статус проекта

Последнее обновление: 2026-12-29.

## Кратко

| Область | Статус |
|---|---|
| Phase 0 — Bootstrap | завершена |
| Phase 1 — Panel POC | POC реализован; открыты multi-output/fractional scale и 30-мин soak |
| Workspace | 9 крейтов собираются, 25 тестов проходят |
| CI | `.github/workflows/ci.yml` (fmt + clippy + test + release), статус — во вкладке Actions |
| Публичный репозиторий | https://github.com/mars74da4p/lumen-de |

## Что уже работает

- `cargo fmt --all -- --check` — без замечаний.
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений.
- `cargo test --workspace` — 25 тестов: `lumen-common` (2), `lumen-config` (6),
  `lumen-panel` (11), `lumen-session` (6).
- `cargo build --release --workspace` — собирается; release-бинарники:
  `lumen-panel` ≈ 4.2 МБ, `lumen-session` ≈ 446 КБ, `lumen-ctl` ≈ 298 КБ,
  заглушки ≈ 279 КБ.
- `lumen-ctl doctor` печатает отчёт об окружении, бинарниках и конфигах.
- Конфиги `configs/labwc/*.xml` и `configs/lumen/config.toml` проходят парсинг;
  `lumen-panel --check-config --config configs/lumen/config.toml` — `config ok`.
- Скрипты `scripts/*.sh` и `configs/labwc/autostart` проходят `bash -n`.
- Панель проверена во вложенном labwc (`WLR_BACKENDS=x11`, `WLR_RENDERER=pixman`,
  изолированный `XDG_RUNTIME_DIR`): Win10-вид, hot reload цвета, `SIGUSR1`,
  `kill -9` → перезапуск через `lumen-session`, `SIGTERM` сессии → остановка панели.

## Замеры Phase 1 (release, вложенный labwc, один выход 1024×768)

| Метрика | Значение | Цель |
|---|---:|---:|
| RSS панели (idle) | 8.6–8.9 МБ (VmHWM 11.6–11.8 МБ) | ≤ 40 МБ |
| Idle CPU панели (5 с) | 0.00% | ~0% |
| Первый кадр (`first view after`) | 5.8–6.1 мс | < 300 мс |
| Размер release-бинарника `lumen-panel` | ≈ 4.2 МБ | — |
| Размер release-бинарника `lumen-session` | ≈ 446 КБ | — |

Ограничения замеров: один выход, без fractional scale; 30-минутный soak и
multi-output ещё не проводились.

## Текущее состояние компонентов

| Компонент | Состояние |
|---|---|
| `lumen-common` | XDG-пути (`LumenPaths`), включая `state_home`/`state_dir`/`session_log()`, константы, `banner()`, хелперы |
| `lumen-config` | `Config`, `PanelConfig`, `PanelPosition`, `WidgetsConfig`, `ClockConfig`, `Rgb`; загрузка TOML с лимитом 256 КиБ, ошибки без паник |
| `lumen-ctl` | `doctor`, `version`, `help`; вывод в стиле `[ok]` / `[--]` / `[!!]` |
| `lumen-panel` | Phase 1 POC: layer-shell панель в стиле Windows 10 (кнопка «Пуск» с фирменным знаком Lumen, часы и дата в трее), `--config`/`--check-config`, inotify hot reload + `SIGUSR1`, `lumen-launcher` по клику с reaper-потоком |
| `lumen-launcher` | заглушка, Phase 3 |
| `lumen-notifyd` | заглушка, Phase 4 |
| `lumen-osd` | заглушка, Phase 4 |
| `lumen-settings` | заглушка, Phase 6 |
| `lumen-session` | v0: запуск панели, лог в `~/.local/state/lumen/session.log`, backoff 1→30 с, `SIGTERM`/`SIGINT`, `--panel`/`--log` |

## Проверка на машине разработки

- Дистрибутив: Arch Linux.
- `labwc 0.20.3` установлен (собраны `+xwayland`, `+nls`, `+rsvg`, `+libsfdo`, wlroots 0.20.3).
- Сейчас пользователь работает в labwc-сессии (LXQt + labwc, XDG_CURRENT_DESKTOP=LXQt:labwc:wlroots);
  тесты панели проводились во **вложенном** labwc на X11-бэкенде с изолированными
  `XDG_RUNTIME_DIR`/`XDG_CONFIG_HOME`/`XDG_STATE_HOME`, реальная сессия и `~/.config/labwc`
  не менялись.
- В `~/.config/labwc/` уже есть пользовательские конфиги (`rc.xml`, `menu.xml`,
  `autostart`, `environment`, `themerc`, `themerc-override`) — их не трогали.
- `~/.config/lumen/` пока не создавался; `scripts/install-session.sh` не запускался
  (при запуске делает бэкапы существующих файлов с суффиксом `.bak.<timestamp>`).

## Следующие шаги

1. Phase 1 (добить): 30-минутный soak-тест панели (RSS не растёт), проверка
   multi-output и fractional scale (`WLR_X11_OUTPUTS=2`, масштаб), при необходимости
   поправить `layer_settings`/раскладку.
2. Проверить запуск `lumen-launcher` именно из кнопки «Пуск» (клик) и отсутствие
   зомби-процессов; сейчас reaper-поток реализован, но клик проверялся косвенно.
3. Phase 2: `wlr-foreign-toplevel-management` (список задач), `ext-workspace-v1`
   (проверить наличие в labwc 0.20.3), UPower/NetworkManager/PipeWire через `zbus`.
4. Расширить `lumen-panel` до зон `left`/`center`/`right` из `config.toml`
   (сейчас `[panel.widgets]` только в схеме и примере).
5. `lumen-session`: добавить остальные компоненты (notifyd и т.д.) по мере их готовности,
   D-Bus activation и systemd units — в Phase 6.

## Принятые решения

- **labwc остаётся композитором.** Свой композитор не пишем; при нехватке IPC —
  сначала штатные протоколы/действия, потом обсуждение апстрима.
- **Один крейт = один бинарник.** Общий код — в `lumen-common` и `lumen-config`;
  позже `lumen-theme` / `lumen-ipc`.
- **UI-стек зафиксирован:** Iced 0.14 + `iced_layershell` 0.19.1 + `tiny-skia`
  (фичи `tiny-skia`, `crisp`, `smol`, `wayland`; `smol` executor; clipboard отключён).
  GTK4 + Relm4 + `gtk4-layer-shell` остаётся запасным вариантом для лаунчера/настроек,
  если Iced упрётся в IME или трей.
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

## Как продолжать работу

1. Прочитать `README.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`, этот файл.
2. Взять первую незакрытую задачу из `ROADMAP.md` (сейчас — добить Phase 1:
   multi-output/fractional scale и soak, затем Phase 2).
3. После изменений прогнать `./scripts/check.sh` и `cargo run -p lumen-ctl -- doctor`.
4. Обновить чекбоксы в `ROADMAP.md` и запись в журнале этого файла.
5. Закоммитить изменения в стиле Conventional Commits и запушить в `main`
   (перед пушем убедиться, что CI и локальные проверки зелёные).
