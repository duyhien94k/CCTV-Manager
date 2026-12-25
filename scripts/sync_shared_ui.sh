#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cp "$ROOT/pwa/cctv-shared.js" "$ROOT/mobile-android/app/src/main/assets/cctv-shared.js"
echo "Synced pwa/cctv-shared.js -> mobile-android/app/src/main/assets/cctv-shared.js"
echo "Note: src-tauri/src/web_server.rs embeds pwa/cctv-shared.js directly via include_str!"
