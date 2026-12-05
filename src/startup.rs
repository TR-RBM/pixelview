use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask};

/// refid: 139
const PATIENCE: Duration = Duration::from_millis(500);

/// refid: 140
pub struct Gate {
    reached: Arc<AtomicBool>,
    deadline: Instant,
}

impl Gate {
    /// refid: 141
    pub fn new(window: &Window, wake: impl Fn() + Send + 'static) -> Option<Gate> {
        let id = match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok()?,
            RawWindowHandle::Xcb(handle) => handle.window.get(),
            _ => return None,
        };
        let reached = Arc::new(AtomicBool::new(false));
        let flag = reached.clone();
        std::thread::spawn(move || {
            watch(id);
            flag.store(true, Ordering::Release);
            wake();
        });
        Some(Gate { reached, deadline: Instant::now() + PATIENCE })
    }

    pub fn reached(&self) -> bool {
        self.reached.load(Ordering::Acquire)
    }

    pub fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    pub fn waited(&self) -> Duration {
        PATIENCE.saturating_sub(self.deadline.saturating_duration_since(Instant::now()))
    }
}

/// refid: 142
fn watch(window: u32) -> Option<()> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    let state = connection.intern_atom(false, b"_NET_WM_STATE").ok()?;
    let fullscreen = connection.intern_atom(false, b"_NET_WM_STATE_FULLSCREEN").ok()?;
    let supported = connection.intern_atom(false, b"_NET_SUPPORTED").ok()?;
    let (state, fullscreen, supported) = (state.reply().ok()?.atom, fullscreen.reply().ok()?.atom, supported.reply().ok()?.atom);
    let lists = |owner: u32, property: u32| -> Option<bool> {
        let reply = connection.get_property(false, owner, property, AtomEnum::ATOM, 0, 1024).ok()?.reply().ok()?;
        Some(reply.value32().is_some_and(|mut atoms| atoms.any(|atom| atom == fullscreen)))
    };
    if !lists(root, supported)? {
        return None;
    }
    let events = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    connection.change_window_attributes(window, &events).ok()?;
    while !lists(window, state)? {
        loop {
            match connection.wait_for_event().ok()? {
                Event::PropertyNotify(event) if event.atom == state => break,
                _ => {}
            }
        }
    }
    Some(())
}
