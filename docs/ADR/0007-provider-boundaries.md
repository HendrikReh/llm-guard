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
