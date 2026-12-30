//! `lumen-desktop` — desktop icons layer-shell service for the Lumen shell.
//!
//! Shows `.desktop` launchers found in the user's desktop directory (usually
//! `~/Desktop`) in columns on every output, on the `bottom` layer above the
//! wallpaper and below normal windows. The layer surface is rendered into our
//! own ARGB8888 shm buffers (tiny-skia) so everything except the icon cells is
//! fully transparent. Only the icon cells are part of the surface input region;
//! clicks on empty desktop still reach labwc's root menu.
//!
//! A double click launches the application. Dragging an icon onto the panel
//! pins it to the taskbar by writing `pinned.toml`, which the panel hot-reloads.

mod watch;

use std::collections::HashMap;
use std::env;
use std::fs::{self, File};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, OnceLock};

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache};
use image::imageops::FilterType;
use layershellev::calloop::channel::channel;
use layershellev::id::Id;
use layershellev::reexport::wayland_client::WEnum;
use layershellev::reexport::{Anchor, KeyboardInteractivity, Layer};
use layershellev::{DispatchMessage, LayerShellEvent, RefreshRequest, ReturnData, WindowState};
use lumen_apps::app_icons::{self, AppIcon};
use lumen_apps::desktop::{self, DesktopEntry};
use lumen_apps::pinned::{PinnedApp, PinnedStore};
use lumen_common::{LumenPaths, VERSION};
use lumen_config::{Config, PanelPosition};
use tiny_skia::{
    Color, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, PixmapPaint, PixmapRef, Rect,
    SpreadMode, Transform,
};
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;

const APP_ID: &str = "lumen-desktop";
const ICON_SIZE: f32 = 48.0;
const CELL_WIDTH: f32 = 88.0;
const CELL_HEIGHT: f32 = 92.0;
const CELL_GAP: f32 = 4.0;
const DESKTOP_PADDING: f32 = 12.0;
const ICON_TOP: f32 = 8.0;
const LABEL_TOP: f32 = 60.0;
const LABEL_HEIGHT: f32 = 18.0;
const LABEL_FONT_SIZE: f32 = 12.0;
const LABEL_MARGIN: f32 = 4.0;
const DRAG_THRESHOLD: f32 = 8.0;
const PANEL_DROP_TOLERANCE: f32 = 6.0;
const DOUBLE_CLICK_MS: u32 = 400;
const FALLBACK_ROWS: usize = 11;
const BTN_LEFT: u32 = 0x110;
const LABEL_INITIAL_CHARS: usize = 24;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[lumen-desktop] {err}");
            ExitCode::FAILURE
        }
    }
}

enum Invocation {
    Run { config_path: PathBuf },
    CheckConfig { config_path: PathBuf },
    Exit,
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let paths = LumenPaths::from_env();
    let invocation = parse_args(env::args().skip(1), paths.config_file())?;
    let config_path = match invocation {
        Invocation::Run { config_path } => config_path,
        Invocation::CheckConfig { config_path } => {
            lumen_config::load(&config_path)?;
            println!("config ok: {}", config_path.display());
            return Ok(());
        }
        Invocation::Exit => return Ok(()),
    };

    let config = lumen_config::load_or_default(&config_path);
    let desktop_dir = desktop::user_desktop_dir().unwrap_or_default();

    let state: WindowState<Desktop> = WindowState::new(APP_ID)
        .with_allscreens()
        .with_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right)
        .with_layer(Layer::Bottom)
        .with_size((0, 0))
        .with_exclusive_zone(-1)
        .with_keyboard_interacivity(KeyboardInteractivity::None)
        .build()?;

    let app = Desktop::new(config, config_path.clone(), desktop_dir.clone())?;
    let _ = APP.set(Mutex::new(app));

    let (sender, messages) = channel::<UserMessage>();
    watch::spawn_config_watcher(config_path, sender.clone());
    watch::spawn_dir_watcher(desktop_dir, sender.clone());
    watch::spawn_signal_watcher(sender);

    state.running_with_proxy(messages, event_handler)?;
    Ok(())
}

/// Single shared service state. layershellev binds data per surface, while the
/// desktop keeps one icon list, drag state and font/render cache for all outputs.
static APP: OnceLock<Mutex<Desktop>> = OnceLock::new();

fn with_app<R>(f: impl FnOnce(&mut Desktop) -> R) -> Option<R> {
    let app = APP.get()?;
    let mut guard = app.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    Some(f(&mut guard))
}

#[derive(Debug, Clone, Copy)]
enum UserMessage {
    ConfigChanged,
    DesktopChanged,
    Signal,
}

struct DesktopItem {
    entry: DesktopEntry,
    icon: Option<AppIcon>,
    icon_key: String,
    label: String,
}

impl DesktopItem {
    fn new(entry: DesktopEntry) -> Self {
        let icon = app_icons::resolve_entry(&entry);
        let icon_key = match &icon {
            Some(AppIcon::Svg(path)) => format!("svg:{}", path.display()),
            Some(AppIcon::Png(path)) => format!("png:{}", path.display()),
            None => format!("initial:{}", entry.name),
        };
        let label = initial_label(&entry.name);
        Self {
            entry,
            icon,
            icon_key,
            label,
        }
    }
}

struct ShmSurface {
    file: File,
    width: u32,
    height: u32,
    scale: u32,
}

struct PressState {
    unit: Id,
    index: usize,
    start: (f32, f32),
}

struct DragState {
    unit: Id,
    index: usize,
    pos: (f32, f32),
}

struct Desktop {
    config: Config,
    config_path: PathBuf,
    desktop_dir: PathBuf,
    items: Vec<DesktopItem>,
    icon_cache: HashMap<String, Pixmap>,
    label_cache: HashMap<(usize, u32), Pixmap>,
    compositor: Option<WlCompositor>,
    qh: Option<QueueHandle<WindowState<Desktop>>>,
    surfaces: HashMap<Id, ShmSurface>,
    hover: HashMap<Id, (f32, f32)>,
    press: Option<PressState>,
    drag: Option<DragState>,
    last_click: Option<(Id, usize, u32)>,
    font_system: FontSystem,
    swash: SwashCache,
}

impl Desktop {
    fn new(config: Config, config_path: PathBuf, desktop_dir: PathBuf) -> io::Result<Self> {
        let items = load_items(&desktop_dir);
        Ok(Self {
            config,
            config_path,
            desktop_dir,
            items,
            icon_cache: HashMap::new(),
            label_cache: HashMap::new(),
            compositor: None,
            qh: None,
            surfaces: HashMap::new(),
            hover: HashMap::new(),
            press: None,
            drag: None,
            last_click: None,
            font_system: FontSystem::new(),
            swash: SwashCache::new(),
        })
    }

    fn reload_config(&mut self) {
        match lumen_config::load(&self.config_path) {
            Ok(config) => {
                self.config = config;
                eprintln!(
                    "[lumen-desktop] configuration reloaded from {}",
                    self.config_path.display()
                );
            }
            Err(err) => eprintln!(
                "[lumen-desktop] failed to reload {}: {err}; keeping previous config",
                self.config_path.display()
            ),
        }
    }

    fn reload_items(&mut self) {
        self.items = load_items(&self.desktop_dir);
        self.label_cache.clear();
        self.hover.clear();
        self.press = None;
        self.drag = None;
        self.last_click = None;
    }

    fn apply_input_region(&self, surface: &WlSurface, rows: usize, count: usize) {
        let (Some(compositor), Some(qh)) = (&self.compositor, &self.qh) else {
            return;
        };
        let region = compositor.create_region(qh, ());
        for (x, y, w, h) in input_rects(rows, count) {
            region.add(x, y, w, h);
        }
        surface.set_input_region(Some(&region));
        region.destroy();
    }

    fn hovered_index(&self, unit: Id) -> Option<usize> {
        let &(x, y) = self.hover.get(&unit)?;
        let surface = self.surfaces.get(&unit)?;
        let rows = rows_for_height(surface.height as f32);
        hit_test(rows, self.items.len(), x, y)
    }

    fn pointer_moved(&mut self, unit: Id, x: f32, y: f32, motion: bool) -> bool {
        let old_index = self.hovered_index(unit);
        self.hover.insert(unit, (x, y));
        let mut redraw = false;

        if motion
            && let Some(press) = &self.press
            && press.unit == unit
            && self.drag.is_none()
        {
            let dx = x - press.start.0;
            let dy = y - press.start.1;
            if dx * dx + dy * dy >= DRAG_THRESHOLD * DRAG_THRESHOLD {
                self.drag = Some(DragState {
                    unit,
                    index: press.index,
                    pos: (x, y),
                });
                redraw = true;
            }
        }
        if let Some(drag) = &mut self.drag
            && drag.unit == unit
        {
            drag.pos = (x, y);
            redraw = true;
        }
        if self.hovered_index(unit) != old_index {
            redraw = true;
        }
        redraw
    }

    fn pointer_left(&mut self, unit: Id) -> bool {
        let had_hover = self.hover.remove(&unit).is_some();
        had_hover || self.drag.as_ref().is_some_and(|drag| drag.unit == unit)
    }

    fn pointer_press(&mut self, unit: Id, time: u32) -> bool {
        let Some(&pos) = self.hover.get(&unit) else {
            return false;
        };
        let Some(surface) = self.surfaces.get(&unit) else {
            return false;
        };
        let rows = rows_for_height(surface.height as f32);
        let Some(index) = hit_test(rows, self.items.len(), pos.0, pos.1) else {
            return false;
        };
        self.press = Some(PressState {
            unit,
            index,
            start: pos,
        });
        self.drag = None;
        let _ = time;
        true
    }

    fn pointer_release(&mut self, unit: Id, time: u32) -> bool {
        let Some(press) = self.press.take() else {
            return false;
        };
        let drag = self.drag.take();

        if let Some(drag) = drag {
            if drag.unit == unit
                && let Some(surface) = self.surfaces.get(&unit)
            {
                let pos = self.hover.get(&unit).copied().unwrap_or(drag.pos);
                if over_panel_at(&self.config, surface.width, surface.height, pos) {
                    self.pin_item(drag.index);
                }
            }
            return true;
        }

        if press.unit != unit {
            return false;
        }
        let Some(surface) = self.surfaces.get(&unit) else {
            return false;
        };
        let rows = rows_for_height(surface.height as f32);
        let pos = self.hover.get(&unit).copied().unwrap_or(press.start);
        let same_cell = hit_test(rows, self.items.len(), pos.0, pos.1) == Some(press.index);
        if same_cell {
            let is_double = self
                .last_click
                .is_some_and(|(last_unit, last_index, last_time)| {
                    last_unit == unit
                        && last_index == press.index
                        && time.wrapping_sub(last_time) <= DOUBLE_CLICK_MS
                });
            if is_double {
                self.last_click = None;
                if let Some(item) = self.items.get(press.index)
                    && let Err(err) = desktop::launch(&item.entry)
                {
                    eprintln!("[lumen-desktop] failed to launch {}: {err}", item.entry.id);
                }
            } else {
                self.last_click = Some((unit, press.index, time));
            }
        } else {
            self.last_click = None;
        }
        true
    }

    fn pin_item(&self, index: usize) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        let pin = pin_from_entry(&item.entry);
        let path = self.config_path.with_file_name("pinned.toml");
        let mut store = PinnedStore::load(path);
        if store.apps().iter().any(|existing| {
            existing.matches(&pin.app_id)
                || pin.desktop_id.as_deref().is_some_and(|desktop_id| {
                    existing
                        .desktop_id
                        .as_deref()
                        .is_some_and(|id| id.eq_ignore_ascii_case(desktop_id))
                })
        }) {
            return;
        }
        if store.pin(pin)
            && let Err(err) = store.save()
        {
            eprintln!(
                "[lumen-desktop] failed to save {}: {err}",
                store.path().display()
            );
        }
    }

    fn prepare_caches(&mut self, scale: u32) {
        let keys: Vec<String> = self
            .items
            .iter()
            .map(|item| item.icon_key.clone())
            .collect();
        for (index, key) in keys.iter().enumerate() {
            if !self.icon_cache.contains_key(key) {
                let icon = self.items[index].icon.clone();
                let name = self.items[index].entry.name.clone();
                let pixmap = icon.as_ref().and_then(load_icon).unwrap_or_else(|| {
                    render_initial_icon(&mut self.font_system, &mut self.swash, &name)
                });
                self.icon_cache.insert(key.clone(), pixmap);
            }
            let label_key = (index, scale);
            if !self.label_cache.contains_key(&label_key) {
                let label = self.items[index].label.clone();
                let pixmap = render_label(&mut self.font_system, &mut self.swash, &label, scale);
                self.label_cache.insert(label_key, pixmap);
            }
        }
    }

    fn render_frame(&mut self, unit: Id, width: u32, height: u32, scale: u32) -> Pixmap {
        let s = scale.max(1) as f32;
        let px_w = (width.max(1) as f32 * s).round() as u32;
        let px_h = (height.max(1) as f32 * s).round() as u32;
        let Some(mut pixmap) = Pixmap::new(px_w, px_h) else {
            return Pixmap::new(1, 1).expect("1x1 pixmap");
        };
        pixmap.fill(Color::TRANSPARENT);
        self.prepare_caches(scale);

        let rows = rows_for_height(height as f32);
        let rects = icon_rects(rows, self.items.len());
        let hovered = self.hovered_index(unit);
        let pressed = self
            .press
            .as_ref()
            .filter(|press| press.unit == unit)
            .map(|press| press.index);
        let dragged = self
            .drag
            .as_ref()
            .filter(|drag| drag.unit == unit)
            .map(|drag| drag.index);

        for (index, item) in self.items.iter().enumerate() {
            let Some(&(x, y, w, h)) = rects.get(index) else {
                continue;
            };
            let highlighted =
                hovered == Some(index) || pressed == Some(index) || dragged == Some(index);
            let color = if dragged == Some(index) {
                Color::from_rgba8(255, 255, 255, 90)
            } else if highlighted {
                Color::from_rgba8(255, 255, 255, 72)
            } else {
                Color::from_rgba8(0, 0, 0, 60)
            };
            fill_round_rect(&mut pixmap, x * s, y * s, w * s, h * s, 6.0 * s, color);

            if let Some(icon) = self.icon_cache.get(&item.icon_key) {
                draw_scaled_pixmap(
                    &mut pixmap,
                    icon,
                    (x + (CELL_WIDTH - ICON_SIZE) / 2.0) * s,
                    (y + ICON_TOP) * s,
                    ICON_SIZE * s,
                    ICON_SIZE * s,
                    1.0,
                );
            }
            if let Some(label) = self.label_cache.get(&(index, scale)) {
                let lx = ((x + LABEL_MARGIN) * s).round() as i32;
                let ly = ((y + LABEL_TOP) * s).round() as i32;
                pixmap.draw_pixmap(
                    lx,
                    ly,
                    label.as_ref(),
                    &PixmapPaint {
                        quality: FilterQuality::Nearest,
                        ..PixmapPaint::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }

        if let Some(drag) = self.drag.as_ref().filter(|drag| drag.unit == unit) {
            let ghost_x =
                (drag.pos.0 - ICON_SIZE / 2.0).clamp(0.0, (width as f32 - ICON_SIZE).max(0.0));
            let ghost_y =
                (drag.pos.1 - ICON_SIZE / 2.0).clamp(0.0, (height as f32 - ICON_SIZE).max(0.0));
            fill_round_rect(
                &mut pixmap,
                (ghost_x - 6.0) * s,
                (ghost_y - 6.0) * s,
                (ICON_SIZE + 12.0) * s,
                (ICON_SIZE + 12.0) * s,
                8.0 * s,
                Color::from_rgba8(0, 0, 0, 90),
            );
            if let Some(item) = self.items.get(drag.index)
                && let Some(icon) = self.icon_cache.get(&item.icon_key)
            {
                draw_scaled_pixmap(
                    &mut pixmap,
                    icon,
                    ghost_x * s,
                    ghost_y * s,
                    ICON_SIZE * s,
                    ICON_SIZE * s,
                    0.9,
                );
            }
            if over_panel_at(&self.config, width, height, drag.pos) {
                let bar_h = 4.0 * s;
                let bar = match self.config.panel.position {
                    PanelPosition::Bottom => (0.0, px_h as f32 - bar_h, px_w as f32, bar_h),
                    PanelPosition::Top => (0.0, 0.0, px_w as f32, bar_h),
                };
                if let Some(rect) = Rect::from_xywh(bar.0, bar.1, bar.2, bar.3) {
                    let mut paint = Paint {
                        anti_alias: false,
                        ..Paint::default()
                    };
                    paint.set_color_rgba8(0, 120, 215, 235);
                    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                }
            }
        }

        pixmap
    }
}

fn event_handler(
    event: LayerShellEvent<'_, Desktop, UserMessage>,
    ev: &mut WindowState<Desktop>,
    unit_id: Option<Id>,
) -> ReturnData<Desktop> {
    match event {
        LayerShellEvent::InitRequest => ReturnData::RequestBind,
        LayerShellEvent::BindProvide(_globals, _qh) => ReturnData::RequestCompositor,
        LayerShellEvent::CompositorProvide(compositor, qh) => {
            with_app(|app| {
                app.compositor = Some(compositor.clone());
                app.qh = Some(qh.clone());
            });
            ReturnData::None
        }
        LayerShellEvent::RequestBuffer(file, shm, qh, width, height) => {
            handle_request_buffer(file, shm, qh, width, height, ev, unit_id)
        }
        LayerShellEvent::RequestMessages(message) => {
            let (data, redraw) = handle_message(message, ev, unit_id);
            if redraw {
                ev.request_refresh_all(RefreshRequest::NextFrame);
            }
            data
        }
        LayerShellEvent::UserEvent(message) => {
            with_app(|app| match message {
                UserMessage::ConfigChanged => app.reload_config(),
                UserMessage::DesktopChanged => app.reload_items(),
                UserMessage::Signal => {
                    app.reload_config();
                    app.reload_items();
                }
            });
            ev.request_refresh_all(RefreshRequest::NextFrame);
            ReturnData::None
        }
        LayerShellEvent::XdgInfoChanged(_) | LayerShellEvent::NormalDispatch => ReturnData::None,
    }
}

fn handle_request_buffer(
    file: &mut File,
    shm: &WlShm,
    qh: &QueueHandle<WindowState<Desktop>>,
    width: u32,
    height: u32,
    ev: &mut WindowState<Desktop>,
    unit_id: Option<Id>,
) -> ReturnData<Desktop> {
    let Some(unit) = unit_id.and_then(|id| ev.get_window_with_id(id)) else {
        return ReturnData::None;
    };
    let id = unit.id();
    let surface = unit.get_wlsurface().clone();
    let scale = buffer_scale(unit.scale_u32());
    let Some(px_w) = width.max(1).checked_mul(scale) else {
        return ReturnData::None;
    };
    let Some(px_h) = height.max(1).checked_mul(scale) else {
        return ReturnData::None;
    };

    let pixmap = with_app(|app| app.render_frame(id, width, height, scale));
    let Some(pixmap) = pixmap else {
        return ReturnData::None;
    };
    if let Err(err) = write_pixmap(file, &pixmap) {
        eprintln!("[lumen-desktop] failed to write first frame: {err}");
    }
    let Ok(file_clone) = file.try_clone() else {
        eprintln!("[lumen-desktop] failed to duplicate shm file");
        return ReturnData::None;
    };

    with_app(|app| {
        app.surfaces.insert(
            id,
            ShmSurface {
                file: file_clone,
                width,
                height,
                scale,
            },
        );
        let rows = rows_for_height(height as f32);
        let count = app.items.len();
        app.apply_input_region(&surface, rows, count);
    });
    if scale > 1 {
        surface.set_buffer_scale(scale as i32);
    }

    let stride = px_w.saturating_mul(4);
    let size = stride.saturating_mul(px_h);
    let Ok(pool_size) = i32::try_from(size) else {
        eprintln!("[lumen-desktop] frame too large: {px_w}x{px_h}");
        return ReturnData::None;
    };
    let pool = shm.create_pool(file.as_fd(), pool_size, qh, ());
    let buffer = pool.create_buffer(
        0,
        px_w as i32,
        px_h as i32,
        stride as i32,
        Format::Argb8888,
        qh,
        (),
    );
    pool.destroy();
    ReturnData::WlBuffer(buffer)
}

fn handle_message(
    message: &DispatchMessage,
    ev: &mut WindowState<Desktop>,
    unit_id: Option<Id>,
) -> (ReturnData<Desktop>, bool) {
    match message {
        DispatchMessage::RequestRefresh { .. } => {
            let Some(id) = unit_id else {
                return (ReturnData::None, false);
            };
            let Some(unit) = ev.get_window_with_id(id) else {
                return (ReturnData::None, false);
            };
            let surface = unit.get_wlsurface().clone();
            with_app(|app| {
                let Some(shm) = app.surfaces.get(&id) else {
                    return;
                };
                let (width, height, scale) = (shm.width, shm.height, shm.scale);
                let pixmap = app.render_frame(id, width, height, scale);
                let rows = rows_for_height(height as f32);
                let count = app.items.len();
                app.apply_input_region(&surface, rows, count);
                if let Some(shm) = app.surfaces.get_mut(&id)
                    && let Err(err) = write_pixmap(&shm.file, &pixmap)
                {
                    eprintln!("[lumen-desktop] failed to write frame: {err}");
                }
            });
            if let Some(unit) = ev.get_window_with_id(id) {
                unit.refresh();
            }
            (ReturnData::None, false)
        }
        DispatchMessage::MouseEnter {
            surface_x,
            surface_y,
            ..
        } => {
            let redraw = unit_id.is_some_and(|id| {
                with_app(|app| app.pointer_moved(id, *surface_x as f32, *surface_y as f32, false))
                    .unwrap_or(false)
            });
            (ReturnData::None, redraw)
        }
        DispatchMessage::MouseMotion {
            surface_x,
            surface_y,
            ..
        } => {
            let redraw = unit_id.is_some_and(|id| {
                with_app(|app| app.pointer_moved(id, *surface_x as f32, *surface_y as f32, true))
                    .unwrap_or(false)
            });
            (ReturnData::None, redraw)
        }
        DispatchMessage::MouseLeave => {
            let redraw =
                unit_id.is_some_and(|id| with_app(|app| app.pointer_left(id)).unwrap_or(false));
            (ReturnData::None, redraw)
        }
        DispatchMessage::MouseButton {
            state,
            button,
            time,
            ..
        } if *button == BTN_LEFT => {
            let pressed = matches!(state, WEnum::Value(ButtonState::Pressed));
            let redraw = unit_id.is_some_and(|id| {
                with_app(|app| {
                    if pressed {
                        app.pointer_press(id, *time)
                    } else {
                        app.pointer_release(id, *time)
                    }
                })
                .unwrap_or(false)
            });
            (ReturnData::None, redraw)
        }
        DispatchMessage::Closed => {
            if let Some(id) = unit_id {
                with_app(|app| {
                    app.surfaces.remove(&id);
                    app.hover.remove(&id);
                    if app.press.as_ref().is_some_and(|press| press.unit == id) {
                        app.press = None;
                    }
                    if app.drag.as_ref().is_some_and(|drag| drag.unit == id) {
                        app.drag = None;
                    }
                });
            }
            (ReturnData::None, false)
        }
        _ => (ReturnData::None, false),
    }
}

fn load_items(dir: &Path) -> Vec<DesktopItem> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("desktop"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| desktop::load_file(&path).map(DesktopItem::new))
        .collect()
}

fn initial_label(name: &str) -> String {
    let trimmed = name.trim();
    let raw = if trimmed.is_empty() {
        "Application"
    } else {
        trimmed
    };
    let mut chars = raw.chars();
    let prefix: String = chars.by_ref().take(LABEL_INITIAL_CHARS - 1).collect();
    if chars.next().is_some() {
        let mut shortened = prefix;
        shortened.push('…');
        shortened
    } else {
        raw.to_string()
    }
}

fn load_icon(icon: &AppIcon) -> Option<Pixmap> {
    match icon {
        AppIcon::Png(path) => {
            let image = image::open(path).ok()?.to_rgba8();
            let (width, height) = (image.width() as f32, image.height() as f32);
            if width <= 0.0 || height <= 0.0 {
                return None;
            }
            let scale = (ICON_SIZE / width).min(ICON_SIZE / height);
            let new_w = ((width * scale).round() as u32).max(1);
            let new_h = ((height * scale).round() as u32).max(1);
            let resized = image::imageops::resize(&image, new_w, new_h, FilterType::Lanczos3);
            let canvas = ICON_SIZE as u32;
            let mut pixmap = Pixmap::new(canvas, canvas)?;
            let ox = ((canvas - new_w) / 2) as i32;
            let oy = ((canvas - new_h) / 2) as i32;
            blit_rgba(&mut pixmap, ox, oy, &resized);
            Some(pixmap)
        }
        AppIcon::Svg(path) => {
            let data = fs::read(path).ok()?;
            let tree =
                resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default()).ok()?;
            let size = tree.size();
            let (width, height) = (size.width(), size.height());
            if width <= 0.0 || height <= 0.0 {
                return None;
            }
            let scale = (ICON_SIZE / width).min(ICON_SIZE / height);
            let canvas = ICON_SIZE as u32;
            let mut pixmap = Pixmap::new(canvas, canvas)?;
            let ox = (ICON_SIZE - width * scale) / 2.0;
            let oy = (ICON_SIZE - height * scale) / 2.0;
            resvg::render(
                &tree,
                Transform::from_row(scale, 0.0, 0.0, scale, ox, oy),
                &mut pixmap.as_mut(),
            );
            Some(pixmap)
        }
    }
}

fn blit_rgba(pixmap: &mut Pixmap, ox: i32, oy: i32, image: &image::RgbaImage) {
    let canvas_w = pixmap.width() as i32;
    let canvas_h = pixmap.height() as i32;
    let data = pixmap.data_mut();
    for (x, y, pixel) in image.enumerate_pixels() {
        let px = ox + x as i32;
        let py = oy + y as i32;
        if px < 0 || py < 0 || px >= canvas_w || py >= canvas_h {
            continue;
        }
        let [r, g, b, a] = pixel.0;
        let a16 = a as u32;
        let idx = ((py * canvas_w + px) * 4) as usize;
        data[idx] = ((r as u32 * a16 + 127) / 255) as u8;
        data[idx + 1] = ((g as u32 * a16 + 127) / 255) as u8;
        data[idx + 2] = ((b as u32 * a16 + 127) / 255) as u8;
        data[idx + 3] = a;
    }
}

fn render_initial_icon(font_system: &mut FontSystem, swash: &mut SwashCache, name: &str) -> Pixmap {
    let canvas = ICON_SIZE as u32;
    let mut pixmap = Pixmap::new(canvas, canvas).expect("icon pixmap");
    fill_round_rect(
        &mut pixmap,
        0.0,
        0.0,
        ICON_SIZE,
        ICON_SIZE,
        10.0,
        Color::from_rgba8(0, 120, 215, 255),
    );
    let initial = name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    let text = render_text(
        font_system,
        swash,
        &initial,
        ICON_SIZE as u32,
        ICON_SIZE as u32,
        22.0,
        [255, 255, 255],
        false,
    );
    pixmap.draw_pixmap(
        0,
        0,
        text.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    pixmap
}

fn render_label(
    font_system: &mut FontSystem,
    swash: &mut SwashCache,
    text: &str,
    scale: u32,
) -> Pixmap {
    let s = scale.max(1) as f32;
    let width = ((CELL_WIDTH - 2.0 * LABEL_MARGIN) * s).round() as u32;
    let height = (LABEL_HEIGHT * s).round() as u32;
    render_text(
        font_system,
        swash,
        text,
        width,
        height,
        LABEL_FONT_SIZE * s,
        [255, 255, 255],
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_text(
    font_system: &mut FontSystem,
    swash: &mut SwashCache,
    text: &str,
    width: u32,
    height: u32,
    font_size: f32,
    color: [u8; 3],
    shadow: bool,
) -> Pixmap {
    let Some(mut pixmap) = Pixmap::new(width.max(1), height.max(1)) else {
        return Pixmap::new(1, 1).expect("1x1 pixmap");
    };
    let max_width = width as f32;
    let metrics = Metrics::new(font_size, font_size * 1.25);
    let mut buffer = Buffer::new(font_system, metrics);
    buffer.set_size(font_system, None, None);
    let mut candidate: String = text.chars().collect();
    loop {
        buffer.set_text(
            font_system,
            &candidate,
            &Attrs::new(),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(font_system, false);
        let line_width = buffer.layout_runs().next().map_or(0.0, |run| run.line_w);
        if line_width <= max_width || candidate.chars().count() <= 1 {
            break;
        }
        let mut chars: Vec<char> = candidate.chars().collect();
        if chars.last() == Some(&'…') {
            chars.pop();
        }
        chars.pop();
        chars.push('…');
        candidate = chars.into_iter().collect();
    }

    let shadow_dy = if shadow { font_size / 12.0 } else { 0.0 };
    let passes: &[([u8; 3], f32, f32)] = if shadow {
        &[([0, 0, 0], 0.75, shadow_dy), (color, 1.0, 0.0)]
    } else {
        &[(color, 1.0, 0.0)]
    };

    for &(rgb, alpha, dy) in passes {
        for run in buffer.layout_runs().take(1) {
            let x_off = ((width as f32 - run.line_w) / 2.0).max(0.0);
            let y_off = ((height as f32 - run.line_height) / 2.0).max(0.0);
            let line_y = run.line_y.round() as i32;
            for glyph in run.glyphs {
                let physical = glyph.physical((x_off, y_off + dy), 1.0);
                if let Some(image) = swash.get_image(font_system, physical.cache_key).as_ref() {
                    if !matches!(image.content, cosmic_text::SwashContent::Mask) {
                        continue;
                    }
                    let px = physical.x + image.placement.left;
                    let py = physical.y - image.placement.top + line_y;
                    blend_mask(
                        &mut pixmap,
                        px,
                        py,
                        image.placement.width,
                        image.placement.height,
                        &image.data,
                        rgb,
                        alpha,
                    );
                }
            }
        }
    }
    pixmap
}

#[allow(clippy::too_many_arguments)]
fn blend_mask(
    pixmap: &mut Pixmap,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    mask: &[u8],
    rgb: [u8; 3],
    alpha: f32,
) {
    let canvas_w = pixmap.width() as i32;
    let canvas_h = pixmap.height() as i32;
    let data = pixmap.data_mut();
    let w = width as i32;
    let h = height as i32;
    if mask.len() < (width * height) as usize {
        return;
    }
    for gy in 0..h {
        let py = y + gy;
        if !(0..canvas_h).contains(&py) {
            continue;
        }
        for gx in 0..w {
            let px = x + gx;
            if !(0..canvas_w).contains(&px) {
                continue;
            }
            let coverage = mask[(gy * w + gx) as usize] as f32 / 255.0 * alpha;
            if coverage <= 0.0 {
                continue;
            }
            let inv = 1.0 - coverage;
            let idx = ((py * canvas_w + px) * 4) as usize;
            for channel in 0..3 {
                let src = rgb[channel] as f32 * coverage;
                let dst = data[idx + channel] as f32 * inv;
                data[idx + channel] = (src + dst).round().clamp(0.0, 255.0) as u8;
            }
            let src_a = coverage * 255.0;
            let dst_a = data[idx + 3] as f32 * inv;
            data[idx + 3] = (src_a + dst_a).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn fill_round_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut builder = PathBuilder::new();
    builder.move_to(x + r, y);
    builder.line_to(x + w - r, y);
    builder.quad_to(x + w, y, x + w, y + r);
    builder.line_to(x + w, y + h - r);
    builder.quad_to(x + w, y + h, x + w - r, y + h);
    builder.line_to(x + r, y + h);
    builder.quad_to(x, y + h, x, y + h - r);
    builder.line_to(x, y + r);
    builder.quad_to(x, y, x + r, y);
    builder.close();
    if let Some(path) = builder.finish() {
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color(color);
        pixmap.fill_path(
            &path,
            &paint,
            tiny_skia::FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn draw_scaled_pixmap(
    frame: &mut Pixmap,
    source: &Pixmap,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    opacity: f32,
) {
    let Some(rect) = Rect::from_xywh(x, y, width, height) else {
        return;
    };
    let sx = width / source.width() as f32;
    let sy = height / source.height() as f32;
    let paint = Paint {
        shader: Pattern::new(
            source.as_ref() as PixmapRef<'_>,
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            opacity,
            Transform::from_row(sx, 0.0, 0.0, sy, x, y),
        ),
        anti_alias: true,
        ..Paint::default()
    };
    frame.fill_rect(rect, &paint, Transform::identity(), None);
}

fn write_pixmap(file: &File, pixmap: &Pixmap) -> io::Result<()> {
    let data = pixmap.data();
    let mut out = Vec::with_capacity(data.len());
    for pixel in data.chunks_exact(4) {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    file.write_all_at(&out, 0)
}

fn pin_from_entry(entry: &DesktopEntry) -> PinnedApp {
    let app_id = entry
        .startup_wm_class
        .as_deref()
        .map(str::trim)
        .filter(|class| !class.is_empty())
        .unwrap_or(&entry.id);
    PinnedApp::new(
        app_id,
        Some(entry.id.clone()),
        Some(entry.name.clone()).filter(|name| !name.trim().is_empty()),
    )
    .unwrap_or_else(|| PinnedApp {
        app_id: entry.id.clone(),
        desktop_id: Some(entry.id.clone()),
        name: Some(entry.name.clone()),
    })
}

fn buffer_scale(scale_u32: u32) -> u32 {
    let integer = (scale_u32 / 120).max(1);
    if scale_u32 >= 240 { integer } else { 1 }
}

fn rows_for_height(height: f32) -> usize {
    if height <= 0.0 {
        return FALLBACK_ROWS;
    }
    let usable = height - 2.0 * DESKTOP_PADDING + CELL_GAP;
    ((usable / (CELL_HEIGHT + CELL_GAP)).floor() as usize).max(1)
}

fn icon_rects(rows: usize, count: usize) -> Vec<(f32, f32, f32, f32)> {
    let rows = rows.max(1);
    let stride_x = CELL_WIDTH + CELL_GAP;
    let stride_y = CELL_HEIGHT + CELL_GAP;
    (0..count)
        .map(|index| {
            let column = (index / rows) as f32;
            let row = (index % rows) as f32;
            (
                DESKTOP_PADDING + column * stride_x,
                DESKTOP_PADDING + row * stride_y,
                CELL_WIDTH,
                CELL_HEIGHT,
            )
        })
        .collect()
}

fn input_rects(rows: usize, count: usize) -> Vec<(i32, i32, i32, i32)> {
    icon_rects(rows, count)
        .into_iter()
        .map(|(x, y, w, h)| (x.round() as i32, y.round() as i32, w as i32, h as i32))
        .collect()
}

fn hit_test(rows: usize, count: usize, x: f32, y: f32) -> Option<usize> {
    for (index, (rx, ry, rw, rh)) in icon_rects(rows, count).into_iter().enumerate() {
        if x >= rx && x < rx + rw && y >= ry && y < ry + rh {
            return Some(index);
        }
    }
    None
}

/// True when `position` lies on the configured panel edge strip.
fn over_panel_at(config: &Config, width: u32, height: u32, position: (f32, f32)) -> bool {
    if position.0 < 0.0
        || position.0 > width as f32
        || position.1 < 0.0
        || position.1 > height as f32
    {
        return false;
    }
    let panel = &config.panel;
    let edge = panel.margin.max(0) as f32 + panel.height as f32 + PANEL_DROP_TOLERANCE;
    match panel.position {
        PanelPosition::Top => position.1 <= edge,
        PanelPosition::Bottom => position.1 >= height as f32 - edge,
    }
}

fn parse_args<I>(args: I, default_config: PathBuf) -> Result<Invocation, String>
where
    I: IntoIterator<Item = String>,
{
    let mut config_path = default_config;
    let mut check_config = false;
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("lumen-desktop {VERSION}");
                return Ok(Invocation::Exit);
            }
            "--help" | "-h" => {
                print_help();
                return Ok(Invocation::Exit);
            }
            "--check-config" => check_config = true,
            "--config" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--config requires a path".to_string())?;
                config_path = PathBuf::from(value);
            }
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }

    if config_path.is_relative() {
        if let Ok(cwd) = env::current_dir() {
            config_path = cwd.join(config_path);
        }
    }

    if check_config {
        Ok(Invocation::CheckConfig { config_path })
    } else {
        Ok(Invocation::Run { config_path })
    }
}

fn print_help() {
    println!(
        "lumen-desktop {VERSION} — desktop icons service for Lumen\n\
         \n\
         USAGE:\n  lumen-desktop [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \x20 --config <PATH>   Use a custom config file instead of the XDG default\n\
         \x20 --check-config    Validate the config and exit\n\
         \x20 -V, --version     Print version and exit\n\
         \x20 -h, --help        Print this help and exit\n\
         \n\
         ACTIONS:\n\
         \x20 Double-click an icon       Launch the application\n\
         \x20 Drag an icon onto the panel Pin the application to the taskbar\n\
         \n\
         SIGNALS:\n\
         \x20 SIGUSR1            Reload the configuration and desktop entries"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_rows_and_icon_rects() {
        assert_eq!(rows_for_height(1080.0), 11);
        assert_eq!(rows_for_height(720.0), 7);
        assert_eq!(rows_for_height(10.0), 1);
        assert_eq!(rows_for_height(0.0), FALLBACK_ROWS);
        let rects = icon_rects(2, 3);
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[0], (12.0, 12.0, 88.0, 92.0));
        assert_eq!(rects[1], (12.0, 108.0, 88.0, 92.0));
        assert_eq!(rects[2], (104.0, 12.0, 88.0, 92.0));
        assert_eq!(input_rects(2, 1), vec![(12, 12, 88, 92)]);
    }

    #[test]
    fn hit_test_finds_cells_and_ignores_gaps() {
        assert_eq!(hit_test(2, 3, 20.0, 20.0), Some(0));
        assert_eq!(hit_test(2, 3, 20.0, 150.0), Some(1));
        assert_eq!(hit_test(2, 3, 150.0, 20.0), Some(2));
        assert_eq!(hit_test(2, 3, 102.0, 20.0), None);
        assert_eq!(hit_test(2, 3, 500.0, 500.0), None);
    }

    #[test]
    fn detects_bottom_and_top_panel_drop_zones() {
        let mut config = Config::default();
        assert!(over_panel_at(&config, 1920, 1080, (900.0, 1060.0)));
        assert!(over_panel_at(&config, 1920, 1080, (900.0, 1038.0)));
        assert!(!over_panel_at(&config, 1920, 1080, (900.0, 900.0)));
        assert!(!over_panel_at(&config, 1920, 1080, (1925.0, 1060.0)));

        config.panel.position = PanelPosition::Top;
        config.panel.margin = 4;
        assert!(over_panel_at(&config, 1920, 1080, (900.0, 40.0)));
        assert!(!over_panel_at(&config, 1920, 1080, (900.0, 1060.0)));
    }

    #[test]
    fn truncates_initial_labels() {
        assert_eq!(initial_label("QTerminal"), "QTerminal");
        assert_eq!(initial_label("   "), "Application");
        assert_eq!(
            initial_label("VeryLongApplicationName"),
            "VeryLongApplicationName"
        );
        assert_eq!(
            initial_label("1234567890123456789012345"),
            "12345678901234567890123…"
        );
        assert_eq!(
            initial_label("12345678901234567890123456789")
                .chars()
                .count(),
            24
        );
    }

    #[test]
    fn buffer_scale_is_integer_only() {
        assert_eq!(buffer_scale(120), 1);
        assert_eq!(buffer_scale(180), 1);
        assert_eq!(buffer_scale(240), 2);
        assert_eq!(buffer_scale(360), 3);
    }

    #[test]
    fn pin_uses_startup_wm_class_and_desktop_id() {
        let entry = DesktopEntry {
            id: "codium".to_string(),
            path: PathBuf::from("/home/user/Desktop/codium.desktop"),
            entry_type: Some("Application".to_string()),
            name: "VSCodium".to_string(),
            exec: "/usr/bin/codium %F".to_string(),
            icon: Some("vscodium".to_string()),
            startup_wm_class: Some("VSCodium".to_string()),
            terminal: false,
            working_dir: None,
            hidden: false,
            no_display: false,
        };
        let pin = pin_from_entry(&entry);
        assert_eq!(pin.app_id, "VSCodium");
        assert_eq!(pin.desktop_id.as_deref(), Some("codium"));
        assert_eq!(pin.name.as_deref(), Some("VSCodium"));

        let plain = DesktopEntry {
            id: "qterminal".to_string(),
            startup_wm_class: None,
            name: String::new(),
            ..entry
        };
        let pin = pin_from_entry(&plain);
        assert_eq!(pin.app_id, "qterminal");
        assert_eq!(pin.name, None);
    }

    #[test]
    fn parses_cli_flags() {
        let default = PathBuf::from("/tmp/lumen/config.toml");
        assert!(matches!(
            parse_args(["--check-config".to_string()], default.clone()),
            Ok(Invocation::CheckConfig { .. })
        ));
        assert!(parse_args(["--bogus".to_string()], default.clone()).is_err());
        assert!(matches!(
            parse_args(["--version".to_string()], default),
            Ok(Invocation::Exit)
        ));
    }
}
