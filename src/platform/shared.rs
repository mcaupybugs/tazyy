//! What Windows and Linux have in common.

use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use arboard::Clipboard;

use super::{Key, Notch};

/// Follows one key being held on its own. Any other key pressed meanwhile makes it a shortcut.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Hold {
    #[default]
    Up,
    Held,
    Shortcut,
}

impl Hold {
    pub fn key(&mut self, hotkey: bool, down: bool) -> Option<Key> {
        let (next, event) = match (*self, hotkey, down) {
            (Hold::Up, true, true) => (Hold::Held, Some(Key::Pressed)),
            (Hold::Held, true, false) => (Hold::Up, Some(Key::Released)),
            (Hold::Held, false, true) => (Hold::Shortcut, Some(Key::Cancelled)),
            (Hold::Shortcut, true, false) => (Hold::Up, None),
            (same, ..) => (same, None),
        };
        *self = next;
        event
    }
}

pub fn notch() -> Notch {
    Notch { width: 0.0, height: 32.0 }
}

// Linux serves the clipboard from this process, so it has to stay open.
static CLIPBOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

fn with_clipboard<T>(action: impl FnOnce(&mut Clipboard) -> Result<T>) -> Result<T> {
    let mut slot = CLIPBOARD.lock().unwrap();
    if slot.is_none() {
        *slot = Some(Clipboard::new().context("could not open the clipboard")?);
    }
    action(slot.as_mut().unwrap())
}

pub fn copy(text: &str) -> Result<()> {
    with_clipboard(|board| board.set_text(text).context("could not write to the clipboard"))
}

/// Pastes at the cursor, then puts back the text or image that was on the clipboard.
pub fn paste_with(text: &str, press_paste: impl FnOnce() -> Result<()>) -> Result<()> {
    let (old_text, old_image) =
        with_clipboard(|board| Ok((board.get_text().ok(), board.get_image().ok())))?;
    copy(text)?;
    std::thread::sleep(Duration::from_millis(30));
    press_paste()?;
    std::thread::sleep(Duration::from_millis(500));
    with_clipboard(|board| {
        if board.get_text().ok().as_deref() != Some(text) {
            return Ok(()); // Something else was copied meanwhile.
        }
        match (old_text, old_image) {
            (Some(old), _) => board.set_text(old)?,
            (None, Some(old)) => board.set_image(old)?,
            (None, None) => board.clear()?,
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holding_the_key_alone_dictates() {
        let mut hold = Hold::default();
        assert_eq!(hold.key(true, true), Some(Key::Pressed));
        assert_eq!(hold.key(true, true), None); // The keyboard repeats held keys.
        assert_eq!(hold.key(true, false), Some(Key::Released));
    }

    #[test]
    fn shortcuts_do_not_dictate() {
        let mut hold = Hold::default();
        hold.key(true, true);
        assert_eq!(hold.key(false, true), Some(Key::Cancelled));
        assert_eq!(hold.key(true, true), None);
        assert_eq!(hold.key(true, false), None);
        assert_eq!(hold.key(true, true), Some(Key::Pressed));
    }
}
