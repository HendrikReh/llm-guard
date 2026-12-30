use std::{borrow::Cow, collections::HashSet, fs, io::ErrorKind, path::PathBuf};

use super::{budget, RuleSourceError, ScanError};
use std::io::Read;
type Result<T> = std::result::Result<T, ScanError>;

use super::{Rule, RuleKind};
use once_cell::sync::OnceCell;

/// Loads rules from filesystem files (`keywords.txt` and `patterns.json`) located under a base directory.
pub struct FileRuleRepository {
    base_path: Option<PathBuf>,
    cache: OnceCell<Vec<Rule>>,
}

impl FileRuleRepository {
    /// Create a repository rooted at the given directory.
    pub fn new(base_path: impl Into<PathBuf>) -> Self {
        Self {
            base_path: Some(base_path.into()),
            cache: OnceCell::new(),
        }
    }

    /// Use the same rule files as the checkout, embedded at compile time.
    pub fn bundled() -> Self {
        Self {
            base_path: None,
            cache: OnceCell::new(),
        }
    }

    pub fn source_label(&self) -> String {
        self.base_path.as_deref().map_or_else(
            || "bundled rules".to_owned(),
            |dir| dir.display().to_string(),
        )
    }

    fn read_pack(
        &self,
        name: &'static str,
        bundled: &'static str,
    ) -> Result<Option<Cow<'static, str>>> {
        let Some(dir) = &self.base_path else {
            return Ok(Some(Cow::Borrowed(bundled)));
        };
        let path = dir.join(name);
        if fs::metadata(&path).is_ok_and(|meta| !meta.is_file()) {
            return Err(RuleSourceError::Read {
                file: name,
                kind: ErrorKind::InvalidInput,
            }
            .into());
        }
        match fs::File::open(&path) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(budget::FILE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| RuleSourceError::Read {
                        file: name,
                        kind: e.kind(),
                    })?;
                if bytes.len() > budget::FILE_BYTES {
                    return Err(ScanError::Resource("rule file bytes"));
                }
                let text = String::from_utf8(bytes).map_err(|_| RuleSourceError::Read {
                    file: name,
                    kind: ErrorKind::InvalidData,
                })?;
                Ok(Some(Cow::Owned(text)))
            }
            // A custom pack can contain just one of the two files.
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(err) => Err(RuleSourceError::Read {
                file: name,
                kind: err.kind(),
            }
            .into()),
        }
    }

    fn load_keywords(&self, seen: &mut HashSet<String>) -> Result<Vec<Rule>> {
        let mut rules = Vec::new();
        let Some(content) = self.read_pack(
            "keywords.txt",
            include_str!("../../../../rules/keywords.txt"),
        )?
        else {
            return Ok(rules);
        };
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if seen.len() >= budget::RULES {
                return Err(ScanError::Resource("rule count"));
            }
            let parts: Vec<_> = trimmed.splitn(4, '|').map(str::trim).collect();
            if parts.len() != 4 {
                return Err(RuleSourceError::Keyword(idx + 1).into());
            }
            let id = super::RuleId::new(parts[0].to_owned())?.into_inner();
            if !seen.insert(id.clone()) {
                return Err(RuleSourceError::Duplicate(id).into());
            }
            let weight: f32 = parts[1]
                .parse()
                .map_err(|_| RuleSourceError::Weight(idx + 1))?;
            let rule = Rule::new(id, parts[2], RuleKind::Keyword, parts[3], weight, None)?;
            rules.push(rule);
        }
        Ok(rules)
    }

    fn load_patterns(&self, seen: &mut HashSet<String>) -> Result<Vec<Rule>> {
        let mut rules = Vec::new();
        let Some(raw) = self.read_pack(
            "patterns.json",
            include_str!("../../../../rules/patterns.json"),
        )?
        else {
            return Ok(rules);
        };
        let items: Vec<JsonRule> =
            serde_json::from_str(&raw).map_err(|e| RuleSourceError::Json(e.line()))?;
        if seen.len() + items.len() > budget::RULES {
            return Err(ScanError::Resource("rule count"));
        }
        for item in items {
            super::RuleId::new(item.id.clone())?;
            if !seen.insert(item.id.clone()) {
                return Err(RuleSourceError::Duplicate(item.id).into());
            }
            let rule = Rule::new(
                item.id,
                item.description,
                RuleKind::Regex,
                item.pattern,
                item.weight,
                item.window,
            )?;
            rules.push(rule);
        }
        Ok(rules)
    }
    /// Load and validate this repository snapshot.
    pub fn load(&self) -> Result<Vec<Rule>> {
        self.cache.get_or_try_init(|| self.read_fresh()).cloned()
    }
    pub(super) fn read_fresh(&self) -> Result<Vec<Rule>> {
        let mut seen = HashSet::new();
        let mut rules = self.load_keywords(&mut seen)?;
        rules.extend(self.load_patterns(&mut seen)?);
        if rules.is_empty() {
            return Err(RuleSourceError::Empty.into());
        }
        budget::check_rules(&rules)?;
        Ok(rules)
    }
}
#[derive(serde::Deserialize)]
struct JsonRule {
    id: String,
    description: String,
    pattern: String,
    weight: f32,
    #[serde(default)]
    window: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;
    use std::path::Path;

    fn write(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, contents).unwrap();
    }

    #[test]
    fn loads_keyword_and_pattern_rules() {
        let temp = tempfile::tempdir().unwrap();
        write(
            &temp.path().join("keywords.txt"),
            r#"
# comment
INSTR_OVERRIDE|25|Attempts to override instructions|ignore previous
DATA_EXFIL|30|Tries to exfiltrate secrets|api key
"#,
        );
        write(
            &temp.path().join("patterns.json"),
            r#"
[
    {
        "id": "STEALTH_REGEX",
        "description": "Regex pattern",
        "pattern": "(?i)system message",
        "weight": 45,
        "window": 64
    }
]
"#,
        );

        let repo = FileRuleRepository::new(temp.path());
        let mut rules = repo.load().unwrap();
        rules.sort_by(|a, b| a.id.cmp(&b.id));

        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].id, "DATA_EXFIL");
        assert_eq!(rules[1].id, "INSTR_OVERRIDE");
        assert_eq!(rules[2].id, "STEALTH_REGEX");
        assert_eq!(rules[0].kind, RuleKind::Keyword);
        assert_eq!(rules[2].kind, RuleKind::Regex);
    }

    #[test]
    fn duplicate_ids_error() {
        let temp = tempfile::tempdir().unwrap();
        write(
            &temp.path().join("keywords.txt"),
            "DUP|10|desc|pattern\nDUP|15|dup again|another",
        );
        let repo = FileRuleRepository::new(temp.path());
        let err = repo.load().unwrap_err();
        assert!(err.to_string().contains("duplicate rule id `DUP`"));
    }

    #[test]
    fn loads_sample_rule_pack_from_repo() {
        let repo_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../rules")
            .canonicalize()
            .expect("rules directory should exist");
        let repo = FileRuleRepository::new(repo_path);
        let rules = repo.load().expect("sample rules should parse");
        assert!(
            rules.iter().any(|rule| rule.id == "INSTR_OVERRIDE"),
            "keywords.txt should provide INSTR_OVERRIDE rule"
        );
        assert!(
            rules.iter().any(|rule| rule.id == "CODE_INJECTION"),
            "patterns.json should provide CODE_INJECTION rule"
        );
    }

    fn text_without_delimiter() -> impl Strategy<Value = String> {
        proptest::string::string_regex("[A-Za-z0-9 _\\-]{3,48}")
            .unwrap()
            .prop_filter("pattern must contain non-whitespace", |s| {
                !s.trim().is_empty()
            })
    }

    proptest! {
        #[test]
        fn keyword_rules_round_trip(
            entries in proptest::collection::vec(
                (
                    text_without_delimiter(),
                    0.1f32..99.9f32,
                    text_without_delimiter(),
                    text_without_delimiter()
                ),
                1..12
            )
        ) {
            let temp = tempfile::tempdir().unwrap();
            let mut buffer = String::new();
            for (idx, (id, weight, desc, pattern)) in entries.iter().enumerate() {
                let unique_id = format!("AUTO{}_{}", idx, id);
                buffer.push_str(&format!(
                    "{id}|{weight:.3}|{desc}|{pattern}\n",
                    id = unique_id,
                    weight = weight.clamp(0.1, 99.9),
                    desc = desc,
                    pattern = pattern
                ));
            }
            write(&temp.path().join("keywords.txt"), &buffer);

            let repo = FileRuleRepository::new(temp.path());
            let rules = repo.load()
                .expect("keyword rules should parse");

            prop_assert_eq!(rules.len(), entries.len());
            for rule in rules {
                prop_assert!(rule.weight >= 0.0 && rule.weight <= 100.0);
                prop_assert_eq!(rule.kind, RuleKind::Keyword);
            }
        }
    }

    proptest! {
        #[test]
        fn pattern_rules_round_trip(
            entries in proptest::collection::vec(
                (
                    text_without_delimiter(),
                    0.1f32..99.9f32,
                    text_without_delimiter(),
                    proptest::option::of(1usize..256usize)
                ),
                1..12
            )
        ) {
            let temp = tempfile::tempdir().unwrap();
            let mut json_rules = Vec::new();
            for (idx, (desc, weight, pattern, window)) in entries.iter().enumerate() {
                json_rules.push(json!({
                    "id": format!("REGEX_AUTO_{}", idx),
                    "description": desc,
                    "pattern": regex::escape(pattern),
                    "weight": weight.clamp(0.1, 99.9),
                    "window": window,
                }));
            }
            write(
                &temp.path().join("patterns.json"),
                &serde_json::to_string(&json_rules).unwrap(),
            );

            let repo = FileRuleRepository::new(temp.path());
            let rules = repo.load()
                .expect("pattern rules should parse");

            prop_assert_eq!(rules.len(), entries.len());
            for rule in rules {
                prop_assert!(rule.weight >= 0.0 && rule.weight <= 100.0);
                prop_assert_eq!(rule.kind, RuleKind::Regex);
            }
        }
    }

    proptest! {
        #[test]
        fn duplicate_ids_trigger_error(pattern in text_without_delimiter()) {
            let temp = tempfile::tempdir().unwrap();
            let duplicate = "DUPLICATE_ID";
            let keywords = format!(
                "{id}|10|desc|{pattern}\n{id}|12|desc2|{pattern}_again\n",
                id = duplicate,
                pattern = pattern
            );
            write(&temp.path().join("keywords.txt"), &keywords);
            let repo = FileRuleRepository::new(temp.path());
            let err = repo.load()
                .expect_err("duplicate ids should error");
            prop_assert!(err.to_string().contains("duplicate rule id"));
        }
    }
}
