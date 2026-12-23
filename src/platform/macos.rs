use std::cell::Cell;
use std::ffi::c_void;
use std::time::Duration;

use anyhow::{Result, anyhow};
use core_foundation::base::TCFType;
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventType, CallbackResult, EventField,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting, NSScreen,
    NSWindow, NSWindowCollectionBehavior, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSString};

use super::{Key, Notch};

pub const HOTKEY: &str = "Option";

const LEFT_OPTION: i64 = 58;
const RIGHT_OPTION: i64 = 61;
const V: u16 = 9;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
}

pub fn has_permission(ask: bool) -> bool {
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::from(ask))]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef())
    }
}

pub fn notice() -> Option<&'static str> {
    None
}

/// Watches both Option keys. Blocks the calling thread.
pub fn watch_hotkey(on_key: impl Fn(Key) + Send + 'static) -> Result<()> {
    thread_local!(static TAP: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) });
    let hold = Cell::new(Hold::default());

    let tap = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![CGEventType::FlagsChanged, CGEventType::KeyDown],
        move |_, kind, event| {
            let mut state = hold.get();
            let key = match kind {
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
                    TAP.with(|tap| unsafe { CGEventTapEnable(tap.get(), true) });
                    state.interrupted()
                }
                CGEventType::FlagsChanged => state.modifier(
                    event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE),
                    event.get_flags(),
                ),
                CGEventType::KeyDown => state.interrupted(),
                _ => None,
            };
            hold.set(state);
            if let Some(key) = key {
                on_key(key);
            }
            CallbackResult::Keep
        },
    )
    .map_err(|_| anyhow!("macOS refused access to the keyboard"))?;

    TAP.with(|cell| cell.set(tap.mach_port().as_concrete_TypeRef() as *mut c_void));
    let source = tap
        .mach_port()
        .create_runloop_source(0)
        .map_err(|_| anyhow!("could not listen for the hotkey"))?;
    CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
    tap.enable();
    CFRunLoop::run_current();
    Ok(())
}

/// The Option key being held for dictation, if any.
#[derive(Clone, Copy, Default)]
struct Hold(Option<i64>);

impl Hold {
    fn modifier(&mut self, code: i64, flags: CGEventFlags) -> Option<Key> {
        if self.0 == Some(code) {
            self.0 = None;
            return Some(Key::Released);
        }
        if self.0.is_some() {
            return self.interrupted();
        }
        let others = CGEventFlags::CGEventFlagCommand
            | CGEventFlags::CGEventFlagControl
            | CGEventFlags::CGEventFlagShift;
        let option = code == LEFT_OPTION || code == RIGHT_OPTION;
        if option && flags.contains(CGEventFlags::CGEventFlagAlternate) && !flags.intersects(others) {
            self.0 = Some(code);
            return Some(Key::Pressed);
        }
        None
    }

    fn interrupted(&mut self) -> Option<Key> {
        self.0.take().map(|_| Key::Cancelled)
    }
}

/// Measures the main screen. Call it on the main thread.
pub fn notch() -> Notch {
    let screen = MainThreadMarker::new().and_then(|main| NSScreen::screens(main).firstObject());
    let Some(screen) = screen else { return Notch { width: 0.0, height: 24.0 } };
    let (frame, visible) = (screen.frame(), screen.visibleFrame());
    let menu_bar = frame.size.height - visible.size.height - (visible.origin.y - frame.origin.y);
    let height = screen.safeAreaInsets().top.max(menu_bar).max(24.0);
    let (left, right) = (screen.auxiliaryTopLeftArea(), screen.auxiliaryTopRightArea());
    let width = match screen.safeAreaInsets().top > 0.0 {
        true => (frame.size.width - left.size.width - right.size.width).max(0.0),
        false => 0.0,
    };
    Notch { width, height }
}

/// Lifts a window above the menu bar, on every desktop and over full-screen apps.
///
/// # Safety
/// `window` must point to a live `NSWindow`, and this must run on the main thread.
pub unsafe fn float_over_menu_bar(window: *mut c_void) {
    const ABOVE_THE_MENU_BAR: isize = 26;
    let window = unsafe { &*(window as *const NSWindow) };
    window.setLevel(ABOVE_THE_MENU_BAR);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
}

pub fn active_app() -> Option<String> {
    autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        Some(app.localizedName()?.to_string())
    })
}

/// Pastes at the cursor, then puts back whatever was on the clipboard.
pub fn paste(text: &str) -> Result<()> {
    autoreleasepool(|_| {
        let board = NSPasteboard::generalPasteboard();
        let saved = copy_items(&board);

        copy(text)?;
        let ours = board.changeCount();
        std::thread::sleep(Duration::from_millis(20));
        press_cmd_v()?;
        std::thread::sleep(Duration::from_millis(400));

        if board.changeCount() == ours {
            board.clearContents();
            if !saved.is_empty() {
                board.writeObjects(&NSArray::from_retained_slice(&saved));
            }
        }
        Ok(())
    })
}

pub fn copy(text: &str) -> Result<()> {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    let kind = unsafe { NSPasteboardTypeString };
    if !board.setString_forType(&NSString::from_str(text), kind) {
        return Err(anyhow!("could not write to the clipboard"));
    }
    Ok(())
}

fn copy_items(board: &NSPasteboard) -> Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> {
    let Some(items) = board.pasteboardItems() else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let copy = NSPasteboardItem::new();
            for kind in item.types().iter() {
                if let Some(data) = item.dataForType(&kind) {
                    copy.setData_forType(&data, &kind);
                }
            }
            ProtocolObject::from_retained(copy)
        })
        .collect()
}

fn press_cmd_v() -> Result<()> {
    let source = CGEventSource::new(CGEventSourceStateID::Private)
        .map_err(|_| anyhow!("could not simulate the keyboard"))?;
    for down in [true, false] {
        let event = CGEvent::new_keyboard_event(source.clone(), V, down)
            .map_err(|_| anyhow!("could not simulate the keyboard"))?;
        event.set_flags(CGEventFlags::CGEventFlagCommand);
        event.post(CGEventTapLocation::HID);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_option_key_dictates() {
        let option = CGEventFlags::CGEventFlagAlternate;
        for code in [LEFT_OPTION, RIGHT_OPTION] {
            let mut hold = Hold::default();
            assert_eq!(hold.modifier(code, option), Some(Key::Pressed));
            assert_eq!(hold.modifier(code, CGEventFlags::empty()), Some(Key::Released));
        }
    }

    #[test]
    fn shortcuts_do_not_dictate() {
        let option = CGEventFlags::CGEventFlagAlternate;
        let command = CGEventFlags::CGEventFlagCommand;
        let mut hold = Hold::default();
        assert_eq!(hold.modifier(LEFT_OPTION, option | command), None);
        hold.modifier(LEFT_OPTION, option);
        assert_eq!(hold.interrupted(), Some(Key::Cancelled));
        assert_eq!(hold.modifier(LEFT_OPTION, CGEventFlags::empty()), None);
        hold.modifier(LEFT_OPTION, option);
        assert_eq!(hold.modifier(55, option | command), Some(Key::Cancelled));
    }

    #[test]
    fn sees_the_active_app() {
        println!("{:?}", active_app());
    }
}
