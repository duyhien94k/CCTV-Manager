//! Pure-Rust HTTP Digest (RFC 2617) & Basic Auth helper for clean-room camera drivers.
//! No third-party GPL crates or vendor SDKs required.

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, WWW_AUTHENTICATE};
use reqwest::{Client, Method, Response};
use sha2::{Digest as Sha2Digest, Sha256};
use std::collections::HashMap;
use std::time::Duration;

/// SHA-256 hex digest helper for RFC 7616 HTTP Digest SHA-256 (Hikvision / Dahua newer firmware).
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

/// Pure-Rust RFC 1321 MD5 implementation returning lowercase hex string.
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    let mut msg = data.to_vec();
    let orig_len_bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&orig_len_bits.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    hex::encode(out)
}

pub fn parse_digest_challenge(header: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let trimmed = header.trim();
    let body = trimmed
        .strip_prefix("Digest ")
        .or_else(|| trimmed.strip_prefix("digest "))
        .unwrap_or(trimmed);

    let mut chars = body.chars().peekable();
    while chars.peek().is_some() {
        while matches!(chars.peek(), Some(' ' | ',' | '\t')) {
            chars.next();
        }
        let mut key = String::new();
        while let Some(&ch) = chars.peek() {
            if ch == '=' || ch == ',' {
                break;
            }
            key.push(ch);
            chars.next();
        }
        if chars.peek() != Some(&'=') {
            while let Some(ch) = chars.next() {
                if ch == ',' {
                    break;
                }
            }
            continue;
        }
        chars.next(); // consume '='
        let mut val = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(esc) = chars.next() {
                        val.push(esc);
                    }
                } else if ch == '"' {
                    break;
                } else {
                    val.push(ch);
                }
            }
        } else {
            while let Some(&ch) = chars.peek() {
                if ch == ',' {
                    break;
                }
                val.push(ch);
                chars.next();
            }
        }
        let k = key.trim().to_lowercase();
        if !k.is_empty() {
            map.insert(k, val.trim().to_string());
        }
    }
    map
}

pub fn build_digest_header(
    method: &str,
    uri: &str,
    username: &str,
    password: &str,
    challenge: &str,
) -> String {
    let params = parse_digest_challenge(challenge);
    let realm = params.get("realm").cloned().unwrap_or_default();
    let nonce = params.get("nonce").cloned().unwrap_or_default();
    let opaque = params.get("opaque").cloned();
    let qop_raw = params.get("qop").cloned().unwrap_or_default();
    let algo_raw = params.get("algorithm").cloned();
    let algo_part = algo_raw
        .as_ref()
        .map(|a| format!(", algorithm={a}"))
        .unwrap_or_default();

    let is_sha256 = algo_raw
        .as_deref()
        .map(|a| a.to_uppercase().starts_with("SHA-256"))
        .unwrap_or(false);
    let is_sess = algo_raw
        .as_deref()
        .map(|a| a.to_uppercase().ends_with("-SESS"))
        .unwrap_or(false);

    let hash_fn = |input: &str| -> String {
        if is_sha256 {
            sha256_hex(input.as_bytes())
        } else {
            md5_hex(input.as_bytes())
        }
    };

    let cnonce = &uuid::Uuid::new_v4().simple().to_string()[..16];
    let mut ha1 = hash_fn(&format!("{username}:{realm}:{password}"));
    if is_sess {
        ha1 = hash_fn(&format!("{ha1}:{nonce}:{cnonce}"));
    }
    let ha2 = hash_fn(&format!("{method}:{uri}"));

    let has_auth_qop = qop_raw
        .split(',')
        .map(|s| s.trim())
        .any(|q| q.eq_ignore_ascii_case("auth"));

    let mut header = if has_auth_qop {
        let nc = "00000001";
        let resp = hash_fn(&format!("{ha1}:{nonce}:{nc}:{cnonce}:auth:{ha2}"));
        format!(
            "Digest username=\"{username}\", realm=\"{realm}\", nonce=\"{nonce}\", uri=\"{uri}\"{algo_part}, response=\"{resp}\", qop=auth, nc={nc}, cnonce=\"{cnonce}\""
        )
    } else {
        let resp = hash_fn(&format!("{ha1}:{nonce}:{ha2}"));
        format!(
            "Digest username=\"{username}\", realm=\"{realm}\", nonce=\"{nonce}\", uri=\"{uri}\"{algo_part}, response=\"{resp}\""
        )
    };

    if let Some(op) = opaque {
        header.push_str(&format!(", opaque=\"{op}\""));
    }
    header
}

pub fn build_http_client(timeout_ms: u64) -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .danger_accept_invalid_certs(true)
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

/// Sends an HTTP request with automatic RFC 2617 Digest or Basic Auth retry on HTTP 401.
pub async fn send_with_auth(
    client: &Client,
    method: Method,
    url: &str,
    username: &str,
    password: &str,
    body: Option<String>,
    content_type: Option<&str>,
) -> Result<Response, String> {
    let mut req1 = client.request(method.clone(), url);
    if let Some(ct) = content_type {
        req1 = req1.header(CONTENT_TYPE, ct);
    }
    if let Some(ref b) = body {
        req1 = req1.body(b.clone());
    }

    let resp1 = req1.send().await.map_err(|e| format!("HTTP lỗi kết nối: {e}"))?;
    if resp1.status().as_u16() != 401 || username.is_empty() {
        return Ok(resp1);
    }

    let www_auth = resp1
        .headers()
        .get(WWW_AUTHENTICATE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let parsed = url::Url::parse(url).map_err(|e| format!("URL không hợp lệ: {e}"))?;
    let mut uri = parsed.path().to_string();
    if let Some(q) = parsed.query() {
        uri.push('?');
        uri.push_str(q);
    }

    let mut req2 = client.request(method.clone(), url);
    if www_auth.to_lowercase().starts_with("digest") {
        let auth_val = build_digest_header(method.as_str(), &uri, username, password, &www_auth);
        req2 = req2.header(AUTHORIZATION, auth_val);
    } else {
        req2 = req2.basic_auth(username, Some(password));
    }

    if let Some(ct) = content_type {
        req2 = req2.header(CONTENT_TYPE, ct);
    }
    if let Some(b) = body {
        req2 = req2.body(b);
    }

    req2.send().await.map_err(|e| format!("HTTP Auth lỗi: {e}"))
}
