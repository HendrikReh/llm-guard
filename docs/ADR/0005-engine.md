# ADR 0005 — Compile an independent, synchronous scanner

Accepted for v1.0 on 2026-12-30. Extends [ADR 0002](0002-workspace-architecture.md).

## Context

The native core pulls in HTTP, Rig and Tokio. The current async scanner optionally prepares matchers. Inspector blocks on compilation and scanning, while the browser constructs an unprepared scanner on every request. Most scanning work is CPU-bound.

## Decision

An application resolves rule sources, validates a pack and constructs an immutable scanner. Construction returns typed errors before reading stdin. A successful instance owns all compiled matchers and can be shared across threads. Replacing rules creates a new instance. A failed reload leaves the last valid instance intact and reports the failure explicitly.

Keep domain types, detection and scoring in a safe Rust core. Use private fields, validated constructors and checked deserialization for identifiers, spans, bounded scores, limits and thresholds. Validate byte boundaries against the original input. Use non-exhaustive typed errors where callers must distinguish causes. Keep contextual presentation in the application.

Extract provider clients and async I/O first. Give rules and reporting clear internal boundaries, then extract crates when packaging, dependency or reuse measurements justify the cost. Keep platform-specific credential access in a macOS adapter. Expose a small documented builder and report surface, with explicit traits for detectors and scoring strategies. Keep matcher internals private. Defer dynamic plugins.

## Consequences and verification

Callers must handle initialization failure and explicit reload. Cost moves to preparation and is paid once per pack. Compare cold construction and repeated scans separately. Check the native scanner dependency tree, external consumer examples, Send and Sync, concurrent determinism, invalid pack handling and CLI/Inspector/WASM parity before retiring the legacy API. Start with sequential execution and profile before adding parallelism.
