use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const HEADER: &str = "# Names and words tazyy should know, one per line.\n# To fix a word it mishears: tazyy = tassy, taz E\n";
// Shorter words sound like too many others: "Cal" would swallow every "call".
const SHORTEST_SOUND: usize = 5;
const LONGEST_PHRASE: usize = 4;

/// A word tazyy should know, and what the speech model tends to write instead.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub word: String,
    #[serde(default)]
    pub heard: Vec<String>,
}

pub fn path(folder: &Path) -> PathBuf {
    folder.join("dictionary.txt")
}

pub fn read(folder: &Path) -> Vec<Entry> {
    parse(&fs::read_to_string(path(folder)).unwrap_or_default())
}

pub fn write(folder: &Path, entries: &[Entry]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let part = path(folder).with_extension("part");
    fs::write(&part, HEADER.to_string() + &format(entries))?;
    fs::rename(part, path(folder))
}

pub fn words(entries: &[Entry]) -> Vec<String> {
    entries.iter().map(|entry| entry.word.clone()).collect()
}

fn parse(text: &str) -> Vec<Entry> {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
    lines
        .map(|line| {
            let (word, heard) = line.split_once('=').unwrap_or((line, ""));
            let heard = heard.split(',').map(str::trim).filter(|heard| !heard.is_empty());
            Entry { word: word.trim().into(), heard: heard.map(String::from).collect() }
        })
        .filter(|entry| !entry.word.is_empty())
        .collect()
}

fn format(entries: &[Entry]) -> String {
    let clean = |text: &str| text.replace(['\n', '\r', '='], " ").trim().to_string();
    let mut text = String::new();
    for entry in entries {
        let word = clean(&entry.word).trim_start_matches('#').trim().to_string();
        let heard: Vec<_> =
            entry.heard.iter().map(|heard| clean(&heard.replace(',', " "))).filter(|heard| !heard.is_empty()).collect();
        match (word.is_empty(), heard.is_empty()) {
            (true, _) => continue,
            (false, true) => text += &format!("{word}\n"),
            (false, false) => text += &format!("{word} = {}\n", heard.join(", ")),
        }
    }
    text
}

/// Puts dictionary words where the text has something that was taught, or that sounds the same.
pub fn apply(text: &str, entries: &[Entry]) -> String {
    if entries.is_empty() {
        return text.to_string();
    }
    // Words and the gaps between them, in turn.
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0;
    let mut in_word = false;
    for (at, letter) in text.char_indices() {
        if letter.is_alphanumeric() != in_word {
            parts.push(&text[start..at]);
            start = at;
            in_word = !in_word;
        }
    }
    parts.push(&text[start..]);

    let mut out = parts[0].to_string();
    let mut at = 1;
    while at < parts.len() {
        let found = (1..=LONGEST_PHRASE).rev().find_map(|count| {
            let end = at + count * 2 - 1;
            let phrase = parts.get(at..end)?;
            let joined = phrase.iter().skip(1).step_by(2).all(|gap| matches!(*gap, " " | "-"));
            let spoken: Vec<&str> = phrase.iter().step_by(2).copied().collect();
            let entry = joined.then(|| entries.iter().find(|entry| matches(entry, &spoken)))??;
            Some((entry, end))
        });
        let (word, end) = match found {
            Some((entry, end)) => (entry.word.as_str(), end),
            None => (parts[at], at + 1),
        };
        out += word;
        out += parts.get(end).unwrap_or(&"");
        at = end + 1;
    }
    out
}

fn matches(entry: &Entry, spoken: &[&str]) -> bool {
    let plain = |text: &str| text.to_lowercase().split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().join(" ");
    let said = plain(&spoken.join(" "));
    if said == plain(&entry.word) || entry.heard.iter().any(|heard| said == plain(heard)) {
        return true;
    }
    let letters = entry.word.chars().filter(|letter| letter.is_alphanumeric()).count();
    letters >= SHORTEST_SOUND && sound_of(&spoken.concat()) == sound_of(&entry.word)
}

fn sound_of(word: &str) -> String {
    let word = word.to_lowercase().replace("ph", "f").replace("ee", "i").replace("ck", "k");
    let mut sound = String::new();
    for letter in word.chars().filter(|letter| letter.is_alphanumeric()) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(text: &str, dictionary: &str) -> String {
        apply(text, &parse(dictionary))
    }

    #[test]
    fn fixes_words_that_sound_the_same() {
        let words = "tazyy\nGitHub\nPriya";
        assert_eq!(fix("Push Tazzi to Jithub, then ask Preeya.", words), "Push tazyy to GitHub, then ask Priya.");
        assert_eq!(fix("Open git hub.", words), "Open GitHub.");
        assert_eq!(fix("Githubs stay. The price is 5.", words), "Githubs stay. The price is 5.");
        assert_eq!(fix("(tazzi)", words), "(tazyy)");
        assert_eq!(fix("", words), "");
    }

    #[test]
    fn short_words_only_match_exactly() {
        assert_eq!(fix("Call cal about the call.", "Cal"), "Call Cal about the call.");
    }

    #[test]
    fn learns_what_was_misheard() {
        let words = "Tauri = towery, tau ri\nClaude Code = cloud code";
        assert_eq!(fix("Use Towery and cloud code. Then tau ri.", words), "Use Tauri and Claude Code. Then Tauri.");
        assert_eq!(fix("In the cloud. Code it.", words), "In the cloud. Code it.");
    }

    #[test]
    fn survives_a_round_trip() {
        let entries = parse("# note\n\n Priya \ntazyy = tassy , taz E\n= nothing");
        assert_eq!(words(&entries), ["Priya", "tazyy"]);
        assert_eq!(entries[1].heard, ["tassy", "taz E"]);
        assert_eq!(parse(&format(&entries)), entries);
        let odd = [Entry { word: "#a=b\nc".into(), heard: vec!["x,y".into(), " ".into()] }];
        assert_eq!(format(&odd), "a b c = x y\n");
    }
}
