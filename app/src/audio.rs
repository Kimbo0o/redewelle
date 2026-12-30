//! Microphone recording. The data stays in memory.

use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use cpal::{
    BufferSize, FromSample, SampleFormat, SizedSample, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rubato::{Fft, FixedSync, Resampler, audioadapter_buffers::owned::InterleavedOwned};
use serde::Serialize;

use crate::i18n::tr;

/// Whisper expects 16 kHz mono.
pub const WHISPER_RATE: u32 = 16_000;
/// Safeguard in case the release of the key is never reported.
const MAX_SECONDS: usize = 300;

#[derive(Serialize)]
pub struct Microphone {
    id: String,
    name: String,
}

fn host() -> cpal::Host {
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::PulseAudio) {
        return host;
    }
    cpal::default_host()
}

pub fn microphones() -> Result<Vec<Microphone>, String> {
    let devices = host().input_devices().map_err(|e| {
        tr!(
            "Cannot list microphones: {e}",
            "Mikrofone nicht lesbar: {e}"
        )
    })?;
    Ok(devices
        .filter_map(|device| {
            let id = device.id().ok()?.to_string();
            // PulseAudio also lists the output devices as sources that can be monitored.
            if cfg!(target_os = "linux") && id.ends_with(".monitor") {
                return None;
            }
            let name = device.description().ok()?.name().to_owned();
            Some(Microphone { id, name })
        })
        .collect())
}

pub struct Recording {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
}

impl Recording {
    pub fn start(microphone: Option<&str>) -> Result<Self, String> {
        let host = host();
        let device = match microphone {
            Some(id) => id
                .parse()
                .ok()
                .and_then(|id| host.device_by_id(&id))
                .ok_or_else(|| {
                    tr!(
                        "The chosen microphone is not connected",
                        "Das gewählte Mikrofon ist nicht angeschlossen",
                    )
                })?,
            None => host
                .default_input_device()
                .ok_or_else(|| tr!("No microphone found", "Kein Mikrofon gefunden"))?,
        };
        let supported = device
            .default_input_config()
            .map_err(|e| tr!("Microphone not usable: {e}", "Mikrofon nicht nutzbar: {e}"))?;
        let format = supported.sample_format();
        let mut config = supported.config();
        if cfg!(target_os = "linux") {
            // Without this, PulseAudio only delivers data every two seconds.
            config.buffer_size = BufferSize::Fixed(config.sample_rate / 20);
        }
        let samples = Arc::new(Mutex::new(Vec::new()));
        let stream = match format {
            SampleFormat::F32 => open::<f32>(&device, &config, &samples),
            SampleFormat::I16 => open::<i16>(&device, &config, &samples),
            SampleFormat::I32 => open::<i32>(&device, &config, &samples),
            SampleFormat::U8 => open::<u8>(&device, &config, &samples),
            SampleFormat::U16 => open::<u16>(&device, &config, &samples),
            other => {
                return Err(tr!(
                    "Audio format {other} is not supported",
                    "Audioformat {other} wird nicht unterstützt",
                ));
            }
        }
        .and_then(|stream| stream.play().map(|()| stream))
        .map_err(|e| {
            tr!(
                "Cannot open the microphone: {e}",
                "Mikrofon lässt sich nicht öffnen: {e}"
            )
        })?;
        Ok(Self {
            stream,
            samples,
            rate: config.sample_rate,
        })
    }

    /// Ends the recording and returns 16 kHz mono.
    pub fn finish(self) -> Result<Vec<f32>, String> {
        // Wait for the last block that has not been delivered yet.
        thread::sleep(Duration::from_millis(120));
        drop(self.stream);
        let samples = std::mem::take(&mut *self.samples.lock().unwrap());
        resample(samples, self.rate)
    }
}

fn open<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    samples: &Arc<Mutex<Vec<f32>>>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let limit = MAX_SECONDS * config.sample_rate as usize;
    let samples = Arc::clone(samples);
    device.build_input_stream(
        *config,
        move |data: &[T], _| {
            let mut samples = samples.lock().unwrap();
            if samples.len() < limit {
                samples.extend(data.chunks_exact(channels).map(|frame| {
                    frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / channels as f32
                }));
            }
        },
        |e| crate::log(&format!("Recording error: {e}")),
        None,
    )
}

fn resample(samples: Vec<f32>, rate: u32) -> Result<Vec<f32>, String> {
    if rate == WHISPER_RATE || samples.is_empty() {
        return Ok(samples);
    }
    let error =
        |e: &dyn std::fmt::Display| tr!("Resampling: {e}", "Umrechnung der Abtastrate: {e}");
    let frames = samples.len();
    let input = InterleavedOwned::new_from(samples, 1, frames).map_err(|e| error(&e))?;
    let mut resampler = Fft::<f32>::new(
        rate as usize,
        WHISPER_RATE as usize,
        1024,
        1,
        FixedSync::Both,
    )
    .map_err(|e| error(&e))?;
    let output = resampler
        .process_all(&input, frames, None)
        .map_err(|e| error(&e))?;
    Ok(output.take_data())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RMS of the loudest tenth of a second.
    fn loudest(samples: &[f32]) -> f32 {
        samples
            .chunks(WHISPER_RATE as usize / 10)
            .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
            .fold(0.0, f32::max)
    }

    fn tone(rate: u32) -> Vec<f32> {
        (0..rate)
            .map(|i| (i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.5)
            .collect()
    }

    #[test]
    fn resamples_to_whisper_rate() {
        for rate in [16_000, 44_100, 48_000] {
            let out = resample(tone(rate), rate).unwrap();
            assert!(
                out.len().abs_diff(16_000) < 50,
                "{rate} Hz yielded {} samples",
                out.len()
            );
            // The tone must survive the conversion at the same volume.
            assert!((loudest(&out) - 0.5 / 2f32.sqrt()).abs() < 0.02);
        }
    }

    /// `cargo test -- --ignored records_without_gaps --nocapture`
    #[test]
    #[ignore = "needs a microphone"]
    fn records_without_gaps() {
        let start = std::time::Instant::now();
        let recording = Recording::start(None).unwrap();
        println!("Started after {:?}", start.elapsed());
        thread::sleep(Duration::from_secs(3));
        let samples = recording.finish().unwrap();
        let seconds = samples.len() as f32 / WHISPER_RATE as f32;
        println!("{seconds:.2} s, level {:.4}", loudest(&samples));
        assert!((2.9..3.4).contains(&seconds));
    }
}
