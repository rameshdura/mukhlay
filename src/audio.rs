use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    match host.input_devices() {
        Ok(devices) => devices
            .filter_map(|d| d.name().ok())
            .collect(),
        Err(_) => Vec::new(),
    }
}

pub struct AudioRecorder {
    _stream: Stream,
    buffer: Arc<Mutex<Vec<f32>>>,
    level_bits: Arc<AtomicU32>,
    input_sample_rate: u32,
    started_at: Instant,
}

impl AudioRecorder {
    pub fn start(preferred_device: Option<&str>) -> Result<Self> {
        let host = cpal::default_host();
        let device = if let Some(name) = preferred_device {
            host.input_devices()?
                .find(|d| d.name().ok().as_deref() == Some(name))
                .or_else(|| host.default_input_device())
        } else {
            host.default_input_device()
        }
        .ok_or_else(|| anyhow!("No audio input device found"))?;

        let supported = device
            .default_input_config()
            .context("Failed to get default input audio config")?;
        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let channels = config.channels as usize;
        let input_sample_rate = config.sample_rate.0;

        let buffer = Arc::new(Mutex::new(Vec::<f32>::with_capacity(
            input_sample_rate as usize * 15,
        )));
        let buf_clone = buffer.clone();
        let level_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let level_clone = level_bits.clone();

        let err_fn = |err| {
            log::error!("Audio input stream error: {err}");
        };

        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _| push_mono_f32(&buf_clone, &level_clone, data, channels),
                err_fn,
                None,
            )?,
            SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    let converted: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                    push_mono_f32(&buf_clone, &level_clone, &converted, channels);
                },
                err_fn,
                None,
            )?,
            SampleFormat::U16 => device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    let converted: Vec<f32> = data
                        .iter()
                        .map(|&s| (s as f32 - 32768.0) / 32768.0)
                        .collect();
                    push_mono_f32(&buf_clone, &level_clone, &converted, channels);
                },
                err_fn,
                None,
            )?,
            other => return Err(anyhow!("Unsupported audio sample format: {other:?}")),
        };

        stream.play()?;

        Ok(Self {
            _stream: stream,
            buffer,
            level_bits,
            input_sample_rate,
            started_at: Instant::now(),
        })
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.started_at.elapsed().as_secs_f32()
    }

    pub fn current_level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    pub fn stop(self) -> Result<Vec<f32>> {
        let input_sr = self.input_sample_rate;
        drop(self._stream);
        let raw = {
            let mut guard = self.buffer.lock().unwrap();
            std::mem::take(&mut *guard)
        };

        if raw.is_empty() {
            return Ok(raw);
        }
        if input_sr == TARGET_SAMPLE_RATE {
            return Ok(raw);
        }

        resample_to_16k(&raw, input_sr)
    }
}

fn push_mono_f32(
    buffer: &Arc<Mutex<Vec<f32>>>,
    level_bits: &Arc<AtomicU32>,
    data: &[f32],
    channels: usize,
) {
    if channels == 0 || data.is_empty() {
        return;
    }
    let mut sum_sq = 0.0f32;
    let mut count = 0usize;
    {
        let mut guard = buffer.lock().unwrap();
        if channels == 1 {
            guard.extend_from_slice(data);
            for &s in data {
                sum_sq += s * s;
            }
            count = data.len();
        } else {
            for frame in data.chunks_exact(channels) {
                let sum: f32 = frame.iter().sum();
                let mono = sum / channels as f32;
                guard.push(mono);
                sum_sq += mono * mono;
                count += 1;
            }
        }
    }
    if count > 0 {
        let rms = (sum_sq / count as f32).sqrt();
        // Scale speech RMS (~0.01..0.25) into 0.0..1.0 and smooth slightly.
        let normalized = (rms * 6.5).clamp(0.0, 1.0);
        let prev = f32::from_bits(level_bits.load(Ordering::Relaxed));
        let smoothed = prev * 0.55 + normalized * 0.45;
        level_bits.store(smoothed.to_bits(), Ordering::Relaxed);
    }
}

fn resample_to_16k(input: &[f32], input_rate: u32) -> Result<Vec<f32>> {
    let ratio = TARGET_SAMPLE_RATE as f64 / input_rate as f64;
    let params = SincInterpolationParameters {
        sinc_len: 128,
        f_cutoff: 0.95,
        interpolation: SincInterpolationType::Linear,
        oversampling_factor: 128,
        window: WindowFunction::BlackmanHarris2,
    };
    let chunk_size = 1024;
    let mut resampler = SincFixedIn::<f32>::new(ratio, 2.0, params, chunk_size, 1)?;
    let mut output = Vec::with_capacity((input.len() as f64 * ratio) as usize + 1024);

    let mut pos = 0;
    while pos + chunk_size <= input.len() {
        let waves_in = [&input[pos..pos + chunk_size]];
        let waves_out = resampler.process(&waves_in, None)?;
        output.extend_from_slice(&waves_out[0]);
        pos += chunk_size;
    }

    if pos < input.len() {
        let mut tail = vec![0.0f32; chunk_size];
        let rem = input.len() - pos;
        tail[..rem].copy_from_slice(&input[pos..]);
        let waves_in = [&tail[..]];
        let waves_out = resampler.process(&waves_in, None)?;
        let expected_rem = ((rem as f64) * ratio).round() as usize;
        let take = expected_rem.min(waves_out[0].len());
        output.extend_from_slice(&waves_out[0][..take]);
    }

    Ok(output)
}
