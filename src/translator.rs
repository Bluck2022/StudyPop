use crate::config::AppConfig;
use crate::grammar::{FixResult, GrammarChange, GrammarEngine};
use crate::win_util::to_wide;
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Networking::WinHttp::*;

pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", "译为 · 英语 (English)"),
    ("fi", "译为 · 芬兰语 (Suomi)"),
    ("sv", "译为 · 瑞典语 (Svenska)"),
    ("de", "译为 · 德语 (Deutsch)"),
    ("no", "译为 · 挪威语 (Norsk)"),
    ("da", "译为 · 丹麦语 (Dansk)"),
    ("fr", "译为 · 法语 (Français)"),
    ("es", "译为 · 西班牙语 (Español)"),
    ("it", "译为 · 意大利语 (Italiano)"),
    ("pt", "译为 · 葡萄牙语 (Português)"),
    ("nl", "译为 · 荷兰语 (Nederlands)"),
    ("zh-Hans", "译为 · 汉语 (简体中文)"),
    ("ja", "译为 · 日语 (日本語)"),
    ("ko", "译为 · 韩语 (한국어)"),
    ("pl", "译为 · 波兰语 (Polski)"),
    ("ru", "译为 · 俄语 (Русский)"),
    ("uk", "译为 · 乌克兰语 (Українська)"),
    ("cs", "译为 · 捷克语 (Čeština)"),
    ("tr", "译为 · 土耳其语 (Türkçe)"),
    ("ar", "译为 · 阿拉伯语 (العربية)"),
    ("vi", "译为 · 越南语 (Tiếng Việt)"),
    ("th", "译为 · 泰语 (ไทย)"),
];

fn google_lang_code(code: &str) -> &str {
    match code {
        "zh-Hans" => "zh-CN",
        other => other,
    }
}

fn lang_english_name(code: &str) -> &str {
    match code {
        "en" => "English",
        "zh-Hans" => "Simplified Chinese",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "it" => "Italian",
        "pt" => "Portuguese",
        "nl" => "Dutch",
        "sv" => "Swedish",
        "fi" => "Finnish",
        "no" => "Norwegian",
        "da" => "Danish",
        "pl" => "Polish",
        "ru" => "Russian",
        "uk" => "Ukrainian",
        "cs" => "Czech",
        "tr" => "Turkish",
        "ar" => "Arabic",
        "ja" => "Japanese",
        "ko" => "Korean",
        "vi" => "Vietnamese",
        "th" => "Thai",
        _ => "English",
    }
}

#[derive(Debug, Clone)]
pub struct TranslateResult {
    pub ok: bool,
    pub translated: String,
    pub provider: String,
    pub error: String,
    pub elapsed_ms: f64,
}

struct WinHttpState {
    session: *mut c_void,
    google_conn: *mut c_void,
    cache: HashMap<(String, String, String), (String, String)>,
}

// WinHTTP handles are thread-safe when serialized via Mutex
unsafe impl Send for WinHttpState {}

impl Drop for WinHttpState {
    fn drop(&mut self) {
        unsafe {
            if !self.google_conn.is_null() {
                WinHttpCloseHandle(self.google_conn);
            }
            if !self.session.is_null() {
                WinHttpCloseHandle(self.session);
            }
        }
    }
}

pub struct Translator {
    state: Mutex<WinHttpState>,
}

impl Translator {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(WinHttpState {
                session: null_mut(),
                google_conn: null_mut(),
                cache: HashMap::new(),
            }),
        }
    }

    pub fn clear_cache(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.cache.clear();
        }
    }

    /// Fetch English IPA phonetic and brief POS definition from free dictionaryapi.dev.
    /// Returns `(phonetic, pos_def)`; returns empty strings gracefully if unavailable.
    pub fn lookup_english_dict(&self, word: &str) -> (String, String) {
        let clean = word.trim();
        if clean.is_empty()
            || clean.contains(' ')
            || !clean.chars().all(|c| c.is_ascii_alphabetic() || c == '-' || c == '\'')
        {
            return (String::new(), String::new());
        }
        let path = format!("/api/v2/entries/en/{}", url_encode(&clean.to_lowercase()));
        let Ok(mut st) = self.state.lock() else {
            return (String::new(), String::new());
        };
        let Ok(session) = Self::ensure_session(&mut st) else {
            return (String::new(), String::new());
        };
        let host = to_wide("api.dictionaryapi.dev");
        let conn = unsafe { WinHttpConnect(session, host.as_ptr(), 443, 0) };
        if conn.is_null() {
            return (String::new(), String::new());
        }
        let body = winhttp_request(conn, "GET", &path, true, "", None);
        unsafe { WinHttpCloseHandle(conn) };
        let Ok(body) = body else {
            return (String::new(), String::new());
        };
        let Ok(v) = serde_json::from_str::<Value>(&body) else {
            return (String::new(), String::new());
        };
        let Some(entry) = v.get(0) else {
            return (String::new(), String::new());
        };

        let mut phonetic = entry
            .get("phonetic")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if phonetic.is_empty() {
            if let Some(arr) = entry.get("phonetics").and_then(|x| x.as_array()) {
                for p in arr {
                    if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                        if !t.trim().is_empty() {
                            phonetic = t.trim().to_string();
                            break;
                        }
                    }
                }
            }
        }

        let mut pos_parts = Vec::new();
        if let Some(meanings) = entry.get("meanings").and_then(|x| x.as_array()) {
            for m in meanings.iter().take(2) {
                let pos = m.get("partOfSpeech").and_then(|x| x.as_str()).unwrap_or("");
                let def = m
                    .get("definitions")
                    .and_then(|d| d.get(0))
                    .and_then(|d| d.get("definition"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                if !def.is_empty() {
                    if !pos.is_empty() {
                        pos_parts.push(format!("[{}] {}", pos, def));
                    } else {
                        pos_parts.push(def.to_string());
                    }
                }
            }
        }
        (phonetic, pos_parts.join(" ; "))
    }

    /// Lookup translation for hotkey word/phrase capture:
    /// For single words / short terms in free mode, requests Google `dt=t&dt=bd` to return
    /// multi-POS Chinese/target definitions (e.g. `v. 跑；运行；经营\nn. 跑步；行程`),
    /// while falling back seamlessly to `translate()` for sentences or LLM mode.
    pub fn lookup_translate(&self, text: &str, target_lang: &str, cfg: &AppConfig) -> TranslateResult {
        let cleaned = text.trim();
        let is_short_term = !cleaned.is_empty()
            && !cleaned.contains('\n')
            && cleaned.chars().count() <= 40
            && cleaned.split_whitespace().count() <= 3;

        if cfg.translate_provider == "openai" || !is_short_term {
            return self.translate(cleaned, target_lang, cfg);
        }

        let cache_key = (
            format!("dict:{}", cfg.translate_provider),
            target_lang.to_string(),
            cleaned.to_string(),
        );
        if let Ok(st) = self.state.lock() {
            if let Some((cached, prov)) = st.cache.get(&cache_key) {
                return TranslateResult {
                    ok: true,
                    translated: cached.clone(),
                    provider: format!("{}(缓存)", prov),
                    error: String::new(),
                    elapsed_ms: 0.1,
                };
            }
        }

        let start = Instant::now();
        let res = self
            .translate_google_dict(cleaned, target_lang)
            .map(|t| (t, "Google词典".to_string()))
            .or_else(|e1| {
                self.translate_mymemory(cleaned, target_lang)
                    .map(|t| (t, "MyMemory".to_string()))
                    .map_err(|e2| format!("Google: {} | MyMemory: {}", e1, e2))
            });

        let elapsed_ms = (start.elapsed().as_secs_f64() * 10000.0).round() / 10.0;
        match res {
            Ok((translated, provider)) => {
                if let Ok(mut st) = self.state.lock() {
                    if st.cache.len() > 256 {
                        st.cache.clear();
                    }
                    st.cache
                        .insert(cache_key, (translated.clone(), provider.clone()));
                }
                TranslateResult {
                    ok: true,
                    translated,
                    provider,
                    error: String::new(),
                    elapsed_ms,
                }
            }
            Err(err) => TranslateResult {
                ok: false,
                translated: String::new(),
                provider: String::new(),
                error: err,
                elapsed_ms,
            },
        }
    }

    pub fn translate(&self, text: &str, target_lang: &str, cfg: &AppConfig) -> TranslateResult {
        let cleaned = text.trim();
        if cleaned.is_empty() {
            return TranslateResult {
                ok: true,
                translated: String::new(),
                provider: "none".to_string(),
                error: String::new(),
                elapsed_ms: 0.0,
            };
        }

        let cache_key = (
            cfg.translate_provider.clone(),
            target_lang.to_string(),
            cleaned.to_string(),
        );
        if let Ok(st) = self.state.lock() {
            if let Some((cached, prov)) = st.cache.get(&cache_key) {
                return TranslateResult {
                    ok: true,
                    translated: cached.clone(),
                    provider: format!("{}(缓存)", prov),
                    error: String::new(),
                    elapsed_ms: 0.1,
                };
            }
        }

        let start = Instant::now();
        let res = if cfg.translate_provider == "openai" {
            self.translate_openai(cleaned, target_lang, cfg)
                .map(|t| (t, "LLM API".to_string()))
        } else {
            self.translate_google(cleaned, target_lang)
                .map(|t| (t, "Google".to_string()))
                .or_else(|e1| {
                    self.translate_mymemory(cleaned, target_lang)
                        .map(|t| (t, "MyMemory".to_string()))
                        .map_err(|e2| format!("Google: {} | MyMemory: {}", e1, e2))
                })
        };

        let elapsed_ms = (start.elapsed().as_secs_f64() * 10000.0).round() / 10.0;
        match res {
            Ok((translated, provider)) => {
                if let Ok(mut st) = self.state.lock() {
                    if st.cache.len() > 256 {
                        st.cache.clear();
                    }
                    st.cache.insert(cache_key, (translated.clone(), provider.clone()));
                }
                TranslateResult {
                    ok: true,
                    translated,
                    provider,
                    error: String::new(),
                    elapsed_ms,
                }
            }
            Err(err) => TranslateResult {
                ok: false,
                translated: String::new(),
                provider: String::new(),
                error: err,
                elapsed_ms,
            },
        }
    }

    fn ensure_session(st: &mut WinHttpState) -> Result<*mut c_void, String> {
        if st.session.is_null() {
            let ua = to_wide("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
            let h = unsafe {
                WinHttpOpen(
                    ua.as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    null(),
                    null(),
                    0,
                )
            };
            if h.is_null() {
                return Err("WinHttpOpen failed".to_string());
            }
            unsafe {
                WinHttpSetTimeouts(h, 4000, 4000, 5000, 8000);
            }
            st.session = h;
        }
        Ok(st.session)
    }

    fn translate_google(&self, text: &str, target_lang: &str) -> Result<String, String> {
        let tl = google_lang_code(target_lang);
        let path = format!(
            "/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
            tl,
            url_encode(text)
        );
        let mut st = self.state.lock().map_err(|_| "lock poisoned".to_string())?;
        let session = Self::ensure_session(&mut st)?;

        if st.google_conn.is_null() {
            let host = to_wide("translate.googleapis.com");
            let conn = unsafe { WinHttpConnect(session, host.as_ptr(), 443, 0) };
            if conn.is_null() {
                return Err("WinHttpConnect google failed".to_string());
            }
            st.google_conn = conn;
        }

        let body = match winhttp_request(st.google_conn, "GET", &path, true, "", None) {
            Ok(b) => b,
            Err(_) => {
                // Reconnect once if keep-alive socket closed
                unsafe {
                    if !st.google_conn.is_null() {
                        WinHttpCloseHandle(st.google_conn);
                        st.google_conn = null_mut();
                    }
                }
                let host = to_wide("translate.googleapis.com");
                let conn = unsafe { WinHttpConnect(session, host.as_ptr(), 443, 0) };
                if conn.is_null() {
                    return Err("WinHttpConnect retry failed".to_string());
                }
                st.google_conn = conn;
                winhttp_request(st.google_conn, "GET", &path, true, "", None)?
            }
        };

        let v: Value = serde_json::from_str(&body).map_err(|e| format!("JSON: {}", e))?;
        let mut out = String::new();
        if let Some(arr) = v.get(0).and_then(|x| x.as_array()) {
            for seg in arr {
                if let Some(s) = seg.get(0).and_then(|x| x.as_str()) {
                    out.push_str(s);
                }
            }
        }
        let trimmed = out.trim().to_string();
        if trimmed.is_empty() {
            Err("Empty Google translation".to_string())
        } else {
            Ok(trimmed)
        }
    }

    fn translate_google_dict(&self, text: &str, target_lang: &str) -> Result<String, String> {
        let tl = google_lang_code(target_lang);
        let path = format!(
            "/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&dt=bd&q={}",
            tl,
            url_encode(text)
        );
        let mut st = self.state.lock().map_err(|_| "lock poisoned".to_string())?;
        let session = Self::ensure_session(&mut st)?;

        if st.google_conn.is_null() {
            let host = to_wide("translate.googleapis.com");
            let conn = unsafe { WinHttpConnect(session, host.as_ptr(), 443, 0) };
            if conn.is_null() {
                return Err("WinHttpConnect google failed".to_string());
            }
            st.google_conn = conn;
        }

        let body = match winhttp_request(st.google_conn, "GET", &path, true, "", None) {
            Ok(b) => b,
            Err(_) => {
                unsafe {
                    if !st.google_conn.is_null() {
                        WinHttpCloseHandle(st.google_conn);
                        st.google_conn = null_mut();
                    }
                }
                let host = to_wide("translate.googleapis.com");
                let conn = unsafe { WinHttpConnect(session, host.as_ptr(), 443, 0) };
                if conn.is_null() {
                    return Err("WinHttpConnect retry failed".to_string());
                }
                st.google_conn = conn;
                winhttp_request(st.google_conn, "GET", &path, true, "", None)?
            }
        };

        let v: Value = serde_json::from_str(&body).map_err(|e| format!("JSON: {}", e))?;

        let mut primary = String::new();
        if let Some(arr) = v.get(0).and_then(|x| x.as_array()) {
            for seg in arr {
                if let Some(s) = seg.get(0).and_then(|x| x.as_str()) {
                    primary.push_str(s);
                }
            }
        }
        let primary = primary.trim().to_string();

        let mut dict_lines: Vec<String> = Vec::new();
        let mut all_terms: Vec<String> = Vec::new();
        if let Some(bd_arr) = v.get(1).and_then(|x| x.as_array()) {
            for entry in bd_arr.iter().take(4) {
                let raw_pos = entry.get(0).and_then(|x| x.as_str()).unwrap_or("").trim();
                let pos_abbr = match raw_pos.to_ascii_lowercase().as_str() {
                    "noun" => "n.",
                    "verb" => "v.",
                    "adjective" => "adj.",
                    "adverb" => "adv.",
                    "preposition" => "prep.",
                    "conjunction" => "conj.",
                    "pronoun" => "pron.",
                    "interjection" => "int.",
                    "abbreviation" => "abbr.",
                    "article" => "art.",
                    "auxiliary verb" => "aux.v.",
                    "prefix" => "pref.",
                    "suffix" => "suff.",
                    _ => raw_pos,
                };
                let mut terms: Vec<String> = Vec::new();
                if let Some(t_arr) = entry.get(1).and_then(|x| x.as_array()) {
                    for t in t_arr {
                        if let Some(s) = t.as_str() {
                            let s = s.trim();
                            if !s.is_empty() && !terms.iter().any(|x| x == s) {
                                terms.push(s.to_string());
                                all_terms.push(s.to_string());
                                if terms.len() >= 5 {
                                    break;
                                }
                            }
                        }
                    }
                }
                if !terms.is_empty() {
                    let sep = if tl.starts_with("zh") || tl == "ja" {
                        "；"
                    } else {
                        "; "
                    };
                    if pos_abbr.is_empty() {
                        dict_lines.push(terms.join(sep));
                    } else {
                        dict_lines.push(format!("{} {}", pos_abbr, terms.join(sep)));
                    }
                }
            }
        }

        if !dict_lines.is_empty() {
            if !primary.is_empty() && !all_terms.iter().any(|x| x.eq_ignore_ascii_case(&primary)) {
                dict_lines.insert(0, primary);
            }
            return Ok(dict_lines.join("\n"));
        }

        if primary.is_empty() {
            Err("Empty Google translation".to_string())
        } else {
            Ok(primary)
        }
    }

    fn translate_mymemory(&self, text: &str, target_lang: &str) -> Result<String, String> {
        let tl = google_lang_code(target_lang);
        let sl = if tl.starts_with("zh") { "en" } else { "zh-CN" };
        let path = format!("/get?q={}&langpair={}%7C{}", url_encode(text), sl, tl);

        let mut st = self.state.lock().map_err(|_| "lock poisoned".to_string())?;
        let session = Self::ensure_session(&mut st)?;
        let host = to_wide("api.mymemory.translated.net");
        let conn = unsafe { WinHttpConnect(session, host.as_ptr(), 443, 0) };
        if conn.is_null() {
            return Err("WinHttpConnect mymemory failed".to_string());
        }
        let res = winhttp_request(conn, "GET", &path, true, "", None);
        unsafe { WinHttpCloseHandle(conn) };
        let body = res?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("JSON: {}", e))?;
        let translated = v
            .get("responseData")
            .and_then(|x| x.get("translatedText"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if translated.is_empty() {
            Err("Empty MyMemory translation".to_string())
        } else {
            Ok(translated)
        }
    }

    fn translate_openai(
        &self,
        text: &str,
        target_lang: &str,
        cfg: &AppConfig,
    ) -> Result<String, String> {
        let base = cfg.llm_base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err("未配置自定义大模型 Base URL".to_string());
        }
        let full_url = if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{}/chat/completions", base)
        };
        let (is_https, host, port, path) = parse_url(&full_url)?;

        let target_name = lang_english_name(target_lang);
        let model = if cfg.llm_model.trim().is_empty() {
            "deepseek-chat"
        } else {
            cfg.llm_model.trim()
        };
        let payload = serde_json::json!({
            "model": model,
            "temperature": 0.2,
            "messages": [
                {
                    "role": "system",
                    "content": format!(
                        "You are a concise, natural real-time input translator. Translate the user's input accurately and idiomatically into {}. Output ONLY the translated text, with no quotes, explanations, or markdown.",
                        target_name
                    )
                },
                {
                    "role": "user",
                    "content": text
                }
            ]
        })
        .to_string();

        let mut headers = String::from("Content-Type: application/json\r\n");
        if !cfg.llm_api_key.trim().is_empty() {
            headers.push_str(&format!("Authorization: Bearer {}\r\n", cfg.llm_api_key.trim()));
        }

        let mut st = self.state.lock().map_err(|_| "lock poisoned".to_string())?;
        let session = Self::ensure_session(&mut st)?;
        let host_w = to_wide(&host);
        let conn = unsafe { WinHttpConnect(session, host_w.as_ptr(), port, 0) };
        if conn.is_null() {
            return Err(format!("连接 {} 失败", host));
        }
        let res = winhttp_request(conn, "POST", &path, is_https, &headers, Some(payload.as_bytes()));
        unsafe { WinHttpCloseHandle(conn) };
        let body = res?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("JSON: {}", e))?;
        let content = v
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if content.is_empty() {
            Err(format!("模型返回为空: {}", &body[..body.len().min(120)]))
        } else {
            Ok(content)
        }
    }

    /// Scheme B (default) + Optional LLM API multi-language grammar & spelling checker:
    /// - English -> local offline harper-core (~10ms, zero language pack needed)
    /// - Other languages:
    ///   1. If user explicitly configured LLM API (DeepSeek / OpenAI / Ollama) -> full sentence LLM proofread
    ///      (with graceful fallback to Windows offline ISpellChecker if LLM fails).
    ///   2. Default (Zero-Config Free Offline) -> Windows 10/11 built-in `ISpellChecker` (<2ms offline!).
    ///      If the Windows language pack is not installed yet, returns `missing_lang_code` so UI / hotkey
    ///      can guide the user directly to `ms-settings:regionlanguage`.
    pub fn check_grammar_multi(
        &self,
        text: &str,
        lang: &str,
        cfg: &AppConfig,
        eng: &mut GrammarEngine,
    ) -> MultiCheckResult {
        let start = Instant::now();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return MultiCheckResult {
                fix: FixResult {
                    original: text.to_string(),
                    fixed: text.to_string(),
                    changed: false,
                    changes: Vec::new(),
                    elapsed_ms: 0.0,
                },
                engine: format!("StudyPop 本地离线 ({})", cfg.dialect),
                note: String::new(),
                missing_lang_code: String::new(),
                missing_lang_name: String::new(),
            };
        }

        let eff_lang: &str = if lang == "auto" {
            if let Some(guessed) = crate::win_spell::guess_non_english_lang(trimmed) {
                guessed
            } else if looks_like_english(trimmed) {
                "en"
            } else {
                "en"
            }
        } else {
            lang
        };

        if eff_lang == "en" {
            let fix = eng.fix(text);
            return MultiCheckResult {
                fix,
                engine: format!("StudyPop 离线英语 ({})", cfg.dialect),
                note: String::new(),
                missing_lang_code: String::new(),
                missing_lang_name: String::new(),
            };
        }

        // Optional upgrade: if user explicitly configured Custom LLM API (DeepSeek / OpenAI / Ollama)
        if cfg.translate_provider == "openai" && !cfg.llm_base_url.trim().is_empty() {
            match self.check_grammar_openai(text, eff_lang, cfg) {
                Ok(mut fix) => {
                    fix.elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
                    return MultiCheckResult {
                        fix,
                        engine: format!("LLM 多语种 ({})", cfg.llm_model),
                        note: String::new(),
                        missing_lang_code: String::new(),
                        missing_lang_name: String::new(),
                    };
                }
                Err(llm_err) => {
                    // Graceful fallback to Windows offline spellchecker if language pack is installed
                    if let Some(tag) = crate::win_spell::resolve_installed_tag(eff_lang) {
                        if let Ok(fix) = crate::win_spell::check_with_windows_spellchecker(text, &tag) {
                            return MultiCheckResult {
                                fix,
                                engine: format!("Windows 离线拼写 ({}) · LLM回退", tag),
                                note: String::new(),
                                missing_lang_code: String::new(),
                                missing_lang_name: String::new(),
                            };
                        }
                    }
                    return MultiCheckResult {
                        fix: FixResult {
                            original: text.to_string(),
                            fixed: text.to_string(),
                            changed: false,
                            changes: Vec::new(),
                            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                        },
                        engine: format!("LLM ({}) 错误", cfg.llm_model),
                        note: format!("大模型纠错请求失败：{}", llm_err),
                        missing_lang_code: String::new(),
                        missing_lang_name: String::new(),
                    };
                }
            }
        }

        // Default Scheme B: Windows 10/11 built-in native offline ISpellChecker (zero API, zero network!)
        if let Some(tag) = crate::win_spell::resolve_installed_tag(eff_lang) {
            match crate::win_spell::check_with_windows_spellchecker(text, &tag) {
                Ok(fix) => MultiCheckResult {
                    fix,
                    engine: format!("Windows 系统离线拼写 ({})", tag),
                    note: String::new(),
                    missing_lang_code: String::new(),
                    missing_lang_name: String::new(),
                },
                Err(e) => MultiCheckResult {
                    fix: FixResult {
                        original: text.to_string(),
                        fixed: text.to_string(),
                        changed: false,
                        changes: Vec::new(),
                        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                    },
                    engine: format!("Windows 离线引擎 ({})", tag),
                    note: format!("调用 Windows 系统拼写引擎失败：{}", e),
                    missing_lang_code: String::new(),
                    missing_lang_name: String::new(),
                },
            }
        } else {
            let disp = crate::win_spell::lang_display_zh(eff_lang);
            MultiCheckResult {
                fix: FixResult {
                    original: text.to_string(),
                    fixed: text.to_string(),
                    changed: false,
                    changes: Vec::new(),
                    elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
                },
                engine: format!("未安装 {}", disp),
                note: format!("尚未安装「{}」语言包，点击下方「添加语言包」即可直接安装并启用离线纠错。", disp),
                missing_lang_code: eff_lang.to_string(),
                missing_lang_name: disp.to_string(),
            }
        }
    }

    #[allow(dead_code)]
    fn check_grammar_languagetool(
        &self,
        text: &str,
        lang: &str,
    ) -> Result<(FixResult, String), String> {
        let lt_lang = match lang {
            "de" => "de-DE",
            "fr" => "fr",
            "es" => "es",
            "sv" => "sv",
            "da" => "da-DK",
            "ja" => "ja-JP",
            "zh-Hans" => "zh-CN",
            "en" => "en-US",
            _ => "auto",
        };
        let form = format!("text={}&language={}", url_encode(text), url_encode(lt_lang));
        let headers = "Content-Type: application/x-www-form-urlencoded\r\nAccept: application/json\r\n";

        let mut st = self.state.lock().map_err(|_| "lock poisoned".to_string())?;
        let session = Self::ensure_session(&mut st)?;
        let host_w = to_wide("api.languagetool.org");
        let conn = unsafe { WinHttpConnect(session, host_w.as_ptr(), 443, 0) };
        if conn.is_null() {
            return Err("无法连接 api.languagetool.org".to_string());
        }
        let res = winhttp_request(conn, "POST", "/v2/check", true, headers, Some(form.as_bytes()));
        unsafe { WinHttpCloseHandle(conn) };
        let body = res?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("JSON 解析失败: {}", e))?;

        let detected = v
            .get("language")
            .and_then(|l| {
                l.get("detectedLanguage")
                    .and_then(|d| d.get("name"))
                    .or_else(|| l.get("name"))
            })
            .and_then(|s| s.as_str())
            .unwrap_or(lt_lang)
            .to_string();

        let matches = v
            .get("matches")
            .and_then(|m| m.as_array())
            .cloned()
            .unwrap_or_default();

        // Collect valid non-overlapping edits
        struct Edit {
            start: usize,
            end: usize,
            from: String,
            to: String,
            kind: String,
            message: String,
        }
        let chars: Vec<char> = text.chars().collect();
        let mut edits = Vec::new();
        for m in matches {
            let offset = m.get("offset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let length = m.get("length").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let Some(rep) = m
                .get("replacements")
                .and_then(|r| r.as_array())
                .and_then(|a| a.first())
                .and_then(|o| o.get("value"))
                .and_then(|s| s.as_str())
            else {
                continue;
            };
            if length == 0 || offset + length > chars.len() {
                continue;
            }
            let from: String = chars[offset..offset + length].iter().collect();
            if from == rep {
                continue;
            }
            let kind = m
                .get("rule")
                .and_then(|r| r.get("issueType"))
                .and_then(|s| s.as_str())
                .unwrap_or("Grammar")
                .to_string();
            let message = m
                .get("shortMessage")
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| m.get("message").and_then(|s| s.as_str()))
                .unwrap_or("")
                .to_string();
            edits.push(Edit {
                start: offset,
                end: offset + length,
                from,
                to: rep.to_string(),
                kind,
                message,
            });
        }

        // Apply from right to left avoiding overlaps
        edits.sort_by(|a, b| b.start.cmp(&a.start));
        let mut out_chars = chars;
        let mut last_start = out_chars.len() + 1;
        let mut changes = Vec::new();
        for e in edits {
            if e.end > last_start || e.end > out_chars.len() {
                continue;
            }
            out_chars.splice(e.start..e.end, e.to.chars());
            last_start = e.start;
            changes.push(GrammarChange {
                from: e.from,
                to: e.to,
                kind: e.kind,
                message: e.message,
            });
        }
        changes.reverse();
        let fixed: String = out_chars.into_iter().collect();
        let changed = fixed != text && !changes.is_empty();
        Ok((
            FixResult {
                original: text.to_string(),
                fixed,
                changed,
                changes,
                elapsed_ms: 0.0,
            },
            detected,
        ))
    }

    fn check_grammar_openai(&self, text: &str, lang: &str, cfg: &AppConfig) -> Result<FixResult, String> {
        let base = cfg.llm_base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err("未配置 API Base URL".to_string());
        }
        let endpoint = if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{}/chat/completions", base)
        };
        let (is_https, host, port, path) = parse_url(&endpoint)?;
        let lang_hint = if lang == "auto" {
            "the same language as the input text (auto-detect whether it is German, Swedish, Finnish, Norwegian, Danish, French, Spanish, Japanese, Korean, Chinese, or English)".to_string()
        } else {
            lang_english_name(lang).to_string()
        };

        let sys_prompt = format!(
            "You are a precise spelling and grammar proofreader for {}. Fix spelling, grammar, inflection, and punctuation mistakes while preserving original meaning and tone. Return ONLY valid JSON with this exact schema: {{\"fixed\":\"corrected full text\",\"changes\":[{{\"kind\":\"Spelling|Grammar\",\"from\":\"original phrase\",\"to\":\"corrected phrase\",\"message\":\"short Chinese explanation\"}}]}}. If there are no errors, return {{\"fixed\":\"<original text>\",\"changes\":[]}}. No markdown fences.",
            lang_hint
        );

        let payload = serde_json::json!({
            "model": if cfg.llm_model.trim().is_empty() { "deepseek-chat" } else { cfg.llm_model.trim() },
            "temperature": 0.1,
            "messages": [
                { "role": "system", "content": sys_prompt },
                { "role": "user", "content": text }
            ]
        })
        .to_string();

        let mut headers = String::from("Content-Type: application/json\r\n");
        if !cfg.llm_api_key.trim().is_empty() {
            headers.push_str(&format!("Authorization: Bearer {}\r\n", cfg.llm_api_key.trim()));
        }

        let mut st = self.state.lock().map_err(|_| "lock poisoned".to_string())?;
        let session = Self::ensure_session(&mut st)?;
        let host_w = to_wide(&host);
        let conn = unsafe { WinHttpConnect(session, host_w.as_ptr(), port, 0) };
        if conn.is_null() {
            return Err(format!("连接 {} 失败", host));
        }
        let res = winhttp_request(conn, "POST", &path, is_https, &headers, Some(payload.as_bytes()));
        unsafe { WinHttpCloseHandle(conn) };
        let body = res?;
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("JSON: {}", e))?;
        let raw_content = v
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let cleaned = strip_json_fences(&raw_content);
        let parsed: Value = serde_json::from_str(&cleaned)
            .map_err(|_| format!("模型未返回有效 JSON: {}", cleaned.chars().take(100).collect::<String>()))?;
        let fixed = parsed
            .get("fixed")
            .and_then(|s| s.as_str())
            .unwrap_or(text)
            .to_string();
        let mut changes = Vec::new();
        if let Some(arr) = parsed.get("changes").and_then(|a| a.as_array()) {
            for item in arr {
                let from = item.get("from").and_then(|s| s.as_str()).unwrap_or("").to_string();
                let to = item.get("to").and_then(|s| s.as_str()).unwrap_or("").to_string();
                if from.is_empty() && to.is_empty() {
                    continue;
                }
                changes.push(GrammarChange {
                    from,
                    to,
                    kind: item.get("kind").and_then(|s| s.as_str()).unwrap_or("Grammar").to_string(),
                    message: item.get("message").and_then(|s| s.as_str()).unwrap_or("").to_string(),
                });
            }
        }
        let changed = fixed != text || !changes.is_empty();
        Ok(FixResult {
            original: text.to_string(),
            fixed,
            changed,
            changes,
            elapsed_ms: 0.0,
        })
    }
}

#[derive(Debug, Clone)]
pub struct MultiCheckResult {
    pub fix: FixResult,
    pub engine: String,
    pub note: String,
    pub missing_lang_code: String,
    pub missing_lang_name: String,
}

#[allow(dead_code)]
fn _keep_lang_zh_used() {
    let _ = lang_zh_name("en");
}

fn strip_json_fences(s: &str) -> String {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix("```") {
        let rest = rest.trim_start_matches("json").trim_start_matches("JSON").trim_start();
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim().to_string();
        }
    }
    if let (Some(a), Some(b)) = (t.find('{'), t.rfind('}')) {
        if b >= a {
            return t[a..=b].to_string();
        }
    }
    t.to_string()
}

fn lang_zh_name(code: &str) -> &'static str {
    match code {
        "en" => "英语",
        "de" => "德语",
        "fr" => "法语",
        "es" => "西班牙语",
        "sv" => "瑞典语",
        "da" => "丹麦语",
        "no" => "挪威语",
        "fi" => "芬兰语",
        "ja" => "日语",
        "ko" => "韩语",
        "zh-Hans" => "中文",
        _ => "该语言",
    }
}

fn looks_like_english(text: &str) -> bool {
    // Any non-ASCII letter (umlauts äöüåøæß, French/Spanish accents, CJK/Kana/Hangul) -> non-English!
    if text.chars().any(|c| !c.is_ascii() && c.is_alphabetic()) {
        return false;
    }
    // Check common non-English function words even when written in plain ASCII
    const NON_EN_MARKERS: &[&str] = &[
        "ich", "und", "nicht", "ist", "das", "ein", "eine", "haben", "sind", "aber",
        "jag", "och", "inte", "det", "som", "har", "eller", "hvor",
        "minun", "olen", "ole", "mutta", "koska", "kiitos", "hei", "hyvaa",
        "jeg", "ikke", "og", "er", "med", "til",
        "je", "suis", "est", "les", "des", "dans", "pour", "avec", "merci",
        "hola", "pero", "para", "como", "esta", "estoy", "gracias", "porque",
    ];
    let mut hits = 0usize;
    for raw in text.split(|c: char| !c.is_ascii_alphabetic()) {
        if raw.is_empty() {
            continue;
        }
        let low = raw.to_ascii_lowercase();
        if NON_EN_MARKERS.contains(&low.as_str()) {
            hits += 1;
            if hits >= 2 {
                return false;
            }
        }
    }
    true
}

fn winhttp_request(
    conn: *mut c_void,
    method: &str,
    path: &str,
    is_https: bool,
    extra_headers: &str,
    body: Option<&[u8]>,
) -> Result<String, String> {
    let method_w = to_wide(method);
    let path_w = to_wide(path);
    let flags = if is_https { WINHTTP_FLAG_SECURE } else { 0 };
    let req = unsafe {
        WinHttpOpenRequest(
            conn,
            method_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            flags,
        )
    };
    if req.is_null() {
        return Err("WinHttpOpenRequest failed".to_string());
    }

    let result = (|| {
        if !extra_headers.is_empty() {
            let hdr_w = to_wide(extra_headers);
            unsafe {
                WinHttpAddRequestHeaders(
                    req,
                    hdr_w.as_ptr(),
                    u32::MAX,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                );
            }
        }

        let (ptr, len) = match body {
            Some(b) => (b.as_ptr() as *const c_void, b.len() as u32),
            None => (null(), 0),
        };
        let sent = unsafe { WinHttpSendRequest(req, null(), 0, ptr, len, len, 0) };
        if sent == 0 {
            return Err("WinHttpSendRequest failed".to_string());
        }
        let recvd = unsafe { WinHttpReceiveResponse(req, null_mut()) };
        if recvd == 0 {
            return Err("WinHttpReceiveResponse failed".to_string());
        }

        let mut status: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                &mut status as *mut u32 as *mut c_void,
                &mut status_len,
                null_mut(),
            );
        }

        let mut data = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if unsafe { WinHttpQueryDataAvailable(req, &mut avail) } == 0 || avail == 0 {
                break;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            if unsafe {
                WinHttpReadData(req, chunk.as_mut_ptr() as *mut c_void, avail, &mut read)
            } == 0
                || read == 0
            {
                break;
            }
            data.extend_from_slice(&chunk[..read as usize]);
        }

        let text = String::from_utf8_lossy(&data).to_string();
        if status >= 400 {
            return Err(format!("HTTP {} {}", status, &text[..text.len().min(80)]));
        }
        Ok(text)
    })();

    unsafe { WinHttpCloseHandle(req) };
    result
}

fn parse_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let (is_https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("URL 必须以 http:// 或 https:// 开头".to_string());
    };
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match host_port.rfind(':') {
        Some(idx) => {
            let p = host_port[idx + 1..]
                .parse::<u16>()
                .map_err(|_| "无效端口号".to_string())?;
            (host_port[..idx].to_string(), p)
        }
        None => (host_port.to_string(), if is_https { 443 } else { 80 }),
    };
    Ok((is_https, host, port, path))
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}
