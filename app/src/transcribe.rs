//! Umwandlung von Sprache in Text mit whisper.cpp.

use std::path::Path;

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::audio::{WHISPER_RATE, loudest};

/// Lenkt die Schreibweise englischer Begriffe in deutschen Sätzen.
const PROMPT: &str = "Ich habe den Branch gepusht und einen Pull Request erstellt. \
    Nach dem Code Review kommt der Commit in den Main Branch.";
/// Kürzere Aufnahmen gelten als versehentlicher Tastendruck.
const MIN_SAMPLES: usize = WHISPER_RATE as usize * 3 / 10;
/// Darunter ist es Stille. Whisper erfindet dafür sonst Text.
const SILENCE: f32 = 0.002;

pub struct Transcriber {
    context: WhisperContext,
}

impl Transcriber {
    pub fn load(path: &Path) -> Result<Self, String> {
        whisper_rs::install_logging_hooks();
        WhisperContext::new_with_params(path, WhisperContextParameters::default())
            .map(|context| Self { context })
            .map_err(|e| format!("Modell lässt sich nicht laden: {e}"))
    }

    /// Liefert `None`, wenn nichts gesprochen wurde.
    pub fn transcribe(&self, mut samples: Vec<f32>) -> Result<Option<String>, String> {
        if samples.len() < MIN_SAMPLES || loudest(&samples) < SILENCE {
            return Ok(None);
        }
        // whisper.cpp verweigert Aufnahmen unter einer Sekunde.
        samples.resize(samples.len().max(WHISPER_RATE as usize * 11 / 10), 0.0);

        let error = |e| format!("Umwandlung fehlgeschlagen: {e}");
        let mut state = self.context.create_state().map_err(error)?;
        let mut params = FullParams::new(SamplingStrategy::BeamSearch {
            beam_size: 5,
            patience: -1.0,
        });
        params.set_language(Some("de"));
        params.set_initial_prompt(PROMPT);
        params.set_suppress_nst(true);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        // Hyperthreading bringt whisper.cpp nichts.
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get() / 2);
        params.set_n_threads(threads.clamp(1, 8) as i32);
        state.full(params, &samples).map_err(error)?;

        let text: String = state.as_iter().map(|s| s.to_string()).collect();
        Ok(Some(tidy(&text)).filter(|t| !t.is_empty()))
    }
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidies_whitespace() {
        assert_eq!(
            tidy(" Hallo  Welt.\n Neuer Satz. "),
            "Hallo Welt. Neuer Satz."
        );
    }

    /// Braucht Modell und Aufnahme (16 kHz, mono, 16 Bit):
    /// `WHISPR_TEST_MODEL=… WHISPR_TEST_WAV=… cargo test -- --ignored --nocapture`
    #[test]
    #[ignore = "braucht Modell und Aufnahme"]
    fn transcribes_file() {
        let env = |name| std::env::var(name).expect(name);
        let wav = std::fs::read(env("WHISPR_TEST_WAV")).unwrap();
        let samples = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
            .collect();
        let transcriber = Transcriber::load(Path::new(&env("WHISPR_TEST_MODEL"))).unwrap();
        let start = std::time::Instant::now();
        let text = transcriber.transcribe(samples).unwrap().unwrap();
        println!("{:?}: {text}", start.elapsed());
        assert!(transcriber.transcribe(vec![0.0; 32_000]).unwrap().is_none());
    }
}
