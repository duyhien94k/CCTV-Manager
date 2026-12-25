use crate::models::*;
use crate::secrets::SecretBox;
use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Database {
    pub conn: Mutex<Connection>,
    pub db_path: PathBuf,
    secret_box: SecretBox,
}

impl Database {
    pub fn open(app_data_dir: &PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(app_data_dir).map_err(|e| format!("Failed creating data dir: {e}"))?;
        let db_path = app_data_dir.join("cctv_super.db");
        let conn = Connection::open(&db_path).map_err(|e| format!("Failed opening sqlite: {e}"))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS cameras (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                brand TEXT NOT NULL,
                model TEXT NOT NULL,
                ip TEXT NOT NULL,
                port INTEGER NOT NULL,
                onvif_port INTEGER NOT NULL,
                username TEXT NOT NULL,
                password TEXT NOT NULL,
                main_rtsp TEXT NOT NULL,
                sub_rtsp TEXT NOT NULL,
                use_tcp INTEGER NOT NULL DEFAULT 1,
                stream_profile TEXT NOT NULL DEFAULT 'sub',
                group_name TEXT NOT NULL DEFAULT 'Mặc định',
                nvr_id TEXT,
                channel INTEGER NOT NULL DEFAULT 1,
                recording_mode TEXT NOT NULL DEFAULT 'off',
                ai_enabled INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'unknown',
                serial TEXT NOT NULL DEFAULT '',
                mac TEXT NOT NULL DEFAULT '',
                role TEXT NOT NULL DEFAULT 'normal',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS nvrs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                brand TEXT NOT NULL,
                host TEXT NOT NULL,
                http_port INTEGER NOT NULL,
                rtsp_port INTEGER NOT NULL,
                server_port INTEGER NOT NULL,
                username TEXT NOT NULL,
                password TEXT NOT NULL,
                channel_count INTEGER NOT NULL,
                use_tcp INTEGER NOT NULL DEFAULT 1,
                status TEXT NOT NULL DEFAULT 'unknown',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS recordings (
                id TEXT PRIMARY KEY,
                camera_id TEXT NOT NULL,
                camera_name TEXT NOT NULL,
                file_path TEXT NOT NULL,
                start_time TEXT NOT NULL,
                end_time TEXT NOT NULL,
                duration_sec INTEGER NOT NULL,
                size_bytes INTEGER NOT NULL,
                rec_type TEXT NOT NULL,
                locked INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS events (
                id TEXT PRIMARY KEY,
                camera_id TEXT NOT NULL,
                camera_name TEXT NOT NULL,
                event_type TEXT NOT NULL,
                severity TEXT NOT NULL,
                confidence REAL NOT NULL,
                summary TEXT NOT NULL,
                gemini_analysis TEXT NOT NULL DEFAULT '',
                snapshot_path TEXT NOT NULL DEFAULT '',
                plate_number TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                acknowledged INTEGER NOT NULL DEFAULT 0
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS events_fts USING fts5(
                event_id UNINDEXED,
                camera_name,
                event_type,
                summary,
                gemini_analysis,
                plate_number
            );

            CREATE TABLE IF NOT EXISTS kv_config (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS emaps (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                image_data TEXT NOT NULL,
                pins_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS parking_sessions (
                id TEXT PRIMARY KEY,
                plate TEXT NOT NULL,
                vehicle_type TEXT NOT NULL,
                entry_time TEXT NOT NULL,
                exit_time TEXT,
                entry_cam TEXT NOT NULL,
                exit_cam TEXT,
                fee_vnd INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'in'
            );
            ",
        )
        .map_err(|e| format!("Schema migration failed: {e}"))?;

        // Safe additive migrations for existing databases
        let _ = conn.execute("ALTER TABLE cameras ADD COLUMN ptz_supported INTEGER NOT NULL DEFAULT 1", []);
        let _ = conn.execute("ALTER TABLE cameras ADD COLUMN onvif_pullpoint INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE cameras ADD COLUMN control_protocol TEXT NOT NULL DEFAULT 'auto'", []);
        let _ = conn.execute("ALTER TABLE events ADD COLUMN ai_feedback TEXT NOT NULL DEFAULT 'unverified'", []);

        // Encrypt legacy plaintext secrets in place (camera/NVR
        // passwords, RTSP URLs that may embed credentials, kv config).
        let secret_box = SecretBox::load(app_data_dir);
        migrate_plaintext_secrets(&conn, &secret_box);

        Ok(Self {
            conn: Mutex::new(conn),
            db_path,
            secret_box,
        })
    }

    pub fn get_kv<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> T {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let res: Result<String, _> =
            conn.query_row("SELECT value FROM kv_config WHERE key = ?1", params![key], |r| r.get(0));
        match res {
            Ok(stored) => {
                let json = self.secret_box.decrypt(&stored);
                serde_json::from_str(&json).unwrap_or_default()
            }
            Err(_) => T::default(),
        }
    }

    pub fn set_kv<T: serde::Serialize>(&self, key: &str, val: &T) -> Result<(), String> {
        let json = serde_json::to_string(val).map_err(|e| e.to_string())?;
        let stored = self.secret_box.encrypt(&json);
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO kv_config (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, stored],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_cameras(&self) -> Result<Vec<Camera>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, name, brand, model, ip, port, onvif_port, username, password,
                        main_rtsp, sub_rtsp, use_tcp, stream_profile, group_name, nvr_id,
                        channel, recording_mode, ai_enabled, status, serial, mac, role,
                        ptz_supported, onvif_pullpoint, control_protocol, created_at
                 FROM cameras ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Camera {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    brand: r.get(2)?,
                    model: r.get(3)?,
                    ip: r.get(4)?,
                    port: r.get(5)?,
                    onvif_port: r.get(6)?,
                    username: r.get(7)?,
                    password: r.get(8)?,
                    main_rtsp: r.get(9)?,
                    sub_rtsp: r.get(10)?,
                    use_tcp: r.get::<_, i32>(11)? != 0,
                    stream_profile: r.get(12)?,
                    group_name: r.get(13)?,
                    nvr_id: r.get(14)?,
                    channel: r.get(15)?,
                    recording_mode: r.get(16)?,
                    ai_enabled: r.get::<_, i32>(17)? != 0,
                    status: r.get(18)?,
                    serial: r.get(19)?,
                    mac: r.get(20)?,
                    role: r.get(21)?,
                    ptz_supported: r.get::<_, i32>(22).unwrap_or(1) != 0,
                    onvif_pullpoint: r.get::<_, i32>(23).unwrap_or(0) != 0,
                    control_protocol: r.get::<_, String>(24).unwrap_or_else(|_| "auto".to_string()),
                    created_at: r.get(25)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut list = Vec::new();
        for row in rows {
            let mut cam = row.map_err(|e| e.to_string())?;
            cam.password = self.secret_box.decrypt(&cam.password);
            cam.main_rtsp = self.secret_box.decrypt(&cam.main_rtsp);
            cam.sub_rtsp = self.secret_box.decrypt(&cam.sub_rtsp);
            list.push(cam);
        }
        Ok(list)
    }

    pub fn upsert_camera(&self, cam: &Camera) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO cameras (
                id, name, brand, model, ip, port, onvif_port, username, password,
                main_rtsp, sub_rtsp, use_tcp, stream_profile, group_name, nvr_id,
                channel, recording_mode, ai_enabled, status, serial, mac, role,
                ptz_supported, onvif_pullpoint, control_protocol, created_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, brand=excluded.brand, model=excluded.model, ip=excluded.ip,
                port=excluded.port, onvif_port=excluded.onvif_port, username=excluded.username,
                password=excluded.password, main_rtsp=excluded.main_rtsp, sub_rtsp=excluded.sub_rtsp,
                use_tcp=excluded.use_tcp, stream_profile=excluded.stream_profile,
                group_name=excluded.group_name, nvr_id=excluded.nvr_id, channel=excluded.channel,
                recording_mode=excluded.recording_mode, ai_enabled=excluded.ai_enabled,
                status=excluded.status, serial=excluded.serial, mac=excluded.mac, role=excluded.role,
                ptz_supported=excluded.ptz_supported, onvif_pullpoint=excluded.onvif_pullpoint,
                control_protocol=excluded.control_protocol",
            params![
                cam.id,
                cam.name,
                cam.brand,
                cam.model,
                cam.ip,
                cam.port,
                cam.onvif_port,
                cam.username,
                self.secret_box.encrypt(&cam.password),
                self.secret_box.encrypt(&cam.main_rtsp),
                self.secret_box.encrypt(&cam.sub_rtsp),
                if cam.use_tcp { 1 } else { 0 },
                cam.stream_profile,
                cam.group_name,
                cam.nvr_id,
                cam.channel,
                cam.recording_mode,
                if cam.ai_enabled { 1 } else { 0 },
                cam.status,
                cam.serial,
                cam.mac,
                cam.role,
                if cam.ptz_supported { 1 } else { 0 },
                if cam.onvif_pullpoint { 1 } else { 0 },
                if cam.control_protocol.trim().is_empty() { "auto" } else { cam.control_protocol.as_str() },
                cam.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_camera(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM cameras WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_camera_status(&self, id: &str, status: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE cameras SET status = ?1 WHERE id = ?2",
            params![status, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_nvrs(&self) -> Result<Vec<NvrDevice>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, name, brand, host, http_port, rtsp_port, server_port,
                        username, password, channel_count, use_tcp, status, created_at
                 FROM nvrs ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(NvrDevice {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    brand: r.get(2)?,
                    host: r.get(3)?,
                    http_port: r.get(4)?,
                    rtsp_port: r.get(5)?,
                    server_port: r.get(6)?,
                    username: r.get(7)?,
                    password: r.get(8)?,
                    channel_count: r.get(9)?,
                    use_tcp: r.get::<_, i32>(10)? != 0,
                    status: r.get(11)?,
                    created_at: r.get(12)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut list = Vec::new();
        for row in rows {
            let mut nvr = row.map_err(|e| e.to_string())?;
            nvr.password = self.secret_box.decrypt(&nvr.password);
            list.push(nvr);
        }
        Ok(list)
    }

    pub fn upsert_nvr(&self, nvr: &NvrDevice) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO nvrs (
                id, name, brand, host, http_port, rtsp_port, server_port,
                username, password, channel_count, use_tcp, status, created_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, brand=excluded.brand, host=excluded.host,
                http_port=excluded.http_port, rtsp_port=excluded.rtsp_port,
                server_port=excluded.server_port, username=excluded.username,
                password=excluded.password, channel_count=excluded.channel_count,
                use_tcp=excluded.use_tcp, status=excluded.status",
            params![
                nvr.id,
                nvr.name,
                nvr.brand,
                nvr.host,
                nvr.http_port,
                nvr.rtsp_port,
                nvr.server_port,
                nvr.username,
                self.secret_box.encrypt(&nvr.password),
                nvr.channel_count,
                if nvr.use_tcp { 1 } else { 0 },
                nvr.status,
                nvr.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_nvr(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM nvrs WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM cameras WHERE nvr_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn insert_recording(&self, seg: &RecordingSegment) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR REPLACE INTO recordings
             (id, camera_id, camera_name, file_path, start_time, end_time, duration_sec, size_bytes, rec_type, locked)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                seg.id,
                seg.camera_id,
                seg.camera_name,
                seg.file_path,
                seg.start_time,
                seg.end_time,
                seg.duration_sec,
                seg.size_bytes as i64,
                seg.rec_type,
                if seg.locked { 1 } else { 0 }
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_recordings(
        &self,
        date_prefix: Option<&str>,
        camera_id: Option<&str>,
        rec_type: Option<&str>,
    ) -> Result<Vec<RecordingSegment>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut sql = String::from(
            "SELECT id, camera_id, camera_name, file_path, start_time, end_time, duration_sec, size_bytes, rec_type, locked
             FROM recordings WHERE 1=1",
        );
        if date_prefix.map(|s| !s.is_empty()).unwrap_or(false) {
            sql.push_str(" AND start_time LIKE ?1");
        }
        let date_pat = format!("{}%", date_prefix.unwrap_or(""));
        sql.push_str(" ORDER BY start_time DESC LIMIT 500");

        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let map_row = |r: &rusqlite::Row| -> rusqlite::Result<RecordingSegment> {
            Ok(RecordingSegment {
                id: r.get(0)?,
                camera_id: r.get(1)?,
                camera_name: r.get(2)?,
                file_path: r.get(3)?,
                start_time: r.get(4)?,
                end_time: r.get(5)?,
                duration_sec: r.get(6)?,
                size_bytes: r.get::<_, i64>(7)? as u64,
                rec_type: r.get(8)?,
                locked: r.get::<_, i32>(9)? != 0,
            })
        };

        let mut out = Vec::new();
        if date_prefix.map(|s| !s.is_empty()).unwrap_or(false) {
            let rows = stmt.query_map(params![date_pat], map_row).map_err(|e| e.to_string())?;
            for r in rows {
                out.push(r.map_err(|e| e.to_string())?);
            }
        } else {
            let rows = stmt.query_map([], map_row).map_err(|e| e.to_string())?;
            for r in rows {
                out.push(r.map_err(|e| e.to_string())?);
            }
        }

        if let Some(cid) = camera_id.filter(|s| !s.is_empty() && *s != "all") {
            out.retain(|r| r.camera_id == cid);
        }
        if let Some(rt) = rec_type.filter(|s| !s.is_empty() && *s != "all") {
            out.retain(|r| r.rec_type == rt);
        }
        Ok(out)
    }

    pub fn toggle_recording_lock(&self, id: &str, locked: bool) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE recordings SET locked = ?1 WHERE id = ?2",
            params![if locked { 1 } else { 0 }, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn insert_event(&self, ev: &SecurityEvent) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let feedback = if ev.ai_feedback.trim().is_empty() {
            "unverified"
        } else {
            ev.ai_feedback.as_str()
        };
        conn.execute(
            "INSERT OR REPLACE INTO events
             (id, camera_id, camera_name, event_type, severity, confidence, summary, gemini_analysis, snapshot_path, plate_number, created_at, acknowledged, ai_feedback)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                ev.id,
                ev.camera_id,
                ev.camera_name,
                ev.event_type,
                ev.severity,
                ev.confidence,
                ev.summary,
                ev.gemini_analysis,
                ev.snapshot_path,
                ev.plate_number,
                ev.created_at,
                if ev.acknowledged { 1 } else { 0 },
                feedback
            ],
        )
        .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "INSERT INTO events_fts (event_id, camera_name, event_type, summary, gemini_analysis, plate_number)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                ev.id,
                ev.camera_name,
                ev.event_type,
                ev.summary,
                ev.gemini_analysis,
                ev.plate_number
            ],
        );
        Ok(())
    }

    pub fn set_event_feedback(&self, id: &str, feedback: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE events SET ai_feedback = ?1, acknowledged = 1 WHERE id = ?2",
            params![feedback, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_events(&self, query: Option<&str>, date_prefix: Option<&str>, camera_id: Option<&str>, event_type: Option<&str>) -> Result<Vec<SecurityEvent>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, camera_id, camera_name, event_type, severity, confidence,
                        summary, gemini_analysis, snapshot_path, plate_number, created_at, acknowledged, ai_feedback
                 FROM events ORDER BY created_at DESC LIMIT 500",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SecurityEvent {
                    id: r.get(0)?,
                    camera_id: r.get(1)?,
                    camera_name: r.get(2)?,
                    event_type: r.get(3)?,
                    severity: r.get(4)?,
                    confidence: r.get(5)?,
                    summary: r.get(6)?,
                    gemini_analysis: r.get(7)?,
                    snapshot_path: r.get(8)?,
                    plate_number: r.get(9)?,
                    created_at: r.get(10)?,
                    acknowledged: r.get::<_, i32>(11)? != 0,
                    ai_feedback: r.get::<_, String>(12).unwrap_or_else(|_| "unverified".to_string()),
                })
            })
            .map_err(|e| e.to_string())?;

        let mut list = Vec::new();
        for r in rows {
            list.push(r.map_err(|e| e.to_string())?);
        }

        if let Some(dp) = date_prefix.filter(|s| !s.is_empty()) {
            list.retain(|e| e.created_at.starts_with(dp));
        }
        if let Some(cid) = camera_id.filter(|s| !s.is_empty() && *s != "all") {
            list.retain(|e| e.camera_id == cid);
        }
        if let Some(et) = event_type.filter(|s| !s.is_empty() && *s != "all") {
            list.retain(|e| e.event_type == et);
        }
        if let Some(q) = query.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
            list.retain(|e| {
                e.summary.to_lowercase().contains(&q)
                    || e.gemini_analysis.to_lowercase().contains(&q)
                    || e.camera_name.to_lowercase().contains(&q)
                    || e.plate_number.to_lowercase().contains(&q)
                    || e.event_type.to_lowercase().contains(&q)
            });
        }
        Ok(list)
    }

    pub fn list_emaps(&self) -> Result<Vec<EMapFloor>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare("SELECT id, name, image_data, pins_json FROM emaps")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let pins_str: String = r.get(3)?;
                let pins: Vec<EMapPin> = serde_json::from_str(&pins_str).unwrap_or_default();
                Ok(EMapFloor {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    image_data: r.get(2)?,
                    pins,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn upsert_emap(&self, floor: &EMapFloor) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let pins_json = serde_json::to_string(&floor.pins).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO emaps (id, name, image_data, pins_json) VALUES (?1,?2,?3,?4)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, image_data=excluded.image_data, pins_json=excluded.pins_json",
            params![floor.id, floor.name, floor.image_data, pins_json],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_emap(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM emaps WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_parking_sessions(&self) -> Result<Vec<ParkingSession>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, plate, vehicle_type, entry_time, exit_time, entry_cam, exit_cam, fee_vnd, status
                 FROM parking_sessions ORDER BY entry_time DESC LIMIT 300",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ParkingSession {
                    id: r.get(0)?,
                    plate: r.get(1)?,
                    vehicle_type: r.get(2)?,
                    entry_time: r.get(3)?,
                    exit_time: r.get(4)?,
                    entry_cam: r.get(5)?,
                    exit_cam: r.get(6)?,
                    fee_vnd: r.get(7)?,
                    status: r.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn upsert_parking_session(&self, s: &ParkingSession) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR REPLACE INTO parking_sessions
             (id, plate, vehicle_type, entry_time, exit_time, entry_cam, exit_cam, fee_vnd, status)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                s.id,
                s.plate,
                s.vehicle_type,
                s.entry_time,
                s.exit_time,
                s.entry_cam,
                s.exit_cam,
                s.fee_vnd,
                s.status
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn integrity_check(&self) -> Result<String, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let res: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        Ok(res)
    }

    /// Periodic 24/7 hygiene: truncates SQLite WAL journal & runs query planner optimize.
    pub fn wal_checkpoint_truncate(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA optimize;");
        }
    }
}

/// Encrypt any legacy plaintext secret fields in place. Idempotent:
/// values already carrying the `enc:v1:` prefix are left untouched.
fn migrate_plaintext_secrets(conn: &Connection, secret_box: &SecretBox) {
    let encrypt_rows = |sql: &str, update: &str, cols: usize| {
        let Ok(mut stmt) = conn.prepare(sql) else {
            return;
        };
        let Ok(rows) = stmt.query_map([], |r| {
            let mut vals = Vec::with_capacity(cols + 1);
            for i in 0..=cols {
                vals.push(r.get::<_, String>(i)?);
            }
            Ok(vals)
        }) else {
            return;
        };
        let collected: Vec<Vec<String>> = rows.flatten().collect();
        drop(stmt);
        for vals in collected {
            if vals[1..]
                .iter()
                .all(|v| v.is_empty() || SecretBox::is_encrypted(v))
            {
                continue;
            }
            let encrypted: Vec<String> = vals[1..].iter().map(|v| secret_box.encrypt(v)).collect();
            let mut params: Vec<&dyn rusqlite::ToSql> =
                encrypted.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
            params.push(&vals[0]);
            let _ = conn.execute(update, params.as_slice());
        }
    };

    encrypt_rows(
        "SELECT id, password, main_rtsp, sub_rtsp FROM cameras",
        "UPDATE cameras SET password = ?1, main_rtsp = ?2, sub_rtsp = ?3 WHERE id = ?4",
        3,
    );
    encrypt_rows(
        "SELECT id, password FROM nvrs",
        "UPDATE nvrs SET password = ?1 WHERE id = ?2",
        1,
    );
    encrypt_rows(
        "SELECT key, value FROM kv_config",
        "UPDATE kv_config SET value = ?1 WHERE key = ?2",
        1,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cctv-db-test-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn camera_password_and_rtsp_are_encrypted_at_rest() {
        let dir = temp_dir("enc");
        let db = Database::open(&dir).unwrap();
        let cam = Camera {
            id: "cam1".into(),
            name: "Gate".into(),
            brand: "Hikvision".into(),
            model: "DS-2CD".into(),
            ip: "192.168.1.10".into(),
            port: 80,
            onvif_port: 80,
            username: "admin".into(),
            password: "s3cret-p@ss".into(),
            main_rtsp: "rtsp://admin:s3cret-p@ss@192.168.1.10/main".into(),
            sub_rtsp: "rtsp://admin:s3cret-p@ss@192.168.1.10/sub".into(),
            use_tcp: true,
            stream_profile: "sub".into(),
            group_name: "Mặc định".into(),
            nvr_id: None,
            channel: 1,
            recording_mode: "off".into(),
            ai_enabled: false,
            status: "unknown".into(),
            serial: String::new(),
            mac: String::new(),
            role: "normal".into(),
            ptz_supported: true,
            onvif_pullpoint: false,
            control_protocol: "auto".into(),
            created_at: "2026-12-21".into(),
        };
        db.upsert_camera(&cam).unwrap();

        // Raw rows must not contain the plaintext password.
        {
            let conn = db.conn.lock().unwrap_or_else(|e| e.into_inner());
            let (pw, main): (String, String) = conn
                .query_row(
                    "SELECT password, main_rtsp FROM cameras WHERE id = 'cam1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert!(SecretBox::is_encrypted(&pw));
            assert!(SecretBox::is_encrypted(&main));
            assert!(!pw.contains("s3cret"));
            assert!(!main.contains("s3cret"));
        }

        let listed = db.list_cameras().unwrap();
        assert_eq!(listed[0].password, "s3cret-p@ss");
        assert_eq!(
            listed[0].main_rtsp,
            "rtsp://admin:s3cret-p@ss@192.168.1.10/main"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_plaintext_rows_migrate_on_open() {
        let dir = temp_dir("legacy");
        {
            let db = Database::open(&dir).unwrap();
            let conn = db.conn.lock().unwrap_or_else(|e| e.into_inner());
            conn.execute(
                "INSERT INTO cameras (id, name, brand, model, ip, port, onvif_port, username, password, main_rtsp, sub_rtsp, created_at)
                 VALUES ('old1','Old','Dahua','IPC','192.168.1.20',80,80,'admin','plain-pw','rtsp://admin:plain-pw@192.168.1.20/main','', '2026-01-01')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO kv_config (key, value) VALUES ('webapp_config', '{\"pin\":\"1357\"}')",
                [],
            )
            .unwrap();
        }
        let db = Database::open(&dir).unwrap();
        {
            let conn = db.conn.lock().unwrap_or_else(|e| e.into_inner());
            let pw: String = conn
                .query_row("SELECT password FROM cameras WHERE id = 'old1'", [], |r| r.get(0))
                .unwrap();
            assert!(SecretBox::is_encrypted(&pw));
            let kv: String = conn
                .query_row("SELECT value FROM kv_config WHERE key = 'webapp_config'", [], |r| r.get(0))
                .unwrap();
            assert!(SecretBox::is_encrypted(&kv));
            assert!(!kv.contains("1357"));
        }
        let cams = db.list_cameras().unwrap();
        assert_eq!(cams[0].password, "plain-pw");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kv_values_are_encrypted_at_rest() {
        let dir = temp_dir("kv");
        let db = Database::open(&dir).unwrap();
        db.set_kv("telegram", &serde_json::json!({"token": "bot-secret"}))
            .unwrap();
        {
            let conn = db.conn.lock().unwrap_or_else(|e| e.into_inner());
            let raw: String = conn
                .query_row(
                    "SELECT value FROM kv_config WHERE key = 'telegram'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(SecretBox::is_encrypted(&raw));
            assert!(!raw.contains("bot-secret"));
        }
        let back: serde_json::Value = db.get_kv("telegram");
        assert_eq!(back["token"], "bot-secret");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
