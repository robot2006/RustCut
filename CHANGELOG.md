# Changelog

All notable changes to RustCut are documented here.

## [1.0.0] - 2026-12-24

First public GitHub release.

### Added

- Native Windows desktop application built with Rust, `egui`/`eframe` and FFmpeg.
- **Convert** tab: hardware (CPU / NVIDIA NVENC / AMD AMF) and software encoding with H.264, H.265 and VP9 in MP4 or WebM.
- Convert presets: Old TV Preset (MP4 + H.264 + AAC stereo) and Modern Web (WebM + VP9 + Opus).
- Bitrate control: match input, custom kbps or target file size with a +5% helper.
- Audio modes: copy, AAC, Opus, mute, or replace with an external audio file (offset, volume, optional mix), plus Stereo / 5.1 channels.
- Single-pass subtitle burn-in during conversion.
- **Split** tab: lossless chunking by target size.
- **Extract Audio** tab: MP3 extraction with source bitrate match or custom VBR quality.
- **Cut** tab: preview player, multi-range A–B deletion with undo/redo, waveform and subtitle timing lanes, draggable replacement audio lane, re-encoded keep-part export.
- **Audio Cut** tab: A–B trimming for audio-only files with MP3, WAV, M4A and FLAC output.
- **Tools** tab: Quick Video Fix (lossless remux) and Subtitle Burner with style controls, live preview and shifted SRT export.
- **Settings** tab: language switch and FFmpeg folder picker with validation.
- Bilingual Hungarian / English UI with persistent language setting.
- Drag & drop input, multi-file queue, live FFmpeg command preview and copy, progress with speed, ETA and frame, cancellation.
- Automated subtitle tests, GitHub Actions CI and tag-driven release workflow.
