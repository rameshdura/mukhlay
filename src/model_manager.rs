use anyhow::{Context, Result};
use directories::BaseDirs;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;

pub const MODEL_URL: &str = "https://dl.yohostudios.com/models/rameshdura-dev.YohoNepali.models.indicconformer/1.1.0/model.int8.onnx";
pub const TOKENS_URL: &str = "https://dl.yohostudios.com/models/rameshdura-dev.YohoNepali.models.indicconformer/1.1.0/tokens.txt";
pub const LICENSE_URL: &str = "https://dl.yohostudios.com/models/rameshdura-dev.YohoNepali.models.indicconformer/1.1.0/LICENSE.txt";

#[derive(Debug, Clone)]
pub struct ModelPaths {
    pub dir: PathBuf,
    pub model_onnx: PathBuf,
    pub tokens_txt: PathBuf,
    pub license_txt: PathBuf,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub file_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

/// Minimum plausible sizes. A file below its floor is treated as a
/// truncated/corrupt download and fetched again, never loaded.
pub const MODEL_MIN_BYTES: u64 = 10 * 1024 * 1024;
pub const TOKENS_MIN_BYTES: u64 = 100;
pub const LICENSE_MIN_BYTES: u64 = 10;

/// Snapshot of the on-disk model files, for the Setup checks card.
#[derive(Debug, Clone)]
pub struct ModelStatus {
    /// Model + tokens present and plausibly complete (license is not blocking).
    pub ready: bool,
    pub model_bytes: u64,
    pub tokens_bytes: u64,
    pub license_bytes: u64,
    /// Human names of missing/incomplete files, e.g. "model.int8.onnx".
    pub missing: Vec<&'static str>,
    /// A leftover `.part` file from an interrupted download.
    pub partial_download: bool,
}

impl ModelStatus {
    pub fn detail(&self) -> String {
        if self.ready {
            format!(
                "Downloaded ({:.1} MB)",
                self.model_bytes as f64 / (1024.0 * 1024.0)
            )
        } else if self.partial_download {
            "Download interrupted — resume it".to_string()
        } else if self.missing.is_empty() {
            "Not downloaded".to_string()
        } else {
            format!("Missing: {}", self.missing.join(", "))
        }
    }
}

fn file_len(path: &PathBuf) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

impl ModelPaths {
    pub fn resolve() -> Result<Self> {
        let base = BaseDirs::new().context("Failed to resolve local app data directory")?;
        let dir = base
            .data_local_dir()
            .join("Mukhlay")
            .join("models")
            .join("indicconformer-ne-1.1.0");
        Ok(Self {
            model_onnx: dir.join("model.int8.onnx"),
            tokens_txt: dir.join("tokens.txt"),
            license_txt: dir.join("LICENSE.txt"),
            dir,
        })
    }

    pub fn status(&self) -> ModelStatus {
        let model_bytes = file_len(&self.model_onnx);
        let tokens_bytes = file_len(&self.tokens_txt);
        let license_bytes = file_len(&self.license_txt);
        let mut missing = Vec::new();
        if model_bytes < MODEL_MIN_BYTES {
            missing.push("model.int8.onnx");
        }
        if tokens_bytes < TOKENS_MIN_BYTES {
            missing.push("tokens.txt");
        }
        if license_bytes < LICENSE_MIN_BYTES {
            missing.push("LICENSE.txt");
        }
        let partial_download = [&self.model_onnx, &self.tokens_txt, &self.license_txt]
            .iter()
            .any(|p| p.with_extension("part").exists());
        ModelStatus {
            ready: model_bytes >= MODEL_MIN_BYTES && tokens_bytes >= TOKENS_MIN_BYTES,
            model_bytes,
            tokens_bytes,
            license_bytes,
            missing,
            partial_download,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.status().ready
    }

    /// Remove leftover `.part` files from interrupted downloads.
    pub fn cleanup_partial_downloads(&self) {
        for path in [&self.model_onnx, &self.tokens_txt, &self.license_txt] {
            let part = path.with_extension("part");
            if part.exists() {
                let _ = fs::remove_file(part);
            }
        }
    }

    pub fn ensure_downloaded<F>(&self, mut on_progress: F) -> Result<()>
    where
        F: FnMut(DownloadProgress),
    {
        fs::create_dir_all(&self.dir)?;
        self.cleanup_partial_downloads();

        let items = [
            ("tokens.txt", TOKENS_URL, &self.tokens_txt, TOKENS_MIN_BYTES),
            ("LICENSE.txt", LICENSE_URL, &self.license_txt, LICENSE_MIN_BYTES),
            ("model.int8.onnx", MODEL_URL, &self.model_onnx, MODEL_MIN_BYTES),
        ];

        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .build()?;

        for (name, url, dest, min_size) in items {
            let already_ok = fs::metadata(dest)
                .map(|m| m.len() >= min_size)
                .unwrap_or(false);
            if already_ok {
                continue;
            }
            download_file(&client, name, url, dest, min_size, &mut on_progress)?;
        }

        // Final verification: every file must be present and complete
        // before the model is handed to the loader.
        let status = self.status();
        if !status.ready || !status.missing.is_empty() {
            anyhow::bail!(
                "Model download incomplete: {}",
                status.missing.join(", ")
            );
        }
        Ok(())
    }
}

fn download_file<F>(
    client: &reqwest::blocking::Client,
    name: &str,
    url: &str,
    dest: &PathBuf,
    min_size: u64,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(DownloadProgress),
{
    let mut resp = client
        .get(url)
        .send()
        .with_context(|| format!("Failed to request {url}"))?
        .error_for_status()
        .with_context(|| format!("HTTP error downloading {url}"))?;

    let total_bytes = resp.content_length();
    let part_path = dest.with_extension("part");
    let mut file = File::create(&part_path)?;
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;

    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        downloaded += n as u64;
        on_progress(DownloadProgress {
            file_name: name.to_string(),
            downloaded_bytes: downloaded,
            total_bytes,
        });
    }
    file.flush()?;
    drop(file);

    // Integrity check: a short read or an HTML error page must never
    // replace a good file or count as a finished download.
    let complete = downloaded >= min_size
        && total_bytes.map(|t| downloaded >= t).unwrap_or(true);
    if !complete {
        let _ = fs::remove_file(&part_path);
        anyhow::bail!(
            "Download of {name} was incomplete ({downloaded} bytes); please retry"
        );
    }

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part_path, dest)?;
    Ok(())
}
