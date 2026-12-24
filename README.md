<div align="center">

<img src="assets/icon.png" alt="RustCut icon" width="112" />

# RustCut

**Precision Media Forge — a fast, native Windows media toolkit for converting, cutting, extracting and subtitle work, built with Rust, `egui` and FFmpeg.**

[![CI](https://github.com/robot2006/RustCut/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/robot2006/RustCut/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/robot2006/RustCut?color=e03a3a)](https://github.com/robot2006/RustCut/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-e03a3a.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%2F11-0078d4?logo=windows&logoColor=white)](#english)

**English** · [Magyar](#magyar)

</div>

---

## English

![RustCut main window — English UI](docs/screenshot-en.png)

### What is RustCut?

RustCut is a desktop front-end for FFmpeg with a clean dark interface, live command preview and a built-in video/audio preview player. It packs the media tasks you do every day — format conversion, splitting, audio extraction, multi-range cutting, audio trimming and subtitle burning — into one small native Windows application written in Rust with `egui`/`eframe`.

The app is **bilingual (English / Hungarian)** and saves your language choice between launches.

### Features

| Tab | What it does |
|---|---|
| **Convert** | Re-encode video with hardware or CPU encoders, presets, bitrate control, audio replacement/mute and optional subtitle burn-in in a single pass. |
| **Split** | Losslessly split a video into chunks by target size (for example 3900 MB for FAT32 USB drives). |
| **Extract Audio** | Extract the audio track as MP3, either matching the source bitrate or with custom VBR quality (0 = best). |
| **Cut** | Preview and mark multiple A–B ranges for deletion, keep the rest, drag a replacement audio track under the video and edit subtitle timing on the same timeline. |
| **Audio Cut** | Trim audio-only files (MP3, WAV, M4A, FLAC) with A–B points and export as MP3, WAV, M4A or FLAC. |
| **Tools** | Quick Video Fix (remux a damaged container without re-encoding) and Subtitle Burner with styling and live subtitle preview. |
| **Settings** | Switch language and point RustCut to the folder containing `ffmpeg.exe` and `ffprobe.exe`. |

#### Convert

- **Input** — pick one or more files, a folder, or drag & drop files/folders onto the window. Multiple selected files are processed in sequence as a queue.
- **Presets** — *Old TV Preset* (MP4 + H.264 + AAC Stereo for older TVs and USB players) and *Modern Web* (WebM + VP9 + Opus).
- **Hardware & codec** — CPU, NVIDIA NVENC or AMD AMF encoding with H.264, H.265 or VP9 in MP4 or WebM. An indicator shows whether the selected GPU encoder is active; availability depends on your GPU and FFmpeg build.
- **Video settings** — source or custom resolution, framerate, aspect ratio, and subtitle burn-in during conversion.
- **Bitrate control** — Match Input, Custom kbps, or Target File Size in MB with a one-click +5% helper and a calculated video bitrate hint.
- **Audio mode** — Copy, AAC, Opus, Mute or Replace with an external audio file (offset, volume, optional mixing with the original), plus audio bitrate and Stereo/5.1 channel selection.
- **Audio-only input** — an audio file can be paired with a cover image and turned into an MP4, or sent straight to **Audio Cut**.
- **Command preview** — inspect and copy the exact FFmpeg command before running. Progress shows speed, ETA and frame number, and a running job can be cancelled.
- **In-app preview** — video preview with play/pause, start, +10 s step, volume and frame-by-frame stepping.

#### Cut

- Timeline with video thumbnails, draggable A (start) and B (end) markers, a delete-range list with **Undo / Redo**, and a waveform lane.
- Mark several A–B ranges to delete; the kept parts are joined and re-encoded with the selected hardware codec (CRF 18, AAC 192 kbps).
- Load SRT/VTT/ASS/SSA subtitles to edit their timing, nudge the global offset and save a shifted SRT.
- A draggable replacement audio lane (with offset and volume) can lay a new audio bed under the cut video.

#### Audio Cut and Tools

- **Audio Cut** opens automatically when an audio-only file is loaded. Mark A–B on the waveform timeline and export MP3, WAV, M4A or FLAC.
- **Quick Video Fix** remuxes the file (`-c copy`) to repair a broken container without quality loss.
- **Subtitle Burner** supports font size, bottom and side margins, a black subtitle box with opacity control, live preview over the video frame, editable subtitle lines, and saving a time-shifted SRT. The same style is applied when subtitle burning is enabled on the Convert tab.

### Requirements

- Windows 10/11 x64
- **FFmpeg** — `ffmpeg.exe` and `ffprobe.exe` must be available either on `PATH` or in a folder selected in **Settings → FFmpeg Folder Path**.
- The official release binary is the lightweight build and does **not** bundle FFmpeg. If you build from source, see the optional `bundled` feature below.

### Download

Prebuilt Windows binaries are published on the [Releases page](https://github.com/robot2006/RustCut/releases/latest).

### Building from source

**Requirements:** Windows 10/11 x64, a current stable [Rust](https://rustup.rs/) toolchain (MSVC target), and FFmpeg on `PATH` for running the app.

```powershell
git clone https://github.com/robot2006/RustCut.git
cd RustCut

# Run from source
cargo run --release

# Build the executable
cargo build --release --locked

# Run the tests
cargo test --locked
```

The release build is written to `target\release\RustCut.exe` (the icon and version info are embedded by `build.rs`).

**Optional bundled build:** place `ffmpeg.exe` and `ffprobe.exe` in `bin\` and build with `cargo build --release --locked --features bundled`. The binaries are then embedded in the executable and extracted to `%LOCALAPPDATA%\RustCut` on first launch. FFmpeg is not included in this repository; when redistributing a bundled build, comply with the license of the FFmpeg build you ship.

### Files and settings

| What | Where |
|---|---|
| Language (`en` / `hu`) | `%LOCALAPPDATA%\RustCut\language.txt` |
| Custom FFmpeg folder | `%LOCALAPPDATA%\RustCut\ffmpeg_path.txt` |
| Thumbnail, waveform and preview caches | `%LOCALAPPDATA%\RustCut\` |
| Legacy settings migration | Existing files from the old `%LOCALAPPDATA%\AetherCut` folder are copied over on first run |

### Project structure

```text
src/
  main.rs       Entry point, window/icon setup, bundled tool extraction
  app.rs        egui application state, drag & drop, process lifecycle
  state.rs      Application state, settings persistence, data types
  i18n.rs       Hungarian / English strings
  theme.rs      Dark theme, colors and reusable widgets
  ffmpeg.rs     FFmpeg / FFprobe invocation and command builders
  process.rs    Background process runner, progress parsing, cancellation
  preview.rs    Video preview player (FFmpeg pipe) and rodio audio playback
  subtitles.rs  SRT/VTT/ASS parsing, timestamp helpers, shifted SRT writer
  tabs/         Convert, Split, Extract, Cut, Audio Cut, Tools, Settings tabs
  widgets/      Timeline, audio track, subtitle lane, file card, progress, presets
assets/icon.png App icon (window + embedded)
icon.ico        Windows executable icon (build.rs)
build.rs        Embeds the Windows icon and version resources
docs/           Screenshots (English and Hungarian UI)
.github/        CI, release workflow, issue templates
```

### Testing

```powershell
cargo test --locked
```

The test suite currently covers subtitle parsing (SRT/VTT/ASS timestamps, hash-comment lines and normalized burn output).

### Contributing

Pull requests and issue reports are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

### License

RustCut is released under the [MIT License](LICENSE). FFmpeg is a separate project and is not bundled in the lightweight release — see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

---

## Magyar

![A RustCut főablaka — magyar felület](docs/screenshot-hu.png)

### Mi az a RustCut?

A RustCut egy FFmpeg grafikus felülete letisztult, sötét dizájnnal, élő parancselőnézettel és beépített videó- és hanglejátszó előnézettel. Egyetlen kicsi, natív Windows programba gyűjti a mindennapi médiakezelési feladatokat — átkódolás, darabolás, hangkinyerés, több tartományt érintő vágás, hangvágás és feliratégetés — Rustban, `egui`/`eframe` segítségével.

A program **kétnyelvű (magyar / angol)**, és a nyelvválasztást megjegyzi a következő indításig.

### Funkciók

| Lap | Mit csinál |
|---|---|
| **Konvertálás** | Videó átkódolása GPU-s vagy CPU-s kódolóval, presetekkel, bitráta-vezérléssel, hangcserével/némítással és opcionális feliratégetéssel egyetlen menetben. |
| **Darabolás** | Videó veszteségmentes darabolása célméret szerint (például 3900 MB FAT32-es pendrive-hoz). |
| **Audió kinyerés** | A hangsáv kimentése MP3-ként, az eredeti bitráta megtartásával vagy egyéni VBR minőséggel (0 = legjobb). |
| **Vágás** | Előnézet és több A–B törlendő tartomány kijelölése, a többi rész megtartása, cserehang behúzása a videó alá és feliratidőzítés szerkesztése ugyanazon az idővonalon. |
| **Hangvágás** | Csak hangot tartalmazó fájlok (MP3, WAV, M4A, FLAC) vágása A–B pontokkal, export MP3, WAV, M4A vagy FLAC formátumba. |
| **Eszközök** | Gyors videójavítás (sérült konténer javítása újrakódolás nélkül, remux) és Feliratégető stílusbeállításokkal, élő felirat-előnézettel. |
| **Beállítások** | Nyelv váltása és az `ffmpeg.exe`, illetve `ffprobe.exe` mappájának megadása. |

#### Konvertálás

- **Bemenet** — válassz egy vagy több fájlt, egy mappát, vagy húzd be a fájlokat/mappákat az ablakra. Több kiválasztott fájl egymás után, sorban dolgozódik fel.
- **Presetek** — *Régi TV Preset* (MP4 + H.264 + AAC Sztereó régi TV-khez és USB lejátszókhoz) és *Modern Web* (WebM + VP9 + Opus).
- **Hardver és kodek** — CPU, NVIDIA NVENC vagy AMD AMF kódolás H.264, H.265 vagy VP9 kodekkel, MP4 vagy WebM konténerben. Egy jelző mutatja, hogy az adott GPU-kódoló aktív-e; elérhetősége a GPU-tól és az FFmpeg buildtől függ.
- **Videó beállítások** — forrás vagy egyéni felbontás, képkockasebesség, képarány, valamint feliratégetés a konvertálás során.
- **Bitráta vezérlés** — Match Input (forrás szerinti), egyéni kbps, vagy célfájlméret MB-ban, egykattintásos +5% gombbal és számolt videó bitráta tippel.
- **Hang mód** — Copy, AAC, Opus, Némítás vagy Csere külső hangfájllal (eltolás, hangerő, opcionális keverés az eredetivel), valamint hang bitráta és Sztereó/5.1 csatornák.
- **Csak hang bemenet** — hangfájlhoz borítókép választható, amiből MP4 lesz, vagy egyenesen a **Hangvágás** lapra ugorhatsz.
- **Parancs előnézet** — a pontos FFmpeg parancs futtatás előtt megtekinthető és másolható. Az előrehaladás sebességet, hátralévő időt és képkockaszámot mutat; a futó folyamat megszakítható.
- **Beépített előnézet** — videólejátszó lejátszás/szünet, elejére ugrás, +10 mp lépés, hangerő és képkockánkénti léptetés támogatással.

#### Vágás

- Idővonal videó-bélyegképekkel, húzható A (kezdet) és B (vég) jelölőkkel, törlendő tartományok listájával és **Visszavonás / Újra** funkcióval, valamint hullámforma sávval.
- Több A–B tartomány is megjelölhető törlésre; a megtartott részek összefűzve, a kiválasztott hardveres kódolóval kerülnek újrakódolásra (CRF 18, AAC 192 kbps).
- SRT/VTT/ASS/SSA felirat betöltése az időzítések szerkesztéséhez, globális eltolás állítása és eltolt SRT mentése.
- Húzható cserehang sáv (eltolással és hangerővel), amivel új hang fektethető a vágott videó alá.

#### Hangvágás és Eszközök

- A **Hangvágás** automatikusan megnyílik, ha csak hangot tartalmazó fájlt töltesz be. Jelöld ki az A–B pontokat a hullámforma idővonalon, majd exportálj MP3, WAV, M4A vagy FLAC formátumba.
- A **Gyors videójavítás** remuxol (`-c copy`), így minőségvesztés nélkül javítja a sérült konténert.
- A **Feliratégető** támogatja a betűméretet, alsó és oldalsó margót, a fekete feliratdobozt állítható átlátszósággal, élő előnézetet a videókép fölött, a feliratsorok szerkesztését és az eltolt SRT mentését. Ugyanez a stílus érvényesül, ha a Konvertálás lapon bekapcsolod a feliratégetést.

### Rendszerkövetelmények

- Windows 10/11 x64
- **FFmpeg** — az `ffmpeg.exe` és az `ffprobe.exe` legyen elérhető a `PATH`-ban, vagy abban a mappában, amelyet a **Beállítások → FFmpeg mappa elérési útja** alatt kiválasztasz.
- A hivatalos kiadási futtatható fájl a könnyű build, és **nem** tartalmazza az FFmpeg-et. Ha forrásból építesz, lásd az opcionális `bundled` funkciót alább.

### Letöltés

Az előre lefordított Windows futtatható fájlok a [Kiadások oldalon](https://github.com/robot2006/RustCut/releases/latest) érhetők el.

### Fordítás forrásból

**Szükséges:** Windows 10/11 x64, naprakész stabil [Rust](https://rustup.rs/) toolchain (MSVC target), valamint FFmpeg a `PATH`-ban a futtatáshoz.

```powershell
git clone https://github.com/robot2006/RustCut.git
cd RustCut

# Futtatás forrásból
cargo run --release

# Futtatható fájl készítése
cargo build --release --locked

# Tesztek futtatása
cargo test --locked
```

A release build a `target\release\RustCut.exe` fájlba kerül (az ikont és verzióinformációt a `build.rs` ágyazza be).

**Opcionális beágyazott build:** tedd az `ffmpeg.exe` és `ffprobe.exe` fájlokat a `bin\` mappába, majd fordíts így: `cargo build --release --locked --features bundled`. A binárisok ilyenkor a futtatható fájlba kerülnek, és az első indításkor a `%LOCALAPPDATA%\RustCut` mappába csomagolódnak ki. Az FFmpeg nem része ennek a repónak; beágyazott build terjesztésekor tartsd be a mellékelt FFmpeg build licencét.

### Fájlok és beállítások

| Mi | Hol |
|---|---|
| Nyelv (`en` / `hu`) | `%LOCALAPPDATA%\RustCut\language.txt` |
| Egyéni FFmpeg mappa | `%LOCALAPPDATA%\RustCut\ffmpeg_path.txt` |
| Bélyegkép-, hullámforma- és előnézeti gyorsítótár | `%LOCALAPPDATA%\RustCut\` |
| Régi beállítások átvétele | Az első indításkor a régi `%LOCALAPPDATA%\AetherCut` mappa megfelelő fájljai átmásolódnak |

### Projekt szerkezete

```text
src/
  main.rs       Belépési pont, ablak/ikon beállítása, beágyazott eszközök kicsomagolása
  app.rs        egui alkalmazásállapot, drag & drop, folyamatkezelés
  state.rs      Alkalmazásállapot, beállítások mentése, adattípusok
  i18n.rs       Magyar / angol szövegek
  theme.rs      Sötét téma, színek és újrafelhasználható widgetek
  ffmpeg.rs     FFmpeg / FFprobe hívások és parancsépítők
  process.rs    Háttérfolyamat-futtató, előrehaladás-elemzés, megszakítás
  preview.rs    Videó előnézeti lejátszó (FFmpeg pipe) és rodio hanglejátszás
  subtitles.rs  SRT/VTT/ASS feldolgozás, időbélyeg-segédek, eltolt SRT írása
  tabs/         Konvertálás, Darabolás, Kinyerés, Vágás, Hangvágás, Eszközök, Beállítások
  widgets/      Idővonal, hangsáv, feliratsáv, fájlkártya, előrehaladás, presetek
assets/icon.png Alkalmazásikon (ablak + beágyazott)
icon.ico        Windows futtatható fájl ikonja (build.rs)
build.rs        Windows ikon és verzióerőforrás beágyazása
docs/           Képernyőképek (angol és magyar felület)
.github/        CI, kiadási workflow, hibajegy-sablonok
```

### Tesztelés

```powershell
cargo test --locked
```

A tesztcsomag jelenleg a feliratfeldolgozást fedi (SRT/VTT/ASS időbélyegek, megjegyzéssel kezdődő sorok és a normalizált égetési kimenet).

### Közreműködés

Pull requesteket és hibajegyeket szívesen fogadunk. Lásd a [CONTRIBUTING.md](CONTRIBUTING.md) fájlt.

### Licenc

A RustCut az [MIT Licenc](LICENSE) alatt érhető el. Az FFmpeg külön projekt, a könnyű kiadás nem tartalmazza — lásd a [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) fájlt.
