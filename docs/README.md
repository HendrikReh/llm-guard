# LLM-Guard Documentation

[Try the browser scanner](https://hendrikreh.github.io/llm-guard/#scanner) · [Install with Homebrew](../README.md#install-with-homebrew) · [Download for macOS](../README.md#download-for-macos-on-apple-silicon) · [Release notes](../RELEASE_NOTES.md)

## Using LLM-Guard

- [Inspector for macOS](INSPECTOR.md) covers installation, highlighted findings and comparing revisions.
- [CLI guide](USAGE.md) covers files, stdin, JSON and exit codes.
- [Provider setup](INSPECTOR.md#configure-the-same-profiles-in-yaml) explains the [YAML profiles](../llm_providers.example.yaml) shared by both tools.
- [Request preview](INSPECTOR.md#review-a-request-before-sending) shows how to edit the masked excerpt, limit findings and review the outgoing JSON.
- [Data handling and limitations](SECURITY.md) explains what stays local and what a provider can see.

## Development

- [ARCHITECTURE.md](./ARCHITECTURE.md) — high-level system overview and data flow.
- [RULE_AUTHORING.md](./RULE_AUTHORING.md) — guidance for extending keyword/regex packs.
- [TESTING_GUIDE.md](./TESTING_GUIDE.md) — recommended test commands and coverage tips.
- [RELEASE_CHECKLIST.md](./RELEASE_CHECKLIST.md) — tasks to complete before publishing a release.
- [`ADR/`](./ADR/) — design decisions captured as lightweight ADRs.

See [hackathon notes](HACKATHON.md) for the original development workflow.
