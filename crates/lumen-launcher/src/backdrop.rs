//! Transparent full-output capture layer used to dismiss the launcher on a
//! click outside the Start panel.
//!
//! The iced tiny-skia backend presents `XRGB8888` via softbuffer, so its
//! surfaces cannot be transparent. This internal helper mode creates its own
//! ARGB8888 layer-shell surface on `Layer::Top` (below the `Layer::Overlay`
//! Start panel), fills it with fully transparent pixels, and reports the first
//! pointer button press to the parent launcher over stdout. The parent keeps
//! our stdin open; when it closes, this helper exits.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::process::ExitCode;

use layershellev::calloop::channel::channel;
use layershellev::id::Id;
use layershellev::reexport::wayland_client::WEnum;
use layershellev::reexport::{Anchor, KeyboardInteractivity, Layer};
use layershellev::{DispatchMessage, LayerShellEvent, ReturnData, WindowState};
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_client::protocol::wl_shm::{Format, WlShm};

const APP_ID: &str = "lumen-launcher-backdrop";

struct Backdrop;

/// Runs the backdrop helper until it is dismissed or the parent exits.
pub fn run() -> ExitCode {
    match run_inner() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[lumen-launcher] backdrop: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_inner() -> Result<(), Box<dyn std::error::Error>> {
    let state: WindowState<Backdrop> = WindowState::new(APP_ID)
        .with_allscreens()
        .with_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right)
        .with_layer(Layer::Top)
        .with_size((0, 0))
        .with_exclusive_zone(-1)
        .with_keyboard_interacivity(KeyboardInteractivity::None)
        .build()?;

    // Exit as soon as the parent launcher closes our stdin (it exited or
    // crashed), so no stale capture surface is left behind.
    std::thread::spawn(|| {
        let mut stdin = io::stdin();
        let mut buf = [0u8; 1];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => std::process::exit(0),
                Ok(_) => {}
            }
        }
    });

    let (_sender, messages) = channel::<()>();
    state.running_with_proxy(messages, event_handler)?;
    Ok(())
}

fn event_handler(
    event: LayerShellEvent<'_, Backdrop, ()>,
    ev: &mut WindowState<Backdrop>,
    unit_id: Option<Id>,
) -> ReturnData<Backdrop> {
    match event {
        LayerShellEvent::InitRequest => ReturnData::RequestBind,
        LayerShellEvent::BindProvide(_globals, _qh) => ReturnData::RequestCompositor,
        LayerShellEvent::CompositorProvide(_compositor, _qh) => ReturnData::None,
        LayerShellEvent::RequestBuffer(file, shm, qh, width, height) => {
            request_buffer(file, shm, qh, width, height, ev, unit_id)
        }
        LayerShellEvent::RequestMessages(message) => {
            if let DispatchMessage::MouseButton {
                state: WEnum::Value(ButtonState::Pressed),
                ..
            } = message
            {
                let mut stdout = io::stdout();
                let _ = stdout.write_all(b"dismiss\n");
                let _ = stdout.flush();
                std::process::exit(0);
            }
            ReturnData::None
        }
        _ => ReturnData::None,
    }
}

fn request_buffer(
    file: &mut File,
    shm: &WlShm,
    qh: &QueueHandle<WindowState<Backdrop>>,
    width: u32,
    height: u32,
    ev: &mut WindowState<Backdrop>,
    unit_id: Option<Id>,
) -> ReturnData<Backdrop> {
    let Some(unit) = unit_id.and_then(|id| ev.get_window_with_id(id)) else {
        return ReturnData::None;
    };
    let surface = unit.get_wlsurface().clone();
    let scale_u32 = unit.scale_u32();
    let integer = (scale_u32 / 120).max(1);
    let scale = if scale_u32 >= 240 { integer } else { 1 };
    let Some(px_w) = width.max(1).checked_mul(scale) else {
        return ReturnData::None;
    };
    let Some(px_h) = height.max(1).checked_mul(scale) else {
        return ReturnData::None;
    };
    let stride = px_w.saturating_mul(4);
    let Some(size) = stride.checked_mul(px_h) else {
        return ReturnData::None;
    };
    if file.set_len(u64::from(size)).is_err() {
        return ReturnData::None;
    }
    if scale > 1 {
        surface.set_buffer_scale(scale as i32);
    }
    let Ok(pool_size) = i32::try_from(size) else {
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
