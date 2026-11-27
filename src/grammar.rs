use harper_core::linting::{LintGroup, Linter, Suggestion};
use harper_core::parsers::PlainEnglish;
use harper_core::spell::{Dictionary, FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{remove_overlaps, Dialect, DictWordMetadata, Document};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct GrammarChange {
    pub from: String,
    pub to: String,
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct FixResult {
    pub original: String,
    pub fixed: String,
    pub changed: bool,
    pub changes: Vec<GrammarChange>,
    pub elapsed_ms: f64,
}

pub struct GrammarEngine {
    dialect: Dialect,
    user_words: Vec<String>,
    dict: Arc<MergedDictionary>,
    linter: LintGroup,
}

impl GrammarEngine {
    pub fn new(dialect_name: &str, user_words: Vec<String>) -> Self {
        let dialect = parse_dialect(dialect_name);
        let dict = build_dict(&user_words);
        let linter = LintGroup::new_curated(dict.clone(), dialect);
        Self {
            dialect,
            user_words,
            dict,
            linter,
        }
    }

    pub fn set_dialect(&mut self, dialect_name: &str) {
        self.dialect = parse_dialect(dialect_name);
        self.linter = LintGroup::new_curated(self.dict.clone(), self.dialect);
    }

    pub fn add_words(&mut self, words: &[String]) {
        for w in words {
            let trimmed = w.trim();
            if !trimmed.is_empty() && !self.user_words.iter().any(|x| x == trimmed) {
                self.user_words.push(trimmed.to_string());
            }
        }
        self.dict = build_dict(&self.user_words);
        self.linter = LintGroup::new_curated(self.dict.clone(), self.dialect);
    }

    pub fn fix(&mut self, text: &str) -> FixResult {
        let start = Instant::now();
        let mut current = text.to_string();
        let mut all_changes = Vec::new();

        for _pass in 0..3 {
            let doc = Document::new(&current, &PlainEnglish, &*self.dict);
            let mut lints = self.linter.lint(&doc);
            if lints.is_empty() {
                break;
            }
            remove_overlaps(&mut lints);

            // Keep only lints that have at least one suggestion
            lints.retain(|l| !l.suggestions.is_empty());
            if lints.is_empty() {
                break;
            }

            // Sort descending by start index so applying edits never shifts earlier spans
            lints.sort_by(|a, b| b.span.start.cmp(&a.span.start));

            let mut chars: Vec<char> = current.chars().collect();
            let mut last_start = chars.len() + 1;
            let mut pass_changes = Vec::new();

            for lint in lints {
                if lint.span.end > last_start || lint.span.end > chars.len() || lint.span.start > lint.span.end {
                    continue;
                }
                let sug = &lint.suggestions[0];
                let from: String = chars[lint.span.start..lint.span.end].iter().collect();
                let to = match sug {
                    Suggestion::ReplaceWith(v) => v.iter().collect::<String>(),
                    Suggestion::InsertAfter(v) => format!("{}{}", from, v.iter().collect::<String>()),
                    Suggestion::Remove => "(删除)".to_string(),
                };
                sug.apply(lint.span, &mut chars);
                last_start = lint.span.start;
                pass_changes.push(GrammarChange {
                    from,
                    to,
                    kind: lint.lint_kind.to_string(),
                    message: lint.message.clone(),
                });
            }

            if pass_changes.is_empty() {
                break;
            }
            pass_changes.reverse();
            all_changes.extend(pass_changes);

            let next: String = chars.into_iter().collect();
            if next == current {
                break;
            }
            current = next;
        }

        let elapsed_ms = (start.elapsed().as_secs_f64() * 10000.0).round() / 10.0;
        let changed = current != text;
        FixResult {
            original: text.to_string(),
            fixed: current,
            changed,
            changes: all_changes,
            elapsed_ms,
        }
    }
}

fn parse_dialect(name: &str) -> Dialect {
    match name {
        "British" => Dialect::British,
        "Canadian" => Dialect::Canadian,
        "Australian" => Dialect::Australian,
        "Indian" => Dialect::Indian,
        _ => Dialect::American,
    }
}

fn build_dict(user_words: &[String]) -> Arc<MergedDictionary> {
    let mut merged = MergedDictionary::new();
    merged.add_dictionary(FstDictionary::curated());
    if !user_words.is_empty() {
        let mut custom = MutableDictionary::new();
        for w in user_words {
            custom.append_word_str(w, DictWordMetadata::default());
        }
        merged.add_dictionary(Arc::new(custom) as Arc<dyn Dictionary>);
    }
    Arc::new(merged)
}
