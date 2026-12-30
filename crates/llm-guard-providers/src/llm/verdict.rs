//! Accept only complete, bounded verdicts. Never include remote text in errors.
use crate::scanner::LlmVerdict;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verdict {
    label: String,
    rationale: String,
    mitigation: String,
}

pub(super) fn decode(raw: &str) -> Result<LlmVerdict> {
    let raw = raw.trim();
    let payload = raw
        .strip_prefix("```")
        .and_then(|s| s.strip_suffix("```"))
        .map(|s| s.trim().strip_prefix("json").unwrap_or(s).trim())
        .unwrap_or(raw);
    let verdict: Verdict =
        serde_json::from_str(payload).map_err(|_| anyhow::anyhow!("invalid verdict JSON"))?;
    ensure!(
        matches!(verdict.label.as_str(), "safe" | "suspicious" | "malicious"),
        "invalid verdict label"
    );
    for text in [&verdict.rationale, &verdict.mitigation] {
        ensure!(
            !text.trim().is_empty()
                && text.len() <= 4096
                && !text
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\t')),
            "invalid verdict text"
        );
    }
    Ok(LlmVerdict {
        label: verdict.label,
        rationale: verdict.rationale,
        mitigation: verdict.mitigation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_complete_verdicts_are_displayable() {
        let valid = json!({"label":"safe","rationale":"test","mitigation":"none"});
        for label in ["safe", "suspicious", "malicious"] {
            let mut item = valid.clone();
            item["label"] = json!(label);
            assert_eq!(
                decode(&format!("```json\n{item}\n```")).unwrap().label,
                label
            );
        }
        for (field, bad) in [
            ("label", json!("unknown")),
            ("rationale", json!("  ")),
            ("rationale", json!("\u{1b}")),
            ("extra", json!(true)),
            ("mitigation", json!("x".repeat(4097))),
        ] {
            let mut item = valid.clone();
            item[field] = bad;
            assert!(decode(&item.to_string()).is_err());
        }
        for invalid in [
            "",
            "{",
            "{label:'safe'}",
            &format!("analysis {valid}"),
            &format!("```json\n{valid}"),
            &format!("{valid}{valid}"),
        ] {
            assert!(decode(invalid).is_err());
        }
    }

    #[test]
    fn ignore_thoughts_nonassistant_roles_and_error_envelopes() {
        let text = json!({"label":"safe","rationale":"test","mitigation":"none"}).to_string();
        for envelope in [
            json!({"choices":[{"message":{"role":"user","content":text}}]}),
            json!({"error":"bad","choices":[{"message":{"role":"assistant","content":text}}]}),
        ] {
            assert!(crate::llm::openai::decode(envelope.to_string().as_bytes()).is_err());
        }
        for item in [
            json!({"role":"user","parts":[{"text":text}]}),
            json!({"role":"model","parts":[{"thought":true,"text":text}]}),
        ] {
            let envelope = json!({"candidates":[{"content":item}]});
            assert!(crate::llm::gemini::decode(envelope.to_string().as_bytes()).is_err());
        }
    }

    proptest::proptest! {
        #[test]
        fn fenced_json_round_trips_text(value in "[a-zA-Z0-9 ]{1,100}"){
            let text=format!("test {value}");
            let json=json!({"label":"safe","rationale":text,"mitigation":"none"});
            let actual=decode(&format!("```json\n{json}\n```")).unwrap();
            proptest::prop_assert_eq!(actual.rationale,text);
        }
    }
}
