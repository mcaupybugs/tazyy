use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, anyhow};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use super::Key;
use super::shared::{Hold, paste_with};

pub use super::shared::copy;

pub const HOTKEY: &str = "right Ctrl";

const CONTROL_L: u32 = 0xffe3;
const CONTROL_R: u32 = 0xffe4;
const LETTER_V: u32 = 0x76;

pub fn has_permission(_ask: bool) -> bool {
    true
}

pub fn notice() -> Option<&'static str> {
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    (session == "wayland").then_some(
        "You are on Wayland, which hides the keyboard from apps like tazyy. \
         Log out and pick an X11 (Xorg) session to dictate everywhere.",
    )
}

/// Watches the right Ctrl key. Blocks the calling thread.
pub fn watch_hotkey(on_key: impl Fn(Key) + Send + 'static) -> Result<()> {
    let (display, root) = connect()?;
    let hotkey = keycode(&display, CONTROL_R)? as u32;
    display.xinput_xi_query_version(2, 2)?.reply().context("the X server is too old")?;
    let mask = EventMask {
        deviceid: Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE],
    };
    display.xinput_xi_select_events(root, &[mask])?.check()?;

    let mut hold = Hold::default();
    loop {
        let (code, down) = match display.wait_for_event()? {
            Event::XinputRawKeyPress(event) => (event.detail, true),
            Event::XinputRawKeyRelease(event) => (event.detail, false),
            _ => continue,
        };
        if let Some(event) = hold.key(code == hotkey, down) {
            on_key(event);
        }
    }
}

/// The class of the window in front, such as "Slack".
pub fn active_app() -> Option<String> {
    let (display, root) = connect().ok()?;
    let active = display.intern_atom(false, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
    let window: Window = display
        .get_property(false, root, active, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?
        .value32()?
        .next()?;
    let class = display
        .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
        .ok()?
        .reply()
        .ok()?
        .value;
    let name = class.split(|&byte| byte == 0).nth(1)?;
    Some(String::from_utf8_lossy(name).into_owned())
}

pub fn paste(text: &str) -> Result<()> {
    paste_with(text, || {
        let (display, root) = connect()?;
        let (control, v) = (keycode(&display, CONTROL_L)?, keycode(&display, LETTER_V)?);
        for (kind, key) in [
            (KEY_PRESS_EVENT, control),
            (KEY_PRESS_EVENT, v),
            (KEY_RELEASE_EVENT, v),
            (KEY_RELEASE_EVENT, control),
        ] {
            display.xtest_fake_input(kind, key, 0, root, 0, 0, 0)?.check()?;
        }
        Ok(())
    })
}

pub fn open_text(path: &Path) {
    let _ = Command::new("xdg-open").arg(path).spawn();
}

fn connect() -> Result<(RustConnection, Window)> {
    let (display, screen) = x11rb::connect(None).context("tazyy needs an X11 session")?;
    let root = display.setup().roots[screen].root;
    Ok((display, root))
}

fn keycode(display: &RustConnection, symbol: u32) -> Result<u8> {
    let (first, last) = (display.setup().min_keycode, display.setup().max_keycode);
    let map = display.get_keyboard_mapping(first, last - first + 1)?.reply()?;
    let row = map
        .keysyms
        .chunks(map.keysyms_per_keycode as usize)
        .position(|symbols| symbols.contains(&symbol))
        .ok_or_else(|| anyhow!("this keyboard has no {HOTKEY} or V key"))?;
    Ok(first + row as u8)
}
