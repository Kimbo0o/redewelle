//! Umwandlung von Sprache in Text mit whisper.cpp.

use std::path::Path;

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperVadContext,
    WhisperVadContextParams, WhisperVadParams,
};

use crate::audio::WHISPER_RATE;

/// Lenkt die Schreibweise englischer Begriffe in deutschen Sätzen.
const PROMPT: &str = "Ich habe den Branch gepusht und einen Pull Request erstellt. \
    Nach dem Code Review kommt der Commit in den Main Branch.";
/// Kürzere Aufnahmen gelten als versehentlicher Tastendruck.
const MIN_SAMPLES: usize = WHISPER_RATE as usize * 3 / 10;
/// So viel bleibt vor und nach der Sprache stehen, damit keine Silbe fehlt.
const MARGIN: usize = WHISPER_RATE as usize / 4;

pub struct Transcriber {
    context: WhisperContext,
    speech: WhisperVadContext,
}

impl Transcriber {
    pub fn load(model: &Path, speech_model: &Path) -> Result<Self, String> {
        whisper_rs::install_logging_hooks();
        let error = |e| format!("Modell lässt sich nicht laden: {e}");
        let context = WhisperContext::new_with_params(model, WhisperContextParameters::default())
            .map_err(error)?;
        let speech_model = speech_model.to_str().ok_or("Ungültiger Modellpfad")?;
        let speech = WhisperVadContext::new(speech_model, WhisperVadContextParams::default())
            .map_err(error)?;
        Ok(Self { context, speech })
    }

    /// Schneidet Stille vorn und hinten ab. `None`, wenn niemand spricht: Whisper erfindet
    /// für Stille und Rauschen sonst Text, gern aus dem Start-Prompt.
    fn trim_silence(&mut self, samples: &[f32]) -> Result<Option<Vec<f32>>, String> {
        let segments = self
            .speech
            .segments_from_samples(WhisperVadParams::default(), samples)
            .map_err(|e| format!("Spracherkennung fehlgeschlagen: {e}"))?;
        // Zeitangaben in Hundertstelsekunden.
        let index = |time: f32| (time / 100.0 * WHISPER_RATE as f32) as usize;
        let range = segments.fold(None, |range: Option<(f32, f32)>, s| {
            Some(range.map_or((s.start, s.end), |(start, _)| (start, s.end)))
        });
        Ok(range.map(|(start, end)| {
            let start = index(start).saturating_sub(MARGIN);
            let end = (index(end) + MARGIN).min(samples.len());
            samples[start.min(end)..end].to_vec()
        }))
    }

    /// Liefert `None`, wenn nichts gesprochen wurde.
    pub fn transcribe(&mut self, samples: &[f32]) -> Result<Option<String>, String> {
        if samples.len() < MIN_SAMPLES {
            return Ok(None);
        }
        let Some(mut samples) = self.trim_silence(samples)? else {
            return Ok(None);
        };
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

    /// Gleichmäßiges Rauschen, wie es ein Mikrofon im stillen Raum liefert.
    fn noise(seconds: usize, level: f32) -> Vec<f32> {
        let mut state = 1u32;
        std::iter::repeat_with(|| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state as f32 / u32::MAX as f32 * 2.0 - 1.0) * level
        })
        .take(seconds * WHISPER_RATE as usize)
        .collect()
    }

    /// Braucht einen Ordner mit den Modellen und `test.wav` (16 kHz, mono, 16 Bit):
    /// `REDEWELLE_TEST_MODEL=base REDEWELLE_TEST_DIR=… cargo test --release -- --ignored --nocapture hears_only_speech`
    #[test]
    #[ignore = "braucht Modelle und Aufnahme"]
    fn hears_only_speech() {
        let dir = std::path::PathBuf::from(std::env::var("REDEWELLE_TEST_DIR").unwrap());
        let wav = std::fs::read(dir.join("test.wav")).unwrap();
        let speech: Vec<f32> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
            .collect();
        let load = |model: &crate::model::Model| dir.join(model.file);
        let mut transcriber = Transcriber::load(
            &load(crate::model::find(
                &std::env::var("REDEWELLE_TEST_MODEL").unwrap_or("base".into()),
            )),
            &load(&crate::model::SPEECH_MODEL),
        )
        .unwrap();

        for level in [0.0, 0.005, 0.02, 0.08] {
            let text = transcriber.transcribe(&noise(4, level)).unwrap();
            println!("Rauschen {level}: {text:?}");
            assert_eq!(text, None);
        }

        let start = std::time::Instant::now();
        let alone = transcriber.transcribe(&speech).unwrap().unwrap();
        println!("Sprache nach {:?}: {alone}", start.elapsed());
        assert!(alone.contains("Pull Request"));

        // Pausen davor und danach fallen weg, ohne etwas vom Satz abzuschneiden.
        let padded = [noise(3, 0.005), speech.clone(), noise(5, 0.005)].concat();
        let cut = transcriber.trim_silence(&padded).unwrap().unwrap();
        let seconds = |samples: &[f32]| samples.len() as f32 / WHISPER_RATE as f32;
        println!("{:.2} s auf {:.2} s", seconds(&padded), seconds(&cut));
        assert!((seconds(&cut) - seconds(&speech)).abs() < 0.6);
        let text = transcriber.transcribe(&padded).unwrap().unwrap();
        println!("Mit Pausen: {text}");
        assert!(text.contains("Pull Request"));
        assert!(text.split_whitespace().count() <= alone.split_whitespace().count() + 1);
    }
}
