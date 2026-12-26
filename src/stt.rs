use anyhow::{anyhow, Context, Result};
use ndarray::{Array1, Array2, Array3};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::TensorRef;
use rustfft::{num_complex::Complex, FftPlanner};
use std::f32::consts::PI;
use std::fs;
use std::path::Path;

const SAMPLE_RATE: usize = 16_000;
const N_FFT: usize = 512;
const WIN_LEN: usize = 400; // 25 ms
const HOP_LEN: usize = 160; // 10 ms
const N_MELS: usize = 80;
const PREEMPH: f32 = 0.97;

pub struct IndicConformerStt {
    _env: ort::environment::Environment,
    session: Session,
    tokens: Vec<String>,
    blank_id: usize,
    mel_filters: Array2<f32>,
    hann_window: Vec<f32>,
}

impl IndicConformerStt {
    pub fn load(model_path: &Path, tokens_path: &Path) -> Result<Self> {
        let env = ort::init()
            .with_name("mukhlay")
            .build()
            .map_err(|e| anyhow!("ORT init error: {e}"))?;
        let session = Session::builder(&env)
            .map_err(|e| anyhow!("ORT SessionBuilder error: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| anyhow!("ORT optimization level error: {e}"))?
            .with_intra_threads(4)
            .map_err(|e| anyhow!("ORT intra threads error: {e}"))?
            .commit_from_file(model_path)
            .map_err(|e| anyhow!("Failed to load ONNX model from {}: {e}", model_path.display()))?;

        log::info!(
            "Loaded ONNX model. Inputs: {:?}, Outputs: {:?}",
            session.inputs().iter().map(|i| i.name()).collect::<Vec<_>>(),
            session.outputs().iter().map(|o| o.name()).collect::<Vec<_>>()
        );

        let raw_tokens = fs::read_to_string(tokens_path)
            .with_context(|| format!("Failed to read tokens from {}", tokens_path.display()))?;

        let mut max_id = 0usize;
        let mut parsed = Vec::new();
        let mut blank_id = None;

        for line in raw_tokens.lines() {
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            if let Some((tok, id_str)) = line.rsplit_once(' ') {
                if let Ok(id) = id_str.parse::<usize>() {
                    max_id = max_id.max(id);
                    if tok == "<blk>" || tok == "<blank>" {
                        blank_id = Some(id);
                    }
                    parsed.push((id, tok.to_string()));
                }
            }
        }

        let mut tokens = vec![String::new(); max_id + 1];
        for (id, tok) in parsed {
            tokens[id] = tok;
        }
        let blank_id = blank_id.unwrap_or(tokens.len().saturating_sub(1));

        let mel_filters = build_mel_filterbank(SAMPLE_RATE, N_FFT, N_MELS, 0.0, 8000.0);
        let hann_window = build_hann_window(WIN_LEN);

        Ok(Self {
            _env: env,
            session,
            tokens,
            blank_id,
            mel_filters,
            hann_window,
        })
    }

    pub fn transcribe(&mut self, samples_16k: &[f32]) -> Result<String> {
        if samples_16k.len() < WIN_LEN {
            return Ok(String::new());
        }

        let rms = (samples_16k.iter().map(|&s| s * s).sum::<f32>() / samples_16k.len() as f32).sqrt();
        if rms < 1e-4 {
            return Ok(String::new());
        }

        let features = self.extract_nemo_fbank(samples_16k);
        let n_frames = features.shape()[1];
        if n_frames == 0 {
            return Ok(String::new());
        }

        // Shape: [1, 80, T]
        let input_feats: Array3<f32> = features.insert_axis(ndarray::Axis(0));
        let input_len: Array1<i64> = Array1::from_vec(vec![n_frames as i64]);

        let feats_ref = TensorRef::from_array_view(&input_feats)?;
        let len_ref = TensorRef::from_array_view(&input_len)?;

        let input_names: Vec<String> = self
            .session
            .inputs()
            .iter()
            .map(|i| i.name().to_string())
            .collect();
        if input_names.len() < 2 {
            return Err(anyhow!(
                "Expected at least 2 ONNX inputs, got {:?}",
                input_names
            ));
        }

        let outputs = self.session.run(ort::inputs![
            input_names[0].as_str() => feats_ref,
            input_names[1].as_str() => len_ref,
        ])?;

        let (_shape, data) = outputs[0].try_extract_tensor::<f32>()?;
        let shape = _shape;
        if shape.len() != 3 {
            return Err(anyhow!("Unexpected output rank: {:?}", shape));
        }
        let time_steps = shape[1] as usize;
        let vocab_size = shape[2] as usize;

        let mut prev_id: Option<usize> = None;
        let mut piece = String::new();

        for t in 0..time_steps {
            let row = &data[t * vocab_size..(t + 1) * vocab_size];
            let mut best_id = 0usize;
            let mut best_val = f32::NEG_INFINITY;
            for (i, &val) in row.iter().enumerate() {
                if val > best_val {
                    best_val = val;
                    best_id = i;
                }
            }

            if Some(best_id) != prev_id {
                if best_id != self.blank_id && best_id < self.tokens.len() {
                    let tok = &self.tokens[best_id];
                    if tok != "<unk>" && tok != "<blk>" {
                        piece.push_str(tok);
                    }
                }
                prev_id = Some(best_id);
            }
        }

        let text = piece.replace('\u{2581}', " ").trim().to_string();
        Ok(text)
    }

    fn extract_nemo_fbank(&self, samples: &[f32]) -> Array2<f32> {
        // 1. Pre-emphasis
        let mut pre = Vec::with_capacity(samples.len());
        pre.push(samples[0]);
        for i in 1..samples.len() {
            pre.push(samples[i] - PREEMPH * samples[i - 1]);
        }

        // 2. Center-pad by N_FFT / 2 on both sides (matching torch.stft center=True / NeMo)
        let pad = N_FFT / 2;
        let mut padded = vec![0.0f32; pre.len() + 2 * pad];
        padded[pad..pad + pre.len()].copy_from_slice(&pre);

        let n_frames = (padded.len() - WIN_LEN) / HOP_LEN + 1;
        let n_bins = N_FFT / 2 + 1;

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N_FFT);
        let mut fft_buf = vec![Complex::new(0.0f32, 0.0f32); N_FFT];
        let mut power_spec = Array2::<f32>::zeros((n_bins, n_frames));

        let win_offset = (N_FFT - WIN_LEN) / 2;

        for frame_idx in 0..n_frames {
            let start = frame_idx * HOP_LEN;
            for c in &mut fft_buf {
                *c = Complex::new(0.0, 0.0);
            }
            for i in 0..WIN_LEN {
                fft_buf[win_offset + i] = Complex::new(padded[start + i] * self.hann_window[i], 0.0);
            }
            fft.process(&mut fft_buf);

            for b in 0..n_bins {
                let c = fft_buf[b];
                power_spec[[b, frame_idx]] = c.re * c.re + c.im * c.im;
            }
        }

        // 3. Apply Mel filterbank: [N_MELS, n_bins] x [n_bins, n_frames] -> [N_MELS, n_frames]
        let mut mel_spec = self.mel_filters.dot(&power_spec);

        // 4. Log mel (NeMo log_zero_guard_value = 2^-24)
        let guard = 2.0f32.powi(-24);
        mel_spec.mapv_inplace(|v| (v + guard).ln());

        // 5. Per-feature normalization across time
        for m in 0..N_MELS {
            let mut sum = 0.0f32;
            for t in 0..n_frames {
                sum += mel_spec[[m, t]];
            }
            let mean = sum / n_frames as f32;

            let mut var_sum = 0.0f32;
            for t in 0..n_frames {
                let d = mel_spec[[m, t]] - mean;
                var_sum += d * d;
            }
            let std = if n_frames > 1 {
                (var_sum / (n_frames - 1) as f32).sqrt()
            } else {
                0.0
            };
            let denom = std + 1e-5;
            for t in 0..n_frames {
                mel_spec[[m, t]] = (mel_spec[[m, t]] - mean) / denom;
            }
        }

        mel_spec
    }
}

fn build_hann_window(len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / len as f32).cos()))
        .collect()
}

/// Slaney-scale Mel filterbank matching librosa / NeMo AudioToMelSpectrogramPreprocessor.
fn hz_to_mel_slaney(hz: f32) -> f32 {
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let logstep = (6.4f32).ln() / 27.0;
    if hz >= min_log_hz {
        min_log_mel + (hz / min_log_hz).ln() / logstep
    } else {
        hz / f_sp
    }
}

fn mel_to_hz_slaney(mel: f32) -> f32 {
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0;
    let min_log_mel = min_log_hz / f_sp;
    let logstep = (6.4f32).ln() / 27.0;
    if mel >= min_log_mel {
        min_log_hz * (logstep * (mel - min_log_mel)).exp()
    } else {
        f_sp * mel
    }
}

fn build_mel_filterbank(
    sample_rate: usize,
    n_fft: usize,
    n_mels: usize,
    fmin: f32,
    fmax: f32,
) -> Array2<f32> {
    let n_bins = n_fft / 2 + 1;
    let mut weights = Array2::<f32>::zeros((n_mels, n_bins));

    let fft_freqs: Vec<f32> = (0..n_bins)
        .map(|b| (b as f32) * (sample_rate as f32) / (n_fft as f32))
        .collect();

    let mel_min = hz_to_mel_slaney(fmin);
    let mel_max = hz_to_mel_slaney(fmax);

    let mel_pts: Vec<f32> = (0..=(n_mels + 1))
        .map(|i| mel_min + (mel_max - mel_min) * (i as f32) / ((n_mels + 1) as f32))
        .collect();
    let hz_pts: Vec<f32> = mel_pts.into_iter().map(mel_to_hz_slaney).collect();

    for m in 0..n_mels {
        let f_left = hz_pts[m];
        let f_center = hz_pts[m + 1];
        let f_right = hz_pts[m + 2];
        let enorm = 2.0 / (f_right - f_left);

        for (b, &freq) in fft_freqs.iter().enumerate() {
            let lower = (freq - f_left) / (f_center - f_left);
            let upper = (f_right - freq) / (f_right - f_center);
            let val = lower.min(upper).max(0.0) * enorm;
            weights[[m, b]] = val;
        }
    }

    weights
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_manager::ModelPaths;

    #[test]
    fn test_load_and_transcribe_silence() {
        let paths = ModelPaths::resolve().unwrap();
        if !paths.is_ready() {
            return;
        }
        let mut stt = IndicConformerStt::load(&paths.model_onnx, &paths.tokens_txt).unwrap();
        let silence = vec![0.0f32; 16_000];
        let text = stt.transcribe(&silence).unwrap();
        assert_eq!(text, "");
    }
}
