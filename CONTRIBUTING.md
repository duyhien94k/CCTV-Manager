# Contributing to CCTV Manager

Contributions are welcome! To keep this project **GPLv3-compliant and legally clean**, please follow these rules when submitting Pull Requests:

1. **No Proprietary SDKs or Binaries**: Do not commit `.dll`, `.so`, `.lib`, `.exe`, or vendor SDK headers (`HCNetSDK`, `dhnetsdk`, `libdanale`, `EzvizOpenSDK`, etc.).
2. **Clean-Room Implementations Only**: Built-in drivers in `src-tauri/src/drivers/` must be clean-room Rust implementations of public/documented protocols (ISAPI, Dahua HTTP CGI, Hi3510 CGI, DVRIP, RTSP, ONVIF, official BYOK OpenAPIs). Never copy decompiled vendor code.
3. **No Hardcoded Secrets or Circumvention**: Never add extracted mobile-app signing keys, hardcoded cloud secrets, or DRM bypass logic.
4. **GPLv3-Compatible Dependencies Only**: New Rust crates or npm packages must use GPLv3-compatible licenses (MIT, Apache-2.0, BSD, ISC, MPL-2.0, Zlib, LGPL, GPLv3 — verified via `src-tauri/deny.toml`).
5. **External Plugins for Closed Protocols**: Publish closed/undocumented vendor protocols as independent out-of-process JSON-RPC 2.0 plugins targeting the `drivers/` specification.
6. **Contributor Agreement (CLA)**: By submitting a Pull Request, you agree that your contribution may be distributed under both **GPL-3.0-or-later** and any commercial dual-license offered by the project maintainer (`duyhien94k@gmail.com`).
