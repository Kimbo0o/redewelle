# 0001: Rust, Tauri 2 and whisper.cpp

- Status: accepted
- Date: 2026-12-30

## Context

Redewelle runs permanently in the background on Linux, Windows and macOS. It needs a tray icon, a small settings window, microphone access and local speech recognition. It should not require a Python installation.

## Decision

- Rust for all of the logic, Tauri 2 for the tray and windows.
- whisper.cpp through `whisper-rs`, statically linked.
- Recording through `cpal`, on Linux with its PulseAudio backend, which also works with PipeWire. The block size is fixed at 50 ms there. Otherwise the data only arrives every two seconds and the end of the sentence is lost.
- The user interface is plain HTML/CSS/JS without a Node project or bundler.
- Key capture and inserting text sit behind their own interfaces because they differ greatly between systems.

## Consequences

- A single program without a runtime environment; WebKitGTK or WebView2 comes from the system.
- Building requires CMake, a C++ compiler and libclang.
- `GGML_NATIVE` is turned off, so that a package built on GitHub does not depend on the CPU of the build machine. On x86 this makes AVX2 a requirement.
- On Windows, `.cargo/whisper.cmake` turns on compiler optimization for whisper.cpp, because the `cmake` crate drops it with Visual Studio. Without it, transcription is about 12 times slower. The GitHub build checks this.
- GitHub Actions builds packages for Fedora, macOS and Windows on every push. When started by hand, the build also creates a draft release; publishing is always done by hand. New versions are installed by hand, Redewelle does not update itself.
- The macOS package only runs on Apple Silicon with macOS 11 or later. whisper.cpp needs at least macOS 10.15, while Tauri builds for 10.13 by default.

## Rejected

- Python with faster-whisper: needs a Python environment on every computer.
- Electron: much larger, with no benefit for this purpose.
