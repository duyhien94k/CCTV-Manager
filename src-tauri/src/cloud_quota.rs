//! Cloud OpenAPI Quota Optimization Engine:
//! 1. 2-Layer Token Cache (RAM + SQLite) with proactive refresh buffer (10m) & per-provider Single-Flight lock.
//! 2. HLS Live Stream URL Cache (avoids repeated `bindDeviceLive` / `live/address/get` calls).
//! 3. SWR Batched Device List Cache (60s window + single-call batch sync).
//! 4. Event-Driven Webhook Processor (Secret verification, 10-minute `msgId` idempotency dedup, instant 200 OK).

use crate::db::Database;
use crate::models::{
    CloudDeviceItem, CloudQuotaStats, SecurityEvent, WebhookConfig, WebhookEventLog,
};
use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

const TOKEN_REFRESH_BUFFER_SEC: i64 = 600; // Proactive refresh 10 minutes before expiry
const DEVICE_LIST_SWR_TTL_SEC: i64 = 60; // Coalesce repeated syncs within 60 seconds
const HLS_CACHE_TTL_SEC: i64 = 4 * 3600; // Cache HLS URLs for 4 hours
const WEBHOOK_DEDUP_WINDOW_SEC: i64 = 600; // Drop duplicate msgIds within 10 minutes

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedToken {
    pub access_token: String,
    pub area_domain: String,
    pub expires_at: i64,
    pub fetched_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedLiveUrl {
    pub hd_url: String,
    pub sd_url: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedDeviceList {
    pub items: Vec<CloudDeviceItem>,
    pub fetched_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct DailyCounters {
    pub date: String,
    pub api_calls: u64,
    pub cache_hits: u64,
    pub token_refreshes: u64,
    pub batch_calls: u64,
    pub webhook_events: u64,
    pub webhook_dedup_dropped: u64,
    pub last_webhook_at: String,
}

pub struct CloudQuotaEngine {
    db: Arc<Database>,
    tokens: Mutex<HashMap<String, CachedToken>>,
    hls_urls: Mutex<HashMap<String, CachedLiveUrl>>,
    device_lists: Mutex<HashMap<String, CachedDeviceList>>,
    single_flight: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    webhook_dedup: Mutex<HashMap<String, i64>>,
    recent_webhooks: Mutex<Vec<WebhookEventLog>>,
    counters: Mutex<DailyCounters>,
}

impl CloudQuotaEngine {
    pub fn new(db: Arc<Database>) -> Self {
        let tokens: HashMap<String, CachedToken> = db.get_kv("cloud_token_cache");
        let hls_urls: HashMap<String, CachedLiveUrl> = db.get_kv("cloud_hls_cache");
        let mut counters: DailyCounters = db.get_kv("cloud_quota_counters");
        let today = Local::now().format("%Y-%m-%d").to_string();
        if counters.date != today {
            counters = DailyCounters {
                date: today,
                ..DailyCounters::default()
            };
        }
        Self {
            db,
            tokens: Mutex::new(tokens),
            hls_urls: Mutex::new(hls_urls),
            device_lists: Mutex::new(HashMap::new()),
            single_flight: Mutex::new(HashMap::new()),
            webhook_dedup: Mutex::new(HashMap::new()),
            recent_webhooks: Mutex::new(Vec::new()),
            counters: Mutex::new(counters),
        }
    }

    fn ensure_today(c: &mut DailyCounters) {
        let today = Local::now().format("%Y-%m-%d").to_string();
        if c.date != today {
            *c = DailyCounters {
                date: today,
                ..DailyCounters::default()
            };
        }
    }

    fn persist_counters(&self, snapshot: &DailyCounters) {
        let _ = self.db.set_kv("cloud_quota_counters", snapshot);
    }

    pub fn record_api_call(&self, is_batch: bool) {
        let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
        Self::ensure_today(&mut c);
        c.api_calls += 1;
        if is_batch {
            c.batch_calls += 1;
        }
        self.persist_counters(&c);
    }

    pub fn record_cache_hit(&self) {
        let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
        Self::ensure_today(&mut c);
        c.cache_hits += 1;
        self.persist_counters(&c);
    }

    fn flight_lock(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = self.single_flight.lock().unwrap_or_else(|e| e.into_inner());
        map.entry(key.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    /// 2-Layer Token Cache with Single-Flight locking & proactive 10-minute refresh buffer.
    /// `fetcher` returns `(access_token, area_domain, ttl_seconds)`.
    pub async fn get_or_refresh_token<F, Fut>(
        &self,
        cache_key: &str,
        force_refresh: bool,
        fetcher: F,
    ) -> Result<CachedToken, String>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(String, String, i64), String>>,
    {
        let now = Utc::now().timestamp();
        if !force_refresh {
            if let Some(tok) = self.tokens.lock().unwrap_or_else(|e| e.into_inner()).get(cache_key).cloned() {
                if now < tok.expires_at - TOKEN_REFRESH_BUFFER_SEC {
                    self.record_cache_hit();
                    return Ok(tok);
                }
            }
        }

        // Single-Flight lock per provider key so concurrent callers share 1 token refresh
        let lock = self.flight_lock(cache_key);
        let _guard = lock.lock().await;

        let now2 = Utc::now().timestamp();
        if !force_refresh {
            if let Some(tok) = self.tokens.lock().unwrap_or_else(|e| e.into_inner()).get(cache_key).cloned() {
                if now2 < tok.expires_at - TOKEN_REFRESH_BUFFER_SEC {
                    self.record_cache_hit();
                    return Ok(tok);
                }
            }
        }

        let (access_token, area_domain, ttl_sec) = fetcher().await?;
        let ttl = ttl_sec.max(300);
        let entry = CachedToken {
            access_token,
            area_domain,
            expires_at: now2 + ttl,
            fetched_at: now2,
        };

        {
            let mut map = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
            map.insert(cache_key.to_string(), entry.clone());
            let _ = self.db.set_kv("cloud_token_cache", &*map);
        }
        {
            let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
            Self::ensure_today(&mut c);
            c.api_calls += 1;
            c.token_refreshes += 1;
            self.persist_counters(&c);
        }
        Ok(entry)
    }

    pub fn invalidate_token(&self, cache_key: &str) {
        let mut map = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        if map.remove(cache_key).is_some() {
            let _ = self.db.set_kv("cloud_token_cache", &*map);
        }
    }

    /// Returns cached device list within the SWR window (60s), or runs a single batched API fetch.
    pub async fn get_or_sync_devices<F, Fut>(
        &self,
        cache_key: &str,
        force: bool,
        fetcher: F,
    ) -> Result<Vec<CloudDeviceItem>, String>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Vec<CloudDeviceItem>, String>>,
    {
        let now = Utc::now().timestamp();
        if !force {
            if let Some(cached) = self.device_lists.lock().unwrap_or_else(|e| e.into_inner()).get(cache_key).cloned() {
                if now - cached.fetched_at < DEVICE_LIST_SWR_TTL_SEC {
                    self.record_cache_hit();
                    return Ok(cached.items);
                }
            }
        }

        let lock = self.flight_lock(&format!("sync:{cache_key}"));
        let _guard = lock.lock().await;

        let now2 = Utc::now().timestamp();
        if !force {
            if let Some(cached) = self.device_lists.lock().unwrap_or_else(|e| e.into_inner()).get(cache_key).cloned() {
                if now2 - cached.fetched_at < DEVICE_LIST_SWR_TTL_SEC {
                    self.record_cache_hit();
                    return Ok(cached.items);
                }
            }
        }

        let items = fetcher().await?;
        self.record_api_call(true);
        self.device_lists.lock().unwrap_or_else(|e| e.into_inner()).insert(
            cache_key.to_string(),
            CachedDeviceList {
                items: items.clone(),
                fetched_at: now2,
            },
        );
        Ok(items)
    }

    pub fn invalidate_device_list(&self, cache_key: &str) {
        self.device_lists.lock().unwrap_or_else(|e| e.into_inner()).remove(cache_key);
    }

    /// Caches Cloud HLS (`.m3u8`) HD & SD URLs for 4 hours to avoid burning `bindDeviceLive` quota.
    pub async fn get_or_fetch_hls<F, Fut>(
        &self,
        cache_key: &str,
        force: bool,
        fetcher: F,
    ) -> Result<(String, String), String>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(String, String), String>>,
    {
        let now = Utc::now().timestamp();
        if !force {
            if let Some(cached) = self.hls_urls.lock().unwrap_or_else(|e| e.into_inner()).get(cache_key).cloned() {
                if now < cached.expires_at {
                    self.record_cache_hit();
                    return Ok((cached.hd_url, cached.sd_url));
                }
            }
        }

        let (hd_url, sd_url) = fetcher().await?;
        self.record_api_call(false);
        let entry = CachedLiveUrl {
            hd_url: hd_url.clone(),
            sd_url: sd_url.clone(),
            expires_at: now + HLS_CACHE_TTL_SEC,
        };
        {
            let mut map = self.hls_urls.lock().unwrap_or_else(|e| e.into_inner());
            map.insert(cache_key.to_string(), entry);
            let _ = self.db.set_kv("cloud_hls_cache", &*map);
        }
        Ok((hd_url, sd_url))
    }

    pub fn clear_all_caches(&self) {
        {
            let mut m = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
            m.clear();
            let _ = self.db.set_kv("cloud_token_cache", &*m);
        }
        {
            let mut m = self.hls_urls.lock().unwrap_or_else(|e| e.into_inner());
            m.clear();
            let _ = self.db.set_kv("cloud_hls_cache", &*m);
        }
        self.device_lists.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    pub fn get_stats(&self) -> CloudQuotaStats {
        let now = Utc::now().timestamp();
        let active_tokens = self
            .tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|t| t.expires_at > now)
            .count();
        let cached_hls_streams = self
            .hls_urls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|h| h.expires_at > now)
            .count();
        let cached_device_lists = self.device_lists.lock().unwrap_or_else(|e| e.into_inner()).len();
        let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
        Self::ensure_today(&mut c);
        let recent_webhooks = self.recent_webhooks.lock().unwrap_or_else(|e| e.into_inner()).clone();
        CloudQuotaStats {
            date: c.date.clone(),
            api_calls_today: c.api_calls,
            cache_hits_today: c.cache_hits,
            token_refreshes_today: c.token_refreshes,
            batch_calls_today: c.batch_calls,
            webhook_events_today: c.webhook_events,
            webhook_dedup_dropped: c.webhook_dedup_dropped,
            active_tokens,
            cached_hls_streams,
            cached_device_lists,
            last_webhook_at: c.last_webhook_at.clone(),
            recent_webhooks,
        }
    }

    /// Processes an incoming Cloud Webhook (IMOU / EZVIZ / HikCentral):
    /// - Requires and verifies the configured Webhook Secret.
    /// - Deduplicates repeated deliveries by `msgId` / payload hash within 10 minutes.
    /// - Spawns async worker to update camera online/offline status & save SecurityEvent to SQLite FTS5.
    /// Returns `(http_status_code, json_body)` in < 5ms.
    pub fn ingest_webhook(
        self: &Arc<Self>,
        provider: &str,
        provided_secret: Option<&str>,
        raw_body: &str,
    ) -> (u16, String) {
        let cfg: WebhookConfig = self.db.get_kv("webhook_config");
        if !cfg.enabled {
            return (
                503,
                r#"{"ok":false,"error":"Webhook receiver đang tắt"}"#.to_string(),
            );
        }
        if cfg.secret.trim().is_empty() {
            return (
                503,
                r#"{"ok":false,"error":"Chưa đặt Webhook Secret — receiver từ chối sự kiện để tránh giả mạo"}"#.to_string(),
            );
        }
        let ok = provided_secret
            .map(|s| s.trim() == cfg.secret.trim())
            .unwrap_or(false);
        if !ok {
            return (
                401,
                r#"{"ok":false,"error":"Sai Webhook Secret"}"#.to_string(),
            );
        }

        let val: Value = serde_json::from_str(raw_body).unwrap_or_else(|_| {
            serde_json::json!({ "raw": raw_body.chars().take(200).collect::<String>() })
        });

        // Extract normalized fields across IMOU / EZVIZ / HikCentral formats
        let msg_id = val["msgId"]
            .as_str()
            .or_else(|| val["header"]["messageId"].as_str())
            .or_else(|| val["eventId"].as_str())
            .or_else(|| val["id"].as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                let mut h = Sha256::new();
                h.update(provider.as_bytes());
                h.update(raw_body.as_bytes());
                hex::encode(h.finalize())[..16].to_string()
            });

        let dedup_key = format!("{provider}:{msg_id}");
        let now = Utc::now().timestamp();
        {
            let mut map = self.webhook_dedup.lock().unwrap_or_else(|e| e.into_inner());
            map.retain(|_, ts| now - *ts < WEBHOOK_DEDUP_WINDOW_SEC);
            if map.contains_key(&dedup_key) {
                let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
                Self::ensure_today(&mut c);
                c.webhook_dedup_dropped += 1;
                self.persist_counters(&c);
                return (
                    200,
                    r#"{"ok":true,"deduplicated":true,"message":"Sự kiện trùng lặp đã được lọc"}"#
                        .to_string(),
                );
            }
            map.insert(dedup_key, now);
        }

        let device_id = val["did"]
            .as_str()
            .or_else(|| val["deviceId"].as_str())
            .or_else(|| val["body"]["deviceSerial"].as_str())
            .or_else(|| val["deviceSerial"].as_str())
            .or_else(|| val["resourceId"].as_str())
            .unwrap_or("unknown")
            .to_string();

        let raw_type = val["msgType"]
            .as_str()
            .or_else(|| val["eventType"].as_str())
            .or_else(|| val["header"]["type"].as_str())
            .or_else(|| val["type"].as_str())
            .unwrap_or("motion")
            .to_lowercase();

        let event_type = if raw_type.contains("offline") {
            "offline"
        } else if raw_type.contains("online") {
            "online"
        } else if raw_type.contains("human") || raw_type.contains("person") {
            "person"
        } else if raw_type.contains("vehicle") || raw_type.contains("car") {
            "vehicle"
        } else if raw_type.contains("alarm") || raw_type.contains("intrusion") {
            "alarm"
        } else {
            "motion"
        }
        .to_string();

        let summary = val["summary"]
            .as_str()
            .or_else(|| val["desc"].as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                format!(
                    "Webhook {} · Thiết bị {} ({})",
                    provider.to_uppercase(),
                    device_id,
                    event_type
                )
            });

        let now_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let log_entry = WebhookEventLog {
            id: msg_id.clone(),
            provider: provider.to_uppercase(),
            device_id: device_id.clone(),
            event_type: event_type.clone(),
            summary: summary.clone(),
            received_at: now_str.clone(),
        };

        {
            let mut rec = self.recent_webhooks.lock().unwrap_or_else(|e| e.into_inner());
            rec.insert(0, log_entry);
            if rec.len() > 12 {
                rec.truncate(12);
            }
        }
        {
            let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
            Self::ensure_today(&mut c);
            c.webhook_events += 1;
            c.last_webhook_at = now_str.clone();
            self.persist_counters(&c);
        }

        // Process DB update asynchronously so HTTP caller receives 200 OK in < 5ms
        let db_c = self.db.clone();
        let prov_c = provider.to_string();
        tokio::spawn(async move {
            let mut matched_cam_id = device_id.clone();
            let mut matched_cam_name = format!("{} ({})", prov_c.to_uppercase(), device_id);
            if let Ok(cams) = db_c.list_cameras() {
                if let Some(mut cam) = cams.into_iter().find(|c| {
                    (!c.serial.is_empty() && c.serial.eq_ignore_ascii_case(&device_id))
                        || c.id.contains(&device_id.to_lowercase())
                        || c.model.contains(&device_id)
                }) {
                    matched_cam_id = cam.id.clone();
                    matched_cam_name = cam.name.clone();
                    if event_type == "online" || event_type == "offline" {
                        cam.status = event_type.clone();
                        let _ = db_c.upsert_camera(&cam);
                    }
                }
            }
            if event_type != "online" {
                let ev = SecurityEvent {
                    id: format!("wh_{}", &uuid::Uuid::new_v4().to_string()[..8]),
                    camera_id: matched_cam_id,
                    camera_name: matched_cam_name,
                    event_type: event_type.clone(),
                    severity: if event_type == "offline" || event_type == "alarm" {
                        "warning".to_string()
                    } else {
                        "info".to_string()
                    },
                    confidence: 1.0,
                    summary,
                    gemini_analysis: format!("Nhận qua Webhook {} (0 tốn quota polling)", prov_c.to_uppercase()),
                    snapshot_path: String::new(),
                    plate_number: String::new(),
                    created_at: now_str,
                    acknowledged: false,
                    ai_feedback: "unverified".to_string(),
                };
                let _ = db_c.insert_event(&ev);
            }
        });

        (
            200,
            serde_json::json!({
                "ok": true,
                "deduplicated": false,
                "msgId": msg_id,
                "provider": provider
            })
            .to_string(),
        )
    }
}
