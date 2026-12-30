# <img src="https://raw.githubusercontent.com/omwardhanM/RustDLNA/refs/heads/main/assets/icon.png" width="40" height="40" align="left" alt="RustDLNA logo" /> RustDLNA

<br clear="left" />

[![GitHub Release](https://img.shields.io/github/v/release/omwardhanM/RustDLNA?label=Release&style=flat&labelColor=1e232e&color=0969da&logo=github&logoColor=white)](https://github.com/omwardhanM/RustDLNA/releases)
[![Total Downloads](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FomwardhanM%2FRustDLNA%2Fmain%2F.github%2Fbadges%2Fdownloads.json&style=flat&labelColor=1e232e)](https://github.com/omwardhanM/RustDLNA/releases)
[![Windows](https://img.shields.io/badge/Windows-0078D4?style=flat&labelColor=1e232e&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiIgZmlsbD0iI2ZmZmZmZiI%2BPHBhdGggZD0iTTEgMWg2LjV2Ni41SDF6bTcuNSAwSDE1djYuNUg4LjV6TTEgOC41aDYuNVYxNUgxem03LjUgMEgxNVYxNUg4LjV6Ii8%2BPC9zdmc%2B)](#installation)
[![macOS](https://img.shields.io/badge/macOS-374151?style=flat&labelColor=1e232e&logo=apple&logoColor=white)](#installation)
[![Linux](https://img.shields.io/badge/Linux-FCC624?style=flat&labelColor=1e232e&logo=linux&logoColor=white)](#installation)
[![License](https://img.shields.io/github/license/omwardhanM/RustDLNA?label=License&style=flat&labelColor=1e232e&color=4b5563)](LICENSE)

A fast, lightweight, performance-oriented, portable **DLNA and UPnP AV Digital Media Server (DMS)** written in Rust with a native desktop GUI (`egui` / `eframe`) for Windows, macOS, and Linux.

RustDLNA lets you stream local movies, TV shows, music, and photos over your local network (LAN / Wi-Fi) to Smart TVs, VLC, Kodi, Android TV, Apple TV, PlayStation, Xbox, and any UPnP/DLNA client — without accounts, background databases, or heavy server setup. Files are served directly as-is with no transcoding, keeping CPU and memory usage minimal.

## UI Screenshots

| Library | Settings |
| --- | --- |
| ![Library](https://raw.githubusercontent.com/omwardhanM/RustDLNA/main/docs/screenshots/library.png) | ![Settings](https://raw.githubusercontent.com/omwardhanM/RustDLNA/main/docs/screenshots/settings.png) |

## Quick Start

1. **Launch RustDLNA** — the DLNA server starts automatically on port `8200`.
2. **Add media** — drag and drop folders or files onto the window, click **`+ Add Folder`** / **`+ Add File`**, or press `Ctrl+V` (`Cmd+V` on macOS).
3. **Play on your TV or device** — open **VLC** (`Local Network` → `Universal Plug'n'Play`), **Kodi**, or your Smart TV's **Media Player** on the same Wi-Fi/LAN network and browse **RustDLNA**.

## Highlights

- **Clean, Modern Desktop UI**: Native, responsive interface with Paper Light (default) and Obsidian Dark themes, adjustable UI scaling, expandable folder trees, live activity logs, and system tray controls.
- **Lightweight & Portable**: Zero external runtime dependencies (`VCRUNTIME140.dll` statically linked on Windows). If `rustdlna.json` exists next to the binary, `.AppImage`, or `.app` bundle, settings stay portable (ideal for USB drives); otherwise configuration is stored in your standard OS config directory.
- **Direct Local Streaming**: Serves original media files over HTTP with full `206 Partial Content` byte-range seeking for instant scrubbing and no transcoding overhead.
- **Broad Client & Smart TV Compatibility**: Implements SSDP multicast discovery (`239.255.255.250:1900`), UPnP `ContentDirectory:1` (`Browse` and `Search`), and `ConnectionManager:1`.
- **Automatic Sidecar Subtitles**: Pairs matching external subtitle files (`.srt`, `.vtt`, `.ass`, `.ssa`, `.sub`) and exposes them via `sec:CaptionInfo`, `sec:CaptionInfoEx`, `pv:subtitlefile`, and `CaptionInfo.sec` headers for VLC and Smart TVs.
- **Effortless Library Management**: Watch directories automatically for changes, choose a specific LAN interface, monitor live streams, and keep the system awake while serving.

## Supported Formats

- **Video**: MP4, M4V, MKV, AVI, MOV, WebM, TS, M2TS, MTS, MPG, MPEG, WMV, FLV, 3GP, OGV
- **Audio**: MP3, FLAC, WAV, M4A, AAC, OGG, OGA, OPUS, WMA
- **Images**: JPG, JPEG, PNG, WebP, GIF, BMP
- **Subtitles**: SRT, VTT, ASS, SSA, SUB

## Installation

Prebuilt packages are published on the [Microsoft Store](https://apps.microsoft.com/detail/9pbbfpnnfbzm), [crates.io](https://crates.io/crates/rustdlna), [SourceForge](https://sourceforge.net/projects/rustdlna/), and [GitHub Releases](https://github.com/omwardhanM/RustDLNA/releases) (with `SHA256SUMS.txt` checksums).

[![Microsoft Store](https://img.shields.io/badge/Microsoft%20Store-0078D4?style=flat&labelColor=1e232e&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxNiAxNiI%2BPHJlY3QgeD0iMC41IiB5PSIwLjUiIHdpZHRoPSI3IiBoZWlnaHQ9IjciIGZpbGw9IiNGMjUwMjIiLz48cmVjdCB4PSI4LjUiIHk9IjAuNSIgd2lkdGg9IjciIGhlaWdodD0iNyIgZmlsbD0iIzdGQkEwMCIvPjxyZWN0IHg9IjAuNSIgeT0iOC41IiB3aWR0aD0iNyIgaGVpZ2h0PSI3IiBmaWxsPSIjMDBBNEVGIi8%2BPHJlY3QgeD0iOC41IiB5PSI4LjUiIHdpZHRoPSI3IiBoZWlnaHQ9IjciIGZpbGw9IiNGRkI5MDAiLz48L3N2Zz4%3D)](https://apps.microsoft.com/detail/9pbbfpnnfbzm)
[![SourceForge](https://img.shields.io/badge/SourceForge-EE672A?style=flat&labelColor=1e232e&logo=sourceforge&logoColor=white)](https://sourceforge.net/projects/rustdlna/)
[![crates.io](https://img.shields.io/crates/v/rustdlna?label=crates.io&style=flat&labelColor=1e232e&color=b7410e&logo=rust&logoColor=white)](https://crates.io/crates/rustdlna)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/rustdlna/)
[![AppImageHub](https://img.shields.io/badge/AppImageHub-2C9CD4?style=flat&labelColor=1e232e&logo=linux&logoColor=white)](https://appimage.github.io/RustDLNA/)

| Platform | Package / Method | Install / Download |
| --- | --- | --- |
| **Windows** *(x64, ARM64)* | **Microsoft Store / WinGet** | `winget install rustdlna` or [Microsoft Store](https://apps.microsoft.com/detail/9pbbfpnnfbzm) |
| **Windows** *(x64, ARM64)* | **Portable `.exe`** | [`RustDLNA_<version>_Windows_*.exe`](https://github.com/omwardhanM/RustDLNA/releases) |
| **macOS** *(Apple Silicon, Intel)* | **`.dmg` Disk Image** | [`RustDLNA_<version>_macOS_*.dmg`](https://github.com/omwardhanM/RustDLNA/releases) |
| **Linux** *(x86_64, ARM64)* | **AppImage** | [`RustDLNA_<version>_*.AppImage`](https://github.com/omwardhanM/RustDLNA/releases) |
| **Linux** *(x86_64, ARM64)* | **Flatpak** | [`RustDLNA_<version>_Linux_*.flatpak`](https://github.com/omwardhanM/RustDLNA/releases) |
| **Cross-platform** | **Rustyard** | `rustyard install rustdlna` or [Rustyard](https://rustyard.store/apps/rustdlna/) |
| **Cross-platform** | **Cargo / `cargo-binstall`** *(Rust 1.96+)* | `cargo install --locked rustdlna` or `cargo binstall rustdlna` |

<details>
<summary>Platform-specific setup notes (AppImage, macOS Gatekeeper, Flatpak, Linux Cargo deps, Portable mode, CLI)</summary>

- **AppImage**: Open with **[Gear Lever](https://flathub.org/apps/it.mijorus.gearlever)** to integrate into your app launcher, or make executable and run:
  ```bash
  chmod +x RustDLNA_*.AppImage
  ./RustDLNA_*.AppImage
  ```

- **macOS Gatekeeper**: Drag `RustDLNA.app` to `Applications`, then clear quarantine once if prompted:
  ```bash
  xattr -cr /Applications/RustDLNA.app
  ```
- **Flatpak**: Install and launch a downloaded `.flatpak` bundle:
  ```bash
  flatpak install --user RustDLNA_<version>_Linux_x86_64.flatpak
  flatpak run io.github.omwardhanm.rustdlna
  ```
- **Cargo on Linux**: Install native build libraries before `cargo install`: `pkg-config`, `libwayland-dev`, `libxkbcommon-dev`, `libfontconfig1-dev`. (`cargo binstall` installs prebuilt Windows binaries directly and compiles from source on Linux/macOS.)
- **Portable mode**: Place an empty `{}` file named `rustdlna.json` beside the `.exe`, `.AppImage`, or `RustDLNA.app` bundle to keep configuration portable.
- **CLI & Checksums**: Run `rustdlna --help` (`-h`) or `rustdlna --version` (`-V`, `-v`). Verify downloads with `sha256sum -c SHA256SUMS.txt --ignore-missing`.

</details>

## Troubleshooting

- **TV or VLC doesn't see RustDLNA**:
  - On Windows, allow access on **Private networks** when Windows Defender Firewall prompts on first launch.
  - Make sure your TV and computer are on the same LAN/Wi-Fi subnet (disable router *AP/Client Isolation* and avoid guest Wi-Fi networks).
  - If you have VPN, VM, or Docker virtual adapters active, open **Settings → Network Interface** and select your real LAN/Wi-Fi adapter, then click **Restart Server**.

## Building from Source

```bash
git clone https://github.com/omwardhanM/RustDLNA.git
cd RustDLNA
cargo test --locked
cargo run --release
```

## License

Licensed under the [MIT License](LICENSE).

Developer: [Omwardhan Mishra](https://omwardhan.pages.dev)
