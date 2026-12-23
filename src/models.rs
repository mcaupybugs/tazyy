use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

pub struct Model {
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

pub const SPEECH: Model = Model {
    file: "parakeet-unified-en-0.6b-Q4_K_M.gguf",
    url: "https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf/resolve/843b1b175ace04f5a89d379c79e2518c0d065b25/parakeet-unified-en-0.6b-Q4_K_M.gguf",
    sha256: "a8bf3de2b393bd14ead5a858c3748d5e3b07a20fdeabdd3b498fba4f463fa929",
    size: 477_274_496,
};

pub const CLEANUP: Model = Model {
    file: "Qwen3.5-2B-Q4_K_M.gguf",
    url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf",
    sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
    size: 1_280_835_840,
};

impl Model {
    pub fn path(&self, data: &Path) -> PathBuf {
        data.join("models").join(self.file)
    }

    pub fn installed(&self, data: &Path) -> bool {
        fs::metadata(self.path(data)).is_ok_and(|file| file.len() == self.size)
    }

    pub fn remove(&self, data: &Path) -> Result<()> {
        Ok(fs::remove_file(self.path(data))?)
    }

    /// Resumes where an earlier attempt stopped. `done` counts the bytes on disk.
    pub fn download(&self, data: &Path, done: &AtomicU64) -> Result<()> {
        let path = self.path(data);
        fs::create_dir_all(path.parent().unwrap())?;
        let part = path.with_extension("part");

        let mut have = fs::metadata(&part).map_or(0, |file| file.len());
        if have > self.size {
            fs::remove_file(&part)?;
            have = 0;
        }
        if have < self.size {
            let response = ureq::get(self.url)
                .header("Range", format!("bytes={have}-"))
                .call()
                .context("could not reach the download server")?;
            if response.status() != 206 {
                have = 0;
            }
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .append(have > 0)
                .truncate(have == 0)
                .open(&part)?;
            done.store(have, Ordering::Relaxed);

            let mut body = response.into_body().into_reader();
            let mut buffer = vec![0; 1 << 20];
            loop {
                let read = body.read(&mut buffer).context("the download was interrupted")?;
                if read == 0 {
                    break;
                }
                file.write_all(&buffer[..read]).context("could not save the model")?;
                done.fetch_add(read as u64, Ordering::Relaxed);
            }
        }

        if fs::metadata(&part)?.len() < self.size {
            bail!("the download was interrupted");
        }
        if hash(&part)? != self.sha256 {
            fs::remove_file(&part)?;
            bail!("the download was damaged");
        }
        fs::rename(&part, &path)?;
        Ok(())
    }
}

fn hash(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_files() {
        let path = std::env::temp_dir().join("tazyy-hash-test");
        fs::write(&path, "abc").unwrap();
        let sum = hash(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(sum, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
