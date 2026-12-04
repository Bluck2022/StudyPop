//! Native Linux offline multi-language spellchecker backed by `hunspell` (standard on Ubuntu Desktop).
//! Exposes the same interface as `win_spell.rs` & `macos_spell.rs` so `translator.rs` works seamlessly.

#![allow(dead_code)]

use crate::grammar::{FixResult, GrammarChange};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

pub const COMMON_LANG_CODES: &[&str] = &[
    "en", "fi", "sv", "de", "no", "da", "fr", "es", "it", "pt", "nl", "zh-Hans", "ja", "ko", "pl",
    "ru", "uk", "cs", "tr", "ar", "vi", "th",
];

/// Discover installed hunspell dictionaries from `/usr/share/hunspell` (and `hunspell -D`).
pub fn list_supported_languages() -> Vec<String> {
    let mut set = BTreeSet::new();
    set.insert("en-US".to_string()); // Built-in harper-core English always ready

    for dir in ["/usr/share/hunspell", "/usr/share/myspell/dicts", "/usr/local/share/hunspell"] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.extension().and_then(|e| e.to_str()) == Some("dic") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        if !stem.is_empty() && !stem.starts_with("hyph_") {
                            set.insert(stem.to_string());
                        }
                    }
                }
            }
        }
    }

    if let Ok(out) = Command::new("hunspell").arg("-D").output() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        for line in stderr.lines() {
            let l = line.trim();
            if l.starts_with('/') {
                if let Some(stem) = Path::new(l).file_name().and_then(|s| s.to_str()) {
                    if !stem.is_empty() && !stem.starts_with("hyph_") {
                        set.insert(stem.to_string());
                    }
                }
            }
        }
    }

    set.into_iter().collect()
}

pub fn resolve_installed_tag(code: &str) -> Option<String> {
    let available = list_supported_languages();
    let norm = code.trim().to_ascii_lowercase().replace('_', "-");
    let target_prefixes: Vec<&str> = match norm.as_str() {
        "no" | "nb" => vec!["nb", "nn", "no"],
        "zh-hans" | "zh-cn" | "zh" => vec!["zh-cn", "zh-hans", "zh"],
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
    let mut child = Command::new("hunspell")
        .args(["-a", "-d", lang_tag])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("hunspell not available ({}): install with `sudo apt install hunspell`", e))?;

    // Prefix line with `^` so hunspell treats the line strictly as text (no control commands)
    if let Some(mut stdin) = child.stdin.take() {
        let single_line = text.replace('\r', " ").replace('\n', " ");
        let _ = writeln!(stdin, "^{}", single_line);
    }

    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&output.stdout);

    // Parse `& original count offset: guess1, guess2, ...`
    // Note: hunspell offsets are character offsets (including the leading `^` -> subtract 1)
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut replacements: Vec<(usize, usize, String, String)> = Vec::new();

    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("& ") {
            let Some((meta, guesses_str)) = rest.split_once(": ") else {
                continue;
            };
            let parts: Vec<&str> = meta.split_whitespace().collect();
            if parts.len() < 3 {
                continue;
            }
            let orig = parts[0];
            let raw_offset: usize = parts[2].parse().unwrap_or(0);
            let char_off = raw_offset.saturating_sub(1);
            let best = guesses_str
                .split(',')
                .next()
                .map(|s| s.trim())
                .unwrap_or("");
            if best.is_empty() || best == orig {
                continue;
            }
            let orig_char_len = orig.chars().count();
            if let Some(&(byte_start, _)) = chars.get(char_off) {
                let byte_end = if char_off + orig_char_len < chars.len() {
                    chars[char_off + orig_char_len].0
                } else {
                    text.len()
                };
                if byte_end <= text.len() && &text[byte_start..byte_end] == orig {
                    replacements.push((byte_start, byte_end, orig.to_string(), best.to_string()));
                }
            }
        }
    }

    if replacements.is_empty() {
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
    replacements.sort_by(|a, b| b.0.cmp(&a.0));
    for (s, e, orig, best) in replacements {
        if e <= fixed.len() && fixed.is_char_boundary(s) && fixed.is_char_boundary(e) {
            fixed.replace_range(s..e, &best);
            changes.push(GrammarChange {
                from: orig,
                to: best,
                kind: "Spelling".to_string(),
                message: format!("Hunspell ({})", lang_tag),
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
