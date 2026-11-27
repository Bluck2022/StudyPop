//! Pure-Rust Anki `.apkg` importer for StudyPopVocab.
//! Supports BOTH classic Anki 2.0/2.1 (`collection.anki2` / `collection.anki21` + JSON `media`)
//! AND modern Anki 23.10+ (`collection.anki21b` zstd-compressed SQLite + protobuf/zstd `media`).
//! Zero external DLLs, zero Python, 100% offline and portable.

use crate::vocab::{
    guess_card_kind, load_store, normalize_deck, now_unix, parse_cloze_indices, save_media_bytes,
    save_store, VocabCard, DEFAULT_DECK,
};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::io::{Cursor, Read};

#[derive(Debug, Clone, serde::Serialize)]
pub struct ApkgImportReport {
    pub imported_cards: usize,
    pub skipped_duplicates: usize,
    pub imported_decks: Vec<String>,
    pub imported_media: usize,
    pub format: String,
}

// ---------------------------------------------------------------------------
// Minimal Pure-Rust Read-Only SQLite 3 B-Tree Table Reader
// Supports standard SQLite 3 database files (pages 512..65536, interior/leaf
// table B-trees, overflow payload chains, all record serial types).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum SqlVal {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl SqlVal {
    fn as_i64(&self) -> Option<i64> {
        match self {
            SqlVal::Int(n) => Some(*n),
            SqlVal::Text(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    fn as_str(&self) -> String {
        match self {
            SqlVal::Text(s) => s.clone(),
            SqlVal::Int(n) => n.to_string(),
            SqlVal::Float(f) => f.to_string(),
            SqlVal::Blob(b) => String::from_utf8_lossy(b).into_owned(),
            SqlVal::Null => String::new(),
        }
    }
}

struct SqliteReader<'a> {
    data: &'a [u8],
    page_size: usize,
    usable_size: usize,
}

impl<'a> SqliteReader<'a> {
    fn new(data: &'a [u8]) -> Result<Self, String> {
        if data.len() < 100 || &data[..16] != b"SQLite format 3\0" {
            return Err("无效的 SQLite 数据库文件".to_string());
        }
        let raw_ps = u16::from_be_bytes([data[16], data[17]]) as usize;
        let page_size = if raw_ps == 1 { 65536 } else { raw_ps };
        if page_size < 512 || page_size > 65536 || !page_size.is_power_of_two() {
            return Err(format!("无效的 SQLite 页大小: {}", page_size));
        }
        let reserved = data[20] as usize;
        let usable_size = page_size.saturating_sub(reserved);
        Ok(Self {
            data,
            page_size,
            usable_size,
        })
    }

    fn page_slice(&self, page_no: u32) -> Option<&'a [u8]> {
        if page_no == 0 {
            return None;
        }
        let start = (page_no as usize - 1).checked_mul(self.page_size)?;
        let end = start.checked_add(self.page_size)?;
        if end <= self.data.len() {
            Some(&self.data[start..end])
        } else if start < self.data.len() {
            Some(&self.data[start..])
        } else {
            None
        }
    }

    /// Return map of `table_name_lowercase -> (root_page, create_sql)`.
    fn list_tables(&self) -> HashMap<String, (u32, String)> {
        let mut out = HashMap::new();
        for (_rowid, cols) in self.scan_table(1) {
            if cols.len() >= 5 {
                let kind = cols[0].as_str().to_ascii_lowercase();
                let name = cols[1].as_str().to_ascii_lowercase();
                let root = cols[3].as_i64().unwrap_or(0) as u32;
                let sql = cols[4].as_str();
                if kind == "table" && root > 0 {
                    out.insert(name, (root, sql));
                }
            }
        }
        out
    }

    fn scan_table(&self, root_page: u32) -> Vec<(i64, Vec<SqlVal>)> {
        let mut rows = Vec::new();
        let mut visited = BTreeSet::new();
        self.walk_table_page(root_page, &mut rows, &mut visited);
        rows
    }

    fn walk_table_page(
        &self,
        page_no: u32,
        out: &mut Vec<(i64, Vec<SqlVal>)>,
        visited: &mut BTreeSet<u32>,
    ) {
        if !visited.insert(page_no) {
            return;
        }
        let Some(page) = self.page_slice(page_no) else {
            return;
        };
        let hdr_off = if page_no == 1 { 100 } else { 0 };
        if page.len() < hdr_off + 8 {
            return;
        }
        let page_type = page[hdr_off];
        let cell_count = u16::from_be_bytes([page[hdr_off + 3], page[hdr_off + 4]]) as usize;

        match page_type {
            0x05 => {
                // Interior table B-tree page
                if page.len() < hdr_off + 12 {
                    return;
                }
                let rightmost = u32::from_be_bytes([
                    page[hdr_off + 8],
                    page[hdr_off + 9],
                    page[hdr_off + 10],
                    page[hdr_off + 11],
                ]);
                let ptr_base = hdr_off + 12;
                for i in 0..cell_count {
                    let p_off = ptr_base + i * 2;
                    if p_off + 2 > page.len() {
                        break;
                    }
                    let cell_off = u16::from_be_bytes([page[p_off], page[p_off + 1]]) as usize;
                    if cell_off + 4 <= page.len() {
                        let child = u32::from_be_bytes([
                            page[cell_off],
                            page[cell_off + 1],
                            page[cell_off + 2],
                            page[cell_off + 3],
                        ]);
                        self.walk_table_page(child, out, visited);
                    }
                }
                if rightmost > 0 {
                    self.walk_table_page(rightmost, out, visited);
                }
            }
            0x0D => {
                // Leaf table B-tree page
                let ptr_base = hdr_off + 8;
                for i in 0..cell_count {
                    let p_off = ptr_base + i * 2;
                    if p_off + 2 > page.len() {
                        break;
                    }
                    let cell_off = u16::from_be_bytes([page[p_off], page[p_off + 1]]) as usize;
                    if cell_off >= page.len() {
                        continue;
                    }
                    if let Some((rowid, payload)) = self.read_leaf_cell(page, cell_off) {
                        if let Some(cols) = decode_sqlite_record(&payload) {
                            out.push((rowid, cols));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn read_leaf_cell(&self, page: &[u8], cell_off: usize) -> Option<(i64, Vec<u8>)> {
        let (payload_len_u, n1) = read_sqlite_varint(&page[cell_off..])?;
        let (rowid_u, n2) = read_sqlite_varint(&page[cell_off + n1..])?;
        let payload_len = payload_len_u as usize;
        let rowid = rowid_u as i64;
        let p_start = cell_off + n1 + n2;

        let u = self.usable_size;
        let x = u.saturating_sub(35);
        let m = ((u.saturating_sub(12)) * 32 / 255).saturating_sub(23);
        let inline_len = if payload_len <= x {
            payload_len
        } else {
            let k = m + ((payload_len - m) % u.saturating_sub(4).max(1));
            if k <= x {
                k
            } else {
                m
            }
        };

        if p_start + inline_len > page.len() {
            return None;
        }

        let mut payload = Vec::with_capacity(payload_len.min(16 * 1024 * 1024));
        payload.extend_from_slice(&page[p_start..p_start + inline_len]);

        if payload_len > inline_len {
            if p_start + inline_len + 4 > page.len() {
                return None;
            }
            let mut next_pg = u32::from_be_bytes([
                page[p_start + inline_len],
                page[p_start + inline_len + 1],
                page[p_start + inline_len + 2],
                page[p_start + inline_len + 3],
            ]);
            let mut guard = 0usize;
            while payload.len() < payload_len && next_pg != 0 && guard < 10000 {
                guard += 1;
                let Some(ov_page) = self.page_slice(next_pg) else {
                    break;
                };
                if ov_page.len() < 4 {
                    break;
                }
                next_pg = u32::from_be_bytes([ov_page[0], ov_page[1], ov_page[2], ov_page[3]]);
                let avail = u.saturating_sub(4).min(ov_page.len() - 4);
                let need = (payload_len - payload.len()).min(avail);
                payload.extend_from_slice(&ov_page[4..4 + need]);
            }
        }
        Some((rowid, payload))
    }
}

fn read_sqlite_varint(buf: &[u8]) -> Option<(u64, usize)> {
    let mut val: u64 = 0;
    for i in 0..9 {
        let b = *buf.get(i)?;
        if i == 8 {
            val = (val << 8) | (b as u64);
            return Some((val, 9));
        }
        val = (val << 7) | ((b & 0x7F) as u64);
        if (b & 0x80) == 0 {
            return Some((val, i + 1));
        }
    }
    None
}

fn read_signed_be(bytes: &[u8]) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let neg = (bytes[0] & 0x80) != 0;
    let mut v: u64 = if neg { u64::MAX } else { 0 };
    for &b in bytes {
        v = (v << 8) | (b as u64);
    }
    v as i64
}

fn decode_sqlite_record(payload: &[u8]) -> Option<Vec<SqlVal>> {
    let (hdr_len_u, n0) = read_sqlite_varint(payload)?;
    let hdr_len = hdr_len_u as usize;
    if hdr_len > payload.len() || hdr_len < n0 {
        return None;
    }
    let mut stypes = Vec::new();
    let mut pos = n0;
    while pos < hdr_len {
        let (st, n) = read_sqlite_varint(&payload[pos..hdr_len])?;
        stypes.push(st);
        pos += n;
    }
    let mut val_pos = hdr_len;
    let mut out = Vec::with_capacity(stypes.len());
    for st in stypes {
        match st {
            0 => out.push(SqlVal::Null),
            1 => {
                let s = payload.get(val_pos..val_pos + 1)?;
                val_pos += 1;
                out.push(SqlVal::Int(read_signed_be(s)));
            }
            2 => {
                let s = payload.get(val_pos..val_pos + 2)?;
                val_pos += 2;
                out.push(SqlVal::Int(read_signed_be(s)));
            }
            3 => {
                let s = payload.get(val_pos..val_pos + 3)?;
                val_pos += 3;
                out.push(SqlVal::Int(read_signed_be(s)));
            }
            4 => {
                let s = payload.get(val_pos..val_pos + 4)?;
                val_pos += 4;
                out.push(SqlVal::Int(read_signed_be(s)));
            }
            5 => {
                let s = payload.get(val_pos..val_pos + 6)?;
                val_pos += 6;
                out.push(SqlVal::Int(read_signed_be(s)));
            }
            6 => {
                let s = payload.get(val_pos..val_pos + 8)?;
                val_pos += 8;
                out.push(SqlVal::Int(read_signed_be(s)));
            }
            7 => {
                let s = payload.get(val_pos..val_pos + 8)?;
                val_pos += 8;
                let bits = u64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
                out.push(SqlVal::Float(f64::from_bits(bits)));
            }
            8 => out.push(SqlVal::Int(0)),
            9 => out.push(SqlVal::Int(1)),
            10 | 11 => out.push(SqlVal::Null),
            n if n >= 12 && n % 2 == 0 => {
                let len = ((n - 12) / 2) as usize;
                let s = payload.get(val_pos..val_pos + len)?;
                val_pos += len;
                out.push(SqlVal::Blob(s.to_vec()));
            }
            n if n >= 13 && n % 2 == 1 => {
                let len = ((n - 13) / 2) as usize;
                let s = payload.get(val_pos..val_pos + len)?;
                val_pos += len;
                out.push(SqlVal::Text(String::from_utf8_lossy(s).into_owned()));
            }
            _ => out.push(SqlVal::Null),
        }
    }
    Some(out)
}

/// Extract column index map from `CREATE TABLE ... (col1 TYPE, col2 TYPE, ...)`.
fn parse_column_indices(create_sql: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    let Some(open) = create_sql.find('(') else {
        return map;
    };
    let Some(close) = create_sql.rfind(')') else {
        return map;
    };
    if close <= open {
        return map;
    }
    let body = &create_sql[open + 1..close];
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    for ch in body.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    let mut col_idx = 0usize;
    for p in parts {
        let t = p.trim();
        let up = t.to_ascii_uppercase();
        if up.starts_with("PRIMARY KEY")
            || up.starts_with("FOREIGN KEY")
            || up.starts_with("UNIQUE")
            || up.starts_with("CHECK")
            || up.starts_with("CONSTRAINT")
        {
            continue;
        }
        if let Some(first_tok) = t.split_whitespace().next() {
            let clean = first_tok
                .trim_matches(|c| c == '"' || c == '`' || c == '[' || c == ']')
                .to_ascii_lowercase();
            if !clean.is_empty() {
                map.insert(clean, col_idx);
                col_idx += 1;
            }
        }
    }
    map
}

// ---------------------------------------------------------------------------
// Zstd & Anki 23.10+ Protobuf Media Mapping Helpers
// ---------------------------------------------------------------------------

fn is_zstd(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0..4] == [0x28, 0xB5, 0x2F, 0xFD]
}

fn decompress_zstd(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut dec = ruzstd::decoding::StreamingDecoder::new(Cursor::new(bytes))
        .map_err(|e| format!("Zstd 解压初始化失败: {:?}", e))?;
    let mut out = Vec::new();
    dec.read_to_end(&mut out)
        .map_err(|e| format!("Zstd 解压失败: {}", e))?;
    Ok(out)
}

fn read_pb_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while *pos < buf.len() && shift < 64 {
        let b = buf[*pos];
        *pos += 1;
        val |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

/// Parse Anki 23.10+ protobuf `MediaEntries { repeated MediaEntry entries = 1; }`
/// where each `MediaEntry` has `string name = 1; uint32 size = 2; bytes sha1 = 3;`.
/// Returns map `zip_entry_index_string ("0", "1", ...) -> original_filename`.
fn parse_anki_media_map(raw: &[u8]) -> HashMap<String, String> {
    let data_owned;
    let bytes = if is_zstd(raw) {
        match decompress_zstd(raw) {
            Ok(d) => {
                data_owned = d;
                data_owned.as_slice()
            }
            Err(_) => raw,
        }
    } else {
        raw
    };

    // 1. Try classic JSON format first: {"0": "cat.jpg", "1": "sound.mp3"}
    if let Ok(text) = std::str::from_utf8(bytes) {
        let tr = text.trim();
        if tr.starts_with('{') {
            if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(tr) {
                let mut map = HashMap::new();
                for (k, v) in obj {
                    if let Some(s) = v.as_str() {
                        map.insert(k, s.to_string());
                    }
                }
                return map;
            }
        }
    }

    // 2. Parse protobuf MediaEntries (Anki 23.10+ `.anki21b` format)
    let mut map = HashMap::new();
    let mut pos = 0usize;
    let mut idx = 0usize;
    while pos < bytes.len() {
        let Some(tag) = read_pb_varint(bytes, &mut pos) else {
            break;
        };
        let field = tag >> 3;
        let wire = tag & 7;
        if field == 1 && wire == 2 {
            let Some(len) = read_pb_varint(bytes, &mut pos) else {
                break;
            };
            let end = (pos + len as usize).min(bytes.len());
            let entry = &bytes[pos..end];
            pos = end;
            // Inside MediaEntry, field 1 (wire 2) is `name`
            let mut ep = 0usize;
            while ep < entry.len() {
                let Some(etag) = read_pb_varint(entry, &mut ep) else {
                    break;
                };
                let ef = etag >> 3;
                let ew = etag & 7;
                if ew == 2 {
                    let Some(elen) = read_pb_varint(entry, &mut ep) else {
                        break;
                    };
                    let eend = (ep + elen as usize).min(entry.len());
                    if ef == 1 {
                        if let Ok(name) = std::str::from_utf8(&entry[ep..eend]) {
                            if !name.is_empty() {
                                map.insert(idx.to_string(), name.to_string());
                            }
                        }
                    }
                    ep = eend;
                } else if ew == 0 {
                    let _ = read_pb_varint(entry, &mut ep);
                } else if ew == 1 {
                    ep = (ep + 8).min(entry.len());
                } else if ew == 5 {
                    ep = (ep + 4).min(entry.len());
                } else {
                    break;
                }
            }
            idx += 1;
        } else if wire == 2 {
            let Some(len) = read_pb_varint(bytes, &mut pos) else {
                break;
            };
            pos = (pos + len as usize).min(bytes.len());
        } else if wire == 0 {
            let _ = read_pb_varint(bytes, &mut pos);
        } else if wire == 1 {
            pos = (pos + 8).min(bytes.len());
        } else if wire == 5 {
            pos = (pos + 4).min(bytes.len());
        } else {
            break;
        }
    }
    map
}

// ---------------------------------------------------------------------------
// Anki HTML / Media / Math Extraction Helpers
// ---------------------------------------------------------------------------

fn extract_img_srcs(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some(pos) = lower[i..].find("<img") {
        let start = i + pos;
        let Some(gt) = lower[start..].find('>') else {
            break;
        };
        let tag = &html[start..start + gt];
        let tag_l = &lower[start..start + gt];
        if let Some(s_pos) = tag_l.find("src=") {
            let rest = tag[s_pos + 4..].trim_start();
            let src = if let Some(q) = rest.strip_prefix('"') {
                q.split('"').next().unwrap_or("")
            } else if let Some(q) = rest.strip_prefix('\'') {
                q.split('\'').next().unwrap_or("")
            } else {
                rest.split_whitespace().next().unwrap_or("")
            };
            let clean = percent_decode_simple(src.trim());
            if !clean.is_empty() && !clean.starts_with("http://") && !clean.starts_with("https://") && !clean.starts_with("data:") {
                out.push(clean);
            }
        }
        i = start + gt + 1;
    }
    out
}

fn extract_sound_refs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(pos) = text[i..].find("[sound:") {
        let start = i + pos + 7;
        if let Some(end) = text[start..].find(']') {
            let fname = text[start..start + end].trim();
            if !fname.is_empty() {
                out.push(fname.to_string());
            }
            i = start + end + 1;
        } else {
            break;
        }
    }
    out
}

pub(crate) fn percent_decode_simple(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_html_entities(s: &str) -> String {
    let mut out = s
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'");
    // Handle numeric entities like &#123; or &#x1F;
    let mut res = String::with_capacity(out.len());
    let bytes = out.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' && i + 3 < bytes.len() && bytes[i + 1] == b'#' {
            if let Some(semi_rel) = out[i..].find(';') {
                if semi_rel <= 10 {
                    let inner = &out[i + 2..i + semi_rel];
                    let code_opt = if let Some(hex) = inner.strip_prefix('x').or_else(|| inner.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        inner.parse::<u32>().ok()
                    };
                    if let Some(ch) = code_opt.and_then(char::from_u32) {
                        res.push(ch);
                        i += semi_rel + 1;
                        continue;
                    }
                }
            }
        }
        let ch = out[i..].chars().next().unwrap();
        res.push(ch);
        i += ch.len_utf8();
    }
    out = res;
    out
}

fn clean_anki_html(raw: &str) -> String {
    // 1. Remove [sound:...] markers
    let mut s = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i..].starts_with("[sound:") {
            if let Some(end) = raw[i..].find(']') {
                i += end + 1;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap();
        s.push(ch);
        i += ch.len_utf8();
    }

    // 2. Convert Anki MathJax \( ... \) -> $...$ and \[ ... \] -> $$...$$
    s = s
        .replace("\\(", "$")
        .replace("\\)", "$")
        .replace("\\[", "$$")
        .replace("\\]", "$$");

    // 3. Remove <style>...</style> and <script>...</script> blocks
    for tag in ["style", "script"] {
        let open = format!("<{}", tag);
        let close = format!("</{}>", tag);
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(st) = lower.find(&open) else { break };
            if let Some(en) = lower[st..].find(&close) {
                s.replace_range(st..st + en + close.len(), "");
            } else {
                s.truncate(st);
                break;
            }
        }
    }

    // 4. Convert line-breaking HTML tags to newlines, strip remaining tags
    let mut text = String::with_capacity(s.len());
    let mut chars = s.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '<' {
            let mut end_idx = idx + 1;
            for (j, c2) in chars.by_ref() {
                end_idx = j + c2.len_utf8();
                if c2 == '>' {
                    break;
                }
            }
            let tag = s[idx..end_idx].to_ascii_lowercase();
            if tag.starts_with("<br")
                || tag.starts_with("</div")
                || tag.starts_with("</p")
                || tag.starts_with("</li")
                || tag.starts_with("</tr")
                || tag.starts_with("<hr")
            {
                text.push('\n');
            }
        } else {
            text.push(ch);
        }
    }

    let decoded = decode_html_entities(&text);
    let lines: Vec<&str> = decoded
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

fn is_video_ext(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "webm" | "ogv")
}

fn is_audio_ext(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "mp3" | "wav" | "ogg" | "m4a" | "weba")
}

fn looks_like_phonetic(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 3 || t.len() > 80 || t.contains('\n') {
        return false;
    }
    (t.starts_with('/') && t.ends_with('/'))
        || (t.starts_with('[') && t.ends_with(']') && !t.starts_with("[sound:"))
}

// ---------------------------------------------------------------------------
// Main Public `.apkg` Importer
// ---------------------------------------------------------------------------

pub fn import_apkg_bytes(
    apkg_bytes: &[u8],
    deck_prefix_opt: Option<&str>,
) -> Result<ApkgImportReport, String> {
    if apkg_bytes.len() < 22 {
        return Err("无效的 .apkg 文件（文件过小）".to_string());
    }

    let mut archive = zip::ZipArchive::new(Cursor::new(apkg_bytes))
        .map_err(|e| format!("无法解压 .apkg 文件（不是有效的 ZIP 格式）: {}", e))?;

    // 1. Locate Anki SQLite DB: prefer collection.anki21b -> collection.anki21 -> collection.anki2
    let mut db_bytes: Option<Vec<u8>> = None;
    let mut format_label = String::new();
    for cand in ["collection.anki21b", "collection.anki21", "collection.anki2"] {
        if let Ok(mut f) = archive.by_name(cand) {
            let mut raw = Vec::new();
            f.read_to_end(&mut raw)
                .map_err(|e| format!("读取 {} 失败: {}", cand, e))?;
            if cand == "collection.anki21b" || is_zstd(&raw) {
                db_bytes = Some(decompress_zstd(&raw)?);
                format_label = "Anki 23.10+ (.anki21b)".to_string();
            } else {
                db_bytes = Some(raw);
                format_label = format!("Anki ({})", cand);
            }
            break;
        }
    }
    let db_bytes = db_bytes.ok_or_else(|| {
        "在 .apkg 中未找到 Anki 数据库 (collection.anki2 / anki21 / anki21b)".to_string()
    })?;

    // 2. Read `media` filename mapping (original_name -> zip_key)
    let mut orig_to_zipkey: HashMap<String, String> = HashMap::new();
    if let Ok(mut mf) = archive.by_name("media") {
        let mut raw = Vec::new();
        if mf.read_to_end(&mut raw).is_ok() {
            let key_to_orig = parse_anki_media_map(&raw);
            for (zip_k, orig) in key_to_orig {
                orig_to_zipkey.insert(orig.clone(), zip_k.clone());
                orig_to_zipkey.insert(orig.to_ascii_lowercase(), zip_k);
            }
        }
    }

    // 3. Parse SQLite tables
    let reader = SqliteReader::new(&db_bytes)?;
    let tables = reader.list_tables();

    // 3a. Parse Deck ID -> Deck Name
    let mut deck_names: HashMap<i64, String> = HashMap::new();
    if let Some((root, sql)) = tables.get("decks") {
        // Modern Anki 2.1.28+ `decks` table (id, name, ...) where hierarchy uses \x1f
        let cols = parse_column_indices(sql);
        let id_i = *cols.get("id").unwrap_or(&0);
        let name_i = *cols.get("name").unwrap_or(&1);
        for (rowid, row) in reader.scan_table(*root) {
            let did = row.get(id_i).and_then(|v| v.as_i64()).unwrap_or(rowid);
            let raw_name = row.get(name_i).map(|v| v.as_str()).unwrap_or_default();
            let clean = raw_name.replace('\x1f', "::");
            if !clean.trim().is_empty() {
                deck_names.insert(did, clean);
            }
        }
    }
    if deck_names.is_empty() {
        // Classic `col` table JSON `decks` column
        if let Some((root, sql)) = tables.get("col") {
            let cols = parse_column_indices(sql);
            let decks_i = *cols.get("decks").unwrap_or(&9);
            for (_rowid, row) in reader.scan_table(*root) {
                if let Some(djson) = row.get(decks_i).map(|v| v.as_str()) {
                    if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&djson) {
                        for (k, v) in obj {
                            if let Ok(did) = k.parse::<i64>() {
                                if let Some(nm) = v.get("name").and_then(|x| x.as_str()) {
                                    deck_names.insert(did, nm.replace('\x1f', "::"));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 3b. Parse Model/Notetype ID -> is_cloze flag
    let mut cloze_models: BTreeSet<i64> = BTreeSet::new();
    if let Some((root, sql)) = tables.get("col") {
        let cols = parse_column_indices(sql);
        let models_i = *cols.get("models").unwrap_or(&8);
        for (_rowid, row) in reader.scan_table(*root) {
            if let Some(mjson) = row.get(models_i).map(|v| v.as_str()) {
                if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&mjson) {
                    for (k, v) in obj {
                        if let Ok(mid) = k.parse::<i64>() {
                            let mtype = v.get("type").and_then(|x| x.as_i64()).unwrap_or(0);
                            if mtype == 1 {
                                cloze_models.insert(mid);
                            }
                        }
                    }
                }
            }
        }
    }

    // 3c. Read Notes: note_id -> (mid, tags, fields)
    struct AnkiNote {
        mid: i64,
        tags: Vec<String>,
        fields: Vec<String>,
    }
    let mut notes: HashMap<i64, AnkiNote> = HashMap::new();
    let (notes_root, notes_sql) = tables
        .get("notes")
        .ok_or_else(|| "Anki 数据库中缺少 notes 表".to_string())?;
    let n_cols = parse_column_indices(notes_sql);
    let n_id_i = *n_cols.get("id").unwrap_or(&0);
    let n_mid_i = *n_cols.get("mid").unwrap_or(&2);
    let n_tags_i = *n_cols.get("tags").unwrap_or(&5);
    let n_flds_i = *n_cols.get("flds").unwrap_or(&6);

    for (rowid, row) in reader.scan_table(*notes_root) {
        let nid = row.get(n_id_i).and_then(|v| v.as_i64()).unwrap_or(rowid);
        let mid = row.get(n_mid_i).and_then(|v| v.as_i64()).unwrap_or(0);
        let tags_raw = row.get(n_tags_i).map(|v| v.as_str()).unwrap_or_default();
        let tags: Vec<String> = tags_raw
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        let flds_raw = row.get(n_flds_i).map(|v| v.as_str()).unwrap_or_default();
        let fields: Vec<String> = flds_raw.split('\x1f').map(|s| s.to_string()).collect();
        notes.insert(nid, AnkiNote { mid, tags, fields });
    }

    // 3d. Read Cards: (nid, did, ord)
    struct AnkiCardRow {
        nid: i64,
        did: i64,
        ord: usize,
    }
    let mut anki_cards: Vec<AnkiCardRow> = Vec::new();
    if let Some((cards_root, cards_sql)) = tables.get("cards") {
        let c_cols = parse_column_indices(cards_sql);
        let c_nid_i = *c_cols.get("nid").unwrap_or(&1);
        let c_did_i = *c_cols.get("did").unwrap_or(&2);
        let c_ord_i = *c_cols.get("ord").unwrap_or(&3);
        for (_rowid, row) in reader.scan_table(*cards_root) {
            let nid = row.get(c_nid_i).and_then(|v| v.as_i64()).unwrap_or(0);
            let did = row.get(c_did_i).and_then(|v| v.as_i64()).unwrap_or(1);
            let ord = row.get(c_ord_i).and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
            if notes.contains_key(&nid) {
                anki_cards.push(AnkiCardRow { nid, did, ord });
            }
        }
    }
    // Fallback if cards table was empty: import every note once
    if anki_cards.is_empty() {
        for &nid in notes.keys() {
            anki_cards.push(AnkiCardRow { nid, did: 1, ord: 0 });
        }
    }

    // 4. Lazy Media Extractor Closure (extracts & deduplicates media files from ZIP into `media/`)
    let mut saved_media_cache: HashMap<String, String> = HashMap::new();
    let mut imported_media_count = 0usize;
    let mut extract_media = |orig_name: &str| -> Option<String> {
        let key_l = orig_name.to_ascii_lowercase();
        if let Some(cached) = saved_media_cache.get(&key_l) {
            return Some(cached.clone());
        }
        let zip_key = orig_to_zipkey
            .get(orig_name)
            .or_else(|| orig_to_zipkey.get(&key_l))?
            .clone();
        let mut entry = archive.by_name(&zip_key).ok()?;
        let mut raw = Vec::new();
        entry.read_to_end(&mut raw).ok()?;
        let final_bytes = if is_zstd(&raw) {
            decompress_zstd(&raw).unwrap_or(raw)
        } else {
            raw
        };
        let ext = orig_name.rsplit('.').next().unwrap_or("png");
        let saved_name = save_media_bytes(ext, &final_bytes).ok()?;
        saved_media_cache.insert(key_l, saved_name.clone());
        imported_media_count += 1;
        Some(saved_name)
    };

    // 5. Convert Anki cards into StudyPop VocabCards
    let mut store = load_store();
    let prefix = deck_prefix_opt
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "AUTO");

    // Existing dedup keys (deck + kind + text + front_image + cloze_index)
    let mut existing_keys: BTreeSet<String> = store
        .cards
        .iter()
        .map(|c| {
            format!(
                "{}|{}|{}|{}|{}",
                normalize_deck(&c.deck),
                c.kind,
                c.text.trim().to_ascii_lowercase(),
                c.front_image,
                c.cloze_index
            )
        })
        .collect();

    let now = now_unix();
    let mut imported_cards = 0usize;
    let mut skipped_duplicates = 0usize;
    let mut imported_decks_set: BTreeSet<String> = BTreeSet::new();
    let mut seen_note_ord: BTreeSet<(i64, usize)> = BTreeSet::new();
    let mut seq = store.cards.len() + 1;

    for ac in anki_cards {
        if !seen_note_ord.insert((ac.nid, ac.ord)) {
            continue;
        }
        let Some(note) = notes.get(&ac.nid) else {
            continue;
        };
        if note.fields.is_empty() {
            continue;
        }

        // Resolve Deck Path
        let anki_deck_raw = deck_names
            .get(&ac.did)
            .map(|s| s.as_str())
            .unwrap_or("Anki");
        let deck_clean = if anki_deck_raw.eq_ignore_ascii_case("Default")
            || anki_deck_raw == DEFAULT_DECK
            || anki_deck_raw.trim().is_empty()
        {
            match prefix {
                Some(p) => normalize_deck(p),
                None => DEFAULT_DECK.to_string(),
            }
        } else {
            match prefix {
                Some(p) => normalize_deck(&format!("{}::{}", p, anki_deck_raw)),
                None => normalize_deck(anki_deck_raw),
            }
        };

        let f0 = note.fields.first().map(|s| s.as_str()).unwrap_or("");
        let f1 = note.fields.get(1).map(|s| s.as_str()).unwrap_or("");
        let extra_raw: Vec<&str> = note.fields.iter().skip(2).map(|s| s.as_str()).collect();

        // Extract images and audio/video from front & back fields
        let mut front_imgs = extract_img_srcs(f0);
        let mut back_imgs = extract_img_srcs(f1);
        for ex in &extra_raw {
            back_imgs.extend(extract_img_srcs(ex));
        }

        let mut sound_refs = extract_sound_refs(f0);
        sound_refs.extend(extract_sound_refs(f1));
        for ex in &extra_raw {
            sound_refs.extend(extract_sound_refs(ex));
        }

        let front_image = front_imgs
            .drain(..)
            .find_map(|img| extract_media(&img))
            .unwrap_or_default();
        let back_image = back_imgs
            .drain(..)
            .find_map(|img| extract_media(&img))
            .unwrap_or_default();

        let mut audio_file = String::new();
        let mut video_file = String::new();
        for sr in sound_refs {
            let ext = sr.rsplit('.').next().unwrap_or("");
            if video_file.is_empty() && is_video_ext(ext) {
                if let Some(saved) = extract_media(&sr) {
                    video_file = saved;
                }
            } else if audio_file.is_empty() && is_audio_ext(ext) {
                if let Some(saved) = extract_media(&sr) {
                    audio_file = saved;
                }
            }
        }

        let mut text = clean_anki_html(f0);
        let mut translation = clean_anki_html(f1);
        let mut phonetic = String::new();
        let mut notes_extra = Vec::new();

        for ex in extra_raw {
            let cleaned = clean_anki_html(ex);
            if cleaned.is_empty() {
                continue;
            }
            if phonetic.is_empty() && looks_like_phonetic(&cleaned) {
                phonetic = cleaned;
            } else {
                notes_extra.push(cleaned);
            }
        }
        // If field 1 itself was phonetic and field 2 was meaning, promote field 2 to translation
        if looks_like_phonetic(&translation) && !notes_extra.is_empty() {
            phonetic = translation;
            translation = notes_extra.remove(0);
        }
        let note_str = notes_extra.join("\n");

        // Skip completely empty cards
        if text.is_empty()
            && translation.is_empty()
            && front_image.is_empty()
            && back_image.is_empty()
            && audio_file.is_empty()
            && video_file.is_empty()
        {
            continue;
        }

        // Determine StudyPop card kind
        let cloze_indices = parse_cloze_indices(&text);
        let is_cloze = cloze_models.contains(&note.mid) || !cloze_indices.is_empty();
        let (kind, cloze_index) = if is_cloze {
            let cidx = ac.ord + 1;
            let chosen = if cloze_indices.contains(&cidx) {
                cidx
            } else {
                *cloze_indices.first().unwrap_or(&1)
            };
            ("cloze".to_string(), chosen)
        } else if !video_file.is_empty() {
            ("video".to_string(), 0)
        } else if !front_image.is_empty() && (!back_image.is_empty() || text.chars().count() <= 40) {
            ("image_card".to_string(), 0)
        } else if !audio_file.is_empty() && text.chars().count() <= 120 {
            ("audio".to_string(), 0)
        } else if text.contains('$') || translation.contains('$') {
            ("math".to_string(), 0)
        } else if ac.ord == 1 && !translation.is_empty() && !text.is_empty() {
            // Anki "Basic (and reversed card)" second card -> swap front & back!
            std::mem::swap(&mut text, &mut translation);
            ("reverse".to_string(), 0)
        } else {
            (guess_card_kind(&text).to_string(), 0)
        };

        let dedup_key = format!(
            "{}|{}|{}|{}|{}",
            deck_clean,
            kind,
            text.trim().to_ascii_lowercase(),
            front_image,
            cloze_index
        );
        if !existing_keys.insert(dedup_key) {
            skipped_duplicates += 1;
            continue;
        }

        if !store.decks.iter().any(|d| normalize_deck(d) == deck_clean) {
            store.decks.push(deck_clean.clone());
        }
        imported_decks_set.insert(deck_clean.clone());

        let window_hint = if kind == "image_card" || !front_image.is_empty() || !video_file.is_empty() {
            "wide".to_string()
        } else {
            String::new()
        };

        let card = VocabCard {
            id: format!("apkg-{}-{}", now, seq),
            kind,
            deck: deck_clean,
            text,
            translation,
            phonetic,
            note: note_str,
            source: "Anki .apkg".to_string(),
            tags: note.tags.clone(),
            created_at: now,
            due_at: now,
            front_image,
            back_image,
            cloze_index,
            audio_file,
            video_file,
            window_hint,
            ..Default::default()
        };
        seq += 1;
        store.cards.insert(0, card);
        imported_cards += 1;
    }

    if imported_cards > 0 {
        save_store(&store)?;
    }

    Ok(ApkgImportReport {
        imported_cards,
        skipped_duplicates,
        imported_decks: imported_decks_set.into_iter().collect(),
        imported_media: imported_media_count,
        format: format_label,
    })
}

// ---------------------------------------------------------------------------
// CSV / TSV & Markdown Importers
// ---------------------------------------------------------------------------

struct RawImportItem {
    deck: String,
    text: String,
    translation: String,
    phonetic: String,
    note: String,
    tags: Vec<String>,
    source: String,
}

fn commit_imported_items(
    items: Vec<RawImportItem>,
    deck_prefix_opt: Option<&str>,
    format_label: &str,
) -> Result<ApkgImportReport, String> {
    let prefix = deck_prefix_opt
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"));

    let mut store = load_store();
    let mut existing_keys: BTreeSet<String> = store
        .cards
        .iter()
        .map(|c| {
            format!(
                "{}|{}|{}|{}|{}",
                normalize_deck(&c.deck),
                c.kind,
                c.text.trim().to_ascii_lowercase(),
                c.front_image,
                c.cloze_index
            )
        })
        .collect();

    let now = now_unix();
    let mut imported_cards = 0usize;
    let mut skipped_duplicates = 0usize;
    let mut imported_decks_set: BTreeSet<String> = BTreeSet::new();
    let mut seq = store.cards.len() + 1;

    for item in items {
        let text = item.text.trim().to_string();
        let translation = item.translation.trim().to_string();
        if text.is_empty() && translation.is_empty() {
            continue;
        }
        let deck_raw = item.deck.trim();
        let deck_clean = if deck_raw.is_empty()
            || deck_raw.eq_ignore_ascii_case("Default")
            || deck_raw == DEFAULT_DECK
        {
            match prefix {
                Some(p) => normalize_deck(p),
                None => DEFAULT_DECK.to_string(),
            }
        } else {
            match prefix {
                Some(p) => normalize_deck(&format!("{}::{}", p, deck_raw)),
                None => normalize_deck(deck_raw),
            }
        };

        let cloze_indices = parse_cloze_indices(&text);
        let variants: Vec<(String, usize)> = if !cloze_indices.is_empty() {
            cloze_indices.into_iter().map(|ci| ("cloze".to_string(), ci)).collect()
        } else if text.contains('$') || translation.contains('$') {
            vec![("math".to_string(), 0)]
        } else {
            vec![(guess_card_kind(&text).to_string(), 0)]
        };

        for (kind, cloze_index) in variants {
            let dedup_key = format!(
                "{}|{}|{}||{}",
                deck_clean,
                kind,
                text.trim().to_ascii_lowercase(),
                cloze_index
            );
            if !existing_keys.insert(dedup_key) {
                skipped_duplicates += 1;
                continue;
            }
            if !store.decks.iter().any(|d| normalize_deck(d) == deck_clean) {
                store.decks.push(deck_clean.clone());
            }
            imported_decks_set.insert(deck_clean.clone());

            let card = VocabCard {
                id: format!("imp-{}-{}", now, seq),
                kind,
                deck: deck_clean.clone(),
                text: text.clone(),
                translation: translation.clone(),
                phonetic: item.phonetic.clone(),
                note: item.note.clone(),
                source: item.source.clone(),
                tags: item.tags.clone(),
                created_at: now,
                due_at: now,
                cloze_index,
                ..Default::default()
            };
            seq += 1;
            store.cards.insert(0, card);
            imported_cards += 1;
        }
    }

    if imported_cards > 0 {
        save_store(&store)?;
    }

    Ok(ApkgImportReport {
        imported_cards,
        skipped_duplicates,
        imported_decks: imported_decks_set.into_iter().collect(),
        imported_media: 0,
        format: format_label.to_string(),
    })
}

fn parse_delimited_records(input: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur_field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur_field.push(ch);
            }
        } else if ch == '"' && cur_field.is_empty() {
            in_quotes = true;
        } else if ch == delim {
            cur_row.push(std::mem::take(&mut cur_field));
        } else if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            cur_row.push(std::mem::take(&mut cur_field));
            if cur_row.iter().any(|s| !s.trim().is_empty()) {
                rows.push(std::mem::take(&mut cur_row));
            } else {
                cur_row.clear();
            }
        } else if ch == '\n' {
            cur_row.push(std::mem::take(&mut cur_field));
            if cur_row.iter().any(|s| !s.trim().is_empty()) {
                rows.push(std::mem::take(&mut cur_row));
            } else {
                cur_row.clear();
            }
        } else {
            cur_field.push(ch);
        }
    }
    if !cur_field.is_empty() || !cur_row.is_empty() {
        cur_row.push(cur_field);
        if cur_row.iter().any(|s| !s.trim().is_empty()) {
            rows.push(cur_row);
        }
    }
    rows
}

fn split_front_phonetic(raw: &str) -> (String, String) {
    let s = raw.trim();
    if let Some(pos) = s.rfind(" /") {
        let ph = s[pos + 1..].trim();
        if ph.starts_with('/') && ph.ends_with('/') && ph.len() >= 3 && ph.len() <= 60 {
            return (s[..pos].trim().to_string(), ph.to_string());
        }
    }
    (s.to_string(), String::new())
}

pub fn import_csv_bytes(bytes: &[u8], deck_prefix_opt: Option<&str>) -> Result<ApkgImportReport, String> {
    let raw_str = String::from_utf8_lossy(bytes);
    let content = raw_str.trim_start_matches('\u{FEFF}');

    // Parse optional Anki `#separator:` / `#deck:` directives at top of file
    let mut forced_delim: Option<char> = None;
    let mut file_deck = String::new();
    let mut body_lines = Vec::new();
    let mut past_directives = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if !past_directives && trimmed.starts_with('#') {
            let lower = trimmed.to_ascii_lowercase();
            if let Some(val) = lower.strip_prefix("#separator:") {
                match val.trim() {
                    "tab" => forced_delim = Some('\t'),
                    "comma" => forced_delim = Some(','),
                    "semicolon" => forced_delim = Some(';'),
                    _ => {}
                }
            } else if lower.starts_with("#deck:") {
                file_deck = trimmed[6..].trim().to_string();
            }
            continue;
        }
        past_directives = true;
        body_lines.push(line);
    }
    let body = body_lines.join("\n");
    if body.trim().is_empty() {
        return Err("CSV / TSV 文件内容为空".to_string());
    }

    let delim = forced_delim.unwrap_or_else(|| {
        let sample = body.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        let tabs = sample.matches('\t').count();
        let commas = sample.matches(',').count();
        let semis = sample.matches(';').count();
        if tabs > 0 && tabs >= commas {
            '\t'
        } else if commas == 0 && semis > 0 {
            ';'
        } else {
            ','
        }
    });

    let rows = parse_delimited_records(&body, delim);
    if rows.is_empty() {
        return Err("未在 CSV 文件中解析到有效数据行".to_string());
    }

    // Detect optional header row
    let mut col_deck: Option<usize> = None;
    let mut col_front: Option<usize> = None;
    let mut col_back: Option<usize> = None;
    let mut col_phonetic: Option<usize> = None;
    let mut col_note: Option<usize> = None;
    let mut col_tags: Option<usize> = None;
    let mut col_source: Option<usize> = None;
    let mut start_idx = 0usize;

    if let Some(first) = rows.first() {
        let mut matched_headers = 0usize;
        for (i, h) in first.iter().enumerate() {
            let k = h.trim().to_ascii_lowercase();
            match k.as_str() {
                "deck" | "卡片组" | "卡组" => { col_deck = Some(i); matched_headers += 1; }
                "front" | "question" | "word" | "text" | "term" | "正面" | "单词" | "词条" | "问题" => {
                    if col_front.is_none() { col_front = Some(i); }
                    matched_headers += 1;
                }
                "back" | "answer" | "translation" | "meaning" | "definition" | "背面" | "释义" | "译文" | "答案" => {
                    if col_back.is_none() { col_back = Some(i); }
                    matched_headers += 1;
                }
                "phonetic" | "ipa" | "音标" => { col_phonetic = Some(i); matched_headers += 1; }
                "note" | "notes" | "hint" | "笔记" | "备注" => { col_note = Some(i); matched_headers += 1; }
                "tags" | "tag" | "标签" => { col_tags = Some(i); matched_headers += 1; }
                "source" | "来源" => { col_source = Some(i); matched_headers += 1; }
                _ => {}
            }
        }
        if matched_headers >= 2 && col_front.is_some() {
            start_idx = 1;
        } else {
            col_deck = None;
            col_front = None;
            col_back = None;
            col_phonetic = None;
            col_note = None;
            col_tags = None;
            col_source = None;
        }
    }

    let mut items = Vec::new();
    for row in rows.iter().skip(start_idx) {
        let get = |idx: Option<usize>| -> String {
            idx.and_then(|i| row.get(i)).map(|s| s.trim().to_string()).unwrap_or_default()
        };

        let (deck, front_raw, back_raw, mut phonetic, mut note, tags_raw, source_raw) =
            if col_front.is_some() {
                (
                    get(col_deck),
                    get(col_front),
                    get(col_back),
                    get(col_phonetic),
                    get(col_note),
                    get(col_tags),
                    get(col_source),
                )
            } else if row.len() >= 4 && (row[0].contains("::") || row[0] == DEFAULT_DECK) {
                (
                    row[0].trim().to_string(),
                    row[1].trim().to_string(),
                    row[2].trim().to_string(),
                    String::new(),
                    String::new(),
                    row[3].trim().to_string(),
                    String::new(),
                )
            } else if row.len() >= 3 && looks_like_phonetic(&row[1]) {
                (
                    String::new(),
                    row[0].trim().to_string(),
                    row[2].trim().to_string(),
                    row[1].trim().to_string(),
                    row.get(3).map(|s| s.trim().to_string()).unwrap_or_default(),
                    String::new(),
                    String::new(),
                )
            } else {
                (
                    String::new(),
                    row.first().map(|s| s.trim().to_string()).unwrap_or_default(),
                    row.get(1).map(|s| s.trim().to_string()).unwrap_or_default(),
                    String::new(),
                    row.get(2).map(|s| s.trim().to_string()).unwrap_or_default(),
                    row.get(3).map(|s| s.trim().to_string()).unwrap_or_default(),
                    String::new(),
                )
            };

        let cleaned_front = clean_anki_html(&front_raw);
        let (text, extracted_ph) = split_front_phonetic(&cleaned_front);
        if phonetic.is_empty() {
            phonetic = extracted_ph;
        }
        let mut back_lines: Vec<String> = clean_anki_html(&back_raw)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        // Extract `笔记: ...` suffix generated by StudyPop CSV export
        if note.is_empty() && back_lines.len() > 1 {
            if let Some(last) = back_lines.last().cloned() {
                if let Some(n) = last.strip_prefix("笔记:").or_else(|| last.strip_prefix("笔记：")) {
                    note = n.trim().to_string();
                    back_lines.pop();
                }
            }
        }
        let translation = back_lines.join("\n");
        let tags: Vec<String> = tags_raw
            .split_whitespace()
            .filter(|t| !matches!(*t, "word" | "sentence" | "cloze" | "math"))
            .map(|s| s.to_string())
            .collect();

        items.push(RawImportItem {
            deck: if deck.is_empty() { file_deck.clone() } else { deck },
            text,
            translation,
            phonetic,
            note,
            tags,
            source: if source_raw.is_empty() { "CSV Import".to_string() } else { source_raw },
        });
    }

    if items.is_empty() {
        return Err("CSV 文件中未发现可导入的卡片".to_string());
    }
    let fmt = if delim == '\t' { "TSV (.tsv/.csv)" } else { "CSV (.csv)" };
    commit_imported_items(items, deck_prefix_opt, fmt)
}

fn strip_md_bold(s: &str) -> String {
    let t = s.trim();
    if let Some(inner) = t.strip_prefix("**").and_then(|x| x.strip_suffix("**")) {
        inner.trim().to_string()
    } else if let Some(inner) = t.strip_prefix("__").and_then(|x| x.strip_suffix("__")) {
        inner.trim().to_string()
    } else {
        t.to_string()
    }
}

fn parse_md_table_cells(line: &str) -> Vec<String> {
    let mut t = line.trim();
    if let Some(s) = t.strip_prefix('|') {
        t = s;
    }
    if let Some(s) = t.strip_suffix('|') {
        t = s;
    }
    t.split('|').map(|c| c.trim().to_string()).collect()
}

fn is_md_table_sep(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' '))
}

pub fn import_markdown_bytes(bytes: &[u8], deck_prefix_opt: Option<&str>) -> Result<ApkgImportReport, String> {
    let raw_str = String::from_utf8_lossy(bytes);
    let content = raw_str.trim_start_matches('\u{FEFF}');
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return Err("Markdown 文件内容为空".to_string());
    }

    let mut items: Vec<RawImportItem> = Vec::new();
    let mut i = 0usize;
    let mut in_code_fence = false;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            i += 1;
            continue;
        }
        if in_code_fence || trimmed.is_empty() {
            i += 1;
            continue;
        }

        // 1. Markdown Table: | Front | Back | ...
        if trimmed.contains('|') && i + 1 < lines.len() {
            let next_cells = parse_md_table_cells(lines[i + 1]);
            if lines[i + 1].trim().contains('|') && is_md_table_sep(&next_cells) {
                let hdr = parse_md_table_cells(trimmed);
                let has_deck_col = hdr
                    .first()
                    .map(|h| matches!(h.to_ascii_lowercase().as_str(), "deck" | "卡片组" | "卡组"))
                    .unwrap_or(false);
                i += 2;
                while i < lines.len() && lines[i].trim().contains('|') {
                    let cells = parse_md_table_cells(lines[i]);
                    if cells.len() >= 2 && !is_md_table_sep(&cells) {
                        let (deck, front, back, note) = if has_deck_col && cells.len() >= 3 {
                            (
                                cells[0].clone(),
                                strip_md_bold(&cells[1]),
                                cells[2].clone(),
                                cells.get(3).cloned().unwrap_or_default(),
                            )
                        } else {
                            (
                                String::new(),
                                strip_md_bold(&cells[0]),
                                cells[1].clone(),
                                cells.get(2).cloned().unwrap_or_default(),
                            )
                        };
                        items.push(RawImportItem {
                            deck,
                            text: clean_anki_html(&front),
                            translation: clean_anki_html(&back),
                            phonetic: String::new(),
                            note: clean_anki_html(&note),
                            tags: Vec::new(),
                            source: "Markdown Import".to_string(),
                        });
                    }
                    i += 1;
                }
                continue;
            }
        }

        // 2. StudyPop Obsidian Word Entry (`### term \`/ipa/\`` + `> **中文释义**：...`) or Generic `### Question`
        if let Some(heading) = trimmed.strip_prefix("### ") {
            let h = heading.trim();
            let (term, phonetic) = if let Some(bt) = h.rfind('`') {
                if let Some(st) = h[..bt].rfind('`') {
                    (h[..st].trim().to_string(), h[st + 1..bt].trim().to_string())
                } else {
                    (h.to_string(), String::new())
                }
            } else {
                (h.to_string(), String::new())
            };

            i += 1;
            let mut trans = String::new();
            let mut note_parts = Vec::new();
            let mut src = String::new();
            let mut body_plain = Vec::new();
            while i < lines.len() {
                let l = lines[i].trim();
                if l.starts_with('#') {
                    break;
                }
                if l.is_empty() {
                    i += 1;
                    continue;
                }
                if let Some(q) = l.strip_prefix('>') {
                    let ql = q.trim();
                    if ql.starts_with("[!") {
                        i += 1;
                        continue;
                    }
                    if let Some(v) = ql
                        .strip_prefix("**中文释义**：")
                        .or_else(|| ql.strip_prefix("**中文释义**:"))
                        .or_else(|| ql.strip_prefix("**释义**："))
                        .or_else(|| ql.strip_prefix("**Answer**:"))
                        .or_else(|| ql.strip_prefix("**Back**:"))
                    {
                        trans = v.trim().to_string();
                    } else if let Some(v) = ql
                        .strip_prefix("**词典释义**：")
                        .or_else(|| ql.strip_prefix("**个人笔记**："))
                        .or_else(|| ql.strip_prefix("**笔记**："))
                        .or_else(|| ql.strip_prefix("**Note**:"))
                    {
                        if !v.trim().is_empty() {
                            note_parts.push(v.trim().to_string());
                        }
                    } else if let Some(v) = ql
                        .strip_prefix("**来源**：")
                        .or_else(|| ql.strip_prefix("**Source**:"))
                    {
                        src = v.trim().to_string();
                    } else if !ql.is_empty() {
                        body_plain.push(ql.to_string());
                    }
                } else {
                    body_plain.push(l.to_string());
                }
                i += 1;
            }
            if trans.is_empty() && !body_plain.is_empty() {
                trans = body_plain.join("\n");
            }
            if !term.is_empty() && !trans.is_empty() {
                items.push(RawImportItem {
                    deck: String::new(),
                    text: clean_anki_html(&term),
                    translation: clean_anki_html(&trans),
                    phonetic,
                    note: clean_anki_html(&note_parts.join("\n")),
                    tags: Vec::new(),
                    source: if src.is_empty() { "Markdown Import".to_string() } else { src },
                });
            }
            continue;
        }

        // 3. StudyPop Obsidian Sentence Entry (`- **Sentence**` + indented `  - 译文：...`)
        //    or bullet inline (`- **Term**: Meaning` / `- Term :: Meaning`)
        if let Some(bullet) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let b = bullet.trim();
            // Check indented sub-bullets first
            if i + 1 < lines.len()
                && (lines[i + 1].starts_with("  -")
                    || lines[i + 1].starts_with("  *")
                    || lines[i + 1].starts_with("\t-"))
            {
                let text = strip_md_bold(b);
                i += 1;
                let mut trans = String::new();
                let mut note_parts = Vec::new();
                let mut src = String::new();
                while i < lines.len() {
                    let sub = lines[i];
                    if !(sub.starts_with("  ") || sub.starts_with('\t')) {
                        break;
                    }
                    let st = sub.trim().trim_start_matches('-').trim_start_matches('*').trim();
                    if let Some(v) = st
                        .strip_prefix("译文：")
                        .or_else(|| st.strip_prefix("译文:"))
                        .or_else(|| st.strip_prefix("释义："))
                        .or_else(|| st.strip_prefix("Back:"))
                        .or_else(|| st.strip_prefix("A:"))
                    {
                        trans = v.trim().to_string();
                    } else if let Some(v) = st
                        .strip_prefix("笔记：")
                        .or_else(|| st.strip_prefix("笔记:"))
                        .or_else(|| st.strip_prefix("Note:"))
                    {
                        note_parts.push(v.trim().to_string());
                    } else if let Some(v) = st
                        .strip_prefix("来源：")
                        .or_else(|| st.strip_prefix("来源:"))
                        .or_else(|| st.strip_prefix("Source:"))
                    {
                        src = v.trim().to_string();
                    } else if trans.is_empty() && !st.is_empty() {
                        trans = st.to_string();
                    }
                    i += 1;
                }
                if !text.is_empty() && !trans.is_empty() {
                    items.push(RawImportItem {
                        deck: String::new(),
                        text: clean_anki_html(&text),
                        translation: clean_anki_html(&trans),
                        phonetic: String::new(),
                        note: clean_anki_html(&note_parts.join("\n")),
                        tags: Vec::new(),
                        source: if src.is_empty() { "Markdown Import".to_string() } else { src },
                    });
                }
                continue;
            }

            // Inline bullet `Term :: Back` or `**Term**: Back` or `**Term** — Back`
            if let Some((l, r)) = b
                .split_once("::")
                .or_else(|| b.split_once(" — "))
                .or_else(|| b.split_once(" - "))
                .or_else(|| b.split_once("："))
                .or_else(|| if b.starts_with("**") { b.split_once(':') } else { None })
            {
                let front = strip_md_bold(l);
                let back = r.trim();
                if !front.is_empty() && !back.is_empty() {
                    items.push(RawImportItem {
                        deck: String::new(),
                        text: clean_anki_html(&front),
                        translation: clean_anki_html(back),
                        phonetic: String::new(),
                        note: String::new(),
                        tags: Vec::new(),
                        source: "Markdown Import".to_string(),
                    });
                }
            }
            i += 1;
            continue;
        }

        // 4. Q:/A: or 问：/答： pairs
        if let Some(q_val) = trimmed
            .strip_prefix("Q:")
            .or_else(|| trimmed.strip_prefix("Q："))
            .or_else(|| trimmed.strip_prefix("问："))
            .or_else(|| trimmed.strip_prefix("问:"))
        {
            let q_text = q_val.trim().to_string();
            i += 1;
            let mut a_text = String::new();
            while i < lines.len() && lines[i].trim().is_empty() {
                i += 1;
            }
            if i < lines.len() {
                let nt = lines[i].trim();
                if let Some(a_val) = nt
                    .strip_prefix("A:")
                    .or_else(|| nt.strip_prefix("A："))
                    .or_else(|| nt.strip_prefix("答："))
                    .or_else(|| nt.strip_prefix("答:"))
                {
                    a_text = a_val.trim().to_string();
                    i += 1;
                }
            }
            if !q_text.is_empty() && !a_text.is_empty() {
                items.push(RawImportItem {
                    deck: String::new(),
                    text: clean_anki_html(&q_text),
                    translation: clean_anki_html(&a_text),
                    phonetic: String::new(),
                    note: String::new(),
                    tags: Vec::new(),
                    source: "Markdown Import".to_string(),
                });
            }
            continue;
        }

        // 5. Obsidian Spaced Repetition single-line `Front :: Back`
        if !trimmed.starts_with('#') && !trimmed.starts_with('>') {
            if let Some((l, r)) = trimmed.split_once("::") {
                let front = strip_md_bold(l);
                let back = r.trim();
                if !front.is_empty() && !back.is_empty() {
                    items.push(RawImportItem {
                        deck: String::new(),
                        text: clean_anki_html(&front),
                        translation: clean_anki_html(back),
                        phonetic: String::new(),
                        note: String::new(),
                        tags: Vec::new(),
                        source: "Markdown Import".to_string(),
                    });
                }
            }
        }
        i += 1;
    }

    if items.is_empty() {
        return Err("未在 Markdown 文件中识别到卡片（支持 StudyPop 导出格式、Markdown 表格、Q:/A:、Front :: Back 等格式）".to_string());
    }
    commit_imported_items(items, deck_prefix_opt, "Markdown (.md)")
}
