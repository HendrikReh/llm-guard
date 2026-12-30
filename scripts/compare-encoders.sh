#!/bin/bash
# Run after fetching the locked native dependencies. All generated files stay in target/.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
export CARGO_TARGET_DIR="$PWD/target" CARGO_NET_OFFLINE=true
cargo metadata --format-version 1 --locked --filter-platform aarch64-apple-darwin | python3 -c '
import sys, json
metadata = json.load(sys.stdin)
nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
names = {p["id"]: p["name"] for p in metadata["packages"]}

def walk(root, skip=None):
    todo = [k for k in nodes if names[k] == root]
    seen = set()
    while todo:
        n = todo.pop()
        if n in seen:
            continue
        seen.add(n)
        for dep in nodes[n]["deps"]:
            if names[dep["pkg"]] != skip and any(k["kind"] is None for k in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    return seen

for name in ("llm-guard-providers", "llm-guard-cli", "llm-guard-core"):
    before = walk(name)
    after = walk(name, "rig-core")
    print(name, "including root", len(before), "without Rig", len(after), "difference", len(before-after))
'

# A standalone converter isolates message conversion from transport and the other adapters.
fixture=$(mktemp -d "$PWD/target/encoder.XXXXXX")
mkdir "$fixture/src"
cp Cargo.lock "$fixture/"
cat > "$fixture"/Cargo.toml <<'EOF'
[workspace]
[package]
name = "encoder"
version = "0.0.0"
edition = "2021"
[dependencies]
serde_json = "1"
rig = { package = "rig-core", version = "=0.43.0", default-features = false, optional = true }
[profile.release]
strip = "symbols"
EOF
cat > "$fixture"/src/main.rs <<'EOF'
use serde_json::json;
fn main() -> Result<(),Box<dyn std::error::Error>> {
    let context = std::env::args().nth(1).expect("context");
    #[cfg(feature="rig")]
    let messages = {
        let request = rig::completion::CompletionRequest::new(context).max_tokens(200);
        request.chat_history.into_iter()
            .map(rig::providers::anthropic::completion::Message::try_from)
            .collect::<Result<Vec<_>, _>>()?
    };
    #[cfg(not(feature="rig"))]
    let messages = json!([{"role":"user","content":[{"type":"text","text":context}]}]);
    let body = json!({"model":"review-model","system":"test","messages":messages,
                      "max_tokens":200,"temperature":0.1});
    println!("{}", serde_json::to_string_pretty(&body)?);
    Ok(())
}
EOF
cd "$fixture"
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
cargo build --offline --release
cp target/release/encoder direct
cargo build --locked --offline --release --features rig
cp target/release/encoder sdk
./direct 'synthetic review' > direct.json
./sdk 'synthetic review' > sdk.json
cmp direct.json sdk.json
rustc -V
wc -c direct sdk
size direct sdk
