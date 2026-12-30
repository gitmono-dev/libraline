[中文](README.zh-CN.md) | English

# LibraLine

LibraLine is a proposed desktop companion to [Libra](https://github.com/libra-tools/libra) for developers who work across repositories with different coding agents. The question we want to answer is simple. **When a requirement changes but the code stays the same, can the next person or agent tell which work still applies?**

**Status** · Phase one is in development for macOS. The [desktop editor](crates/libraline-desktop/README.md) supports split views. Drafts live in memory and are lost on exit. Run `cargo test --locked` to check the [document core](crates/libraline-core/README.md), editor commands and test windows.

## A handoff across two repositories

Imagine an API and its client. Halfway through implementation, the team decides that the client may display only a redacted summary. Neither repository has a new commit.

1. In a **Work Note**, link each task block to a specific revision of its instructions, the selected commits and any relevant sessions or diffs. Keep proposals on the block that requested them.
2. Revise the display requirement. Flag proposals that relied on the earlier wording and preserve unrelated work. A developer decides what to keep.
3. Save the confirmed rule as **project memory** with its source, scope and status. Preview the exact Markdown that the next agent will receive. Share only the approved summary with the client repository.

The first experiment would compare this workflow with an issue, Markdown or `AGENTS.md`, and a pull request. Measure time to the first correct next step, missed constraints and the effort of keeping records current.

## Design boundaries

- **Local by default.** Start with two related repositories and a manually selected Markdown file or architecture decision record (ADR). Links grant no access. An unrelated repository should see neither private titles nor backlink counts. Revocation stops future access but cannot recall exported copies.
- **Libra owns repository history and agent capture.** Read documented, machine-readable CLI output when available. Keep manual entry available if a capability is missing. Opening a repository must leave configuration, hooks and private databases untouched.
- **LibraLine owns the work document.** Keep stable block IDs, revisions and permissions independent of the editor. The macOS prototype uses GPUI Kit and gpui-rich. Both panes share a single in-memory document session in the core.

The initial experiment uses Markdown handoff. Automated agent execution, cloud sync, migration of the old UI and changes to `libra agent mcp` are outside its scope.

## Planning

Copy the [Chinese plan template](docs/plan-template.md) to `docs/plan-YYYYMMDD-topic.md`. Define the user task, comparison workflow and acceptance checks before recording results.

## License

[Apache-2.0](LICENSE). See [license scope and upstream notices](LICENSES/README.md) for the template adapted from Libra.
