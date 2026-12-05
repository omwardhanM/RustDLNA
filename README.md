# RustDLNA

A lightweight, performance-oriented, portable **DLNA and UPnP AV Digital Media Server (DMS)** written in Rust with a native desktop GUI (`egui` / `eframe`) for Windows, macOS, and Linux.

RustDLNA lets you stream local movies, TV shows, music, and photos over your local network (LAN / Wi-Fi) to Smart TVs, VLC, Kodi, Android TV, Apple TV, PlayStation, Xbox, and any UPnP/DLNA client — without accounts, background databases, or heavy server setup. Files are served directly as-is with no transcoding, keeping CPU and memory usage minimal.

## Highlights

- **Lightweight & Portable**: Single standalone executable with no runtime dependencies or installation wizard. If `rustdlna.json` exists next to the binary, settings stay portable (ideal for USB drives); otherwise configuration is stored in your standard OS config directory.
- **Direct Local Streaming**: Serves original media files over HTTP with full `206 Partial Content` byte-range seeking for instant scrubbing and no transcoding overhead.
- **Broad Client & Smart TV Compatibility**: Implements SSDP multicast discovery (`239.255.255.250:1900`), UPnP `ContentDirectory:1` (`Browse` and `Search`), and `ConnectionManager:1`.
- **Automatic Sidecar Subtitles**: Pairs matching external subtitle files (`.srt`, `.vtt`, `.ass`, `.ssa`, `.sub`) and exposes them via `sec:CaptionInfo`, `sec:CaptionInfoEx`, `pv:subtitlefile`, and `CaptionInfo.sec` headers for VLC and Smart TVs.
- **Simple Desktop Controls**: Add folders or individual files via file picker or drag-and-drop, watch directories automatically for changes, choose a specific network interface, toggle light/dark themes, adjust UI scale, keep the system awake while streaming, and control the server from the system tray.

## Supported Formats

- **Video**: MP4, M4V, MKV, AVI, MOV, WebM, TS, M2TS, MTS, MPG, MPEG, WMV, FLV, 3GP, OGV
- **Audio**: MP3, FLAC, WAV, M4A, AAC, OGG, OGA, OPUS, WMA
- **Images**: JPG, JPEG, PNG, WebP, GIF, BMP
- **Subtitles**: SRT, VTT, ASS, SSA, SUB

## Installation

Download the latest prebuilt binary for your platform from the [GitHub Releases](https://github.com/omwardhanM/RustDLNA/releases) page:

- **Windows**: `RustDLNA_<version>_Windows_x86_64.exe` / `RustDLNA_<version>_Windows_aarch64.exe`
- **macOS**: `RustDLNA_<version>_macOS_x86_64` / `RustDLNA_<version>_macOS_aarch64`
- **Linux**: `RustDLNA_<version>_Linux_x86_64` / `RustDLNA_<version>_Linux_aarch64`

On Linux and macOS, mark the downloaded binary as executable before running:

```bash
chmod +x RustDLNA_*
```

## Building from Source

If you prefer to build from source, clone the repository and run Cargo (or use the project-local `.toolchain` environment):

```bash
git clone https://github.com/omwardhanM/RustDLNA.git
cd RustDLNA
cargo run --release
```

To use the project-local Rust toolchain under `.toolchain/`:

```bash
export RUSTUP_HOME="$PWD/.toolchain/rustup"
export CARGO_HOME="$PWD/.toolchain/cargo"
export PATH="$CARGO_HOME/bin:$PATH"

cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

## License

Licensed under the MIT License.

Author: [Omwardhan Mishra](https://omwardhan.pages.dev)
