use std::cell::{Cell, RefCell};
use std::path::Path;
use std::process::Command;

use anyhow::{Result, ensure};
use windows_sys::Win32::Foundation::{CloseHandle, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_LCONTROL,
    VK_RCONTROL, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    KBDLLHOOKSTRUCT, MSG, SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

use super::Key;
use super::shared::{Hold, paste_with};

pub use super::shared::copy;

pub const HOTKEY: &str = "right Ctrl";

thread_local! {
    static HOLD: Cell<Hold> = const { Cell::new(Hold::Up) };
    static ON_KEY: RefCell<Option<Box<dyn Fn(Key)>>> = const { RefCell::new(None) };
}

pub fn has_permission(_ask: bool) -> bool {
    true
}

pub fn notice() -> Option<&'static str> {
    None
}

/// Watches the right Ctrl key. Blocks the calling thread.
pub fn watch_hotkey(on_key: impl Fn(Key) + Send + 'static) -> Result<()> {
    ON_KEY.with(|slot| *slot.borrow_mut() = Some(Box::new(on_key)));
    unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_event), std::ptr::null_mut(), 0);
        ensure!(!hook.is_null(), "Windows refused access to the keyboard");
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe extern "system" fn on_event(code: i32, kind: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        let key = unsafe { (*(data as *const KBDLLHOOKSTRUCT)).vkCode };
        let down = kind as u32 == WM_KEYDOWN || kind as u32 == WM_SYSKEYDOWN;
        let mut hold = HOLD.get();
        let event = hold.key(key == VK_RCONTROL as u32, down);
        HOLD.set(hold);
        if let Some(event) = event {
            ON_KEY.with(|slot| slot.borrow().as_ref().map(|on_key| on_key(event)));
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, kind, data) }
}

/// The program's file name without ".exe", such as "Slack".
pub fn active_app() -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length);
        CloseHandle(handle);
        if found == 0 {
            return None;
        }
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    Some(Path::new(&path).file_stem()?.to_str()?.to_string())
}

pub fn paste(text: &str) -> Result<()> {
    paste_with(text, || {
        send(&[(VK_LCONTROL, true), (VK_V, true), (VK_V, false), (VK_LCONTROL, false)])
    })
}

pub fn open_text(path: &Path) {
    let _ = Command::new("notepad").arg(path).spawn();
}

fn send(keys: &[(u16, bool)]) -> Result<()> {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&(key, down)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: 0,
                    dwFlags: if down { 0 } else { KEYEVENTF_KEYUP },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        })
        .collect();
    let sent = unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32)
    };
    ensure!(sent as usize == inputs.len(), "Windows blocked the paste");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[test]
    #[ignore = "presses real keys"]
    fn hears_the_hotkey() {
        let (keys, events) = channel();
        std::thread::spawn(move || watch_hotkey(move |key| keys.send(key).unwrap()));
        std::thread::sleep(Duration::from_secs(1));
        send(&[(VK_RCONTROL, true), (VK_RCONTROL, false)]).unwrap();
        let wait = Duration::from_secs(5);
        assert_eq!(events.recv_timeout(wait), Ok(Key::Pressed));
        assert_eq!(events.recv_timeout(wait), Ok(Key::Released));
    }

    #[test]
    #[ignore = "pastes into the window in front"]
    fn pastes_into_the_active_app() {
        println!("active app: {:?}", active_app());
        copy("before").unwrap();
        paste("tazyy was here").unwrap();
    }
}
