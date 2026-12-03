//! Native macOS offline multi-language spellchecker backed by AppKit `NSSpellChecker`.
//! Exposes the same interface as `win_spell.rs` so `translator.rs` works identically across OSes.

#![allow(dead_code)]

use crate::grammar::{FixResult, GrammarChange};
use crate::macos_native;
use serde::Deserialize;
use std::time::Instant;

pub const COMMON_LANG_CODES: &[&str] = &[
    "en", "fi", "sv", "de", "no", "da", "fr", "es", "it", "pt", "nl", "zh-Hans", "ja", "ko", "pl",
    "ru", "uk", "cs", "tr", "ar", "vi", "th",
];

#[derive(Debug, Deserialize)]
struct MacSpellHit {
    byte_start: usize,
    byte_len: usize,
    word: String,
    guess: String,
}

pub fn list_supported_languages() -> Vec<String> {
    let mut langs = macos_native::available_spell_langs();
    if langs.is_empty() {
        langs.push("en".to_string());
    }
    langs
}

pub fn resolve_installed_tag(code: &str) -> Option<String> {
    let available = list_supported_languages();
    let norm = code.trim().to_ascii_lowercase().replace('_', "-");
    let target_prefixes: Vec<&str> = match norm.as_str() {
        "no" | "nb" => vec!["nb", "no"],
        "zh-hans" | "zh-cn" | "zh" => vec!["zh-hans", "zh_cn", "zh"],
        other => vec![other],
    };

    for pref in &target_prefixes {
        if let Some(found) = available.iter().find(|l| {
            let ll = l.to_ascii_lowercase().replace('_', "-");
            ll == *pref || ll.starts_with(&format!("{}-", pref))
        }) {
            return Some(found.clone());
        }
    }
    None
}

pub fn check_with_windows_spellchecker(text: &str, lang_tag: &str) -> Result<FixResult, String> {
    let start = Instant::now();
    let json_raw = macos_native::check_spelling_json(text, lang_tag);
    let hits: Vec<MacSpellHit> = serde_json::from_str(&json_raw).unwrap_or_default();

    if hits.is_empty() {
        return Ok(FixResult {
            original: text.to_string(),
            fixed: text.to_string(),
            changed: false,
            changes: Vec::new(),
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        });
    }

    let mut fixed = text.to_string();
    let mut changes = Vec::new();

    // Apply replacements from right to left so UTF-8 byte offsets stay exact
    let mut sorted = hits;
    sorted.sort_by(|a, b| b.byte_start.cmp(&a.byte_start));
    for h in sorted {
        let end = h.byte_start.saturating_add(h.byte_len);
        if end <= fixed.len() && fixed.is_char_boundary(h.byte_start) && fixed.is_char_boundary(end)
        {
            fixed.replace_range(h.byte_start..end, &h.guess);
            changes.push(GrammarChange {
                from: h.word,
                to: h.guess,
                kind: "Spelling".to_string(),
                message: format!("macOS NSSpellChecker ({})", lang_tag),
            });
        }
    }
    changes.reverse();

    let changed = fixed != text && !changes.is_empty();
    Ok(FixResult {
        original: text.to_string(),
        fixed,
        changed,
        changes,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

pub fn lang_display_zh(code: &str) -> &'static str {
    match code {
        "en" => "英语 (English)",
        "fi" => "芬兰语 (Suomi)",
        "sv" => "瑞典语 (Svenska)",
        "de" => "德语 (Deutsch)",
        "no" | "nb" => "挪威语 (Norsk)",
        "da" => "丹麦语 (Dansk)",
        "fr" => "法语 (Français)",
        "es" => "西班牙语 (Español)",
        "it" => "意大利语 (Italiano)",
        "pt" => "葡萄牙语 (Português)",
        "nl" => "荷兰语 (Nederlands)",
        "zh-Hans" => "简体中文",
        "ja" => "日语 (日本語)",
        "ko" => "韩语 (한국어)",
        "pl" => "波兰语 (Polski)",
        "ru" => "俄语 (Русский)",
        "uk" => "乌克兰语 (Українська)",
        "cs" => "捷克语 (Čeština)",
        "tr" => "土耳其语 (Türkçe)",
        "ar" => "阿拉伯语 (العربية)",
        "vi" => "越南语 (Tiếng Việt)",
        "th" => "泰语 (ไทย)",
        _ => "其他语言",
    }
}

pub fn guess_non_english_lang(text: &str) -> Option<&'static str> {
    let low = text.to_lowercase();
    if low.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) {
        return Some("ja");
    }
    if low.chars().any(|c| ('\u{ac00}'..='\u{d7af}').contains(&c)) {
        return Some("ko");
    }
    if low.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
        return Some("zh-Hans");
    }
    if low.chars().any(|c| ('\u{0400}'..='\u{04ff}').contains(&c)) {
        return Some("ru");
    }
    if low.contains('ß') {
        return Some("de");
    }
    if low.contains('ñ') || low.contains('¿') || low.contains('¡') {
        return Some("es");
    }
    if low.contains('ø') || low.contains('æ') {
        return Some("no");
    }
    if low.contains('å') {
        return Some("sv");
    }
    if low.contains('ä') || low.contains('ö') {
        // Distinguish Finnish vs Swedish vs German by common stop words
        for w in [
            " on ", " ja ", " ei ", " että ", " mutta ", " minä ", " sinä ", " tämä ", " olen ",
            " kiitos", " hyvää", " päivää",
        ] {
            if format!(" {} ", low).contains(w) {
                return Some("fi");
            }
        }
        for w in [" och ", " är ", " inte ", " jag ", " det ", " att ", " för "] {
            if format!(" {} ", low).contains(w) {
                return Some("sv");
            }
        }
        return Some("de");
    }
    if low.contains('ç') || low.contains('œ') || low.contains('ê') || low.contains('è') {
        return Some("fr");
    }
    None
}
