//! Pure-Rust Uniview (UNV) LAPI v1.0 HTTP/Digest driver.
//! Endpoints: `/LAPI/V1.0/System/...`, `/LAPI/V1.0/Storage/...`, `/LAPI/V1.0/Network/...`.

use crate::drivers::digest::{build_http_client, send_with_auth};
use chrono::Local;
use reqwest::Method;
use serde_json::{json, Value};

fn base_url(host: &str, http_port: u16, path: &str) -> String {
    let p = if http_port == 0 { 80 } else { http_port };
    format!("http://{}:{p}{path}", host.trim())
}

async fn lapi_get(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    path: &str,
) -> Result<Value, String> {
    let client = build_http_client(3500)?;
    let url = base_url(host, http_port, path);
    let resp = send_with_auth(&client, Method::GET, &url, username, password, None, None).await?;
    if !resp.status().is_success() {
        return Err(format!("UNV LAPI GET {path} HTTP {}", resp.status().as_u16()));
    }
    let text = resp.text().await.unwrap_or_default();
    serde_json::from_str::<Value>(&text)
        .map_err(|_| format!("UNV LAPI phản hồi không phải JSON: {}", text.chars().take(120).collect::<String>()))
}

/// Probes and returns UNV DeviceBasicInfo (`/LAPI/V1.0/System/DeviceBasicInfo`).
pub async fn get_device_info(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Value, String> {
    lapi_get(host, http_port, username, password, "/LAPI/V1.0/System/DeviceBasicInfo").await
}

/// Reads UNV system time (`/LAPI/V1.0/System/Time`).
pub async fn get_time_info(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Value, String> {
    lapi_get(host, http_port, username, password, "/LAPI/V1.0/System/Time").await
}

/// Configures Internet NTP sync on UNV NVR/IPC (`/LAPI/V1.0/System/Time/NTP`).
pub async fn set_ntp_config(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
    ntp_host: &str,
    ntp_port: u16,
    interval_min: u32,
) -> Result<String, String> {
    let client = build_http_client(4000)?;
    let srv = if ntp_host.trim().is_empty() { "vn.pool.ntp.org" } else { ntp_host.trim() };
    let p = if ntp_port == 0 { 123 } else { ntp_port };
    let iv = interval_min.clamp(5, 10080);

    let payload = json!({
        "Enabled": 1,
        "AddressType": 1,
        "Address": srv,
        "Port": p,
        "SynchronizeInterval": iv,
        "TimeZone": "GMT+07:00"
    })
    .to_string();

    let url = base_url(host, http_port, "/LAPI/V1.0/System/Time/NTP");
    let resp = send_with_auth(
        &client,
        Method::PUT,
        &url,
        username,
        password,
        Some(payload),
        Some("application/json"),
    )
    .await?;
    if resp.status().is_success() {
        return Ok(format!("Đã bật NTP tự động ({srv}:{p}, chu kỳ {iv} phút) qua UNV LAPI"));
    }

    // Fallback: set manual local time via /LAPI/V1.0/System/Time
    let now_epoch = Local::now().timestamp();
    let time_body = json!({
        "TimeZone": "GMT+07:00",
        "LocalTime": now_epoch
    })
    .to_string();
    let t_url = base_url(host, http_port, "/LAPI/V1.0/System/Time");
    let r2 = send_with_auth(
        &client,
        Method::PUT,
        &t_url,
        username,
        password,
        Some(time_body),
        Some("application/json"),
    )
    .await?;
    if r2.status().is_success() {
        Ok(format!("Đã đồng bộ giờ thủ công qua UNV LAPI (NTP endpoint HTTP {})", resp.status().as_u16()))
    } else {
        Err(format!("UNV LAPI NTP HTTP {} / Time HTTP {}", resp.status().as_u16(), r2.status().as_u16()))
    }
}

/// Reads UNV HDD/Storage details (`/LAPI/V1.0/Storage/Containers/DetailInfos`).
pub async fn get_hdd_status(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Value, String> {
    lapi_get(host, http_port, username, password, "/LAPI/V1.0/Storage/Containers/DetailInfos").await
}

/// Reads UNV Network interface info (`/LAPI/V1.0/Network/Interfaces`).
pub async fn get_network_info(
    host: &str,
    http_port: u16,
    username: &str,
    password: &str,
) -> Result<Value, String> {
    lapi_get(host, http_port, username, password, "/LAPI/V1.0/Network/Interfaces").await
}
