use llm_guard_providers::compat as llm_guard_core;
#[test]
fn legacy_paths_share_report_types() {
    let _: llm_guard_core::LlmVerdict = llm_guard_core::NoopLlmClient::verdict();
    let _: llm_guard_providers::ProviderProfiles = llm_guard_core::llm::ProviderProfiles::default();
}
