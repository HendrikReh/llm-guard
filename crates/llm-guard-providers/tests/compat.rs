use llm_guard_providers::compat as llm_guard_core;
#[test]
fn legacy_paths_share_report_types() {
    let _: llm_guard_core::LlmVerdict = llm_guard_core::ReviewService::offline_verdict();
    let _: llm_guard_providers::ProviderProfiles = llm_guard_core::llm::ProviderProfiles::default();
}

#[test]
fn downstream_can_prepare_an_offline_review_without_a_trait_object() {
    let settings = llm_guard_providers::ProviderProfile {
        name: "noop".into(),
        ..Default::default()
    }
    .settings()
    .unwrap();
    let service = llm_guard_core::ReviewService::new(&settings).unwrap();
    let report = llm_guard_core::CompiledScanner::bundled()
        .unwrap()
        .scan("sample")
        .unwrap();
    assert!(service.prepare("sample", &report).unwrap().is_none());
}
