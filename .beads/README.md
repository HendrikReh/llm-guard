# Issue tracking

Use `bd prime` for current context. In a linked worktree, check `bd where` before making changes. The shared database contains the modernization issues indexed in [the roadmap](../PLAN.md).

Run `bd ready --type task`, inspect a task with `bd show <id>`, and claim it with `bd update <id> --claim`. Record tests and close only completed work. See the [engineering conventions](../AGENTS.md).

Git tracks project configuration. Issues live in Dolt. A fresh clone requires the corresponding Dolt data to see the same backlog. Keep database files, local backups and credentials out of Git. Coordinate remote sync separately from source pushes.
