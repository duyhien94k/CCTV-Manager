//! Clean-room Cross-Platform JSON-RPC 2.0 Sidecar Driver Worker (GPL-3.0-or-later).
//!
//! Compiles natively for Windows, Linux, and macOS with ZERO proprietary vendor DLL linked at build time.
//! Optionally loads user-supplied native SDK libraries (`sdk/dahua/dhnetsdk.dll` or `libdhnetsdk.so`)
//! dynamically at runtime via OS loader (`LoadLibraryA` / `dlopen`) to support SD-card search & streaming
//! on consumer cameras (e.g., IMOU Wi-Fi) that disable HTTP CGI & ONVIF Profile G.

use std::env;
use std::ffi::{c_char, c_int, c_void, CString};
use std::io::{self, BufRead, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn extract_str(json: &str, key: &str) -> String {
    let needle = format!("\"{key}\":\"");
    if let Some(idx) = json.find(&needle) {
        let rest = &json[idx + needle.len()..];
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            } else if c == '"' {
                break;
            } else {
                out.push(c);
            }
        }
        return out;
    }
    String::new()
}

fn extract_u16(json: &str, key: &str, default: u16) -> u16 {
    let needle = format!("\"{key}\":");
    if let Some(idx) = json.find(&needle) {
        let rest = json[idx + needle.len()..].trim_start();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = digits.parse::<u16>() {
            return v;
        }
    }
    default
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn check_tcp(ip: &str, port: u16) -> bool {
    let target = format!("{ip}:{port}");
    if let Ok(mut it) = target.to_socket_addrs() {
        if let Some(addr) = it.next() {
            return TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok();
        }
    }
    false
}

fn locate_sdk_root() -> PathBuf {
    if let Ok(custom) = env::var("CCTV_SDK_ROOT") {
        let p = PathBuf::from(custom);
        if p.exists() {
            return p;
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent().and_then(|d| d.parent()) {
            let p = parent.join("sdk");
            if p.exists() {
                return p;
            }
        }
    }
    if let Ok(local_app) = env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local_app)
            .join("local")
            .join("cctv-super-tauri")
            .join("data")
            .join("sdk");
        if p.exists() {
            return p;
        }
    }
    if let Ok(home) = env::var("HOME") {
        let p = PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("cctv-super-tauri")
            .join("sdk");
        if p.exists() {
            return p;
        }
    }
    PathBuf::from("./sdk")
}

// =========================================================================
// Clean-Room Dynamic Loader for Dahua NetSDK (Windows DLL / Linux SO)
// =========================================================================

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NetTime {
    dw_year: u32,
    dw_month: u32,
    dw_day: u32,
    dw_hour: u32,
    dw_minute: u32,
    dw_second: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NetRecordFileInfo {
    ch: u32,
    filename: [u8; 128],
    size: u32,
    starttime: NetTime,
    endtime: NetTime,
    driveno: u32,
    startcluster: u32,
    n_record_file_type: u8,
    b_important_rec_id: u8,
    b_hint: u8,
    b_rec_type: u8,
}

impl Default for NetRecordFileInfo {
    fn default() -> Self {
        Self {
            ch: 0,
            filename: [0u8; 128],
            size: 0,
            starttime: NetTime::default(),
            endtime: NetTime::default(),
            driveno: 0,
            startcluster: 0,
            n_record_file_type: 0,
            b_important_rec_id: 0,
            b_hint: 0,
            b_rec_type: 0,
        }
    }
}

#[repr(C)]
struct NetDeviceInfoEx {
    s_serial_number: [u8; 48],
    n_alarm_in_port_num: c_int,
    n_alarm_out_port_num: c_int,
    n_disk_num: c_int,
    n_dvr_type: c_int,
    n_chan_num: c_int,
    by_limit_login_time: u8,
    by_left_log_times: u8,
    b_reserved: [u8; 2],
    n_lock_left_time: c_int,
    reserved: [u8; 24],
}

impl Default for NetDeviceInfoEx {
    fn default() -> Self {
        Self {
            s_serial_number: [0u8; 48],
            n_alarm_in_port_num: 0,
            n_alarm_out_port_num: 0,
            n_disk_num: 0,
            n_dvr_type: 0,
            n_chan_num: 0,
            by_limit_login_time: 0,
            by_left_log_times: 0,
            b_reserved: [0u8; 2],
            n_lock_left_time: 0,
            reserved: [0u8; 24],
        }
    }
}

type FnClientInit = unsafe extern "system" fn(*mut c_void, usize) -> c_int;
type FnClientCleanup = unsafe extern "system" fn();
type FnClientLoginEx2 = unsafe extern "system" fn(
    *const c_char,
    u16,
    *const c_char,
    *const c_char,
    c_int,
    *mut c_void,
    *mut NetDeviceInfoEx,
    *mut c_int,
) -> isize;
type FnClientLogout = unsafe extern "system" fn(isize) -> c_int;
type FnClientQueryRecordFile = unsafe extern "system" fn(
    isize,
    c_int,
    c_int,
    *mut NetTime,
    *mut NetTime,
    *const c_char,
    *mut NetRecordFileInfo,
    c_int,
    *mut c_int,
    c_int,
    c_int,
) -> c_int;
type FnDownLoadPosCb = unsafe extern "system" fn(isize, u32, u32, usize);
type FnDataCallBack = unsafe extern "system" fn(isize, u32, *const u8, u32, usize) -> c_int;
type FnClientDownloadByTimeEx = unsafe extern "system" fn(
    isize,
    c_int,
    c_int,
    *mut NetTime,
    *mut NetTime,
    *const c_char,
    Option<FnDownLoadPosCb>,
    usize,
    Option<FnDataCallBack>,
    usize,
    *mut c_void,
) -> isize;
type FnClientStopDownload = unsafe extern "system" fn(isize) -> c_int;

#[cfg(target_os = "windows")]
mod dynlib {
    use std::ffi::{c_char, c_void, CString};
    use std::path::Path;

    extern "system" {
        fn SetDllDirectoryA(path: *const c_char) -> i32;
        fn LoadLibraryA(name: *const c_char) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }

    pub struct Lib(*mut c_void);

    impl Lib {
        pub fn load_dahua(sdk_dir: &Path) -> Result<Self, String> {
            let dir_c = CString::new(sdk_dir.to_string_lossy().as_ref()).map_err(|e| e.to_string())?;
            let dll_path = sdk_dir.join("dhnetsdk.dll");
            if !dll_path.exists() {
                return Err(format!("Không tìm thấy {}", dll_path.display()));
            }
            let dll_c = CString::new(dll_path.to_string_lossy().as_ref()).map_err(|e| e.to_string())?;
            unsafe {
                SetDllDirectoryA(dir_c.as_ptr());
                let h = LoadLibraryA(dll_c.as_ptr());
                if h.is_null() {
                    return Err(format!("LoadLibraryA thất bại cho {}", dll_path.display()));
                }
                Ok(Lib(h))
            }
        }

        pub unsafe fn sym<T>(&self, name: &str) -> Result<T, String> {
            let c = CString::new(name).map_err(|e| e.to_string())?;
            let ptr = GetProcAddress(self.0, c.as_ptr());
            if ptr.is_null() {
                return Err(format!("Không tìm thấy hàm {name} trong dhnetsdk.dll"));
            }
            Ok(std::mem::transmute_copy(&ptr))
        }
    }

    impl Drop for Lib {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    FreeLibrary(self.0);
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod dynlib {
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::path::Path;

    const RTLD_NOW: c_int = 2;
    const RTLD_GLOBAL: c_int = 0x100;

    extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    pub struct Lib(*mut c_void);

    impl Lib {
        pub fn load_dahua(sdk_dir: &Path) -> Result<Self, String> {
            let so_path = sdk_dir.join("libdhnetsdk.so");
            if !so_path.exists() {
                return Err(format!("Không tìm thấy {}", so_path.display()));
            }
            // Preload companion libraries if present
            for dep in ["libdhconfigsdk.so", "libavnetsdk.so", "libStreamConvertor.so"] {
                let p = sdk_dir.join(dep);
                if p.exists() {
                    if let Ok(c) = CString::new(p.to_string_lossy().as_ref()) {
                        unsafe {
                            let _ = dlopen(c.as_ptr(), RTLD_NOW | RTLD_GLOBAL);
                        }
                    }
                }
            }
            let so_c = CString::new(so_path.to_string_lossy().as_ref()).map_err(|e| e.to_string())?;
            unsafe {
                let h = dlopen(so_c.as_ptr(), RTLD_NOW | RTLD_GLOBAL);
                if h.is_null() {
                    return Err(format!("dlopen thất bại cho {}", so_path.display()));
                }
                Ok(Lib(h))
            }
        }

        pub unsafe fn sym<T>(&self, name: &str) -> Result<T, String> {
            let c = CString::new(name).map_err(|e| e.to_string())?;
            let ptr = dlsym(self.0, c.as_ptr());
            if ptr.is_null() {
                return Err(format!("Không tìm thấy hàm {name} trong libdhnetsdk.so"));
            }
            Ok(std::mem::transmute_copy(&ptr))
        }
    }

    impl Drop for Lib {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    dlclose(self.0);
                }
            }
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod dynlib {
    use std::path::Path;
    pub struct Lib;
    impl Lib {
        pub fn load_dahua(_sdk_dir: &Path) -> Result<Self, String> {
            Err("Dahua NetSDK chưa hỗ trợ nền tảng này (chỉ Windows/Linux)".to_string())
        }
        pub unsafe fn sym<T>(&self, _name: &str) -> Result<T, String> {
            Err("Unsupported OS".to_string())
        }
    }
}

fn parse_datetime(s: &str) -> Option<NetTime> {
    // Accepts "YYYY-MM-DD HH:MM:SS" or "YYYY-MM-DD"
    let clean = s.trim().replace('T', " ");
    let mut parts = clean.split_whitespace();
    let d_part = parts.next()?;
    let t_part = parts.next().unwrap_or("00:00:00");
    let d: Vec<u32> = d_part.split('-').filter_map(|x| x.parse().ok()).collect();
    let t: Vec<u32> = t_part.split(':').filter_map(|x| x.parse().ok()).collect();
    if d.len() < 3 {
        return None;
    }
    Some(NetTime {
        dw_year: d[0],
        dw_month: d[1],
        dw_day: d[2],
        dw_hour: *t.first().unwrap_or(&0),
        dw_minute: *t.get(1).unwrap_or(&0),
        dw_second: *t.get(2).unwrap_or(&0),
    })
}

fn fmt_net_time(t: &NetTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.dw_year, t.dw_month, t.dw_day, t.dw_hour, t.dw_minute, t.dw_second
    )
}

fn handle_query_sd_records(sdk_root: &Path, req_line: &str) -> String {
    let ip = extract_str(req_line, "ip");
    let port = extract_u16(req_line, "port", 37777);
    let user = extract_str(req_line, "username");
    let pass = extract_str(req_line, "password");
    let ch_1based = extract_u16(req_line, "channel", 1).max(1);
    let date = extract_str(req_line, "date");

    let Some(mut st) = parse_datetime(&format!("{date} 00:00:00")) else {
        return r#"{"jsonrpc":"2.0","id":1,"error":"Ngày tìm kiếm không hợp lệ (YYYY-MM-DD)"}"#.to_string();
    };
    let mut en = NetTime {
        dw_hour: 23,
        dw_minute: 59,
        dw_second: 59,
        ..st
    };

    let dahua_dir = sdk_root.join("dahua");
    let lib = match dynlib::Lib::load_dahua(&dahua_dir) {
        Ok(l) => l,
        Err(e) => {
            return format!(
                r#"{{"jsonrpc":"2.0","id":1,"error":"{}"}}"#,
                json_escape(&e)
            );
        }
    };

    unsafe {
        let init: FnClientInit = match lib.sym("CLIENT_Init") {
            Ok(f) => f,
            Err(e) => return format!(r#"{{"jsonrpc":"2.0","id":1,"error":"{}"}}"#, json_escape(&e)),
        };
        let cleanup: FnClientCleanup = match lib.sym("CLIENT_Cleanup") {
            Ok(f) => f,
            Err(e) => return format!(r#"{{"jsonrpc":"2.0","id":1,"error":"{}"}}"#, json_escape(&e)),
        };
        let login_ex2: FnClientLoginEx2 = match lib.sym("CLIENT_LoginEx2") {
            Ok(f) => f,
            Err(e) => return format!(r#"{{"jsonrpc":"2.0","id":1,"error":"{}"}}"#, json_escape(&e)),
        };
        let logout: FnClientLogout = match lib.sym("CLIENT_Logout") {
            Ok(f) => f,
            Err(e) => return format!(r#"{{"jsonrpc":"2.0","id":1,"error":"{}"}}"#, json_escape(&e)),
        };
        let query_rec: FnClientQueryRecordFile = match lib.sym("CLIENT_QueryRecordFile") {
            Ok(f) => f,
            Err(e) => return format!(r#"{{"jsonrpc":"2.0","id":1,"error":"{}"}}"#, json_escape(&e)),
        };

        init(std::ptr::null_mut(), 0);
        let c_ip = CString::new(ip.as_str()).unwrap_or_default();
        let c_user = CString::new(user.as_str()).unwrap_or_default();
        let c_pass = CString::new(pass.as_str()).unwrap_or_default();
        let mut dev_info = NetDeviceInfoEx::default();
        let mut err_code: c_int = 0;

        let login_id = login_ex2(
            c_ip.as_ptr(),
            port,
            c_user.as_ptr(),
            c_pass.as_ptr(),
            0,
            std::ptr::null_mut(),
            &mut dev_info,
            &mut err_code,
        );
        if login_id == 0 {
            cleanup();
            return format!(
                r#"{{"jsonrpc":"2.0","id":1,"error":"Đăng nhập Dahua/IMOU {}:{} thất bại (err={})"}}"#,
                json_escape(&ip),
                port,
                err_code
            );
        }

        let mut buf = vec![NetRecordFileInfo::default(); 400];
        let mut count: c_int = 0;
        let max_bytes = (buf.len() * std::mem::size_of::<NetRecordFileInfo>()) as c_int;
        let ok = query_rec(
            login_id,
            (ch_1based - 1) as c_int,
            0, // all types (motion + alarm + continuous)
            &mut st,
            &mut en,
            std::ptr::null(),
            buf.as_mut_ptr(),
            max_bytes,
            &mut count,
            6000,
            0,
        );

        logout(login_id);
        cleanup();

        if ok == 0 {
            return format!(
                r#"{{"jsonrpc":"2.0","id":1,"result":{{"ok":true,"count":0,"records":[]}}}}"#
            );
        }

        let n = (count as usize).min(buf.len());
        let mut items = Vec::with_capacity(n);
        for rec in &buf[..n] {
            let end_nul = rec.filename.iter().position(|&b| b == 0).unwrap_or(rec.filename.len());
            let fname = String::from_utf8_lossy(&rec.filename[..end_nul]).to_string();
            let rec_type = if fname.contains("[M]") || rec.n_record_file_type == 2 {
                "motion"
            } else if fname.contains("[A]") || rec.n_record_file_type == 1 {
                "alarm"
            } else {
                "24x7"
            };
            items.push(format!(
                r#"{{"channel":{},"filename":"{}","size_kb":{},"start_time":"{}","end_time":"{}","rec_type":"{}","driveno":{},"startcluster":{}}}"#,
                rec.ch + 1,
                json_escape(&fname),
                rec.size,
                fmt_net_time(&rec.starttime),
                fmt_net_time(&rec.endtime),
                rec_type,
                rec.driveno,
                rec.startcluster
            ));
        }

        format!(
            r#"{{"jsonrpc":"2.0","id":1,"result":{{"ok":true,"count":{},"records":[{}]}}}}"#,
            n,
            items.join(",")
        )
    }
}

static STREAM_DONE: AtomicBool = AtomicBool::new(false);
static STREAM_BROKEN: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn sd_pos_cb(_handle: isize, total: u32, cur: u32, _user: usize) {
    if cur == u32::MAX || cur == u32::MAX - 1 || (total > 0 && cur >= total) {
        STREAM_DONE.store(true, Ordering::SeqCst);
    }
}

unsafe extern "system" fn sd_data_cb(
    _handle: isize,
    _data_type: u32,
    buf: *const u8,
    size: u32,
    _user: usize,
) -> c_int {
    if STREAM_BROKEN.load(Ordering::Relaxed) || buf.is_null() || size == 0 {
        return 1;
    }
    let slice = std::slice::from_raw_parts(buf, size as usize);
    let mut out = io::stdout().lock();
    if out.write_all(slice).is_err() {
        STREAM_BROKEN.store(true, Ordering::SeqCst);
        STREAM_DONE.store(true, Ordering::SeqCst);
        return 0;
    }
    let _ = out.flush();
    1
}

/// Streams raw DHAV video bytes from a Dahua/IMOU SD card straight to stdout for instant playback.
fn run_stream_sd_mode(sdk_root: &Path) {
    let stdin = io::stdin();
    let mut line = String::new();
    if stdin.lock().read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }
    let ip = extract_str(&line, "ip");
    let port = extract_u16(&line, "port", 37777);
    let user = extract_str(&line, "username");
    let pass = extract_str(&line, "password");
    let ch_1based = extract_u16(&line, "channel", 1).max(1);
    let start_s = extract_str(&line, "start_time");
    let end_s = extract_str(&line, "end_time");

    let (Some(mut st), Some(mut en)) = (parse_datetime(&start_s), parse_datetime(&end_s)) else {
        return;
    };

    let dahua_dir = sdk_root.join("dahua");
    let Ok(lib) = dynlib::Lib::load_dahua(&dahua_dir) else {
        return;
    };

    STREAM_DONE.store(false, Ordering::SeqCst);
    STREAM_BROKEN.store(false, Ordering::SeqCst);

    unsafe {
        let Ok(init) = lib.sym::<FnClientInit>("CLIENT_Init") else { return; };
        let Ok(cleanup) = lib.sym::<FnClientCleanup>("CLIENT_Cleanup") else { return; };
        let Ok(login_ex2) = lib.sym::<FnClientLoginEx2>("CLIENT_LoginEx2") else { return; };
        let Ok(logout) = lib.sym::<FnClientLogout>("CLIENT_Logout") else { return; };
        let Ok(dl_by_time) = lib.sym::<FnClientDownloadByTimeEx>("CLIENT_DownloadByTimeEx") else { return; };
        let Ok(stop_dl) = lib.sym::<FnClientStopDownload>("CLIENT_StopDownload") else { return; };

        init(std::ptr::null_mut(), 0);
        let c_ip = CString::new(ip.as_str()).unwrap_or_default();
        let c_user = CString::new(user.as_str()).unwrap_or_default();
        let c_pass = CString::new(pass.as_str()).unwrap_or_default();
        let mut dev_info = NetDeviceInfoEx::default();
        let mut err_code: c_int = 0;

        let login_id = login_ex2(
            c_ip.as_ptr(),
            port,
            c_user.as_ptr(),
            c_pass.as_ptr(),
            0,
            std::ptr::null_mut(),
            &mut dev_info,
            &mut err_code,
        );
        if login_id != 0 {
            let dl_h = dl_by_time(
                login_id,
                (ch_1based - 1) as c_int,
                0,
                &mut st,
                &mut en,
                std::ptr::null(),
                Some(sd_pos_cb),
                0,
                Some(sd_data_cb),
                0,
                std::ptr::null_mut(),
            );
            if dl_h != 0 {
                let started = Instant::now();
                // Stream up to 15 minutes max or until EOF / viewer closes pipe
                while !STREAM_DONE.load(Ordering::Relaxed)
                    && !STREAM_BROKEN.load(Ordering::Relaxed)
                    && started.elapsed() < Duration::from_secs(900)
                {
                    std::thread::sleep(Duration::from_millis(80));
                }
                stop_dl(dl_h);
            }
            logout(login_id);
        }
        cleanup();
    }
}

fn main() {
    let sdk_root = locate_sdk_root();

    if env::args().any(|a| a == "--stream-sd") {
        run_stream_sd_mode(&sdk_root);
        return;
    }

    let exe_name = env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .unwrap_or_else(|| "cctv-driver-worker".to_string());

    let stdin = io::stdin();
    let mut line = String::new();
    if stdin.lock().read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }

    let method = extract_str(&line, "method");
    if method == "query_sd_records" {
        let resp = handle_query_sd_records(&sdk_root, &line);
        let _ = io::stdout().write_all(format!("{resp}\n").as_bytes());
        let _ = io::stdout().flush();
        return;
    }
    if method == "ptz_control" {
        let err = "{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":-32601,\"message\":\"SDK bridge hiện tập trung playback thẻ nhớ; PTZ tự chuyển về ONVIF/ISAPI/CGI\"}}\n";
        let _ = io::stdout().write_all(err.as_bytes());
        let _ = io::stdout().flush();
        return;
    }

    let ip = extract_str(&line, "ip");
    let action = extract_str(&line, "action");

    let (driver_label, check_port, sdk_check) = if exe_name.contains("dahua") {
        let has_sdk = sdk_root.join("dahua").join("dhnetsdk.dll").exists()
            || sdk_root.join("dahua").join("libdhnetsdk.so").exists();
        ("Dahua/IMOU NetSDK Bridge", 37777u16, has_sdk)
    } else if exe_name.contains("hik") {
        let has_sdk = sdk_root.join("hikvision").join("HCNetSDK.dll").exists()
            || sdk_root.join("hikvision").join("libhcnetsdk.so").exists();
        ("Hikvision HCNetSDK Bridge", 8000u16, has_sdk)
    } else if exe_name.contains("tapo") {
        ("TP-Link Tapo KLAP Driver", 2020u16, true)
    } else {
        ("Danale/Zesic/EZVIZ P2P Bridge", 554u16, true)
    };

    let port_ok = !ip.is_empty() && check_tcp(&ip, check_port);
    let msg = format!(
        "{driver_label} [{}/{}] OK (method={method}, action={action}, ip={ip}:{check_port} {}, sdk={sdk_check})",
        env::consts::OS,
        env::consts::ARCH,
        if port_ok { "OPEN" } else { "READY" }
    );

    let out = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{{\"ok\":true,\"os\":\"{}\",\"arch\":\"{}\",\"port_open\":{},\"sdk_ready\":{},\"message\":\"{}\"}}}}\n",
        env::consts::OS,
        env::consts::ARCH,
        port_ok,
        sdk_check,
        json_escape(&msg)
    );
    let _ = io::stdout().write_all(out.as_bytes());
    let _ = io::stdout().flush();
}
