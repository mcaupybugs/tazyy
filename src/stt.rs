use std::path::Path;

use anyhow::Result;
use transcribe_cpp::{Model, RunOptions, Session};

use crate::audio::SAMPLE_RATE;

const RATE: usize = SAMPLE_RATE as usize;
const LONGEST: usize = 30 * RATE;

pub struct SpeechToText {
    session: Session,
}

impl SpeechToText {
    pub fn load(path: &Path) -> Result<Self> {
        transcribe_cpp::disable_logging();
        let mut session = Model::load(path)?.session()?;
        // The first run prepares the GPU, so do it now instead of on real speech.
        session.run(&vec![0.0; RATE], &RunOptions::default())?;
        Ok(Self { session })
    }

    pub fn transcribe(&mut self, audio: &[f32], dictionary: &[String]) -> Result<String> {
        let options = RunOptions { vocabulary: dictionary.to_vec(), ..Default::default() };
        let mut texts = Vec::new();
        for piece in split(audio) {
            let text = self.session.run(piece, &options)?.text.trim().to_string();
            if !text.is_empty() {
                texts.push(text);
            }
        }
        Ok(texts.join(" "))
    }
}

fn split(mut audio: &[f32]) -> Vec<&[f32]> {
    let window = RATE / 10;
    let mut pieces = Vec::new();
    while audio.len() > LONGEST {
        let quietest = (LONGEST * 2 / 3..LONGEST - window)
            .step_by(window)
            .min_by(|a, b| {
                let energy = |at: usize| audio[at..at + window].iter().map(|s| s * s).sum::<f32>();
                energy(*a).total_cmp(&energy(*b))
            })
            .unwrap();
        let (piece, rest) = audio.split_at(quietest + window / 2);
        pieces.push(piece);
        audio = rest;
    }
    pieces.push(audio);
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_long_audio_at_the_pause_without_losing_any() {
        let mut audio = vec![0.5; 40 * RATE];
        audio[25 * RATE..26 * RATE].fill(0.0);
        let pieces = split(&audio);
        assert_eq!(pieces.len(), 2);
        assert!((25 * RATE..26 * RATE).contains(&pieces[0].len()));
        assert_eq!(pieces.iter().map(|p| p.len()).sum::<usize>(), audio.len());
    }
}
