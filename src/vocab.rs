#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_DECK: &str = "默认卡片组";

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
    if sel.is_empty() || sel == "ALL" {
        return true;
    }
    let cd = normalize_deck(card_deck);
    let sn = normalize_deck(sel);
    cd == sn || cd.starts_with(&format!("{}::", sn))
}

/// True when `card_deck` matches ANY deck in `selected_decks` (empty slice = ALL decks).
pub fn deck_matches_any(card_deck: &str, selected_decks: &[String]) -> bool {
    if selected_decks.is_empty() {
        return true;
    }
    selected_decks.iter().any(|sel| deck_matches(card_deck, sel))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VocabCard {
    pub id: String,
    pub kind: String, // "word" | "sentence"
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
    if secs < 3600 {
        format!("{} 分钟", (secs / 60).max(1))
    } else if secs < 86400 {
        format!("{} 小时", (secs / 3600).max(1))
    } else {
        let days = (secs as f64 / 86400.0).round() as i64;
        if days < 30 {
            format!("{} 天", days)
        } else if days < 365 {
            format!("{:.1} 个月", days as f64 / 30.0)
        } else {
            format!("{:.1} 年", days as f64 / 365.0)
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
