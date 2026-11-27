#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_DECK: &str = "默认卡片组";
pub const NONE_DECK: &str = "__NONE__";

fn default_deck_string() -> String {
    DEFAULT_DECK.to_string()
}

/// Normalize Anki-style nested deck path (e.g. " 英语 :: Unit 1 " -> "英语::Unit 1").
pub fn normalize_deck(raw: &str) -> String {
    let cleaned = raw.replace("：：", "::").replace('/', "::");
    let parts: Vec<&str> = cleaned
        .split("::")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        DEFAULT_DECK.to_string()
    } else {
        parts.join("::")
    }
}

/// True when `card_deck` belongs to `selected` (either exact match or nested sub-deck `selected::...`).
pub fn deck_matches(card_deck: &str, selected: &str) -> bool {
    let sel = selected.trim();
    if sel == NONE_DECK || sel == "NONE" {
        return false;
    }
    if sel.is_empty() || sel == "ALL" {
        return true;
    }
    let cd = normalize_deck(card_deck);
    let sn = normalize_deck(sel);
    cd == sn || cd.starts_with(&format!("{}::", sn))
}

/// True when `card_deck` matches ANY deck in `selected_decks` (empty slice = ALL decks; NONE_DECK = none).
pub fn deck_matches_any(card_deck: &str, selected_decks: &[String]) -> bool {
    if selected_decks.is_empty() {
        return true;
    }
    if selected_decks.iter().any(|s| s == NONE_DECK || s == "NONE") {
        return false;
    }
    selected_decks.iter().any(|sel| deck_matches(card_deck, sel))
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OcclusionBox {
    pub id: String,
    pub x: f64,     // 0.0..1.0 normalized left
    pub y: f64,     // 0.0..1.0 normalized top
    pub w: f64,     // 0.0..1.0 normalized width
    pub h: f64,     // 0.0..1.0 normalized height
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MatchPair {
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VocabCard {
    pub id: String,
    pub kind: String, // "word" | "sentence" | "basic" | "reverse" | "cloze" | "image_card" | "image_occlusion" | "typing" | "true_false" | "error_book" | "mcq" | "multi_mcq" | "math" | "audio" | "video" | "ordering" | "matching" | "code" | "scenario"
    #[serde(default = "default_deck_string")]
    pub deck: String, // Nested deck path e.g. "默认卡片组" or "英语::Unit 1"
    pub text: String,
    pub translation: String,
    pub phonetic: String,
    pub pos_def: String,
    pub note: String,
    pub source: String,
    pub tags: Vec<String>,
    pub created_at: i64,
    // Spaced Repetition (Anki SM-2 enhanced)
    pub due_at: i64,
    pub interval_days: f64,
    pub ease_factor: f64,
    pub reps: u32,
    pub lapses: u32,
    pub state: String, // "new" | "learning" | "review" | "mastered"
    pub last_reviewed_at: i64,
    // v3.0 Phase 1 & 2 Rich Multi-Type Media & Interactive Fields (100% backward-compatible)
    pub front_image: String,
    pub back_image: String,
    pub occlusions: Vec<OcclusionBox>,
    pub cloze_index: usize,
    #[serde(default = "default_true")]
    pub mandala_auto_outline: bool,
    pub mandala_glance_sec: u32,
    pub tf_answer: Option<bool>,
    pub expected_input: String,
    pub error_reason: String,
    pub window_hint: String, // "" | "auto" | "compact" | "wide" | "center"
    // Phase 2 fields
    pub options: Vec<String>,
    pub correct_indices: Vec<usize>,
    pub order_items: Vec<String>,
    pub match_pairs: Vec<MatchPair>,
    pub code_lang: String,
    pub code_snippet: String,
    pub code_answer: String,
    pub audio_file: String,
    pub video_file: String,
    pub scenario_context: String,
}

impl Default for VocabCard {
    fn default() -> Self {
        let now = now_unix();
        Self {
            id: format!("{}-{}", now, 0),
            kind: "word".to_string(),
            deck: DEFAULT_DECK.to_string(),
            text: String::new(),
            translation: String::new(),
            phonetic: String::new(),
            pos_def: String::new(),
            note: String::new(),
            source: String::new(),
            tags: Vec::new(),
            created_at: now,
            due_at: now,
            interval_days: 0.0,
            ease_factor: 2.5,
            reps: 0,
            lapses: 0,
            state: "new".to_string(),
            last_reviewed_at: 0,
            front_image: String::new(),
            back_image: String::new(),
            occlusions: Vec::new(),
            cloze_index: 0,
            mandala_auto_outline: false,
            mandala_glance_sec: 0,
            tf_answer: None,
            expected_input: String::new(),
            error_reason: String::new(),
            window_hint: String::new(),
            options: Vec::new(),
            correct_indices: Vec::new(),
            order_items: Vec::new(),
            match_pairs: Vec::new(),
            code_lang: String::new(),
            code_snippet: String::new(),
            code_answer: String::new(),
            audio_file: String::new(),
            video_file: String::new(),
            scenario_context: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VocabStore {
    pub version: u32,
    pub decks: Vec<String>,
    pub cards: Vec<VocabCard>,
    pub daily_reviews: BTreeMap<String, u32>, // "YYYY-MM-DD" -> count
}

/// Collect all decks (including implicit parent decks of nested `A::B` paths), `DEFAULT_DECK` first.
pub fn list_all_decks(store: &VocabStore) -> Vec<String> {
    let mut set = BTreeSet::new();
    let mut insert_with_parents = |raw: &str| {
        let norm = normalize_deck(raw);
        let parts: Vec<&str> = norm.split("::").collect();
        for i in 1..=parts.len() {
            set.insert(parts[..i].join("::"));
        }
    };
    insert_with_parents(DEFAULT_DECK);
    for d in &store.decks {
        insert_with_parents(d);
    }
    for c in &store.cards {
        insert_with_parents(&c.deck);
    }
    let mut out = vec![DEFAULT_DECK.to_string()];
    for d in set {
        if d != DEFAULT_DECK {
            out.push(d);
        }
    }
    out
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Convert local Unix timestamp (UTC+8 friendly fallback via chrono-free Howard Hinnant civil date)
pub fn unix_to_ymd(ts: i64) -> String {
    // Shift by +8h for local China timezone display (or approximate local day)
    let days = (ts + 8 * 3600).div_euclid(86400);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", year, m, d)
}

pub fn vocab_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vocab.json")
}

pub fn load_store() -> VocabStore {
    let path = vocab_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut store) = serde_json::from_str::<VocabStore>(&raw) {
            for c in &mut store.cards {
                if c.deck.trim().is_empty() {
                    c.deck = DEFAULT_DECK.to_string();
                } else {
                    c.deck = normalize_deck(&c.deck);
                }
            }
            return store;
        }
    }
    VocabStore {
        version: 2,
        decks: vec![DEFAULT_DECK.to_string()],
        cards: Vec::new(),
        daily_reviews: BTreeMap::new(),
    }
}

pub fn save_store(store: &VocabStore) -> Result<(), String> {
    let path = vocab_path();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    // On Windows rename over existing file may need remove first
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Add or update a card in the default deck.
pub fn upsert_card(
    kind: &str,
    text: &str,
    translation: &str,
    phonetic: &str,
    pos_def: &str,
    note: &str,
    source: &str,
) -> Result<(VocabCard, bool), String> {
    upsert_card_in_deck(kind, text, translation, phonetic, pos_def, note, source, DEFAULT_DECK)
}

/// Add or update a card in a specific nested deck (deduplicated by deck + kind + case-insensitive text).
/// Returns `(card, is_new)`.
pub fn upsert_card_in_deck(
    kind: &str,
    text: &str,
    translation: &str,
    phonetic: &str,
    pos_def: &str,
    note: &str,
    source: &str,
    deck: &str,
) -> Result<(VocabCard, bool), String> {
    let clean_text = text.trim();
    if clean_text.is_empty() {
        return Err("内容不能为空".to_string());
    }
    let clean_deck = normalize_deck(deck);
    let mut store = load_store();
    if !store.decks.iter().any(|d| normalize_deck(d) == clean_deck) {
        store.decks.push(clean_deck.clone());
    }

    let lower = clean_text.to_lowercase();
    if let Some(existing) = store
        .cards
        .iter_mut()
        .find(|c| normalize_deck(&c.deck) == clean_deck && c.kind == kind && c.text.to_lowercase() == lower)
    {
        if !translation.trim().is_empty() {
            existing.translation = translation.trim().to_string();
        }
        if !phonetic.trim().is_empty() {
            existing.phonetic = phonetic.trim().to_string();
        }
        if !pos_def.trim().is_empty() {
            existing.pos_def = pos_def.trim().to_string();
        }
        if !note.trim().is_empty() {
            existing.note = note.trim().to_string();
        }
        if !source.trim().is_empty() && existing.source.is_empty() {
            existing.source = source.trim().to_string();
        }
        let cloned = existing.clone();
        save_store(&store)?;
        return Ok((cloned, false));
    }

    let now = now_unix();
    let id = format!("{}-{}", now, store.cards.len() + 1);
    let card = VocabCard {
        id,
        kind: if kind == "sentence" {
            "sentence".to_string()
        } else {
            "word".to_string()
        },
        deck: clean_deck,
        text: clean_text.to_string(),
        translation: translation.trim().to_string(),
        phonetic: phonetic.trim().to_string(),
        pos_def: pos_def.trim().to_string(),
        note: note.trim().to_string(),
        source: source.trim().to_string(),
        tags: Vec::new(),
        created_at: now,
        due_at: now,
        interval_days: 0.0,
        ease_factor: 2.5,
        reps: 0,
        lapses: 0,
        state: "new".to_string(),
        last_reviewed_at: 0,
        ..Default::default()
    };
    store.cards.insert(0, card.clone());
    save_store(&store)?;
    Ok((card, true))
}

pub fn create_deck(name: &str) -> Result<String, String> {
    let norm = normalize_deck(name);
    let mut store = load_store();
    if !store.decks.iter().any(|d| normalize_deck(d) == norm) {
        store.decks.push(norm.clone());
    }
    save_store(&store)?;
    Ok(norm)
}

pub fn rename_deck(old_name: &str, new_name: &str) -> Result<String, String> {
    let old_n = normalize_deck(old_name);
    let new_n = normalize_deck(new_name);
    if old_n == DEFAULT_DECK {
        return Err("默认卡片组不可重命名".to_string());
    }
    if old_n == new_n {
        return Ok(new_n);
    }
    let prefix = format!("{}::", old_n);
    let replace_path = |p: &str| -> String {
        let pn = normalize_deck(p);
        if pn == old_n {
            new_n.clone()
        } else if let Some(rest) = pn.strip_prefix(&prefix) {
            format!("{}::{}", new_n, rest)
        } else {
            pn
        }
    };
    let mut store = load_store();
    for c in &mut store.cards {
        c.deck = replace_path(&c.deck);
    }
    let mut new_decks = Vec::new();
    for d in &store.decks {
        let mapped = replace_path(d);
        if !new_decks.contains(&mapped) {
            new_decks.push(mapped);
        }
    }
    if !new_decks.contains(&new_n) {
        new_decks.push(new_n.clone());
    }
    store.decks = new_decks;
    save_store(&store)?;
    Ok(new_n)
}

pub fn delete_deck(name: &str, delete_cards: bool) -> Result<(), String> {
    let target = normalize_deck(name);
    if target == DEFAULT_DECK {
        return Err("默认卡片组不可删除".to_string());
    }
    let mut store = load_store();
    if delete_cards {
        store.cards.retain(|c| !deck_matches(&c.deck, &target));
    } else {
        for c in &mut store.cards {
            if deck_matches(&c.deck, &target) {
                c.deck = DEFAULT_DECK.to_string();
            }
        }
    }
    store.decks.retain(|d| !deck_matches(d, &target));
    save_store(&store)?;
    Ok(())
}

/// Compute next interval in seconds for rating 1..=4 without mutating card.
pub fn compute_next_schedule(card: &VocabCard, rating: u8) -> (i64, f64, f64, u32, u32, String) {
    let mut ef = if card.ease_factor < 1.3 {
        2.5
    } else {
        card.ease_factor
    };
    let mut reps = card.reps;
    let mut lapses = card.lapses;
    let cur = card.interval_days;

    match rating {
        1 => {
            // Again (Forgot) -> review again in 10 minutes
            lapses += 1;
            reps = 0;
            ef = (ef - 0.20).max(1.3);
            (600, 0.0, ef, reps, lapses, "learning".to_string())
        }
        2 => {
            // Hard
            ef = (ef - 0.15).max(1.3);
            let next_days = if reps == 0 || cur < 1.0 {
                0.5 // 12 hours
            } else {
                (cur * 1.2).max(1.0).round()
            };
            let secs = (next_days * 86400.0).round() as i64;
            let state = if next_days >= 21.0 {
                "mastered"
            } else if next_days >= 1.0 {
                "review"
            } else {
                "learning"
            };
            (secs, next_days, ef, reps.max(1), lapses, state.to_string())
        }
        4 => {
            // Easy
            reps += 1;
            ef = (ef + 0.15).min(3.2);
            let next_days = if reps == 1 {
                4.0
            } else if reps == 2 {
                10.0
            } else {
                (cur.max(1.0) * ef * 1.3).round().max(cur + 2.0)
            };
            let secs = (next_days * 86400.0).round() as i64;
            let state = if next_days >= 21.0 {
                "mastered"
            } else {
                "review"
            };
            (secs, next_days, ef, reps, lapses, state.to_string())
        }
        _ => {
            // 3 = Good
            reps += 1;
            let next_days = if reps == 1 {
                1.0
            } else if reps == 2 {
                6.0
            } else {
                (cur.max(1.0) * ef).round().max(cur + 1.0)
            };
            let secs = (next_days * 86400.0).round() as i64;
            let state = if next_days >= 21.0 {
                "mastered"
            } else {
                "review"
            };
            (secs, next_days, ef, reps, lapses, state.to_string())
        }
    }
}

pub fn format_duration_zh(secs: i64) -> String {
    format_duration_lang(secs, "zh")
}

pub fn format_duration_lang(secs: i64, lang: &str) -> String {
    let (u_min, u_hr, u_day, u_mo, u_yr) = match lang {
        "zh" => (" 分钟", " 小时", " 天", " 个月", " 年"),
        "ja" => (" 分", " 時間", " 日", " ヶ月", " 年"),
        "de" => (" Min.", " Std.", " T.", " Mon.", " J."),
        "fr" => (" min", " h", " j", " mois", " an"),
        "es" => (" min", " h", " d", " m", " a"),
        "fi" => (" min", " t", " pv", " kk", " v"),
        "sv" => (" min", " tim", " d", " mån", " år"),
        _ => (" min", " hr", " d", " mo", " yr"),
    };
    if secs < 3600 {
        format!("{}{}", (secs / 60).max(1), u_min)
    } else if secs < 86400 {
        format!("{}{}", (secs / 3600).max(1), u_hr)
    } else {
        let days = (secs as f64 / 86400.0).round() as i64;
        if days < 30 {
            format!("{}{}", days, u_day)
        } else if days < 365 {
            format!("{:.1}{}", days as f64 / 30.0, u_mo)
        } else {
            format!("{:.1}{}", days as f64 / 365.0, u_yr)
        }
    }
}

pub fn apply_review(card_id: &str, rating: u8) -> Result<VocabCard, String> {
    let mut store = load_store();
    let now = now_unix();
    let card = store
        .cards
        .iter_mut()
        .find(|c| c.id == card_id)
        .ok_or_else(|| "找不到该卡片".to_string())?;

    let (delta_secs, next_days, ef, reps, lapses, state) = compute_next_schedule(card, rating);
    card.due_at = now + delta_secs;
    card.interval_days = next_days;
    card.ease_factor = ef;
    card.reps = reps;
    card.lapses = lapses;
    card.state = state;
    card.last_reviewed_at = now;
    let updated = card.clone();

    let today = unix_to_ymd(now);
    *store.daily_reviews.entry(today).or_insert(0) += 1;
    save_store(&store)?;
    Ok(updated)
}

/// Record an extra practice review during smart-cycle rotation without distorting long-term SRS intervals.
pub fn record_practice_review(card_id: &str) -> Result<(), String> {
    let mut store = load_store();
    let now = now_unix();
    if let Some(card) = store.cards.iter_mut().find(|c| c.id == card_id) {
        card.last_reviewed_at = now;
    }
    let today = unix_to_ymd(now);
    *store.daily_reviews.entry(today).or_insert(0) += 1;
    save_store(&store)?;
    Ok(())
}

pub fn count_due_cards() -> usize {
    count_due_cards_in_deck("ALL")
}

pub fn count_due_cards_in_deck(deck_filter: &str) -> usize {
    let store = load_store();
    let now = now_unix();
    store
        .cards
        .iter()
        .filter(|c| c.due_at <= now && deck_matches(&c.deck, deck_filter))
        .count()
}

pub fn count_due_cards_in_decks(selected_decks: &[String]) -> usize {
    let store = load_store();
    let now = now_unix();
    store
        .cards
        .iter()
        .filter(|c| c.due_at <= now && deck_matches_any(&c.deck, selected_decks))
        .count()
}

pub fn export_obsidian_markdown(store: &VocabStore) -> String {
    let mut md = String::new();
    md.push_str("# StudyPop 单词与句子本\n\n");
    md.push_str(&format!(
        "> 导出日期：{} · 共 {} 条记录\n\n",
        unix_to_ymd(now_unix()),
        store.cards.len()
    ));

    let words: Vec<&VocabCard> = store.cards.iter().filter(|c| c.kind == "word").collect();
    let sentences: Vec<&VocabCard> = store.cards.iter().filter(|c| c.kind == "sentence").collect();

    if !words.is_empty() {
        md.push_str("## 单词本\n\n");
        for c in words {
            let ph = if c.phonetic.is_empty() {
                String::new()
            } else {
                format!(" `{}`", c.phonetic)
            };
            md.push_str(&format!("### {}{}\n", c.text, ph));
            md.push_str("> [!note]- 点击展开释义\n");
            md.push_str(&format!("> **中文释义**：{}\n", c.translation));
            if !c.pos_def.is_empty() {
                md.push_str(&format!("> **词典释义**：{}\n", c.pos_def));
            }
            if !c.note.is_empty() {
                md.push_str(&format!("> **个人笔记**：{}\n", c.note));
            }
            if !c.source.is_empty() {
                md.push_str(&format!("> **来源**：{}\n", c.source));
            }
            md.push('\n');
        }
    }

    if !sentences.is_empty() {
        md.push_str("## 句子本\n\n");
        for c in sentences {
            md.push_str(&format!("- **{}**\n", c.text));
            md.push_str(&format!("  - 译文：{}\n", c.translation));
            if !c.note.is_empty() {
                md.push_str(&format!("  - 笔记：{}\n", c.note));
            }
            if !c.source.is_empty() {
                md.push_str(&format!("  - 来源：{}\n", c.source));
            }
            md.push('\n');
        }
    }
    md
}

pub fn export_anki_csv(store: &VocabStore) -> String {
    let mut out = String::from("\u{FEFF}Deck,Front,Back,Tags\n");
    let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\"").replace('\r', "").replace('\n', "<br>"));
    for c in &store.cards {
        let front = if c.phonetic.is_empty() {
            c.text.clone()
        } else {
            format!("{} {}", c.text, c.phonetic)
        };
        let mut back = c.translation.clone();
        if !c.pos_def.is_empty() {
            back.push_str(&format!("<br>{}", c.pos_def));
        }
        if !c.note.is_empty() {
            back.push_str(&format!("<br>笔记: {}", c.note));
        }
        let mut tags = vec![c.kind.clone()];
        tags.extend(c.tags.clone());
        out.push_str(&format!(
            "{},{},{},{}\n",
            esc(&c.deck),
            esc(&front),
            esc(&back),
            esc(&tags.join(" "))
        ));
    }
    out
}

pub fn guess_card_kind(text: &str) -> &'static str {
    let t = text.trim();
    let word_count = t.split_whitespace().count();
    let has_sent_punct = t.ends_with('.') || t.ends_with('?') || t.ends_with('!') || t.contains('\n');
    if word_count <= 3 && t.chars().count() <= 38 && !has_sent_punct {
        "word"
    } else {
        "sentence"
    }
}

// ---------------------------------------------------------------------------
// v3.0 Local Media Storage (`media/` directory) + Rich Multi-Type Card Engine
// ---------------------------------------------------------------------------

pub fn media_dir() -> PathBuf {
    let d = crate::config::app_dir().join("media");
    let _ = fs::create_dir_all(&d);
    d
}

fn sanitize_media_ext(ext: &str) -> &'static str {
    match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        "gif" => "gif",
        "svg" => "svg",
        "bmp" => "bmp",
        "mp3" => "mp3",
        "wav" => "wav",
        "ogg" => "ogg",
        "m4a" => "m4a",
        "weba" => "weba",
        "mp4" => "mp4",
        "webm" => "webm",
        "ogv" => "ogv",
        _ => "png",
    }
}

pub fn media_content_type(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "weba" => "audio/webm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        _ => "application/octet-stream",
    }
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for (i, &b) in bytes.iter().enumerate() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= (b as u64).wrapping_add(i as u64);
        h2 = h2.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}{:08x}", h1, (h2 & 0xFFFF_FFFF) as u32)
}

pub fn save_media_bytes(ext: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("媒体文件为空".to_string());
    }
    if bytes.len() > 55 * 1024 * 1024 {
        return Err("单个媒体文件不能超过 55 MB".to_string());
    }
    let clean_ext = sanitize_media_ext(ext);
    let fname = format!("m_{}.{}", fnv1a_hex(bytes), clean_ext);
    let path = media_dir().join(&fname);
    if !path.exists() {
        fs::write(&path, bytes).map_err(|e| format!("保存媒体文件失败: {}", e))?;
    }
    Ok(fname)
}

fn decode_base64_pure(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for &b in input.as_bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return Err("无效的 Base64 编码".to_string()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Save a browser `data:<mime>;base64,...` data URL into local `media/` and return filename.
pub fn save_media_data_url(data_url: &str) -> Result<String, String> {
    let trimmed = data_url.trim();
    let Some(comma) = trimmed.find(',') else {
        return Err("无效的数据格式".to_string());
    };
    let header = trimmed[..comma].to_ascii_lowercase();
    let payload = &trimmed[comma + 1..];
    let ext = if header.contains("image/jpeg") || header.contains("image/jpg") {
        "jpg"
    } else if header.contains("image/webp") {
        "webp"
    } else if header.contains("image/gif") {
        "gif"
    } else if header.contains("image/svg") {
        "svg"
    } else if header.contains("image/bmp") {
        "bmp"
    } else if header.contains("audio/mpeg") || header.contains("audio/mp3") {
        "mp3"
    } else if header.contains("audio/wav") || header.contains("audio/x-wav") {
        "wav"
    } else if header.contains("audio/ogg") {
        "ogg"
    } else if header.contains("audio/mp4") || header.contains("audio/m4a") || header.contains("audio/x-m4a") {
        "m4a"
    } else if header.contains("audio/webm") {
        "weba"
    } else if header.contains("video/mp4") {
        "mp4"
    } else if header.contains("video/webm") {
        "webm"
    } else if header.contains("video/ogg") {
        "ogv"
    } else {
        "png"
    };
    let bytes = decode_base64_pure(payload)?;
    save_media_bytes(ext, &bytes)
}

pub fn read_media_file(name: &str) -> Option<(&'static str, Vec<u8>)> {
    let clean = name.trim();
    if clean.is_empty()
        || clean.contains('/')
        || clean.contains('\\')
        || clean.contains("..")
    {
        return None;
    }
    let path = media_dir().join(clean);
    let data = fs::read(&path).ok()?;
    Some((media_content_type(clean), data))
}

/// Parse distinct Cloze indices from Anki-style syntax `{{c1::answer}}` / `{{c2::ans::hint}}`.
pub fn parse_cloze_indices(text: &str) -> Vec<usize> {
    let mut set = BTreeSet::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 5 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' && (bytes[i + 2] == b'c' || bytes[i + 2] == b'C') {
            let mut j = i + 3;
            let mut num: usize = 0;
            let mut has_digit = false;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                has_digit = true;
                num = num.saturating_mul(10).saturating_add((bytes[j] - b'0') as usize);
                j += 1;
            }
            if has_digit && num > 0 && j + 1 < bytes.len() && bytes[j] == b':' && bytes[j + 1] == b':' {
                set.insert(num);
                i = j + 2;
                continue;
            }
        }
        i += 1;
    }
    set.into_iter().collect()
}

/// True if this card contains visual/rich/interactive content that benefits from a wider popup window.
pub fn card_prefers_wide(c: &VocabCard) -> bool {
    if c.window_hint == "compact" {
        return false;
    }
    if c.window_hint == "wide" || c.window_hint == "center" {
        return true;
    }
    !c.front_image.is_empty()
        || !c.back_image.is_empty()
        || !c.occlusions.is_empty()
        || !c.video_file.is_empty()
        || !c.code_snippet.is_empty()
        || matches!(
            c.kind.as_str(),
            "mandala"
                | "image_card"
                | "image_occlusion"
                | "error_book"
                | "video"
                | "code"
                | "matching"
                | "ordering"
                | "mcq"
                | "multi_mcq"
                | "math"
                | "scenario"
        )
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct RichCardPayload {
    pub id: String,
    pub kind: String,
    pub deck: String,
    pub text: String,
    pub translation: String,
    pub phonetic: String,
    pub pos_def: String,
    pub note: String,
    pub source: String,
    pub front_image: String,
    pub back_image: String,
    pub occlusions: Vec<OcclusionBox>,
    pub cloze_index: usize,
    pub bidirectional: bool,
    pub mandala_auto_outline: bool,
    pub mandala_glance_sec: u32,
    pub tf_answer: Option<bool>,
    pub expected_input: String,
    pub error_reason: String,
    pub window_hint: String,
    // Phase 2 fields
    pub options: Vec<String>,
    pub correct_indices: Vec<usize>,
    pub order_items: Vec<String>,
    pub match_pairs: Vec<MatchPair>,
    pub code_lang: String,
    pub code_snippet: String,
    pub code_answer: String,
    pub audio_file: String,
    pub video_file: String,
    pub scenario_context: String,
}

/// Create or update a v3.0 rich card (supports reverse auto-pairing, multi-cloze splitting, and all Phase 1 & 2 types).
pub fn save_rich_card(req: RichCardPayload) -> Result<Vec<VocabCard>, String> {
    let kind = if req.kind.trim().is_empty() {
        "word".to_string()
    } else if req.kind.trim() == "mandala" {
        "image_card".to_string()
    } else {
        req.kind.trim().to_string()
    };
    let clean_deck = normalize_deck(&req.deck);
    let has_content = !req.text.trim().is_empty()
        || !req.front_image.trim().is_empty()
        || !req.back_image.trim().is_empty()
        || !req.audio_file.trim().is_empty()
        || !req.video_file.trim().is_empty()
        || !req.code_snippet.trim().is_empty()
        || !req.order_items.is_empty()
        || !req.match_pairs.is_empty()
        || !req.scenario_context.trim().is_empty();
    if !has_content {
        return Err("请填写卡片内容或上传媒体文件".to_string());
    }

    let mut store = load_store();
    if !store.decks.iter().any(|d| normalize_deck(d) == clean_deck) {
        store.decks.push(clean_deck.clone());
    }

    let clean_opts: Vec<String> = req
        .options
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let clean_order: Vec<String> = req
        .order_items
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let clean_pairs: Vec<MatchPair> = req
        .match_pairs
        .into_iter()
        .filter(|p| !p.left.trim().is_empty() && !p.right.trim().is_empty())
        .map(|p| MatchPair {
            left: p.left.trim().to_string(),
            right: p.right.trim().to_string(),
        })
        .collect();

    // Update existing card by ID
    if !req.id.trim().is_empty() {
        if let Some(c) = store.cards.iter_mut().find(|x| x.id == req.id) {
            c.kind = kind;
            c.deck = clean_deck;
            c.text = req.text.trim().to_string();
            c.translation = req.translation.trim().to_string();
            c.phonetic = req.phonetic.trim().to_string();
            c.pos_def = req.pos_def.trim().to_string();
            c.note = req.note.trim().to_string();
            c.source = req.source.trim().to_string();
            c.front_image = req.front_image.trim().to_string();
            c.back_image = req.back_image.trim().to_string();
            c.occlusions = req.occlusions;
            c.cloze_index = req.cloze_index;
            c.mandala_auto_outline = false;
            c.mandala_glance_sec = req.mandala_glance_sec;
            c.tf_answer = req.tf_answer;
            c.expected_input = req.expected_input.trim().to_string();
            c.error_reason = req.error_reason.trim().to_string();
            c.window_hint = req.window_hint.trim().to_string();
            c.options = clean_opts;
            c.correct_indices = req.correct_indices;
            c.order_items = clean_order;
            c.match_pairs = clean_pairs;
            c.code_lang = req.code_lang.trim().to_string();
            c.code_snippet = req.code_snippet;
            c.code_answer = req.code_answer;
            c.audio_file = req.audio_file.trim().to_string();
            c.video_file = req.video_file.trim().to_string();
            c.scenario_context = req.scenario_context.trim().to_string();
            let updated = c.clone();
            save_store(&store)?;
            return Ok(vec![updated]);
        }
        return Err("找不到要更新的卡片".to_string());
    }

    let now = now_unix();
    let base_seq = store.cards.len() + 1;
    let mut created = Vec::new();

    if kind == "cloze" {
        let mut indices = parse_cloze_indices(&req.text);
        if indices.is_empty() {
            indices.push(1);
        }
        for (offset, cidx) in indices.into_iter().enumerate() {
            let card = VocabCard {
                id: format!("{}-{}-c{}", now, base_seq + offset, cidx),
                kind: "cloze".to_string(),
                deck: clean_deck.clone(),
                text: req.text.trim().to_string(),
                translation: req.translation.trim().to_string(),
                note: req.note.trim().to_string(),
                source: req.source.trim().to_string(),
                front_image: req.front_image.trim().to_string(),
                back_image: req.back_image.trim().to_string(),
                cloze_index: cidx,
                window_hint: req.window_hint.trim().to_string(),
                created_at: now,
                due_at: now,
                ..Default::default()
            };
            created.push(card);
        }
    } else if kind == "reverse" || req.bidirectional {
        let c1 = VocabCard {
            id: format!("{}-{}-f", now, base_seq),
            kind: "reverse".to_string(),
            deck: clean_deck.clone(),
            text: req.text.trim().to_string(),
            translation: req.translation.trim().to_string(),
            phonetic: req.phonetic.trim().to_string(),
            note: req.note.trim().to_string(),
            source: req.source.trim().to_string(),
            front_image: req.front_image.trim().to_string(),
            back_image: req.back_image.trim().to_string(),
            window_hint: req.window_hint.trim().to_string(),
            created_at: now,
            due_at: now,
            ..Default::default()
        };
        created.push(c1);
        if !req.translation.trim().is_empty() && !req.text.trim().is_empty() {
            let c2 = VocabCard {
                id: format!("{}-{}-r", now, base_seq + 1),
                kind: "reverse".to_string(),
                deck: clean_deck.clone(),
                text: req.translation.trim().to_string(),
                translation: req.text.trim().to_string(),
                phonetic: req.phonetic.trim().to_string(),
                note: req.note.trim().to_string(),
                source: req.source.trim().to_string(),
                front_image: req.back_image.trim().to_string(),
                back_image: req.front_image.trim().to_string(),
                window_hint: req.window_hint.trim().to_string(),
                created_at: now,
                due_at: now,
                ..Default::default()
            };
            created.push(c2);
        }
    } else {
        let card = VocabCard {
            id: format!("{}-{}", now, base_seq),
            kind,
            deck: clean_deck,
            text: req.text.trim().to_string(),
            translation: req.translation.trim().to_string(),
            phonetic: req.phonetic.trim().to_string(),
            pos_def: req.pos_def.trim().to_string(),
            note: req.note.trim().to_string(),
            source: req.source.trim().to_string(),
            front_image: req.front_image.trim().to_string(),
            back_image: req.back_image.trim().to_string(),
            occlusions: req.occlusions,
            cloze_index: req.cloze_index,
            mandala_auto_outline: false,
            mandala_glance_sec: req.mandala_glance_sec,
            tf_answer: req.tf_answer,
            expected_input: req.expected_input.trim().to_string(),
            error_reason: req.error_reason.trim().to_string(),
            window_hint: req.window_hint.trim().to_string(),
            options: clean_opts,
            correct_indices: req.correct_indices,
            order_items: clean_order,
            match_pairs: clean_pairs,
            code_lang: req.code_lang.trim().to_string(),
            code_snippet: req.code_snippet,
            code_answer: req.code_answer,
            audio_file: req.audio_file.trim().to_string(),
            video_file: req.video_file.trim().to_string(),
            scenario_context: req.scenario_context.trim().to_string(),
            created_at: now,
            due_at: now,
            ..Default::default()
        };
        created.push(card);
    }

    for card in created.iter().rev() {
        store.cards.insert(0, card.clone());
    }
    save_store(&store)?;
    Ok(created)
}
