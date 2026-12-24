# Third-party notices

RustCut itself is licensed under the MIT License (see [LICENSE](LICENSE)).

## FFmpeg

RustCut is a graphical front-end for **FFmpeg**. FFmpeg is not part of this
repository and is **not bundled** in the lightweight release binaries; it is
installed separately by the user or supplied at build time with the optional
`bundled` feature.

- Project: <https://ffmpeg.org/>
- License information: <https://ffmpeg.org/legal.html>
- FFmpeg is a trademark of Fabrice Bellard, originator of the FFmpeg project.

FFmpeg builds are typically licensed under the LGPL (version 2.1 or later) or
the GPL (version 2 or later), depending on the enabled components. If you
redistribute RustCut together with an FFmpeg binary, you are responsible for
complying with the license of that FFmpeg build.

## Rust crates

RustCut is built with open-source Rust crates, including `eframe`/`egui`
(MIT or Apache-2.0), `rfd`, `dirs`, `image`, `rodio`, `serde_json` and
`winres`. Exact versions and their licenses are listed in `Cargo.lock` and in
each crate's own package metadata.
