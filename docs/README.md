# LLM-Guard Documentation

[Try the browser scanner](https://hendrikreh.github.io/llm-guard/#scanner) · [Install with Homebrew](../README.md#install-with-homebrew) · [Download for macOS](../README.md#download-for-macos-on-apple-silicon) · [Release notes](../RELEASE_NOTES.md)

The guides cover macOS on Apple Silicon and the local browser demo. The downloads are v0.10.0. Features marked as source builds require a local checkout. See the [migration guide](MIGRATION.md) before updating provider settings or rules.

## Using LLM-Guard

- [Inspector for macOS](INSPECTOR.md) covers installation, highlighted findings and comparing revisions.
- [CLI guide](USAGE.md) covers files, stdin, JSON and exit codes. See the [source CLI reference](CLI_REFERENCE.md) for all flags.
- [Provider setup](INSPECTOR.md#configure-the-same-profiles-in-yaml) explains the [YAML profiles](../llm_providers.example.yaml) shared by both tools.
- [Request preview](INSPECTOR.md#review-a-request-before-sending) shows how to edit the masked excerpt, limit findings and review the outgoing JSON.
- [Data handling and limitations](SECURITY.md) explains what stays local and what a provider can see.

## Development

- [Dependency policy and compiler floors](DEPENDENCIES.md) covers both locked builds and exceptions.

- [ARCHITECTURE.md](./ARCHITECTURE.md) — high-level system overview and data flow.
- [RULE_AUTHORING.md](./RULE_AUTHORING.md) — guidance for extending keyword/regex packs.
- [TESTING_GUIDE.md](./TESTING_GUIDE.md) — recommended test commands and coverage tips.
- [RELEASE_CHECKLIST.md](./RELEASE_CHECKLIST.md) — tasks to complete before publishing a release.
- [`ADR/`](./ADR/) — design decisions captured as lightweight ADRs.

## Planning for v1.0

- [Requirements](../PRD.md), [roadmap and Beads epic IDs](../PLAN.md) and [all 68 decisions](DECISIONS.md)
- [Target architecture](ARCHITECTURE.md#target-architecture-for-v1), [threat model](THREAT_MODEL.md) and [migration](MIGRATION.md)
- [M4 Pro release baseline](PERFORMANCE.md#first-production-release-baseline) and [detection evaluation](EVALUATION.md)
- [Historical documents](archive/README.md) and [hackathon notes](HACKATHON.md)
