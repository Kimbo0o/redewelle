//! Speech to text with whisper.cpp.

use std::path::Path;

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperVadContext,
    WhisperVadContextParams, WhisperVadParams,
};

use crate::{
    audio::WHISPER_RATE,
    i18n::{Language, tr},
};

/// Guides the spelling of technical terms, in German sentences too.
fn prompt(language: Language) -> &'static str {
    match language {
        Language::English => {
            "I pushed the branch and opened a pull request. \
            After the code review, the commit goes into the main branch."
        }
        Language::German => {
            "Ich habe den Branch gepusht und einen Pull Request erstellt. \
            Nach dem Code Review kommt der Commit in den Main Branch."
        }
    }
}

/// Shorter recordings count as an accidental key press.
const MIN_SAMPLES: usize = WHISPER_RATE as usize * 3 / 10;
/// This much is kept before and after the speech, so that no syllable is lost.
const MARGIN: usize = WHISPER_RATE as usize / 4;

pub struct Transcriber {
    context: WhisperContext,
    speech: WhisperVadContext,
}

impl Transcriber {
    pub fn load(model: &Path, speech_model: &Path) -> Result<Self, String> {
        whisper_rs::install_logging_hooks();
        let error = |e| {
            tr!(
                "Cannot load the model: {e}",
                "Modell lässt sich nicht laden: {e}"
            )
        };
        let context = WhisperContext::new_with_params(model, WhisperContextParameters::default())
            .map_err(error)?;
        let speech_model = speech_model
            .to_str()
            .ok_or_else(|| tr!("Invalid model path", "Ungültiger Modellpfad"))?;
        let speech = WhisperVadContext::new(speech_model, WhisperVadContextParams::default())
            .map_err(error)?;
        Ok(Self { context, speech })
    }

    /// Cuts off silence at the start and end. `None` if nobody speaks: Whisper would otherwise
    /// make up text for silence and noise, often taken from the prompt.
    fn trim_silence(&mut self, samples: &[f32]) -> Result<Option<Vec<f32>>, String> {
        let segments = self
            .speech
            .segments_from_samples(WhisperVadParams::default(), samples)
            .map_err(|e| {
                tr!(
                    "Speech detection failed: {e}",
                    "Spracherkennung fehlgeschlagen: {e}"
                )
            })?;
        // Times are in hundredths of a second.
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

    /// Returns `None` if nothing was said.
    pub fn transcribe(
        &mut self,
        samples: &[f32],
        language: Language,
    ) -> Result<Option<String>, String> {
        if samples.len() < MIN_SAMPLES {
            return Ok(None);
        }
        let Some(mut samples) = self.trim_silence(samples)? else {
            return Ok(None);
        };
        // whisper.cpp refuses recordings shorter than one second.
        samples.resize(samples.len().max(WHISPER_RATE as usize * 11 / 10), 0.0);

        let error = |e| {
            tr!(
                "Transcription failed: {e}",
                "Umwandlung fehlgeschlagen: {e}"
            )
        };
        let mut state = self.context.create_state().map_err(error)?;
        let mut params = FullParams::new(SamplingStrategy::BeamSearch {
            beam_size: 5,
            patience: -1.0,
        });
        params.set_language(Some(language.code()));
        params.set_initial_prompt(prompt(language));
        params.set_suppress_nst(true);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        // whisper.cpp does not benefit from hyper-threading.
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

    /// Steady noise like that of a microphone in a quiet room.
    fn noise(seconds: usize, level: f32) -> Vec<f32> {
        let mut state = 1u32;
        std::iter::repeat_with(|| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state as f32 / u32::MAX as f32 * 2.0 - 1.0) * level
        })
        .take(seconds * WHISPER_RATE as usize)
        .collect()
    }

    /// Needs a folder with the models and the recordings `test.wav` (German) and `test-en.wav`
    /// (English), 16 kHz, mono, 16 bit, each with one sentence containing "Pull Request":
    /// `REDEWELLE_TEST_MODEL=base REDEWELLE_TEST_DIR=… cargo test --release -- --ignored --nocapture hears_only_speech`
    #[test]
    #[ignore = "needs models and a recording"]
    fn hears_only_speech() {
        let dir = std::path::PathBuf::from(std::env::var("REDEWELLE_TEST_DIR").unwrap());
        let load = |model: &crate::model::Model| dir.join(model.file);
        let mut transcriber = Transcriber::load(
            &load(crate::model::find(
                &std::env::var("REDEWELLE_TEST_MODEL").unwrap_or("base".into()),
            )),
            &load(&crate::model::SPEECH_MODEL),
        )
        .unwrap();

        for (language, file) in [
            (Language::German, "test.wav"),
            (Language::English, "test-en.wav"),
        ] {
            check(&mut transcriber, language, &read_wav(&dir.join(file)));
        }
    }

    fn read_wav(path: &Path) -> Vec<f32> {
        std::fs::read(path).unwrap()[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
            .collect()
    }

    fn check(transcriber: &mut Transcriber, language: Language, speech: &[f32]) {
        for level in [0.0, 0.005, 0.02, 0.08] {
            let text = transcriber.transcribe(&noise(4, level), language).unwrap();
            println!("Noise {level}: {text:?}");
            assert_eq!(text, None);
        }

        let start = std::time::Instant::now();
        let alone = transcriber.transcribe(speech, language).unwrap().unwrap();
        println!("{language:?} speech after {:?}: {alone}", start.elapsed());
        assert!(alone.to_lowercase().contains("pull request"));

        // Pauses before and after are dropped without cutting into the sentence.
        let padded = [&noise(3, 0.005), speech, &noise(5, 0.005)].concat();
        let cut = transcriber.trim_silence(&padded).unwrap().unwrap();
        let seconds = |samples: &[f32]| samples.len() as f32 / WHISPER_RATE as f32;
        println!("{:.2} s to {:.2} s", seconds(&padded), seconds(&cut));
        assert!((seconds(&cut) - seconds(speech)).abs() < 0.6);
        let text = transcriber.transcribe(&padded, language).unwrap().unwrap();
        println!("With pauses: {text}");
        assert!(text.to_lowercase().contains("pull request"));
        assert!(text.split_whitespace().count() <= alone.split_whitespace().count() + 1);
    }
}
