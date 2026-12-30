# Architecture decisions

## Accepted direction for v1.0

- [0005 — Compiled synchronous scanner and library boundaries](0005-engine.md)
- [0006 — Versioned packs, evidence and candidate scoring](0006-evidence.md)
- [0007 — Shared provider request and credential boundaries](0007-provider-boundaries.md)

The [decision register](../DECISIONS.md) maps all accepted choices to [roadmap epics](../../PLAN.md). These decisions specify the target. For the shipped system see [architecture](../ARCHITECTURE.md).

## Historical context

- [0001 — Heuristic scoring](0001-heuristic-risk-scoring.md). The legacy formula includes length normalization and family dampening. There is no shipped synergy bonus.
- [0002 — Workspace separation](0002-workspace-architecture.md). WebAssembly and the standalone Inspector workspace arrived later.
- [0003 — Optional LLM integration](0003-optional-llm-integration.md). v0.10.0 mixes Rig and direct clients.
- [0004 — Aho-Corasick and regex matching](0004-aho-corasick-regex-detection.md). Tail mode reads whole snapshots.

Use the [template](0000-adr-template.md) to record context, decision, alternatives, consequences and verification. Link replacements from this index and identify which release implements each decision.
