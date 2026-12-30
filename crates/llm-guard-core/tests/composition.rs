use llm_guard_core::{
    render_report, CompiledScanner, EffectivePack, FileRuleRepository, OutputFormat, PackError,
    PackLayer, RulePack,
};
use serde_json::{json, Value};

fn layer(name: &str, id: &str, pattern: &str, overrides: &[&str]) -> PackLayer {
    let pack = RulePack::from_json(
        &serde_json::to_vec(&json!({
            "schema_version":1,"pack_id":name,"pack_version":"1","description":"test",
            "rules":[{"id":id,"description":"test","pattern":pattern,"case":"sensitive","weight":20,
            "family":"demo","detector":"keyword","enabled":true}]
        }))
        .unwrap(),
    )
    .unwrap();
    PackLayer {
        pin: pack.pin().unwrap(),
        pack,
        overrides: overrides.iter().map(|s| s.to_string()).collect(),
    }
}
fn base() -> PackLayer {
    layer("base", "A", "abc", &[])
}
fn additional() -> PackLayer {
    layer("extra", "B", "xy", &[])
}
fn replacement() -> PackLayer {
    layer("replace", "A", "xy", &["A"])
}

#[test]
fn ambiguity_stale_actions_and_wrong_order_fail() {
    for layers in [
        vec![base(), base()],
        vec![base(), layer("other", "A", "xy", &[])],
        vec![replacement(), base()],
        vec![base(), layer("other", "B", "xy", &["B"])],
        vec![base(), layer("other", "A", "xy", &["A", "A"])],
    ] {
        assert!(EffectivePack::compose(layers, &[]).is_err());
    }
    for disabled in [
        vec!["C".into()],
        vec!["A".into(), "B".into()],
        vec!["A".into(), "A".into()],
    ] {
        assert!(EffectivePack::compose([base(), additional()], &disabled).is_err());
    }
}

#[test]
fn pins_cover_version_id_and_content() {
    for field in 0..3 {
        let mut input = base();
        match field {
            0 => input.pin.id = "other".into(),
            1 => input.pin.version = "2".into(),
            _ => input.pack = layer("base", "A", "edited", &[]).pack,
        }
        assert!(matches!(
            EffectivePack::compose([input], &[]),
            Err(PackError::Pin)
        ));
    }
    let pack = RulePack::bundled().unwrap();
    let reformatted = serde_json::to_vec(&serde_json::to_value(&pack).unwrap()).unwrap();
    assert_eq!(
        pack.pin().unwrap(),
        RulePack::from_json(&reformatted).unwrap().pin().unwrap()
    );
}

#[test]
fn replacement_keeps_position_and_disable_is_final() {
    let make = |disabled: &[String]| {
        EffectivePack::compose([base(), additional(), replacement()], disabled).unwrap()
    };
    let all = make(&[]);
    let disabled = make(&["A".into()]);
    assert_eq!(all.identity(), make(&[]).identity());
    assert_ne!(all.identity().sha256, disabled.identity().sha256);
    let reversed = EffectivePack::compose([additional(), base(), replacement()], &[]).unwrap();
    assert_ne!(all.identity().sha256, reversed.identity().sha256);
    for (pack, expected) in [(&all, "A"), (&disabled, "B"), (&reversed, "B")] {
        let mut scanner = CompiledScanner::builder().build_composed(pack).unwrap();
        let report = scanner.scan("abc xy").unwrap();
        assert_eq!(report.total_findings(), 1);
        assert_eq!(report.findings[0].rule_id, expected);
        let wire: Value =
            serde_json::from_str(&render_report(&report, OutputFormat::JsonLine).unwrap()).unwrap();
        assert_eq!(wire["pack"]["overrides"], json!([["replace", "A"]]));
        assert_eq!(wire["pack"]["sha256"], pack.identity().sha256);
        scanner.reload(&FileRuleRepository::bundled()).unwrap();
        assert!(scanner.scan("abc").unwrap().pack.is_none());
    }
}
