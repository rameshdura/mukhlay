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

    pub fn is_ready(&self) -> bool {
        let model_ok = fs::metadata(&self.model_onnx)
            .map(|m| m.len() > 10 * 1024 * 1024)
            .unwrap_or(false);
        let tokens_ok = fs::metadata(&self.tokens_txt)
            .map(|m| m.len() > 100)
            .unwrap_or(false);
        model_ok && tokens_ok
    }

    pub fn ensure_downloaded<F>(&self, mut on_progress: F) -> Result<()>
    where
        F: FnMut(DownloadProgress),
    {
        fs::create_dir_all(&self.dir)?;

        let items = [
            ("tokens.txt", TOKENS_URL, &self.tokens_txt, 100u64),
            ("LICENSE.txt", LICENSE_URL, &self.license_txt, 10u64),
            ("model.int8.onnx", MODEL_URL, &self.model_onnx, 10 * 1024 * 1024),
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
            download_file(&client, name, url, dest, &mut on_progress)?;
        }

        Ok(())
    }
}

fn download_file<F>(
    client: &reqwest::blocking::Client,
    name: &str,
    url: &str,
    dest: &PathBuf,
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

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part_path, dest)?;
    Ok(())
}
