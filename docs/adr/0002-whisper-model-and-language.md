# 0002: Multilingual model `large-v3-turbo`, German or English

- Status: accepted
- Date: 2026-12-30

## Context

The spoken language is mostly German with English programming terms, sometimes English. Transcription runs locally and should finish quickly after the key is released.

## Decision

- The default is `ggml-large-v3-turbo-q5_0.bin` (multilingual, 574 MB). `small` (488 MB) and `base` (148 MB) can be chosen in the settings, because computers differ in power.
- Transcription runs on the graphics card: through Vulkan on Linux and Metal on macOS. Without one, the CPU does the work.
- On Windows only the CPU is used for now, so `small` is the default there.
- The model is downloaded from Hugging Face at the first start and checked against a SHA-256 checksum in the code. After that everything works offline.
- If a download receives nothing for 30 seconds, it is aborted. The next key press tries again.
- The spoken language is chosen in the settings, German is the default. The system language is no reliable hint: the author dictates in German on an English system.
- An initial prompt per language with typical terms ("Pull Request", "Commit", "Branch") guides the spelling.
- The models are described as records in the code (name, URL, size, checksum), which makes them easy to replace.
- Before Whisper runs, Silero VAD (0.9 MB, MIT license, through whisper.cpp) checks whether anyone is speaking and cuts off silence at the start and end. It is downloaded and verified at the first start like the Whisper model.
- The text only appears after the key is released, there is no live output.
- Audio stays in memory and is discarded after transcription. The recognized text is never logged.
- A recording is limited to 5 minutes, in case the release of the key is never reported.

## Consequences

- The RPM needs `vulkan-loader`, and building also needs the Vulkan headers and `glslc`.
- On computers with little memory (about 8 GB), the Vulkan build only fails at the linking stage, with `undefined reference to matmul_…`. Running `ulimit -S -s 2048` before the build helps, and GitHub Actions does the same.
- Without a graphics card the default model is too slow, and a smaller one has to be chosen.
- The speed on the slowest target computer (MacBook M1, 16 GB) has not been measured yet.
- Whoever switches between German and English has to change the setting. Sentences in the other language may be recognized less accurately.

## Measurements

One 7 s sentence spoken by a computer voice, Ryzen 7 7800X3D and a Radeon of the RX 7700/7800 XT series:

| Model | CPU | Graphics card | Errors |
| --- | --- | --- | --- |
| `base` | 0.56 s | 0.15 s | "Nach" instead of "Danach" |
| `small` | 1.9 s | 0.32 s | "Morgend" instead of "Morgen" |
| `large-v3-turbo` | 8.5 s | 0.31 s | none |

## Rejected

- Letting Whisper detect the language: it is easily wrong for short recordings and for German sentences with many English terms.
- `base` as the default (first version of this decision): in everyday use the recognized text was often wrong.
- Detecting silence by volume alone: room noise was above the threshold. Whisper then made up text, some of it copied word for word from the initial prompt.
