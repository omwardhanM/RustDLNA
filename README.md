# RustDLNA

A fast, lightweight, performance-oriented, portable **DLNA and UPnP AV Digital Media Server (DMS)** written in Rust with a native desktop GUI (`egui` / `eframe`) for Windows, macOS, and Linux.

RustDLNA lets you stream local movies, TV shows, music, and photos over your local network (LAN / Wi-Fi) to Smart TVs, VLC, Kodi, Android TV, Apple TV, PlayStation, Xbox, and any UPnP/DLNA client — without accounts, background databases, or heavy server setup. Files are served directly as-is with no transcoding, keeping CPU and memory usage minimal.

## UI Screenshots

| Library | Settings |
| --- | --- |
| ![Library](https://raw.githubusercontent.com/omwardhanM/RustDLNA/main/docs/screenshots/library.png) | ![Settings](https://raw.githubusercontent.com/omwardhanM/RustDLNA/main/docs/screenshots/settings.png) |

## Highlights

- **Clean, Modern Desktop UI**: Native, responsive interface with light and dark themes, adjustable UI scaling, expandable folder trees, live activity logs, and system tray controls.
- **Lightweight & Portable**: Single standalone executable with no runtime dependencies or installation wizard. If `rustdlna.json` exists next to the binary, settings stay portable (ideal for USB drives); otherwise configuration is stored in your standard OS config directory.
- **Direct Local Streaming**: Serves original media files over HTTP with full `206 Partial Content` byte-range seeking for instant scrubbing and no transcoding overhead.
- **Broad Client & Smart TV Compatibility**: Implements SSDP multicast discovery (`239.255.255.250:1900`), UPnP `ContentDirectory:1` (`Browse` and `Search`), and `ConnectionManager:1`.
- **Automatic Sidecar Subtitles**: Pairs matching external subtitle files (`.srt`, `.vtt`, `.ass`, `.ssa`, `.sub`) and exposes them via `sec:CaptionInfo`, `sec:CaptionInfoEx`, `pv:subtitlefile`, and `CaptionInfo.sec` headers for VLC and Smart TVs.
- **Effortless Library Management**: Add folders or individual files via file picker or drag-and-drop, watch directories automatically for changes, choose a specific network interface, and keep the system awake while serving.

## Supported Formats

- **Video**: MP4, M4V, MKV, AVI, MOV, WebM, TS, M2TS, MTS, MPG, MPEG, WMV, FLV, 3GP, OGV
- **Audio**: MP3, FLAC, WAV, M4A, AAC, OGG, OGA, OPUS, WMA
- **Images**: JPG, JPEG, PNG, WebP, GIF, BMP
- **Subtitles**: SRT, VTT, ASS, SSA, SUB

## Installation

Download the latest prebuilt binary for your platform from the [GitHub Releases](https://github.com/omwardhanM/RustDLNA/releases) page:

- **Windows**: `RustDLNA_<version>_Windows_x86_64.exe` / `RustDLNA_<version>_Windows_aarch64.exe`
- **macOS**: `RustDLNA_<version>_macOS_aarch64.dmg` (Apple Silicon) / `RustDLNA_<version>_macOS_x86_64.dmg` (Intel)
- **Linux**: `RustDLNA_<version>_x86_64.AppImage` / `RustDLNA_<version>_aarch64.AppImage` or `RustDLNA_<version>_Linux_x86_64.flatpak` / `RustDLNA_<version>_Linux_aarch64.flatpak`

On **Linux**, mark the `.AppImage` executable and run it:

```bash
chmod +x RustDLNA_*.AppImage
./RustDLNA_*.AppImage
```

Or install the Flatpak bundle cleanly on any Linux distro with Flatpak:

```bash
flatpak install --user RustDLNA_<version>_Linux_x86_64.flatpak
flatpak run io.github.omwardhanm.rustdlna
```

On **macOS**, open the `.dmg` and drag `RustDLNA.app` to `Applications`. Because builds are not notarized with an Apple Developer ID yet, clear Gatekeeper quarantine once if prompted:

```bash
xattr -cr /Applications/RustDLNA.app
```

- **Portable mode**: Place an empty `{}` file named `rustdlna.json` beside the executable, `.AppImage`, or `RustDLNA.app` bundle to keep configuration portable; otherwise settings are saved in your standard OS config directory.
- **Checksums**: Each release also publishes `SHA256SUMS.txt` so you can verify downloads (`sha256sum -c SHA256SUMS.txt --ignore-missing`).

### From crates.io (`cargo install` / `cargo binstall`)

Install prebuilt GitHub Release binaries quickly on Windows with [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) *(Linux and macOS compile from source automatically)*:

```bash
cargo binstall rustdlna
```

Or compile from source on [crates.io](https://crates.io/crates/rustdlna) (requires Rust **1.96+** — see the [Cargo installation guide](https://doc.rust-lang.org/cargo/getting-started/installation.html)):

```bash
cargo install --locked rustdlna
```

*(On Linux, install the native build packages first: `pkg-config`, `libwayland-dev`, `libxkbcommon-dev`, `libfontconfig1-dev`.)*

## Building from Source

If you prefer to build from source, clone the repository and run Cargo from the root of the project:

```bash
git clone https://github.com/omwardhanM/RustDLNA.git
cd RustDLNA
cargo run --release
```

To use the project-local Rust toolchain under `.toolchain/`, run these commands from the root of the project:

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
