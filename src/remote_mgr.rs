//! Pure-Rust, zero-extra-crate Cloudflare Remote Management & Anonymous Heartbeat client for StudyPop.
//! - Static config fetch via WinHTTP with ETag / If-None-Match + 6-hour local cache (zero Worker cost)
//! - Standard SemVer 2.0.0 version judgment (maintenance -> blocked -> min_supported -> force -> rollout -> optional)
//! - Persistent anonymous UUID v4 `install_id` (no hardware fingerprint, no IP stored)
//! - Deterministic SHA-256 stable sampling & rollout bucketing
//! - Idempotent UTC once-per-day `POST /v1/heartbeat` decoupled from core app functionality

use crate::config::{app_dir, load_config};
#[cfg(windows)]
use crate::win_util::to_wide;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
#[cfg(windows)]
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
#[cfg(windows)]
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
#[cfg(windows)]
use windows_sys::Win32::Networking::WinHttp::*;

pub const APP_ID: &str = "studypop";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(windows)]
pub const PLATFORM: &str = "windows";
#[cfg(target_os = "macos")]
pub const PLATFORM: &str = "macos";
#[cfg(not(any(windows, target_os = "macos")))]
pub const PLATFORM: &str = "linux";

#[cfg(target_arch = "aarch64")]
pub const ARCH: &str = "arm64";
#[cfg(not(target_arch = "aarch64"))]
pub const ARCH: &str = "x64";

pub const CHANNEL: &str = "stable";

#[cfg(windows)]
pub const DEFAULT_STATIC_CONFIG_URL: &str =
    "https://update.juhani.top/config/studypop/windows/x64/stable.json";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const DEFAULT_STATIC_CONFIG_URL: &str =
    "https://update.juhani.top/config/studypop/macos/arm64/stable.json";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
pub const DEFAULT_STATIC_CONFIG_URL: &str =
    "https://update.juhani.top/config/studypop/macos/x64/stable.json";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub const DEFAULT_STATIC_CONFIG_URL: &str =
    "https://update.juhani.top/config/studypop/linux/arm64/stable.json";
#[cfg(not(any(windows, target_os = "macos", all(target_os = "linux", target_arch = "aarch64"))))]
pub const DEFAULT_STATIC_CONFIG_URL: &str =
    "https://update.juhani.top/config/studypop/linux/x64/stable.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MaintenanceConfig {
    pub enabled: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AnnouncementConfig {
    pub enabled: bool,
    pub id: String,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalyticsConfig {
    pub enabled: bool,
    pub mode: String, // "full" | "sampled" | "paused"
    pub sample_rate: f64,
    pub sample_seed: String,
    pub interval_seconds: u64,
    pub endpoint: String,
}

impl Default for AnalyticsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "full".to_string(),
            sample_rate: 1.0,
            sample_seed: "stable-1".to_string(),
            interval_seconds: 86400,
            endpoint: "https://api-update.juhani.top/v1/heartbeat".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteConfig {
    pub schema_version: u32,
    pub config_revision: u64,
    pub app_id: String,
    pub platform: String,
    pub architecture: String,
    pub channel: String,
    pub latest_version: String,
    pub min_supported_version: String,
    pub blocked_versions: Vec<String>,
    pub force_update: bool,
    pub allow_skip: bool,
    pub auto_update: bool,
    pub rollout_percentage: u32,
    pub check_interval_seconds: u64,
    pub offline_grace_hours: u64,
    pub download_url: String,
    pub installer_sha256: String,
    pub release_notes: String,
    pub published_at: String,
    pub maintenance: MaintenanceConfig,
    pub announcement: AnnouncementConfig,
    pub features: BTreeMap<String, bool>,
    pub analytics: AnalyticsConfig,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            config_revision: 0,
            app_id: APP_ID.to_string(),
            platform: PLATFORM.to_string(),
            architecture: ARCH.to_string(),
            channel: CHANNEL.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            min_supported_version: "3.0.0".to_string(),
            blocked_versions: Vec::new(),
            force_update: false,
            allow_skip: true,
            auto_update: false,
            rollout_percentage: 100,
            check_interval_seconds: 21600,
            offline_grace_hours: 72,
            download_url: String::new(),
            installer_sha256: String::new(),
            release_notes: String::new(),
            published_at: String::new(),
            maintenance: MaintenanceConfig::default(),
            announcement: AnnouncementConfig::default(),
            features: BTreeMap::new(),
            analytics: AnalyticsConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PersistedRemoteState {
    pub install_id: String,
    pub etag: String,
    pub last_checked_unix: u64,
    pub last_reported_utc_day: String,
    pub skipped_version: String,
    pub dismissed_announcement_id: String,
    pub cached_config: Option<RemoteConfig>,
    pub last_error: String,
}

static STATE_LOCK: OnceLock<Mutex<PersistedRemoteState>> = OnceLock::new();

fn state_path() -> PathBuf {
    app_dir().join("remote_state.json")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Format current UTC date as `YYYY-MM-DD` (civil date from Unix days, Howard Hinnant algorithm).
pub fn utc_today() -> String {
    let days = (now_unix() / 86400) as i64;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = y + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02}", yr, m, d)
}

fn generate_uuid_v4() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let ptr_addr = (&t as *const u128) as usize;
    let seed = format!(
        "sp-uuid:{}:{}:{}:{}",
        t,
        pid,
        ptr_addr,
        app_dir().display()
    );
    let mut b = sha256_bytes(seed.as_bytes());
    b[6] = (b[6] & 0x0f) | 0x40; // version 4
    b[8] = (b[8] & 0x3f) | 0x80; // variant RFC 4122
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

fn load_or_init_state() -> &'static Mutex<PersistedRemoteState> {
    STATE_LOCK.get_or_init(|| {
        let mut st: PersistedRemoteState = fs::read_to_string(state_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if st.install_id.len() != 36 {
            st.install_id = generate_uuid_v4();
            save_state_inner(&st);
        }
        Mutex::new(st)
    })
}

fn save_state_inner(st: &PersistedRemoteState) {
    if let Ok(json) = serde_json::to_string_pretty(st) {
        let _ = fs::write(state_path(), json);
    }
}

/// Compact FIPS 180-4 SHA-256 (zero external crates).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn sha256_unit_float(input: &str) -> f64 {
    let d = sha256_bytes(input.as_bytes());
    let u = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as f64;
    u / 4294967296.0
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64, String)> {
    let clean = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let no_build = clean.split('+').next().unwrap_or(clean);
    let mut split = no_build.splitn(2, '-');
    let core = split.next()?;
    let pre = split.next().unwrap_or("").to_string();
    let mut nums = core.split('.');
    let maj = nums.next()?.parse::<u64>().ok()?;
    let min = nums.next()?.parse::<u64>().ok()?;
    let pat = nums.next()?.parse::<u64>().ok()?;
    if nums.next().is_some() {
        return None;
    }
    Some((maj, min, pat, pre))
}

fn compare_semver(a: &str, b: &str) -> i32 {
    let (Some(pa), Some(pb)) = (parse_semver(a), parse_semver(b)) else {
        return 0;
    };
    if pa.0 != pb.0 {
        return if pa.0 < pb.0 { -1 } else { 1 };
    }
    if pa.1 != pb.1 {
        return if pa.1 < pb.1 { -1 } else { 1 };
    }
    if pa.2 != pb.2 {
        return if pa.2 < pb.2 { -1 } else { 1 };
    }
    match (pa.3.is_empty(), pb.3.is_empty()) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => -1,
        (false, false) => pa.3.cmp(&pb.3) as i32,
    }
}

#[cfg(windows)]
fn parse_https_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(443)),
        None => (host_port.to_string(), 443),
    };
    if host.is_empty() {
        None
    } else {
        Some((host, port, path.to_string()))
    }
}

/// Lightweight WinHTTP HTTPS request returning `(status_code, etag, body)`.
#[cfg(windows)]
fn winhttp_https_call(
    method: &str,
    url: &str,
    if_none_match: Option<&str>,
    json_body: Option<&str>,
) -> Result<(u32, Option<String>, String), String> {
    let (host, port, path) = parse_https_url(url).ok_or_else(|| "Invalid HTTPS URL".to_string())?;
    unsafe {
        let ua = to_wide("StudyPop-RMC/1.0");
        let session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed".to_string());
        }
        WinHttpSetTimeouts(session, 5000, 5000, 5000, 5000);

        let host_w = to_wide(&host);
        let conn = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if conn.is_null() {
            WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed".to_string());
        }

        let verb_w = to_wide(method);
        let path_w = to_wide(&path);
        let req = WinHttpOpenRequest(
            conn,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed".to_string());
        }

        let mut hdrs = String::new();
        if let Some(etag) = if_none_match {
            if !etag.is_empty() {
                hdrs.push_str(&format!("If-None-Match: {}\r\n", etag));
            }
        }
        if json_body.is_some() {
            hdrs.push_str("Content-Type: application/json\r\n");
        }
        let hdrs_w = if hdrs.is_empty() {
            None
        } else {
            Some(to_wide(&hdrs))
        };
        let body_bytes = json_body.map(|s| s.as_bytes()).unwrap_or(&[]);

        let sent = WinHttpSendRequest(
            req,
            hdrs_w.as_ref().map(|w| w.as_ptr()).unwrap_or(null()),
            if hdrs_w.is_some() { u32::MAX } else { 0 },
            if body_bytes.is_empty() {
                null()
            } else {
                body_bytes.as_ptr() as *const c_void
            },
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        );
        if sent == 0 || WinHttpReceiveResponse(req, null_mut()) == 0 {
            WinHttpCloseHandle(req);
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            return Err("WinHTTP request failed".to_string());
        }

        let mut status: u32 = 0;
        let mut status_sz = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_sz,
            null_mut(),
        );

        // Query ETag header if present
        let mut etag_buf = [0u16; 256];
        let mut etag_bytes = (etag_buf.len() * 2) as u32;
        let etag = if WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_ETAG,
            null(),
            etag_buf.as_mut_ptr() as *mut c_void,
            &mut etag_bytes,
            null_mut(),
        ) != 0
        {
            let chars = (etag_bytes as usize) / 2;
            let s = String::from_utf16_lossy(&etag_buf[..chars.min(etag_buf.len())])
                .trim_matches('\0')
                .trim()
                .to_string();
            if s.is_empty() { None } else { Some(s) }
        } else {
            None
        };

        let mut out = Vec::new();
        if status != 304 {
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(req, &mut avail) == 0 || avail == 0 {
                    break;
                }
                let mut chunk = vec![0u8; (avail as usize).min(65536)];
                let mut read: u32 = 0;
                if WinHttpReadData(
                    req,
                    chunk.as_mut_ptr() as *mut c_void,
                    chunk.len() as u32,
                    &mut read,
                ) == 0
                    || read == 0
                {
                    break;
                }
                out.extend_from_slice(&chunk[..read as usize]);
                if out.len() > 512 * 1024 {
                    break;
                }
            }
        }

        WinHttpCloseHandle(req);
        WinHttpCloseHandle(conn);
        WinHttpCloseHandle(session);
        Ok((status, etag, String::from_utf8_lossy(&out).into_owned()))
    }
}

/// Lightweight HTTPS request via built-in `/usr/bin/curl` on macOS/Unix returning `(status_code, etag, body)`.
#[cfg(not(windows))]
fn winhttp_https_call(
    method: &str,
    url: &str,
    if_none_match: Option<&str>,
    json_body: Option<&str>,
) -> Result<(u32, Option<String>, String), String> {
    if !url.starts_with("https://") {
        return Err("Invalid HTTPS URL".to_string());
    }
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-sS",
        "-i",
        "--max-time",
        "6",
        "-A",
        "StudyPop-RMC/1.0",
        "-X",
        method,
    ]);
    if let Some(etag) = if_none_match {
        if !etag.is_empty() {
            cmd.args(["-H", &format!("If-None-Match: {}", etag)]);
        }
    }
    if let Some(body) = json_body {
        cmd.args(["-H", "Content-Type: application/json", "--data-raw", body]);
    }
    cmd.arg(url);

    let out = cmd.output().map_err(|e| format!("curl spawn failed: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "curl failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let raw = String::from_utf8_lossy(&out.stdout).into_owned();
    let (hdr_block, body) = if let Some(idx) = raw.find("\r\n\r\n") {
        (&raw[..idx], raw[idx + 4..].to_string())
    } else if let Some(idx) = raw.find("\n\n") {
        (&raw[..idx], raw[idx + 2..].to_string())
    } else {
        (raw.as_str(), String::new())
    };
    let mut status: u32 = 0;
    let mut etag: Option<String> = None;
    for (i, line) in hdr_block.lines().enumerate() {
        let l = line.trim();
        if i == 0 && l.starts_with("HTTP/") {
            if let Some(code_str) = l.split_whitespace().nth(1) {
                status = code_str.parse::<u32>().unwrap_or(0);
            }
        } else if let Some((k, v)) = l.split_once(':') {
            if k.trim().eq_ignore_ascii_case("etag") {
                let val = v.trim();
                if !val.is_empty() {
                    etag = Some(val.to_string());
                }
            }
        }
    }
    if status == 0 {
        return Err("Failed to parse HTTP status".to_string());
    }
    Ok((status, etag, body))
}

/// Start background remote config check + optional UTC daily heartbeat on app startup.
/// Completely decoupled from StudyPop core features — never blocks UI or startup.
pub fn start_background_sync() {
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(1800));
        let _ = sync_remote_config(false);
        maybe_send_daily_heartbeat();
    });
}

/// Fetch static remote config (respects 6h cache unless `force = true`; uses ETag / 304).
pub fn sync_remote_config(force: bool) -> Result<(), String> {
    let lock = load_or_init_state();
    let (etag, last_checked, interval_secs, prev_rev) = {
        let st = lock.lock().map_err(|_| "lock".to_string())?;
        let iv = st
            .cached_config
            .as_ref()
            .map(|c| c.check_interval_seconds.max(300))
            .unwrap_or(21600);
        let rev = st
            .cached_config
            .as_ref()
            .map(|c| c.config_revision)
            .unwrap_or(0);
        (st.etag.clone(), st.last_checked_unix, iv, rev)
    };

    let now = now_unix();
    if !force && last_checked > 0 && now.saturating_sub(last_checked) < interval_secs {
        return Ok(());
    }

    let url = {
        let cfg = load_config();
        let u = cfg.remote_config_url.trim().to_string();
        if u.starts_with("https://") {
            u
        } else {
            DEFAULT_STATIC_CONFIG_URL.to_string()
        }
    };

    match winhttp_https_call("GET", &url, if force { None } else { Some(&etag) }, None) {
        Ok((304, new_etag, _)) => {
            if let Ok(mut st) = lock.lock() {
                st.last_checked_unix = now;
                if let Some(e) = new_etag {
                    st.etag = e;
                }
                st.last_error.clear();
                save_state_inner(&st);
            }
            Ok(())
        }
        Ok((200, new_etag, body)) => {
            let parsed: RemoteConfig =
                serde_json::from_str(&body).map_err(|e| format!("Invalid remote JSON: {}", e))?;
            // Validate app_id, platform, semver, and anti-rollback revision
            if parsed.app_id != APP_ID || parsed.platform != PLATFORM {
                return Err("Mismatched app_id or platform in remote config".to_string());
            }
            if parse_semver(&parsed.latest_version).is_none()
                || parse_semver(&parsed.min_supported_version).is_none()
            {
                return Err("Invalid semver in remote config".to_string());
            }
            if parsed.config_revision < prev_rev {
                return Err("Ignored stale config_revision (anti-rollback)".to_string());
            }
            if let Ok(mut st) = lock.lock() {
                st.last_checked_unix = now;
                if let Some(e) = new_etag {
                    st.etag = e;
                }
                st.cached_config = Some(parsed);
                st.last_error.clear();
                save_state_inner(&st);
            }
            Ok(())
        }
        Ok((code, _, _)) => {
            let msg = format!("HTTP {}", code);
            if let Ok(mut st) = lock.lock() {
                st.last_error = msg.clone();
                save_state_inner(&st);
            }
            Err(msg)
        }
        Err(e) => {
            if let Ok(mut st) = lock.lock() {
                st.last_error = e.clone();
                save_state_inner(&st);
            }
            Err(e)
        }
    }
}

/// Send at most 1 successful anonymous heartbeat per UTC day when user consent & sampling allow.
pub fn maybe_send_daily_heartbeat() {
    let app_cfg = load_config();
    if !app_cfg.analytics_consent {
        return;
    }
    let lock = load_or_init_state();
    let today = utc_today();

    let (install_id, already_reported, remote_cfg) = {
        let Ok(st) = lock.lock() else { return };
        (
            st.install_id.clone(),
            st.last_reported_utc_day == today,
            st.cached_config.clone().unwrap_or_default(),
        )
    };

    if already_reported {
        return;
    }
    if !remote_cfg.analytics.enabled || remote_cfg.analytics.mode == "paused" {
        return;
    }
    let endpoint = remote_cfg.analytics.endpoint.trim();
    if !endpoint.starts_with("https://") {
        return;
    }

    // Stable SHA-256 sampling (matches worker/src/crypto.ts)
    let sr = remote_cfg.analytics.sample_rate.clamp(0.0, 1.0);
    if sr <= 0.0 {
        return;
    }
    if sr < 1.0 {
        let seed_in = format!("{}:{}:{}", APP_ID, install_id, remote_cfg.analytics.sample_seed);
        if sha256_unit_float(&seed_in) >= sr {
            return;
        }
    }

    let payload = json!({
        "app_id": APP_ID,
        "install_id": install_id,
        "version": CURRENT_VERSION,
        "platform": PLATFORM,
        "architecture": ARCH,
        "channel": CHANNEL,
        "sample_rate": sr,
        "config_revision": remote_cfg.config_revision,
        "cohort_id": remote_cfg.analytics.sample_seed,
    })
    .to_string();

    if let Ok((200, _, _)) = winhttp_https_call("POST", endpoint, None, Some(&payload)) {
        if let Ok(mut st) = lock.lock() {
            st.last_reported_utc_day = today;
            save_state_inner(&st);
        }
    }
}

pub fn skip_version(ver: &str) {
    let lock = load_or_init_state();
    if let Ok(mut st) = lock.lock() {
        st.skipped_version = ver.trim().to_string();
        save_state_inner(&st);
    }
}

pub fn dismiss_announcement(id: &str) {
    let lock = load_or_init_state();
    if let Ok(mut st) = lock.lock() {
        st.dismissed_announcement_id = id.trim().to_string();
        save_state_inner(&st);
    }
}

/// Evaluate current update / maintenance / announcement status for Control Center UI.
pub fn get_status_json() -> Value {
    let lock = load_or_init_state();
    let st = lock.lock().map(|s| s.clone()).unwrap_or_default();
    let cfg = st.cached_config.clone().unwrap_or_default();

    let (status, reason, allow_skip) = if cfg.maintenance.enabled {
        ("maintenance", cfg.maintenance.message.clone(), false)
    } else if cfg.blocked_versions.iter().any(|v| v == CURRENT_VERSION) {
        ("force_update", "blocked_version".to_string(), false)
    } else if compare_semver(CURRENT_VERSION, &cfg.min_supported_version) < 0 {
        ("force_update", "below_min_supported".to_string(), false)
    } else if cfg.force_update && compare_semver(CURRENT_VERSION, &cfg.latest_version) < 0 {
        ("force_update", "force_all_old_versions".to_string(), false)
    } else if compare_semver(CURRENT_VERSION, &cfg.latest_version) < 0 {
        if cfg.allow_skip && !st.skipped_version.is_empty() && st.skipped_version == cfg.latest_version {
            ("up_to_date", "skipped_by_user".to_string(), true)
        } else {
            let pct = cfg.rollout_percentage.min(100) as f64;
            let bucket = sha256_unit_float(&format!("{}:{}:{}", APP_ID, st.install_id, cfg.latest_version)) * 100.0;
            if pct >= 100.0 || bucket < pct {
                ("optional_update", "new_version_available".to_string(), cfg.allow_skip)
            } else {
                ("up_to_date", "outside_rollout".to_string(), true)
            }
        }
    } else {
        ("up_to_date", "current".to_string(), true)
    };

    let show_ann = cfg.announcement.enabled
        && !cfg.announcement.title.is_empty()
        && (cfg.announcement.id.is_empty() || cfg.announcement.id != st.dismissed_announcement_id);

    json!({
        "current_version": CURRENT_VERSION,
        "latest_version": cfg.latest_version,
        "status": status,
        "reason": reason,
        "allow_skip": allow_skip,
        "download_url": cfg.download_url,
        "release_notes": cfg.release_notes,
        "config_revision": cfg.config_revision,
        "last_checked_unix": st.last_checked_unix,
        "last_error": st.last_error,
        "announcement": if show_ann {
            json!({
                "id": cfg.announcement.id,
                "title": cfg.announcement.title,
                "content": cfg.announcement.content,
            })
        } else {
            Value::Null
        },
        "features": cfg.features,
    })
}
