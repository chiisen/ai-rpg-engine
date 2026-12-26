//! 驗證錯誤與警告。訊息給 AI 讀，用繁體中文，盡量附上修正提示。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Issue {
    /// 錯誤代碼，例如 unknown_reference。
    pub code: String,
    /// 出錯的位置，例如 maps/village_01.legend.C.chest。
    pub path: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// 機器可套用的建議修法：apply_changes 的 changes 陣列。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<Box<serde_json::Value>>,
}

impl Issue {
    pub fn new(code: &str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            path: path.into(),
            message: message.into(),
            hint: None,
            fix: None,
        }
    }
    /// 附上建議修法（apply_changes 的 changes）。
    pub fn fix(mut self, changes: serde_json::Value) -> Self {
        self.fix = Some(Box::new(changes));
        self
    }
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        let h = hint.into();
        if !h.is_empty() {
            self.hint = Some(h);
        }
        self
    }
}

/// 驗證結果。
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Report {
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
    pub fn error(&mut self, issue: Issue) {
        self.errors.push(issue);
    }
    pub fn warn(&mut self, issue: Issue) {
        self.warnings.push(issue);
    }
}

/// 找出與 target 最相近的幾個候選字，給「相近的 ID」提示用。
pub fn suggest<'a, I: IntoIterator<Item = &'a str>>(target: &str, candidates: I) -> String {
    let mut scored: Vec<(usize, &str)> = candidates
        .into_iter()
        .map(|c| (edit_distance(target, c), c))
        .collect();
    scored.sort();
    let limit = (target.chars().count() / 2).max(2);
    let near: Vec<&str> = scored
        .iter()
        .filter(|(d, _)| *d <= limit)
        .take(3)
        .map(|(_, c)| *c)
        .collect();
    if near.is_empty() {
        let all: Vec<&str> = scored.iter().take(8).map(|(_, c)| *c).collect();
        if all.is_empty() {
            String::new()
        } else {
            format!("現有的 ID：{}", all.join("、"))
        }
    } else {
        format!("相近的 ID：{}", near.join("、"))
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// ID 格式：^[a-z][a-z0-9_]{0,47}$
pub fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    id.len() <= 48 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_format() {
        assert!(valid_id("potion_hp"));
        assert!(valid_id("a1"));
        assert!(!valid_id("1a"));
        assert!(!valid_id("Potion"));
        assert!(!valid_id("a-b"));
        assert!(!valid_id(""));
    }

    #[test]
    fn suggestion() {
        let s = suggest("sword_irn", ["sword_iron", "potion_hp"]);
        assert!(s.contains("sword_iron"));
    }
}
