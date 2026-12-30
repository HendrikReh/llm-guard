# ADR 0007 — Share the exact provider request

Accepted for v1.0 on 2026-12-30. Revises the integration direction of [ADR 0003](0003-optional-llm-integration.md).

## Context

The CLI can invoke the Rig SDK while Inspector separately builds provider requests. Azure preview encoding omits a configured token limit. Independent provider resolution and credential handling increase the cost of adding and reviewing providers.

## Decision

Centralize capability descriptions for authentication, endpoint and deployment support, structured output, timeouts and retries. Resolve settings and consent first. A shared review service applies the disclosure policy, masks before cutting the excerpt, validates edits and serializes the final request. Show the resolved destination, model, body, retry policy and redacted header summary. Seal the destination and request body for execution. Editing invalidates confirmation.

Inspector confirms each request. CLI invocation must explicitly enable review and identify a trusted destination. Both paths use the same validated request and transport. Keep local excerpts within 240 characters. Limit default outbound text to 800 masked characters and eight finding summaries. Allow withholding all metadata independently of local reporting. Exclude local finding excerpts. Recheck the character limit after masking. Validate output structure, allowed labels and body size before display. Never use model text as a command.

Use Keychain and environment references through a credential adapter. Restrict HTTP and retries per the [threat model](../THREAT_MODEL.md). Normalize settings once, including empty environment values. Consolidate the duplicate provider interfaces after caller migration.

## Consequences and verification

Prototype one Rig-backed provider over direct HTTP with synthetic local mocks. Compare URL, headers, body, token limits, errors, timeouts, redirects, dependencies, code size and maintenance burden. Document the result and retain Rig if its benefits justify it. The decision to run the experiment does not authorize removal by itself. Require parity for each provider before retiring its previous implementation.

## Anthropic comparison on Apple Silicon, 2026-12-30

**Retain Rig in production for this batch.** The text-only Anthropic request is straightforward to encode directly. Changing only this adapter would leave the full dependency graph in place and create a second convention for encoding these three providers. Keep the direct implementation as a test fixture. Revisit removal after comparing OpenAI Responses and Azure deployments, including output format and API version handling. Require preview, CLI and migration parity for each.

The [loopback comparison](../../crates/llm-guard-providers/src/llm/review/tests/direct_http.rs) builds a direct reqwest request independently of Rig and compares it with the production prepared request. Both use the same masked context, transport and response decoder. Rig 0.43.0 supplies the message conversion and default API version in the production path. The local mock establishes agreement for the fixtures. It cannot confirm live service compatibility.

| Check | Result for both paths |
| --- | --- |
| Destination and authentication | POST to the base path plus `/v1/messages`. Equal request headers including JSON content type, synthetic `x-api-key` and default `2023-06-01` or custom version. |
| Payload | Byte-identical pretty JSON with a system instruction, one user text block, temperature 0.1 and `max_tokens` 200. Tested explicit and default models, masked Unicode input, included and withheld scan details. |
| Decoding | Same label, rationale and mitigation. Malformed success response returns a generic error. |
| Failures and retries | HTTP 401 and 307 each stop after one attempt. Zero redirect target hits. HTTP 429 and 503 each stop after two attempts with one retry enabled. Matching errors omit the response body and key. |
| Timeout | A silent loopback listener with a one-second timeout and zero retries receives one connection per path. Both report a request timeout. |

The locked normal-dependency graph for `aarch64-apple-darwin` contains 172 packages reachable from providers, 194 from the CLI and 26 from core, counting each root. Omitting all Rig edges in that graph leaves 145, 175 and 26 respectively. These are reachability estimates with the existing feature resolution. **Replacing only Anthropic removes zero packages.**

On an M4 Pro with Rust 1.100.1, stripped release executables for the isolated text conversion measured 394,576 bytes direct and 856,432 bytes with Rig, a difference of 461,856 bytes. The two programs emitted identical JSON for the same synthetic argument. They share envelope construction and omit the HTTP stack, response decoder and other providers. These sizes describe this fixture alone. We measured neither application binary savings nor latency.

The direct implementation owns the text block schema, version default and any future wire changes. Rig provides typed conversion and shared conventions, but already needs provider-specific request shaping and adds a conversion failure path. Neither approach removes our responsibility for validation, credentials, masking, redirects or bounded reads. Keep those responsibilities shared.

Reproduce from the checkout root with the locked crates cached. The script creates an isolated project under `target/`, seeds it with the workspace lock and builds offline. The test only contacts loopback.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo test --locked -p llm-guard-providers --lib direct_http -- --include-ignored
bash scripts/compare-encoders.sh
```
