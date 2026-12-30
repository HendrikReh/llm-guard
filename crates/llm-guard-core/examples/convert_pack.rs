//! Write canonical JSON to stdout only after successful validation and compilation.
use llm_guard_core::{CompiledScanner, FileRuleRepository, RulePack};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [directory, id, version] = args.as_slice() else {
        return Err("usage: convert_pack DIRECTORY PACK_ID PACK_VERSION".into());
    };
    let pack = RulePack::from_legacy(&FileRuleRepository::new(directory), id, version)?;
    CompiledScanner::builder().build_pack(&pack)?;
    let json = serde_json::to_string_pretty(&pack)?;
    RulePack::from_json(json.as_bytes())?;
    println!("{json}");
    Ok(())
}
