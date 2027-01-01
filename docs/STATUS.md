# Статус проекта

Последнее обновление: 2027-01-01.

## Кратко

| Область | Статус |
|---|---|
| Phase 0 — Bootstrap | завершена |
| Phase 1 — Panel POC | завершена: POC, multi-output, fractional scale, 30-мин soak пройден |
| Phase 2 — Window ops | завершена: задачи, закреплённые приложения, столы, батарея, звук, сеть, MPRIS «сейчас играет», зоны виджетов, обои и рабочий стол готовы |
| Phase 3 — Launcher | завершена: меню «Пуск» Windows 10, `.desktop`-каталог, fuzzy-поиск, история, плитки с папками и корзиной, drag&drop, переименование, скроллбар, меню питания, открытие без чёрной полосы, backdrop и single-instance |
| Workspace | 12 крейтов собираются, 161 тест проходит |
| CI | `.github/workflows/ci.yml` (fmt + clippy + test + release), зелёный (run `53164242057` на `6e952b7`, rerun attempt 2) |
| Публичный репозиторий | https://github.com/mars74da4p/lumen-de |

## Что уже работает

- `cargo fmt --all -- --check` — без замечаний.
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений.
- `cargo test --workspace` — 161 тест: `lumen-apps` (16), `lumen-common` (7),
  `lumen-config` (9), `lumen-desktop` (17), `lumen-launcher` (60),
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
  резинка выделения, меню и открепление/hot reload).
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
| `lumen-desktop` | иконки `.desktop` из `XDG_DESKTOP_DIR` на прозрачном `Layer::Bottom` (ARGB8888 через `layershellev`), колоночная сетка, hover/выделение с плавным fade, двойной клик — запуск, drag иконок и групп с `desktop.toml`, drag на панель — закрепление в `pinned.toml`, резинка выделения с живым предпросмотром, собственные меню рабочего стола и иконок с появлением 120 мс (слайд 4 px и fade) и условным condvar-тикером, hot reload + `SIGUSR1`, отключение анимаций через `[ui] animations` |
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
   проверялся); открытие по Super/клику «Пуск», корзину папки, плавные переходы
   панели/рабочего стола и `[ui] animations = false`; бинды перечитаны labwc.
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

## Как продолжать работу

1. Прочитать `README.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`, этот файл.
2. Взять первую незакрытую задачу из `ROADMAP.md` (сейчас — Phase 4, уведомления и OSD).
3. После изменений прогнать `./scripts/check.sh` и `cargo run -p lumen-ctl -- doctor`.
4. Обновить чекбоксы в `ROADMAP.md` и запись в журнале этого файла.
5. Закоммитить изменения в стиле Conventional Commits и запушить в `main`
   (перед пушем убедиться, что CI и локальные проверки зелёные).
