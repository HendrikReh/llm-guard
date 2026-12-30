# Hackathon context

See the [archived project materials](archive/README.md) for the documents used at the time. This repository was created for Maven’s [AI Coding Accelerator](https://maven.com/nila/ai-coding-accelerator) hackathon as a focused experiment in AI-assisted software delivery.

## Goals of This Hackathon

1. Explore how far AI coding assistants can accelerate real-world development.
2. Validate product development workflows where AI contributes to design, implementation, and docs.
3. Produce a demonstrable prompt-injection firewall within a single-day sprint.
4. Capture lessons learned about human + AI collaboration.

## How the team worked

- GPT-5 Codex handled most implementation. Claude Code reviewed and documented.
- The original AGENTS.md documented conventions, PLAN.md recorded progress and PRD.md governed scope and rubric changes.
- RepoPrompt and Context7 MCP servers kept AI agents aware of repository state.

## AI-Assisted Development Insights

### Workflow Highlights

- Requirements captured up front via PRD refinements between GPT-5 Codex and Claude Code.
- Cursor IDE hosted parallel terminals for Codex CLI and Claude Code, enabling rapid iteration.
- RepoPrompt MCP supplied curated repository slices, powering large-scale refactors (e.g., rig.rs migration).
- `just` recipes + cargo aliases standardized formatting, linting, testing, and coverage for every agent.
- Observability (`tracing`, debug flags) was prioritized early to simplify later provider debugging.

### Collaboration Lessons

- Pairing multiple AI agents with distinct strengths reduced blocker time. Humans focused on review and direction.
- Documenting conventions (`AGENTS.md`, `docs/TESTING_GUIDE.md`) minimized context loss between agent hand-offs.
- Maintaining a living plan avoided scope creep and clarified which phases were safe to trim when time-boxed.
- Local fallbacks (noop provider, dry-run health checks) kept demos functional even when real APIs misbehaved.
- Capturing pitfalls immediately in docs or ADRs prevented repeated regressions as agents rotated tasks.

## Acknowledgments

### AI Coding Accelerator Hackathon

- Instructors included [Vignesh Mohankumar](https://x.com/vig_xyz), [Jason Liu](https://x.com/jxnlco)

### Tools and technologies

- [Codex CLI (OpenAI)](https://github.com/openai/codex-cli), [Claude Code (Anthropic)](https://claude.ai)
- [RepoPrompt](https://repoprompt.com/), [Context7](https://context7.com/)
- [Cursor](https://cursor.sh)
- [Perplexity](https://www.perplexity.ai/)
- [Tower](https://www.git-tower.com/mac)
