use figra_scene::Scene;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[error("line {line}:{column} — {message}")]
pub struct DslError {
    pub line: usize,
    pub column: usize,
    #[serde(default = "default_error_code")]
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
}

fn default_error_code() -> String {
    "E_DSL_SYNTAX".to_owned()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DslCompileReport {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene: Option<Scene>,
    #[serde(default)]
    pub errors: Vec<DslError>,
    #[serde(default)]
    pub warnings: Vec<DslError>,
}

impl DslError {
    pub fn new(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            column,
            code: default_error_code(),
            message: message.into(),
            snippet: None,
            hint: None,
            suggestions: Vec::new(),
        }
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = code.into();
        self
    }

    pub fn with_snippet(mut self, snippet: impl Into<String>) -> Self {
        let s = snippet.into();
        if !s.is_empty() {
            self.snippet = Some(s);
        }
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_suggestions(mut self, suggestions: Vec<String>) -> Self {
        self.suggestions = suggestions;
        self
    }

    pub fn formatted(&self) -> String {
        let mut msg = format!(
            "line {}:{} [{}] — {}",
            self.line, self.column, self.code, self.message
        );
        if let Some(h) = &self.hint {
            msg.push_str(&format!(" ({h})"));
        }
        if !self.suggestions.is_empty() {
            msg.push_str(&format!("; did you mean: {}?", self.suggestions.join(", ")));
        }
        msg
    }
}

pub fn suggest_closest(needle: &str, candidates: &[&str], max_dist: usize) -> Vec<String> {
    let needle_low = needle.to_ascii_lowercase();
    let mut scored: Vec<(usize, &str)> = candidates
        .iter()
        .copied()
        .filter_map(|cand| {
            let d = levenshtein(&needle_low, &cand.to_ascii_lowercase());
            (d <= max_dist && cand != needle).then_some((d, cand))
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    scored.truncate(3);
    scored.into_iter().map(|(_, c)| c.to_owned()).collect()
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let n = b_chars.len();
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];

    for (i, &ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b_chars.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}
