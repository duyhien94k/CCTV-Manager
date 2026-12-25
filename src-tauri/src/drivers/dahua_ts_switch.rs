//! Clean-room Dahua Cloud PoE Switch (`CS4xxx` / `DeviceClass: "TS"`) driver.
//!
//! Speaks Dahua's IoT TSP binary-over-HTTP protocol (`/things/v1/login` + `/things/v1/service`)
//! using CTLV framing verified against `DH-CS4006-4ET2GT-36` firmware `1.000.0000000.9.R`.
//! Zero proprietary SDK binaries required.

use crate::drivers::digest::{build_http_client, md5_hex, parse_digest_challenge, sha256_hex};
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Duration;

pub const OK_CODE: i32 = 1879048192; // 0x7000_0000
pub const AUTH_CHALLENGE_CODE: i32 = 1879048194; // 0x7000_0002

// Verified methodRefMap IDs (from DH-CS4006-4ET2GT-36)
pub const REF_PROPERTY_GET: u16 = 1;
pub const REF_PROPERTY_SET: u16 = 2;
pub const REF_GET_PORT_INFO: u16 = 6;
pub const REF_SET_PORT_INFO: u16 = 7;
pub const REF_GET_NEIGHBOR_INFO: u16 = 31;
pub const REF_GET_DEVICE_CAPS: u16 = 45;
pub const REF_CONFIG_WIRED_NET: u16 = 61;
pub const REF_DEV_POE_CAPS: u16 = 74;
pub const REF_GET_POE_PORT_CFG: u16 = 75;
pub const REF_SET_POE_PORT_CFG: u16 = 76;
pub const REF_GET_PORT_POE_POWER: u16 = 100;
pub const REF_REBOOT: u16 = 107;
pub const REF_GET_PORT_VCT_INFO: u16 = 149;

// Verified property.get field IDs
pub const PROP_MODEL: u16 = 34;
pub const PROP_SOFT_VERSION: u16 = 35;
pub const PROP_DEVICE_CLASS: u16 = 36;
pub const PROP_VENDOR: u16 = 37;
pub const PROP_FIRMWARE_VERSION: u16 = 50;
pub const PROP_IP: u16 = 53;
pub const PROP_GATEWAY: u16 = 54;
pub const PROP_NETMASK: u16 = 55;
pub const PROP_DNS1: u16 = 56;
pub const PROP_DNS2: u16 = 57;
pub const PROP_MAC: u16 = 60;
pub const PROP_SN: u16 = 65;
pub const PROP_TOTAL_POWER: u16 = 70;
pub const PROP_USED_POWER: u16 = 71;
pub const PROP_UPTIME: u16 = 83;
pub const PROP_CPU_USAGE: u16 = 84;
pub const PROP_MEM_USAGE: u16 = 85;
pub const PROP_NTP_ENABLE: u16 = 224;
pub const PROP_CLOUD_ENABLE: u16 = 274;
pub const PROP_CLOUD_STATE: u16 = 276;
pub const PROP_OVERLOAD_POWER: u16 = 279;
pub const PROP_AVAILABLE_POWER: u16 = 280;

static REQ_COUNTER: AtomicU16 = AtomicU16::new(1);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CtlvVal {
    Int(i64),
    Bool(bool),
    Float(f64),
    Str(String),
    Bytes(Vec<u8>),
    Obj(BTreeMap<u16, CtlvVal>),
    Arr(Vec<CtlvVal>),
}

#[derive(Debug, Clone)]
pub struct TspFrame {
    pub req_id: u16,
    pub session: u64,
    pub msg_type: u8,
    pub ok: bool,
    pub err_code: Option<i32>,
    pub method_ref: u16,
    pub payload: BTreeMap<u16, CtlvVal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TsPoePortCfg {
    pub port_id: u16,
    pub port_type: u16,
    pub sub_port_id: u16,
    pub poe_enable: bool,
    pub long_distance_enable: bool,
    pub watchdog_enable: bool,
    pub force_poe_enable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TsSwitchOverview {
    pub model: String,
    pub serial: String,
    pub mac: String,
    pub firmware: String,
    pub uptime_sec: i64,
    pub total_power_w: Option<f64>,
    pub used_power_w: Option<f64>,
    pub available_power_w: Option<f64>,
    pub cloud_enable: Option<bool>,
    pub cloud_state: Option<i64>,
    pub ntp_enable: Option<bool>,
}

/// Computes the Dahua TSP trailing checksum (despite being named `xorCheckSum` in JS,
/// it performs a running byte sum with 16-bit two's-complement inversion when >= 255).
pub fn tsp_checksum(bytes: &[u8]) -> u8 {
    let mut acc: u32 = 0;
    for &b in bytes {
        acc = acc.wrapping_add(b as u32);
        if acc >= 255 {
            acc = (!(acc & 0xFFFF) & 0xFFFF).wrapping_add(1);
        }
    }
    (acc & 0xFF) as u8
}

fn encode_tag(tag: u16) -> (u8, Vec<u8>) {
    if tag <= 0xFF {
        (0b001, vec![tag as u8])
    } else {
        (0b011, vec![(tag >> 8) as u8, (tag & 0xFF) as u8])
    }
}

fn encode_int_bytes(v: i64) -> (u8, Vec<u8>) {
    if (-128..=127).contains(&v) {
        (4, vec![v as i8 as u8])
    } else if (-32768..=32767).contains(&v) {
        (5, (v as i16).to_be_bytes().to_vec())
    } else if (-2_147_483_648..=2_147_483_647).contains(&v) {
        (6, (v as i32).to_be_bytes().to_vec())
    } else {
        (7, v.to_be_bytes().to_vec())
    }
}

fn encode_len_be(byte_len: usize) -> (u8, Vec<u8>) {
    if byte_len <= 0xFF {
        (0, vec![byte_len as u8])
    } else if byte_len <= 0xFFFF {
        (1, (byte_len as u16).to_be_bytes().to_vec())
    } else {
        (2, (byte_len as u32).to_be_bytes().to_vec())
    }
}

pub fn encode_ctlv_field(out: &mut Vec<u8>, tag: u16, val: &CtlvVal) {
    let (tag_bits, tag_bytes) = encode_tag(tag);
    match val {
        CtlvVal::Int(v) => {
            let (type_id, data) = encode_int_bytes(*v);
            out.push((tag_bits << 5) | type_id);
            out.extend_from_slice(&tag_bytes);
            out.extend_from_slice(&data);
        }
        CtlvVal::Bool(b) => {
            let type_id = if *b { 9 } else { 8 };
            out.push((tag_bits << 5) | type_id);
            out.extend_from_slice(&tag_bytes);
        }
        CtlvVal::Float(f) => {
            out.push((tag_bits << 5) | 11);
            out.extend_from_slice(&tag_bytes);
            out.extend_from_slice(&f.to_be_bytes());
        }
        CtlvVal::Str(s) => {
            let raw = s.as_bytes();
            let (offset, len_bytes) = encode_len_be(raw.len());
            out.push((tag_bits << 5) | (20 + offset));
            out.extend_from_slice(&tag_bytes);
            out.extend_from_slice(&len_bytes);
            out.extend_from_slice(raw);
        }
        CtlvVal::Bytes(raw) => {
            let (offset, len_bytes) = encode_len_be(raw.len());
            out.push((tag_bits << 5) | (16 + offset));
            out.extend_from_slice(&tag_bytes);
            out.extend_from_slice(&len_bytes);
            out.extend_from_slice(raw);
        }
        CtlvVal::Obj(map) => {
            out.push((tag_bits << 5) | 29);
            out.extend_from_slice(&tag_bytes);
            for (&k, v) in map {
                encode_ctlv_field(out, k, v);
            }
            out.push(0x1F); // End of object
        }
        CtlvVal::Arr(items) => {
            out.push((tag_bits << 5) | 30);
            out.extend_from_slice(&tag_bytes);
            for item in items {
                encode_ctlv_anon(out, item);
            }
            out.push(0x1C); // End of array
        }
    }
}

fn encode_ctlv_anon(out: &mut Vec<u8>, val: &CtlvVal) {
    match val {
        CtlvVal::Int(v) => {
            let (type_id, data) = encode_int_bytes(*v);
            out.push(type_id);
            out.extend_from_slice(&data);
        }
        CtlvVal::Bool(b) => out.push(if *b { 9 } else { 8 }),
        CtlvVal::Float(f) => {
            out.push(11);
            out.extend_from_slice(&f.to_be_bytes());
        }
        CtlvVal::Str(s) => {
            let raw = s.as_bytes();
            let (offset, len_bytes) = encode_len_be(raw.len());
            out.push(20 + offset);
            out.extend_from_slice(&len_bytes);
            out.extend_from_slice(raw);
        }
        CtlvVal::Bytes(raw) => {
            let (offset, len_bytes) = encode_len_be(raw.len());
            out.push(16 + offset);
            out.extend_from_slice(&len_bytes);
            out.extend_from_slice(raw);
        }
        CtlvVal::Obj(map) => {
            out.push(0x1D);
            for (&k, v) in map {
                encode_ctlv_field(out, k, v);
            }
            out.push(0x1F);
        }
        CtlvVal::Arr(items) => {
            out.push(0x1E);
            for item in items {
                encode_ctlv_anon(out, item);
            }
            out.push(0x1C);
        }
    }
}

/// Encodes `thing.service.property.get` parameter list (`3e 02 [ids...] 1c`).
pub fn encode_property_get(prop_ids: &[u16]) -> Vec<u8> {
    let mut out = vec![0x3E, 0x02];
    for &id in prop_ids {
        if id <= 0xFF {
            out.push(0x00);
            out.push(id as u8);
        } else {
            out.push(0x01);
            out.extend_from_slice(&id.to_be_bytes());
        }
    }
    out.push(0x1C);
    out
}

pub fn encode_kv_object(fields: &[(u16, CtlvVal)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, v) in fields {
        encode_ctlv_field(&mut out, *k, v);
    }
    out
}

fn read_be_u64(slice: &[u8]) -> u64 {
    let mut acc = 0u64;
    for &b in slice {
        acc = (acc << 8) | (b as u64);
    }
    acc
}

fn read_be_i64(slice: &[u8]) -> i64 {
    if slice.is_empty() {
        return 0;
    }
    let neg = (slice[0] & 0x80) != 0;
    let mut acc = if neg { u64::MAX } else { 0u64 };
    for &b in slice {
        acc = (acc << 8) | (b as u64);
    }
    acc as i64
}

fn tag_byte_len(tag_bits: u8) -> usize {
    match tag_bits {
        0b000 => 0,
        0b001 | 0b010 | 0b100 => 1,
        _ => 2,
    }
}

pub fn decode_ctlv_map(data: &[u8], pos: &mut usize) -> BTreeMap<u16, CtlvVal> {
    let mut map = BTreeMap::new();
    while *pos < data.len() {
        let ctrl = data[*pos];
        *pos += 1;
        if ctrl == 0x1C || ctrl == 0x1F {
            break;
        }
        let tag_bits = ctrl >> 5;
        let type_id = ctrl & 0x1F;
        let tlen = tag_byte_len(tag_bits);
        if *pos + tlen > data.len() {
            break;
        }
        let tag = if tlen > 0 {
            let t = read_be_u64(&data[*pos..*pos + tlen]) as u16;
            *pos += tlen;
            t
        } else {
            0
        };
        if let Some(val) = decode_ctlv_value(data, pos, type_id) {
            map.insert(tag, val);
        } else {
            break;
        }
    }
    map
}

fn decode_ctlv_arr(data: &[u8], pos: &mut usize) -> Vec<CtlvVal> {
    let mut arr = Vec::new();
    while *pos < data.len() {
        let ctrl = data[*pos];
        *pos += 1;
        if ctrl == 0x1C || ctrl == 0x1F {
            break;
        }
        let tag_bits = ctrl >> 5;
        let type_id = ctrl & 0x1F;
        let tlen = tag_byte_len(tag_bits);
        if *pos + tlen > data.len() {
            break;
        }
        *pos += tlen;
        if let Some(val) = decode_ctlv_value(data, pos, type_id) {
            arr.push(val);
        } else {
            break;
        }
    }
    arr
}

fn decode_ctlv_value(data: &[u8], pos: &mut usize, type_id: u8) -> Option<CtlvVal> {
    match type_id {
        0..=7 => {
            let n = match type_id {
                0 | 4 => 1,
                1 | 5 => 2,
                2 | 6 => 4,
                _ => 8,
            };
            if *pos + n > data.len() {
                return None;
            }
            let slice = &data[*pos..*pos + n];
            *pos += n;
            Some(CtlvVal::Int(if type_id <= 3 {
                read_be_u64(slice) as i64
            } else {
                read_be_i64(slice)
            }))
        }
        8 => Some(CtlvVal::Bool(false)),
        9 => Some(CtlvVal::Bool(true)),
        10 => {
            if *pos + 4 > data.len() {
                return None;
            }
            let b: [u8; 4] = data[*pos..*pos + 4].try_into().ok()?;
            *pos += 4;
            Some(CtlvVal::Float(f32::from_be_bytes(b) as f64))
        }
        11 => {
            if *pos + 8 > data.len() {
                return None;
            }
            let b: [u8; 8] = data[*pos..*pos + 8].try_into().ok()?;
            *pos += 8;
            Some(CtlvVal::Float(f64::from_be_bytes(b)))
        }
        12 | 13 => {
            let lbytes = if type_id == 12 { 1 } else { 2 };
            if *pos + lbytes > data.len() {
                return None;
            }
            let n = read_be_u64(&data[*pos..*pos + lbytes]) as usize;
            *pos += lbytes;
            if *pos + n > data.len() {
                return None;
            }
            let raw = data[*pos..*pos + n].to_vec();
            *pos += n;
            Some(CtlvVal::Bytes(raw))
        }
        16..=23 => {
            let lbytes = match type_id {
                16 | 20 => 1,
                17 | 21 => 2,
                18 => 3,
                19 | 22 => 4,
                _ => 8,
            };
            if *pos + lbytes > data.len() {
                return None;
            }
            let n = read_be_u64(&data[*pos..*pos + lbytes]) as usize;
            *pos += lbytes;
            if *pos + n > data.len() {
                return None;
            }
            let raw = data[*pos..*pos + n].to_vec();
            *pos += n;
            if type_id >= 20 {
                Some(CtlvVal::Str(String::from_utf8_lossy(&raw).to_string()))
            } else {
                Some(CtlvVal::Bytes(raw))
            }
        }
        29 => Some(CtlvVal::Obj(decode_ctlv_map(data, pos))),
        30 => Some(CtlvVal::Arr(decode_ctlv_arr(data, pos))),
        _ => None,
    }
}

/// Builds a complete Dahua TSP binary frame (ready to Base64-encode for `POST /things/v1/service`).
pub fn build_frame(method_ref: u16, ctlv_body: &[u8], session: u64, flag: bool) -> Vec<u8> {
    let req_id = REQ_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut raw = Vec::with_capacity(20 + ctlv_body.len());
    raw.extend_from_slice(&[0x74, 0xE0, 0x01]);
    raw.extend_from_slice(&req_id.to_be_bytes());
    raw.extend_from_slice(&session.to_be_bytes());
    raw.extend_from_slice(&[0x00, 0x04, if flag { 0x04 } else { 0x00 }]);
    raw.extend_from_slice(&method_ref.to_be_bytes());
    raw.extend_from_slice(ctlv_body);

    let pre_len = raw.len();
    let total = if pre_len < 125 {
        pre_len + 2
    } else {
        pre_len + 3
    };
    let len_bytes = if total > 127 {
        vec![((total & 0x7F) | 0x80) as u8, (total >> 7) as u8]
    } else {
        vec![total as u8]
    };

    let mut frame = Vec::with_capacity(raw.len() + len_bytes.len() + 1);
    frame.extend_from_slice(&raw[..3]);
    frame.extend_from_slice(&len_bytes);
    frame.extend_from_slice(&raw[3..]);
    let chk = tsp_checksum(&frame[2..]);
    frame.push(chk);
    frame
}

/// Parses a Dahua TSP binary response frame.
pub fn parse_frame(raw: &[u8]) -> Result<TspFrame, String> {
    if raw.len() < 18 || raw[0] != 0x74 || raw[1] != 0xE0 || raw[2] != 0x01 {
        return Err("Dahua TSP frame header không hợp lệ".to_string());
    }
    let mut pos = 3;
    let first_len = raw[pos];
    pos += 1;
    if (first_len & 0x80) != 0 {
        pos += 1;
    }
    if pos + 13 > raw.len() {
        return Err("Dahua TSP frame quá ngắn".to_string());
    }
    let req_id = u16::from_be_bytes([raw[pos], raw[pos + 1]]);
    pos += 2;
    let session = read_be_u64(&raw[pos..pos + 8]);
    pos += 8;
    let _reserved = raw[pos];
    pos += 1;
    let msg_type = raw[pos];
    pos += 1;
    let status_flag = raw[pos];
    pos += 1;

    let mut ok = true;
    let mut err_code = None;
    if status_flag == 0x01 {
        if pos + 4 > raw.len() {
            return Err("Dahua TSP thiếu mã lỗi".to_string());
        }
        let code = i32::from_be_bytes([raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]]);
        pos += 4;
        err_code = Some(code);
        ok = code == 0 || code == OK_CODE;
    }

    let end = raw.len().saturating_sub(1); // strip trailing checksum
    let (method_ref, payload) = if msg_type == 0x84 && pos + 2 <= end {
        let mref = u16::from_be_bytes([raw[pos], raw[pos + 1]]);
        pos += 2;
        let map = decode_ctlv_map(&raw[..end], &mut pos);
        (mref, map)
    } else {
        (0, BTreeMap::new())
    };

    Ok(TspFrame {
        req_id,
        session,
        msg_type,
        ok,
        err_code,
        method_ref,
        payload,
    })
}

fn build_tsp_digest_auth(
    user: &str,
    pass: &str,
    challenge: &str,
    uri: &str,
) -> String {
    let params = parse_digest_challenge(challenge);
    let realm = params.get("realm").cloned().unwrap_or_default();
    let nonce = params.get("nonce").cloned().unwrap_or_default();
    let opaque = params.get("opaque").cloned().unwrap_or_default();
    let qop = params.get("qop").cloned().unwrap_or_else(|| "auth".to_string());
    let algo = params.get("algorithm").cloned().unwrap_or_else(|| "MD5".to_string());
    let nc = "00000001";
    let cnonce = &uuid::Uuid::new_v4().simple().to_string()[..16];

    let is_sha256 = algo.to_uppercase().contains("SHA-256") || algo.to_uppercase().contains("SHA2_256");
    let hash = |s: &str| {
        if is_sha256 {
            sha256_hex(s.as_bytes())
        } else {
            md5_hex(s.as_bytes())
        }
    };
    let ha1 = hash(&format!("{user}:{realm}:{pass}"));
    let ha2 = hash(&format!("GET:{uri}"));
    let resp = hash(&format!("{ha1}:{nonce}:{nc}:{cnonce}:{qop}:{ha2}"));

    let mut hdr = format!(
        "Digest username=\"{user}\",realm=\"{realm}\",nonce=\"{nonce}\",uri=\"{uri}\",algorithm={algo},response=\"{resp}\",opaque=\"{opaque}\",qop={qop},nc={nc},cnonce=\"{cnonce}\""
    );
    if algo.eq_ignore_ascii_case("MD5-D") || algo.eq_ignore_ascii_case("DigestMD5-D") {
        let ha1_alt = md5_hex(format!("{user}:{pass}:{realm}").as_bytes());
        let resp2 = md5_hex(format!("{ha1_alt}:{nonce}:{nc}:{cnonce}:{qop}:{ha2}").as_bytes());
        hdr.push_str(&format!(",response2=\"{resp2}\""));
    }
    hdr
}

async fn raw_http1_request(
    ip: &str,
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Result<(u16, std::collections::HashMap<String, String>, String), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addr = format!("{}:{port}", ip.trim());
    let mut stream = tokio::time::timeout(
        Duration::from_millis(4500),
        tokio::net::TcpStream::connect(&addr),
    )
    .await
    .map_err(|_| format!("Dahua TS switch timeout kết nối {addr}"))?
    .map_err(|e| format!("Dahua TS switch không phản hồi ({addr}): {e}"))?;

    let host_hdr = if port == 80 {
        ip.trim().to_string()
    } else {
        format!("{}:{port}", ip.trim())
    };
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host_hdr}\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    let payload = body.unwrap_or(&[]);
    if !payload.is_empty() || method == "POST" {
        req.push_str(&format!("Content-Length: {}\r\n", payload.len()));
    }
    req.push_str("Connection: close\r\n\r\n");

    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| format!("Gửi header TSP lỗi: {e}"))?;
    if !payload.is_empty() {
        stream
            .write_all(payload)
            .await
            .map_err(|e| format!("Gửi body TSP lỗi: {e}"))?;
    }

    let mut resp_buf = Vec::with_capacity(4096);
    let _ = tokio::time::timeout(
        Duration::from_millis(4500),
        stream.read_to_end(&mut resp_buf),
    )
    .await;

    let text = String::from_utf8_lossy(&resp_buf).to_string();
    let (head, resp_body) = text
        .split_once("\r\n\r\n")
        .unwrap_or((text.as_str(), ""));
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let mut hdr_map = std::collections::HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            hdr_map.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    Ok((status, hdr_map, resp_body.to_string()))
}

pub struct DahuaTsSwitchClient {
    ip: String,
    port: u16,
    use_https: bool,
    base_url: String,
    origin: String,
    client: Client,
    token: String,
}

impl DahuaTsSwitchClient {
    /// Logs in via `GET /things/v1/login` (`Custom-Authenticate` Digest) and returns a session client.
    pub async fn login(
        ip: &str,
        http_port: u16,
        use_https: bool,
        username: &str,
        password: &str,
    ) -> Result<Self, String> {
        let scheme = if use_https { "https" } else { "http" };
        let port = if http_port == 0 {
            if use_https { 443 } else { 80 }
        } else {
            http_port
        };
        let ip_clean = ip.trim().to_string();
        let origin = if (use_https && port == 443) || (!use_https && port == 80) {
            format!("{scheme}://{ip_clean}")
        } else {
            format!("{scheme}://{ip_clean}:{port}")
        };
        let base_url = format!("{scheme}://{ip_clean}:{port}");
        let referer = format!("{origin}/");
        let ua = "Mozilla/5.0 (Linux; Android 13) AppleWebKit/537.36 Chrome/120.0 Mobile Safari/537.36";
        let client = build_http_client(4500)?;

        let (st1, h1, b1) = if !use_https {
            raw_http1_request(
                &ip_clean,
                port,
                "GET",
                "/things/v1/login",
                &[
                    ("Custom-Authenticate", "a"),
                    ("Username", username),
                    ("User-Agent", ua),
                    ("Referer", &referer),
                ],
                None,
            )
            .await?
        } else {
            let r = client
                .get(format!("{base_url}/things/v1/login"))
                .header("Custom-Authenticate", "a")
                .header("Username", username)
                .header("User-Agent", ua)
                .header("Referer", &referer)
                .send()
                .await
                .map_err(|e| format!("Dahua TS switch không phản hồi: {e}"))?;
            let st = r.status().as_u16();
            let mut hm = std::collections::HashMap::new();
            for (k, v) in r.headers() {
                if let Ok(vs) = v.to_str() {
                    hm.insert(k.as_str().to_lowercase(), vs.to_string());
                }
            }
            let body = r.text().await.unwrap_or_default();
            (st, hm, body)
        };

        if st1 == 404 {
            return Err("NOT_TSP_SWITCH".to_string());
        }

        let token = if (200..300).contains(&st1) {
            let v: serde_json::Value = serde_json::from_str(&b1).unwrap_or_default();
            v["Token"].as_str().unwrap_or("").to_string()
        } else if st1 == 401 {
            let chal = h1
                .get("custom-authenticate")
                .or_else(|| h1.get("www-authenticate"))
                .ok_or_else(|| "Thiếu header Custom-Authenticate từ switch".to_string())?;
            let auth = build_tsp_digest_auth(username, password, chal, "/things/v1/login");
            let (st2, _, b2) = if !use_https {
                raw_http1_request(
                    &ip_clean,
                    port,
                    "GET",
                    "/things/v1/login",
                    &[
                        ("Authorization", &auth),
                        ("User-Agent", ua),
                        ("Referer", &referer),
                    ],
                    None,
                )
                .await?
            } else {
                let r = client
                    .get(format!("{base_url}/things/v1/login"))
                    .header("Authorization", &auth)
                    .header("User-Agent", ua)
                    .header("Referer", &referer)
                    .send()
                    .await
                    .map_err(|e| format!("Lỗi xác thực Dahua TS switch: {e}"))?;
                let st = r.status().as_u16();
                let body = r.text().await.unwrap_or_default();
                (st, std::collections::HashMap::new(), body)
            };
            let v: serde_json::Value = serde_json::from_str(&b2).unwrap_or_default();
            if !(200..300).contains(&st2) {
                return Err(format!(
                    "Đăng nhập Dahua TS switch thất bại (HTTP {st2}, ErrorCode={})",
                    v["ErrorCode"]
                ));
            }
            if let Some(code) = v["ErrorCode"].as_i64() {
                if code != OK_CODE as i64 {
                    return Err(format!("Sai tài khoản/mật khẩu switch (ErrorCode={code})"));
                }
            }
            v["Token"].as_str().unwrap_or("").to_string()
        } else {
            return Err(format!("Dahua TS login HTTP {st1}"));
        };

        if token.is_empty() {
            return Err("Switch không trả về session Token".to_string());
        }

        Ok(Self {
            ip: ip_clean,
            port,
            use_https,
            base_url,
            origin,
            client,
            token,
        })
    }

    /// Calls `POST /things/v1/service` preserving exact header casing (`Content-Type`, `X-custom-token`)
    /// so strict embedded HTTP/1.1 servers (e.g. `DH-CS4006-4ET2GT-36`) never reject with HTTP 403.
    pub async fn call_service(
        &self,
        method_ref: u16,
        ctlv_body: &[u8],
    ) -> Result<TspFrame, String> {
        let frame = build_frame(method_ref, ctlv_body, 1, false);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&frame);
        let referer = format!("{}/", self.origin);
        let ua = "Mozilla/5.0 (Linux; Android 13) AppleWebKit/537.36 Chrome/120.0 Mobile Safari/537.36";

        let (status, resp_b64) = if !self.use_https {
            let (st, _, body) = raw_http1_request(
                &self.ip,
                self.port,
                "POST",
                "/things/v1/service",
                &[
                    ("Content-Type", "plain/text"),
                    ("X-custom-token", &self.token),
                    ("Origin", &self.origin),
                    ("Referer", &referer),
                    ("User-Agent", ua),
                ],
                Some(b64.as_bytes()),
            )
            .await?;
            (st, body)
        } else {
            let resp = self
                .client
                .post(format!("{}/things/v1/service", self.base_url))
                .header("Content-Type", "plain/text")
                .header("X-custom-token", &self.token)
                .header("Origin", &self.origin)
                .header("Referer", &referer)
                .header("User-Agent", ua)
                .body(b64)
                .send()
                .await
                .map_err(|e| format!("Lỗi gọi TSP service (ref={method_ref}): {e}"))?;
            let st = resp.status().as_u16();
            let body = resp.text().await.map_err(|e| e.to_string())?;
            (st, body)
        };

        if !(200..300).contains(&status) {
            return Err(format!("TSP service HTTP {status}"));
        }
        let raw = base64::engine::general_purpose::STANDARD
            .decode(resp_b64.trim())
            .map_err(|e| format!("Base64 TSP phản hồi lỗi: {e}"))?;
        parse_frame(&raw)
    }

    pub async fn get_port_vct_info(&self, port_id: i64) -> Result<TspFrame, String> {
        let body = encode_kv_object(&[(3, CtlvVal::Arr(vec![CtlvVal::Int(port_id)]))]);
        self.call_service(REF_GET_PORT_VCT_INFO, &body).await
    }

    pub async fn logout(&self) {
        let ua = "Mozilla/5.0 (Linux; Android 13) AppleWebKit/537.36 Chrome/120.0 Mobile Safari/537.36";
        if !self.use_https {
            let _ = raw_http1_request(
                &self.ip,
                self.port,
                "GET",
                "/things/v1/logout",
                &[("X-custom-token", &self.token), ("User-Agent", ua)],
                None,
            )
            .await;
        } else {
            let _ = self
                .client
                .get(format!("{}/things/v1/logout", self.base_url))
                .header("X-custom-token", &self.token)
                .header("User-Agent", ua)
                .send()
                .await;
        }
    }

    pub async fn get_switch_overview(&self) -> Result<TsSwitchOverview, String> {
        let body = encode_property_get(&[
            PROP_MODEL,
            PROP_SN,
            PROP_MAC,
            PROP_FIRMWARE_VERSION,
            PROP_UPTIME,
            PROP_TOTAL_POWER,
            PROP_USED_POWER,
            PROP_AVAILABLE_POWER,
            PROP_CLOUD_ENABLE,
            PROP_CLOUD_STATE,
            PROP_NTP_ENABLE,
        ]);
        let frame = self.call_service(REF_PROPERTY_GET, &body).await?;
        let p = &frame.payload;
        let get_s = |k: u16| match p.get(&k) {
            Some(CtlvVal::Str(s)) => s.clone(),
            _ => String::new(),
        };
        let get_i = |k: u16| match p.get(&k) {
            Some(CtlvVal::Int(v)) => Some(*v),
            _ => None,
        };
        let get_f = |k: u16| match p.get(&k) {
            Some(CtlvVal::Float(v)) => Some(*v),
            Some(CtlvVal::Int(v)) => Some(*v as f64),
            _ => None,
        };
        let get_b = |k: u16| match p.get(&k) {
            Some(CtlvVal::Bool(b)) => Some(*b),
            Some(CtlvVal::Int(v)) => Some(*v != 0),
            _ => None,
        };
        // Verified live on DH-CS4006 (20251112): tspUpTime (83) is {1:day, 2:hour, 3:min, 4:sec}
        let uptime_sec = match p.get(&PROP_UPTIME) {
            Some(CtlvVal::Obj(m)) => {
                let d = match m.get(&1) { Some(CtlvVal::Int(v)) => *v, _ => 0 };
                let h = match m.get(&2) { Some(CtlvVal::Int(v)) => *v, _ => 0 };
                let min = match m.get(&3) { Some(CtlvVal::Int(v)) => *v, _ => 0 };
                let s = match m.get(&4) { Some(CtlvVal::Int(v)) => *v, _ => 0 };
                d * 86400 + h * 3600 + min * 60 + s
            }
            Some(CtlvVal::Int(v)) => *v,
            _ => 0,
        };
        Ok(TsSwitchOverview {
            model: get_s(PROP_MODEL),
            serial: get_s(PROP_SN),
            mac: get_s(PROP_MAC),
            firmware: get_s(PROP_FIRMWARE_VERSION),
            uptime_sec,
            // Verified live: tspTotalPower=360 (36.0W), tspUsedPower=171 (17.1W = 5.0+4.9+2.6+4.6W)
            total_power_w: get_f(PROP_TOTAL_POWER).map(|v| v / 10.0),
            used_power_w: get_f(PROP_USED_POWER).map(|v| v / 10.0),
            available_power_w: get_f(PROP_AVAILABLE_POWER),
            cloud_enable: get_b(PROP_CLOUD_ENABLE),
            cloud_state: get_i(PROP_CLOUD_STATE),
            ntp_enable: get_b(PROP_NTP_ENABLE),
        })
    }

    pub async fn get_poe_port_cfg(&self, offset: i64, len: i64) -> Result<TspFrame, String> {
        let body = encode_kv_object(&[(2, CtlvVal::Int(offset)), (3, CtlvVal::Int(len))]);
        self.call_service(REF_GET_POE_PORT_CFG, &body).await
    }

    pub async fn set_poe_port_cfg(&self, cfg: &TsPoePortCfg) -> Result<TspFrame, String> {
        let mut inner = BTreeMap::new();
        inner.insert(1, CtlvVal::Bool(cfg.poe_enable));
        inner.insert(2, CtlvVal::Bool(cfg.long_distance_enable));
        inner.insert(3, CtlvVal::Bool(cfg.watchdog_enable));
        inner.insert(4, CtlvVal::Int(cfg.port_type as i64));
        inner.insert(5, CtlvVal::Int(cfg.port_id as i64));
        inner.insert(6, CtlvVal::Int(cfg.sub_port_id as i64));
        inner.insert(7, CtlvVal::Bool(cfg.force_poe_enable));
        let body = encode_kv_object(&[(2, CtlvVal::Obj(inner))]);
        self.call_service(REF_SET_POE_PORT_CFG, &body).await
    }

    pub async fn get_port_poe_power(&self, offset: i64, len: i64) -> Result<TspFrame, String> {
        let body = encode_kv_object(&[(2, CtlvVal::Int(len)), (3, CtlvVal::Int(offset))]);
        self.call_service(REF_GET_PORT_POE_POWER, &body).await
    }

    pub async fn get_port_info(&self, offset: i64, len: i64) -> Result<TspFrame, String> {
        let body = encode_kv_object(&[(3, CtlvVal::Int(offset)), (4, CtlvVal::Int(len))]);
        self.call_service(REF_GET_PORT_INFO, &body).await
    }

    pub async fn get_neighbors(&self, offset: i64, len: i64) -> Result<TspFrame, String> {
        let body = encode_kv_object(&[(4, CtlvVal::Int(offset)), (5, CtlvVal::Int(len))]);
        self.call_service(REF_GET_NEIGHBOR_INFO, &body).await
    }

    pub async fn reboot(&self, delay_sec: i64) -> Result<TspFrame, String> {
        let body = encode_kv_object(&[(2, CtlvVal::Int(1)), (3, CtlvVal::Int(delay_sec.max(0)))]);
        self.call_service(REF_REBOOT, &body).await
    }
}

/// Power-cycles a single PoE port on a Dahua `CS4xxx` / `TS` switch while preserving its flags.
pub async fn power_cycle_poe_port(
    ip: &str,
    http_port: u16,
    use_https: bool,
    username: &str,
    password: &str,
    port_no: u16,
    off_delay_ms: u64,
) -> Result<String, String> {
    let cli = DahuaTsSwitchClient::login(ip, http_port, use_https, username, password).await?;

    // Read existing port flags so Extend 250m / Watchdog / ForcePoE are preserved.
    let mut cfg = TsPoePortCfg {
        port_id: port_no,
        port_type: 0,
        sub_port_id: 0,
        poe_enable: false,
        long_distance_enable: false,
        watchdog_enable: false,
        force_poe_enable: false,
    };
    if let Ok(cur) = cli.get_poe_port_cfg(0, 32).await {
        // Verified live on DH-CS4006 (20251112): poePortCfg array is tag 7 (older map used tag 1)
        let items_opt = cur.payload.get(&7).or_else(|| cur.payload.get(&1));
        if let Some(CtlvVal::Arr(items)) = items_opt {
            for item in items {
                if let CtlvVal::Obj(m) = item {
                    let pid = match m.get(&4) {
                        Some(CtlvVal::Int(v)) => *v as u16,
                        _ => continue,
                    };
                    if pid == port_no {
                        cfg.long_distance_enable = matches!(m.get(&1), Some(CtlvVal::Bool(true)));
                        cfg.watchdog_enable = matches!(m.get(&2), Some(CtlvVal::Bool(true)));
                        cfg.port_type = match m.get(&5) {
                            Some(CtlvVal::Int(v)) => *v as u16,
                            _ => 0,
                        };
                        cfg.sub_port_id = match m.get(&6) {
                            Some(CtlvVal::Int(v)) => *v as u16,
                            _ => 0,
                        };
                        cfg.force_poe_enable = matches!(m.get(&7), Some(CtlvVal::Bool(true)));
                        break;
                    }
                }
            }
        }
    }

    cfg.poe_enable = false;
    let off_res = match cli.set_poe_port_cfg(&cfg).await {
        Ok(f) => f,
        Err(e) => {
            cli.logout().await;
            return Err(e);
        }
    };
    if !off_res.ok {
        cli.logout().await;
        return Err(format!(
            "Dahua TS từ chối tắt nguồn PoE cổng #{port_no} (err={:?})",
            off_res.err_code
        ));
    }

    tokio::time::sleep(Duration::from_millis(off_delay_ms.clamp(1000, 10000))).await;

    cfg.poe_enable = true;
    let on_res = cli.set_poe_port_cfg(&cfg).await;
    cli.logout().await;
    let on_frame = on_res?;
    if !on_frame.ok {
        return Err(format!(
            "Đã tắt cổng #{port_no} nhưng bật lại thất bại (err={:?}) — kiểm tra Web Switch!",
            on_frame.err_code
        ));
    }

    Ok(format!(
        "Đã power-cycle nguồn PoE cổng #{port_no} trên Dahua TS Switch ({ip})!"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_matches_js_algorithm() {
        assert_eq!(tsp_checksum(&[0x01, 0x02, 0x03]), 0x06);
        assert_eq!(tsp_checksum(&[0xFE, 0x01]), 0x01); // sum=255 -> (~255+1)&0xFF = 1
    }

    #[test]
    fn encode_property_get_format() {
        let out = encode_property_get(&[34, 276]);
        assert_eq!(out, vec![0x3E, 0x02, 0x00, 34, 0x01, 0x01, 0x14, 0x1C]);
    }

    #[test]
    fn ctlv_roundtrip() {
        let mut inner = BTreeMap::new();
        inner.insert(1, CtlvVal::Bool(true));
        inner.insert(2, CtlvVal::Str("CS4006".to_string()));
        inner.insert(5, CtlvVal::Int(36));
        let body = encode_kv_object(&[(2, CtlvVal::Obj(inner.clone()))]);
        let mut pos = 0;
        let decoded = decode_ctlv_map(&body, &mut pos);
        assert_eq!(decoded.get(&2), Some(&CtlvVal::Obj(inner)));
    }

    #[test]
    fn parse_frame_rejects_malformed_network_data() {
        assert!(parse_frame(&[]).is_err());
        assert!(parse_frame(&[0x74, 0xE0, 0x01]).is_err());
        assert!(parse_frame(&[0x00; 32]).is_err());
        // Valid header but truncated body must error, not panic.
        let mut truncated = vec![0x74, 0xE0, 0x01, 0x80];
        truncated.extend_from_slice(&[0u8; 10]);
        assert!(parse_frame(&truncated).is_err());
    }

    #[test]
    fn build_and_parse_frame_header() {
        let body = encode_property_get(&[PROP_MODEL]);
        let frame = build_frame(REF_PROPERTY_GET, &body, 1, false);
        assert_eq!(&frame[..3], &[0x74, 0xE0, 0x01]);
        assert_eq!(frame.last().copied().unwrap(), tsp_checksum(&frame[2..frame.len() - 1]));
    }
}
