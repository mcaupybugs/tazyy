use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, ensure};
use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const SAMPLE_RATE: u32 = 16_000;

pub struct Recorder {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    channels: usize,
    rate: u32,
}

impl Recorder {
    pub fn start() -> Result<Self> {
        let device = cpal::default_host()
            .default_input_device()
            .context("no microphone found")?;
        let config = device.default_input_config()?;
        ensure!(
            config.sample_format() == SampleFormat::F32,
            "unsupported microphone format: {:?}",
            config.sample_format()
        );
        let channels = config.channels() as usize;
        let rate = config.sample_rate();

        let samples = Arc::new(Mutex::new(Vec::new()));
        let sink = samples.clone();
        let stream = device.build_input_stream(
            config.into(),
            move |data: &[f32], _: &_| sink.lock().unwrap().extend_from_slice(data),
            |err| eprintln!("microphone error: {err}"),
            None,
        )?;
        stream.play()?;
        Ok(Self { stream, samples, channels, rate })
    }

    pub fn level(&self) -> f32 {
        let samples = self.samples.lock().unwrap();
        let recent = &samples[samples.len().saturating_sub(self.rate as usize * self.channels / 20)..];
        (recent.iter().map(|s| s * s).sum::<f32>() / recent.len().max(1) as f32).sqrt()
    }

    pub fn stop(self) -> Vec<f32> {
        drop(self.stream);
        let samples = self.samples.lock().unwrap();
        to_mono_16k(&samples, self.channels, self.rate)
    }
}

pub fn write_wav(path: &Path, samples: &[f32]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)?;
    for sample in samples {
        writer.write_sample((sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
    }
    writer.finalize()?;
    Ok(())
}

pub fn read_wav(path: &str) -> Result<Vec<f32>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = (1_i64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|s| s as f32 / scale))
                .collect::<Result<_, _>>()?
        }
    };
    Ok(to_mono_16k(&samples, spec.channels as usize, spec.sample_rate))
}

pub fn to_mono_16k(input: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    let mono: Vec<f32> = input
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect();

    let step = rate as f64 / SAMPLE_RATE as f64;
    let len = (mono.len() as f64 / step) as usize;
    (0..len)
        .map(|i| {
            let start = (i as f64 * step) as usize;
            let end = (((i + 1) as f64 * step) as usize).clamp(start + 1, mono.len().max(start + 1));
            mono[start..end].iter().sum::<f32>() / (end - start) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_48k_becomes_mono_16k() {
        let out = to_mono_16k(&vec![0.5; 48_000 * 2], 2, 48_000);
        assert_eq!(out.len(), 16_000);
        assert!(out.iter().all(|s| (s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn other_rates_work() {
        assert_eq!(to_mono_16k(&vec![0.1; 44_100], 1, 44_100).len(), 16_000);
        assert_eq!(to_mono_16k(&vec![0.1; 16_000], 1, 16_000).len(), 16_000);
        assert!(to_mono_16k(&[], 1, 48_000).is_empty());
    }
}
