# llm-guard-credentials

Credential references and macOS Keychain access for LLM Guard. Tested on macOS with Apple Silicon, Rust 1.95 and stable. MIT licensed.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use llm_guard_credentials::{CredentialStore, SystemStore};
    let _store: &dyn CredentialStore = &SystemStore;
    // Resolve only an explicitly chosen reference after validating the destination.
    Ok(())
}
```

See the [project documentation](https://github.com/HendrikReh/llm-guard/tree/main/docs) for limitations and migration guidance.
