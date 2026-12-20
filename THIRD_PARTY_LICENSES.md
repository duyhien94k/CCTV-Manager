# Third-Party Licenses & Notices

CCTV Manager itself is licensed under the **GNU General Public License v3.0 (`GPL-3.0-or-later`)**.
All bundled Rust crates and npm packages below use permissive licenses (MIT, Apache-2.0, BSD, ISC, Zlib) that are fully compatible with GPLv3.

## Bundled Open-Source Dependencies (Permissive Licenses Only)

### Rust Crates (`src-tauri/Cargo.toml`)
- `tauri` / `tauri-build` — Apache-2.0 OR MIT
- `serde` / `serde_json` — Apache-2.0 OR MIT
- `tokio` — MIT
- `rusqlite` (with bundled SQLite, Public Domain) — MIT
- `sysinfo` — MIT
- `reqwest` — Apache-2.0 OR MIT
- `chrono` — Apache-2.0 OR MIT
- `uuid` — Apache-2.0 OR MIT
- `sha2` — Apache-2.0 OR MIT
- `hex` — Apache-2.0 OR MIT
- `base64` — Apache-2.0 OR MIT
- `directories` — Apache-2.0 OR MIT
- `url` — Apache-2.0 OR MIT

### Frontend Packages (`package.json`)
- `react`, `react-dom` — MIT
- `@tauri-apps/api`, `@tauri-apps/cli` — Apache-2.0 OR MIT
- `lucide-react` — ISC
- `tailwindcss`, `postcss`, `autoprefixer` — MIT
- `vite`, `@vitejs/plugin-react` — MIT
- `typescript` — Apache-2.0

## External Runtime Binaries (Not Bundled in Git Source)

These optional external tools are invoked as separate child processes and are **not** linked into or redistributed within this source repository:

1. **go2rtc** — MIT License (https://github.com/AlexxIT/go2rtc)
2. **FFmpeg / FFprobe** — LGPL v2.1+ or GPL v3.0 (https://ffmpeg.org/legal.html), compatible with CCTV Manager's GPLv3 license when source/download links are preserved.
3. **Optional Native GPU Player (`mpv`)** — GPLv2+ / LGPLv2.1+ (https://mpv.io/ · Windows builds by `shinchiro/mpv-winbuild-cmake`), downloaded on-demand via the in-app Plugin Manager for zero-transcode multi-camera H.265/4K walls.
4. **Optional Local AI Plugin (`YOLOX Nano` Apache-2.0 / `MediaPipe Pose` Apache-2.0)** — Downloaded only when the user opts in via the installer checkbox or in-app Plugin Manager.
5. **Optional User-Installed Driver Plugins** — Installed separately by end users under `<app_data_dir>/drivers/` as independent out-of-process JSON-RPC executables, governed solely by their respective authors' licenses/EULAs.
