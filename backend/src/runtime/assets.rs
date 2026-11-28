//! Verified model installation for online and offline machines.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use reqwest::Client;
use sha2::{Digest, Sha256};
use tokio::{io::AsyncWriteExt, task::spawn_blocking};

use super::{
    catalog::{self, Asset, ModelBuild, ModelPreset},
    error::AssetError,
};
use crate::{FileLock, MediaFile};

const STAGING_FILE: &str = ".leo-model-download.partial";

/// Paths passed to llama.cpp after both members of the pinned release have been verified.
#[derive(Debug)]
pub struct ModelFiles {
    pub weights: PathBuf,
    pub projector: PathBuf,
}

/// Verify local copies and download missing assets. Byte progress is reported only for installs.
pub async fn ensure_model(
    cache_root: &Path,
    preset: ModelPreset,
    progress: impl FnMut(u64, u64),
) -> Result<ModelFiles, AssetError> {
    let build = catalog::build(preset);
    let source = format!(
        "https://huggingface.co/{}/resolve/{}",
        build.repository, build.revision
    );
    install(&preset.directory(cache_root), build, &source, progress).await
}

async fn install(
    directory: &Path,
    build: &ModelBuild,
    source: &str,
    mut progress: impl FnMut(u64, u64),
) -> Result<ModelFiles, AssetError> {
    let entries = [build.weights, build.projector];
    let total = entries.iter().map(|file| file.bytes).sum();
    // Verification can read many gigabytes. Wait for other installers and hash off the UI runtime.
    let root = directory.to_owned();
    let (_lock, missing) = spawn_blocking(move || inspect(&root, &entries)).await??;
    let required = missing.iter().map(|file| file.bytes).sum::<u64>();
    let mut completed = total - required;
    if let Some(first) = missing.first() {
        progress(completed, total);
        let failure = |source: reqwest::Error| AssetError::Download {
            name: first.name,
            directory: directory.to_owned(),
            source: source.without_url(),
        };
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(90))
            .build()
            .map_err(failure)?;
        for file in missing {
            download(&client, source, directory, file, |bytes| {
                progress(completed + bytes, total);
            })
            .await?;
            completed += file.bytes;
            progress(completed, total);
        }
    }
    Ok(ModelFiles {
        weights: directory.join(build.weights.name),
        projector: directory.join(build.projector.name),
    })
}

fn inspect(directory: &Path, entries: &[Asset; 2]) -> Result<(FileLock, Vec<Asset>), AssetError> {
    fs::create_dir_all(directory)?;
    let lock = FileLock::acquire(
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(directory.join(".install.lock"))?,
    )?;
    // A killed installer may leave several GiB of incomplete bytes. Only it used this path.
    match fs::remove_file(directory.join(STAGING_FILE)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let mut missing = Vec::new();
    for &asset in entries {
        match MediaFile::inspect(&directory.join(asset.name)) {
            Ok(file) if file.byte_length() == asset.bytes && file.sha256()? == asset.sha256 => {}
            Ok(_) => missing.push(asset),
            Err(e) if e.kind() == io::ErrorKind::NotFound => missing.push(asset),
            Err(e) => return Err(e.into()),
        }
    }
    if !missing.is_empty() {
        let needed = missing.iter().map(|asset| asset.bytes).sum::<u64>();
        let space = rustix::fs::statvfs(directory).map_err(io::Error::from)?;
        let available = space.f_bavail.saturating_mul(space.f_frsize);
        if needed > available {
            return Err(AssetError::Space {
                directory: directory.to_owned(),
                needed_gib: needed as f64 / (1_u64 << 30) as f64,
                available_gib: available as f64 / (1_u64 << 30) as f64,
            });
        }
    }
    Ok((lock, missing))
}

async fn download(
    client: &Client,
    source: &str,
    directory: &Path,
    asset: Asset,
    mut progress: impl FnMut(u64),
) -> Result<(), AssetError> {
    let failure = |err: reqwest::Error| AssetError::Download {
        name: asset.name,
        directory: directory.to_owned(),
        // Hugging Face redirects to a time-limited CDN URL that can contain a signed query.
        source: err.without_url(),
    };
    let mut response = client
        .get(format!("{source}/{}", asset.name))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failure)?;
    if response.content_length().is_some_and(|n| n != asset.bytes) {
        return Err(AssetError::Integrity(asset.name));
    }
    let (file, temporary) = tempfile::Builder::new()
        .prefix(STAGING_FILE)
        .rand_bytes(0)
        .tempfile_in(directory)?
        .into_parts();
    let mut output =
        tokio::io::BufWriter::with_capacity(1024 * 1024, tokio::fs::File::from_std(file));
    let mut digest = Sha256::new();
    let mut count = 0;
    let mut updated = Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(failure)? {
        count += chunk.len() as u64;
        if count > asset.bytes {
            return Err(AssetError::Integrity(asset.name));
        }
        output.write_all(&chunk).await?;
        digest.update(&chunk);
        if updated.elapsed() >= Duration::from_millis(250) {
            progress(count);
            updated = Instant::now();
        }
    }
    if count != asset.bytes || format!("{:x}", digest.finalize()) != asset.sha256 {
        return Err(AssetError::Integrity(asset.name));
    }
    output.flush().await?;
    output.get_ref().sync_all().await?;
    // Replacing a damaged offline copy is safe only after the new bytes have passed verification.
    temporary
        .persist(directory.join(asset.name))
        .map_err(|error| error.error)?;
    File::open(directory)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/assets.rs"]
mod tests;
