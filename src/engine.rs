use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use crate::audio::{self, Recorder, SAMPLE_RATE};
use crate::cleanup::Cleaner;
use crate::models::{CLEANUP, SPEECH};
use crate::platform::{self, Key};
use crate::stt::SpeechToText;

const SHORTEST: usize = SAMPLE_RATE as usize * 3 / 10;
const QUIETEST: f32 = 0.01;
// Long enough to tell a hold from a shortcut like Option+arrow.
const HOLD: Duration = Duration::from_millis(150);
// Without a GPU, loading the cleanup model again takes much longer.
const UNLOAD_AFTER: Duration = Duration::from_secs(if cfg!(target_os = "macos") { 5 } else { 60 } * 60);
const CHAT_APPS: [&str; 6] = ["Slack", "WhatsApp", "Messages", "Discord", "Telegram", "Signal"];

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Ready,
    Listening(f32),
    Working,
    Done(String),
    Failed(String),
}

enum Work {
    Prepare,
    Clip(Vec<f32>),
}

pub fn start(folder: PathBuf, notify: impl Fn(Status) + Clone + Send + 'static) {
    let (keys, key_events) = channel();
    let (work, work_events) = channel();
    let _ = work.send(Work::Prepare);

    let on_status = notify.clone();
    thread::spawn(move || process(&folder, work_events, on_status));

    let on_status = notify.clone();
    thread::spawn(move || record(key_events, work, on_status));

    thread::spawn(move || {
        while !platform::has_permission(false) {
            thread::sleep(Duration::from_secs(1));
        }
        let watched = platform::watch_hotkey(move |key| {
            let _ = keys.send(key);
        });
        if let Err(err) = watched {
            notify(Status::Failed(err.to_string()));
        }
    });
}

fn record(keys: Receiver<Key>, work: Sender<Work>, notify: impl Fn(Status)) {
    let mut recorder: Option<Recorder> = None;
    loop {
        let key = match &recorder {
            Some(active) => match keys.recv_timeout(Duration::from_millis(60)) {
                Err(RecvTimeoutError::Timeout) => {
                    notify(Status::Listening(active.level()));
                    continue;
                }
                key => key.ok(),
            },
            None => keys.recv().ok(),
        };
        if key == Some(Key::Pressed) && keys.recv_timeout(HOLD).is_ok() {
            continue;
        }
        match key {
            Some(Key::Pressed) => match Recorder::start() {
                Ok(started) => {
                    let _ = work.send(Work::Prepare);
                    recorder = Some(started);
                    notify(Status::Listening(0.0));
                }
                Err(err) => notify(Status::Failed(format!("Microphone: {err}"))),
            },
            Some(Key::Released) => {
                if let Some(recorder) = recorder.take() {
                    notify(Status::Working);
                    let _ = work.send(Work::Clip(recorder.stop()));
                }
            }
            Some(Key::Cancelled) => {
                recorder = None;
                notify(Status::Ready);
            }
            None => return,
        }
    }
}

fn process(folder: &Path, work: Receiver<Work>, notify: impl Fn(Status)) {
    let mut loaded = Loaded::default();
    loop {
        match work.recv_timeout(UNLOAD_AFTER) {
            Ok(Work::Prepare) => {
                if SPEECH.installed(folder) && let Err(err) = loaded.load(folder) {
                    eprintln!("could not load the models: {err}");
                }
            }
            Ok(Work::Clip(clip)) => match dictate(folder, &clip, &mut loaded) {
                Ok(Some(text)) => notify(Status::Done(text)),
                Ok(None) => notify(Status::Ready),
                Err(err) => notify(Status::Failed(err.to_string())),
            },
            Err(RecvTimeoutError::Timeout) => loaded = Loaded::default(),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[derive(Default)]
struct Loaded {
    stt: Option<SpeechToText>,
    cleaner: Option<Cleaner>,
}

impl Loaded {
    fn load(&mut self, folder: &Path) -> Result<()> {
        ensure!(SPEECH.installed(folder), "Download the speech model first");
        if self.stt.is_none() {
            self.stt = Some(SpeechToText::load(&SPEECH.path(folder))?);
        }
        if !CLEANUP.installed(folder) {
            self.cleaner = None;
        } else if self.cleaner.is_none() {
            self.cleaner = Some(Cleaner::load(&CLEANUP.path(folder))?);
        }
        Ok(())
    }
}

fn dictate(
    folder: &Path,
    clip: &[f32],
    loaded: &mut Loaded,
) -> Result<Option<String>> {
    let loudest = clip.iter().fold(0.0_f32, |max, s| max.max(s.abs()));
    if clip.len() < SHORTEST || loudest < QUIETEST {
        return Ok(None);
    }
    if let Err(err) = audio::write_wav(&folder.join("last.wav"), clip) {
        eprintln!("could not save the recording: {err}");
    }

    loaded.load(folder)?;
    let dictionary = &read_dictionary(folder);
    let start = Instant::now();
    let raw = loaded.stt.as_mut().unwrap().transcribe(clip, dictionary)?;
    let raw = fix_spellings(&raw, dictionary);
    let heard = start.elapsed();
    if raw.is_empty() {
        return Ok(None);
    }
    let text = match &mut loaded.cleaner {
        Some(cleaner) => cleaner.clean_or_raw(&raw, dictionary),
        None => raw,
    };
    let cleaned = start.elapsed() - heard;
    let text = fix_spellings(&text, dictionary);
    let app = platform::active_app().unwrap_or_default();
    let text = fit_app(text, &app);
    platform::paste(&text)?;
    eprintln!("speech {heard:.0?}, cleanup {cleaned:.0?}, {} words", text.split(' ').count());
    Ok(Some(text))
}

/// Swaps words that sound like a dictionary entry for that entry: "Jithub" becomes "GitHub".
fn fix_spellings(text: &str, dictionary: &[String]) -> String {
    text.split_inclusive(|c: char| !c.is_alphanumeric())
        .map(|part| {
            let word = part.trim_end_matches(|c: char| !c.is_alphanumeric());
            let sound = sound_of(word);
            match dictionary.iter().find(|entry| !word.is_empty() && sound_of(entry) == sound) {
                Some(entry) => format!("{entry}{}", &part[word.len()..]),
                None => part.to_string(),
            }
        })
        .collect()
}

fn sound_of(word: &str) -> String {
    let word = word.to_lowercase().replace("ph", "f").replace("ee", "i").replace("ck", "k");
    let mut sound = String::new();
    for letter in word.chars() {
        let letter = match letter {
            'y' => 'i',
            'c' | 'q' => 'k',
            'g' => 'j',
            other => other,
        };
        if !sound.ends_with(letter) {
            sound.push(letter);
        }
    }
    sound
}

fn fit_app(text: String, app: &str) -> String {
    let one_sentence = !text.trim_end_matches('.').contains(['.', '?', '!', '\n']);
    if CHAT_APPS.iter().any(|chat| chat.eq_ignore_ascii_case(app)) && one_sentence {
        return text.trim_end_matches('.').to_string();
    }
    text
}

pub fn dictionary_path(folder: &Path) -> PathBuf {
    folder.join("dictionary.txt")
}

fn read_dictionary(folder: &Path) -> Vec<String> {
    parse_dictionary(&std::fs::read_to_string(dictionary_path(folder)).unwrap_or_default())
}

fn parse_dictionary(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_apps_drop_the_last_full_stop() {
        assert_eq!(fit_app("Sounds good.".into(), "Slack"), "Sounds good");
        assert_eq!(fit_app("Sounds good.".into(), "Mail"), "Sounds good.");
        assert_eq!(fit_app("Yes. See you.".into(), "Slack"), "Yes. See you.");
        assert_eq!(fit_app("Are you in?".into(), "Slack"), "Are you in?");
    }

    #[test]
    fn dictionary_fixes_sound_alikes() {
        let words = ["tazyy".to_string(), "GitHub".to_string(), "Priya".to_string()];
        let fix = |text| fix_spellings(text, &words);
        assert_eq!(fix("Push Tazzi to Jithub, then ask Preeya."), "Push tazyy to GitHub, then ask Priya.");
        assert_eq!(fix("Githubs stay. The price is 5."), "Githubs stay. The price is 5.");
        assert_eq!(fix_spellings("Nothing changes.", &[]), "Nothing changes.");
    }

    #[test]
    fn dictionary_skips_comments_and_blanks() {
        assert_eq!(parse_dictionary("# names\n\n Priya \nTauri"), ["Priya", "Tauri"]);
    }
}
