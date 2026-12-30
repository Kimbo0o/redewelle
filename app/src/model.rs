//! Description, download and verification of the Whisper model.

use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use sha2::{Digest, Sha256};

use crate::i18n::{language, tr};

/// How long a download may receive nothing. Otherwise a dead network would block all dictation.
const STALL: Duration = Duration::from_secs(30);

pub struct Model {
    pub id: &'static str,
    /// Name in the settings, in English and German.
    pub labels: [&'static str; 2],
    pub file: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Multilingual Whisper models, most accurate first (ADR 0002).
pub const MODELS: [Model; 3] = [
    Model {
        id: "large-v3-turbo",
        labels: [
            "Accurate: large-v3-turbo (574 MB, needs a graphics card)",
            "Genau: large-v3-turbo (574 MB, braucht eine Grafikkarte)",
        ],
        file: "ggml-large-v3-turbo-q5_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
        size: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
    Model {
        id: "small",
        labels: ["Balanced: small (488 MB)", "Ausgewogen: small (488 MB)"],
        file: "ggml-small.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
        size: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    Model {
        id: "base",
        labels: [
            "Small: base (148 MB, less accurate)",
            "Klein: base (148 MB, ungenauer)",
        ],
        file: "ggml-base.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
        size: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
];

/// On Windows, Redewelle only uses the CPU so far, where the large model would be too slow.
pub const DEFAULT_MODEL: &str = if cfg!(target_os = "windows") {
    "small"
} else {
    "large-v3-turbo"
};

/// An unknown ID yields the default model.
pub fn find(id: &str) -> &'static Model {
    let by_id = |id| MODELS.iter().find(|m| m.id == id);
    by_id(id)
        .or_else(|| by_id(DEFAULT_MODEL))
        .expect("the default model is in the list")
}

/// Silero VAD, detects whether anyone is speaking at all.
pub const SPEECH_MODEL: Model = Model {
    id: "silero-vad",
    labels: [""; 2],
    file: "ggml-silero-v6.2.0.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v6.2.0.bin",
    size: 885_098,
    sha256: "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
};

impl Model {
    pub fn label(&self) -> &'static str {
        self.labels[language() as usize]
    }

    /// Returns the path to the model and downloads it if it is missing.
    pub fn ensure(&self, dir: &Path, progress: impl FnMut(u64)) -> Result<PathBuf, String> {
        let path = dir.join(self.file);
        if fs::metadata(&path).is_ok_and(|m| m.len() == self.size) {
            return Ok(path);
        }
        let source = fetch(self.url, STALL).map_err(|e| failed(&e))?;
        self.store(source, &path, progress)?;
        Ok(path)
    }

    /// Writes to a side file first, so that half a model is never left behind.
    fn store(
        &self,
        mut source: impl Read,
        path: &Path,
        mut progress: impl FnMut(u64),
    ) -> Result<(), String> {
        let error = |e: std::io::Error| failed(&e);
        fs::create_dir_all(path.parent().expect("the model path has a folder")).map_err(error)?;
        let part = path.with_extension("part");
        let mut file = File::create(&part).map_err(error)?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 256 * 1024];
        let mut done = 0;
        loop {
            let n = source.read(&mut buffer).map_err(error)?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n]).map_err(error)?;
            hash.update(&buffer[..n]);
            done += n as u64;
            progress(done);
        }
        file.sync_all().map_err(error)?;
        drop(file);
        let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if digest != self.sha256 {
            let _ = fs::remove_file(&part);
            return Err(tr!(
                "Model download damaged: checksum does not match",
                "Modell-Download beschädigt: Prüfsumme stimmt nicht",
            ));
        }
        fs::rename(&part, path).map_err(error)
    }
}

fn failed(e: &dyn std::fmt::Display) -> String {
    tr!(
        "Model download failed: {e}",
        "Modell-Download fehlgeschlagen: {e}",
    )
}

/// Gives up if the server sends nothing for `stall`, no matter how long the download takes.
fn fetch(url: &str, stall: Duration) -> Result<impl Read, ureq::Error> {
    let response = ureq::get(url)
        .config()
        .timeout_resolve(Some(stall))
        .timeout_connect(Some(stall))
        .timeout_per_read(Some(stall))
        .build()
        .call()?;
    Ok(response.into_body().into_reader())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST: Model = Model {
        id: "test",
        labels: [""; 2],
        file: "test.bin",
        url: "",
        size: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn default_model_exists() {
        assert_eq!(find(DEFAULT_MODEL).id, DEFAULT_MODEL);
        assert_eq!(find("does not exist").id, DEFAULT_MODEL);
    }

    #[test]
    fn gives_up_when_the_download_stalls() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let (done, wait) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let (mut client, _) = server.accept().unwrap();
            let _ = client.read(&mut [0; 4096]);
            let _ = client.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\na");
            // Keep the connection open without sending the rest.
            let _ = wait.recv();
        });
        let start = std::time::Instant::now();
        let mut source = fetch(&url, Duration::from_millis(200)).unwrap();
        assert!(source.read_to_end(&mut Vec::new()).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(done);
    }

    #[test]
    fn keeps_only_verified_downloads() {
        let dir = std::env::temp_dir().join(format!("redewelle-model-{}", std::process::id()));
        let path = dir.join(TEST.file);
        assert!(TEST.store(&b"abX"[..], &path, |_| ()).is_err());
        assert!(!path.exists() && !path.with_extension("part").exists());
        TEST.store(&b"abc"[..], &path, |_| ()).unwrap();
        // Nothing is downloaded if it is already there (the URL is empty).
        assert_eq!(TEST.ensure(&dir, |_| ()).unwrap(), path);
        fs::remove_dir_all(dir).unwrap();
    }
}
