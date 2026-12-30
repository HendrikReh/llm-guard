# llm-guard-providers

Optional, explicitly prepared model reviews for LLM Guard. Tested on macOS with Apple Silicon, Rust 1.95 and stable. MIT licensed.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use llm_guard_providers::{ProviderProfile, ReviewService};
    let settings = ProviderProfile { name: "noop".into(), ..Default::default() }.settings()?;
    let service = ReviewService::new(&settings)?;
    let report = llm_guard_core::CompiledScanner::bundled()?.scan("hello")?;
    assert!(service.prepare("hello", &report)?.is_none());
    Ok(())
}
```

See the [project documentation](https://github.com/HendrikReh/llm-guard/tree/main/docs) for limitations and migration guidance.
