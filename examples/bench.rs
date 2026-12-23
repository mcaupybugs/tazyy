use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use tazyy::{audio, cleanup::Cleaner, stt::SpeechToText};

fn main() -> Result<()> {
    let mode = std::env::args().nth(1).context("usage: bench <model.gguf> [cases|holdout|dict]")?;
    let set = std::env::args().nth(2).unwrap_or("cases".into());
    let cases = std::fs::read_to_string(format!("tests/{set}.tsv"))?;
    let cases = cases.lines().map(|line| line.split('\t').collect::<Vec<_>>());

    if mode.contains("parakeet") {
        let start = Instant::now();
        let mut stt = SpeechToText::load(Path::new(&mode))?;
        println!("loaded in {:.1?}", start.elapsed());
        let words = std::env::var("WORDS").unwrap_or_default();
        let words: Vec<String> = words.split_terminator(',').map(String::from).collect();
        for case in cases {
            let audio = audio::read_wav(&format!("tests/clips/{}.wav", case[0]))?;
            let seconds = audio.len() as f32 / audio::SAMPLE_RATE as f32;
            let start = Instant::now();
            let text = stt.transcribe(&audio, &words)?;
            println!("{} | {seconds:.1}s | {:.0?} | {text}", case[0], start.elapsed());
        }
        return Ok(());
    }

    let start = Instant::now();
    let mut cleaner = Cleaner::load(Path::new(&mode))?;
    println!("loaded in {:.1?}", start.elapsed());
    let (mut exact, mut total) = (0, 0);
    for case in cases {
        let start = Instant::now();
        let text = cleaner.clean_or_raw(case[1], &[]);
        let took = start.elapsed();
        let ok = text == case[2];
        exact += ok as usize;
        total += 1;
        println!("{} {} | {took:.0?} | {text}", if ok { "ok  " } else { "DIFF" }, case[0]);
    }
    println!("{exact}/{total} exact");
    Ok(())
}
