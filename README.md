[中文](README.zh-CN.md) | English

<p align="center">
  <img src="assets/libra-logo-without-words.svg" width="128" height="128" alt="LibraLine">
</p>

# LibraLine

LibraLine is a proposed desktop companion to [Libra](https://github.com/libra-tools/libra) for developers who work across repositories with different coding agents. The question we want to answer is simple. **When a requirement changes but the code stays the same, can the next person or agent tell which work still applies?**

**This is a local macOS test build.** The [desktop editor](crates/libraline-desktop/README.md) supports rich text, nested blocks, backlinks, workspace search and two editable panes sharing one draft and undo history. Use test data. Pages save automatically in the open workspace.

**Default macOS writing interface.** The Roam-style layout opens automatically, including when Daily Notes is off. Open the document list with ⇧⌘B. Press F6 to reach buttons, Tab or Shift+Tab to move, Return to activate and Esc to go back. Use / for block commands or ⌘/ anywhere in the editor. Today groups local tasks. See [UI comparison and acceptance results](docs/ll-65-ui-acceptance.md).

The desktop interface is English only. Open Graphs and Settings with ⇧⌘, to rename the graph. Existing language preferences are ignored. Notes and graph names can use any language.

**Graph Overview** maps page links and block references in the open workspace, including drafts. Search by title, hover to inspect connections, or click a node to open its page.

**Daily Notes (macOS preview, on by default).** LibraLine creates or opens `~/.libraline` at startup. Click the workspace name to search recent local workspaces, open a folder or create a workspace. Choose **Graphs and Settings** to rename the current workspace. Press Return to save. The database stays in place. Today’s writing page appears automatically. Scroll down to edit older entries, or use ⌘/ → Go to date. A blank date stays virtual until you edit it, save it or explicitly create it. Page edits save automatically. The title format `Daily · YYYY-MM-DD` is reserved in this mode. Existing notes with matching titles appear in the stream. Restart with `--no-daily-notes` for the task home and ordinary document editing. [Usage and verification limits](docs/ll-74-daily-acceptance.md).

Type `/` at the start of a block, after whitespace, or with text selected to open the command menu. Filter with `h2` or `todo`, press Return to apply or Esc to cancel. Use ⌘/ anywhere in the editor or `//` for a literal slash.

**Today** groups tasks by local date. When no graph is open, choose Open graph or New Graph. Press Esc to return to the editor. On a saved task, use ⌘/ → Schedule to set a local date (YYYY-MM-DD) or clear it. Press Return to save the date immediately. Use ⌘/ → Today to see today’s tasks and unfinished work once each. Click a row to jump to its original block. Dates stay local and are included in workspace backups.

## Writing and navigation

- Press ⌘F to find a page or block. Return opens a result, ⌘Return creates a page with a unique title, and ⌘, goes back. Use All Pages to sort by title, block count, backlinks or revision.
- Shift-click a reference to open it beside your draft. Press ⌘J to switch panes and ⌘W to close one. Below 728 points of editor width, only the active pane is visible.
- For a read-only view, place the caret beside a block reference and choose **Preview reference** from ⌘/. Switch between Subtree, With path and Children. Press Esc to return.
- In an ordinary page, use **Mark as template** on a named parent. Move to another paragraph on that page, choose **Insert template** and search by name. Each insertion copies the children independently. The template list lasts until you switch graphs or quit.
- Use **Query pages** to combine linked pages, or Graph Overview → Local graph to explore incoming and outgoing links. **Focus mode** hides the sidebar and toolbar. Esc leaves the mode after closing any popovers.

See the [writing and navigation checks](docs/ll-93-roam-acceptance.md) for examples, limits and verification status.

## Build and launch

Run these commands from the repository root on macOS with Rust, full Xcode, the Metal toolchain and Python 3. The first build downloads dependencies. The local build has been tested on Apple Silicon. The app runs independently of the Libra CLI.

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
cargo test --locked --workspace
bundle="$(sh crates/libraline-desktop/package-mac.sh release)"
open "$bundle"
```

The ad hoc signed test app lives in a temporary directory. To keep it, copy it to your Applications folder in Finder. To uninstall, remove just the app and keep the workspace directories. For a debug session, run `cargo run --locked -p libraline-desktop`.

1. **Create or open a workspace.** A workspace corresponds to a Roam graph. Create as many as needed in separate directories and open one at a time. Press ⌘/ and choose New graph or press ⌘S on the initial draft and select a directory. Press ⌘O to reopen a directory. Its `workspace.redb` stores documents, blocks, references and local images.
2. **Edit and save.** Use ⌘N for a document, ⌘R to rename it, ⌘D to split, ⌘J to switch panes and ⌘F to search. Click a regular page title to edit it in place. Press Return or click outside to apply, or Esc to cancel. Both panes share autosave. Quitting or switching workspaces waits for pending writes.
3. **Export a readable copy.** Save the current document and press ⌘⇧M. Choose a destination for `LibraLine-<document ID>/note.md` and its relative images. References show a label or ID and omit the target content.
4. **Back up and restore.** After saving all documents, press ⌘⇧S and choose a directory for the unencrypted `workspace.json`. Press ⌘⇧O, select the backup and choose an empty directory. Press ⌘O to open the restored workspace. IDs and revisions are preserved. The copies evolve independently. Exports refuse to overwrite existing files.

**New workspaces use format 3 by default.** Close the phase-one or phase-two app, choose Upgrade graph from ⌘/, then select the original directory and a separate empty destination. Open the copy with ⌘O. JSON restore accepts versions 1 through 4 up to 512 MiB. Keep backups private. They include saved history and deleted content.

**Repository evidence is off by default.** On macOS, run `cargo run --locked -p libraline-desktop -- --repo-evidence` to create a format 4 test workspace. Use Upgrade evidence copy to upgrade a format 3 copy into an empty directory. Keep the original for older apps. Full backups include private source identifiers. Turning off the flag preserves editing and blocks delivery that depends on evidence.

**Local repository preview on macOS.** A Libra account or CLI is unnecessary for Git. In a disposable workspace, save an unfinished task, type `/Evidence` and choose Detect Git to check the source and version. Choose Later to keep writing, or Choose Git to open a standalone local test repository. The app verifies a pinned Apple Git build and its path. A matching version string alone is insufficient. Check the branch or detached HEAD, status sections and full commit IDs. Pick a commit or parent comparison, review it, then confirm. Unknown status carries no assurance of a clean worktree. Record manual evidence records an unverified note if no tool is available.

Closing the panel cancels pending reads. Registered access stays in this session. Use Unlink to remove a reference and ⌃⌘L to stop access and collaboration. Restart without the flags to keep editing with evidence disabled. For rollback, open the retained format 3 workspace separately. Keep newer work in format 4 and its backup. Already exported copies remain with their recipients.

Standard builds leave Libra repositories disabled. The redb reader is confined to synthetic test builds. Cross-document delivery requires `--cross-memory` and two explicit approvals. See the [phase five plan](docs/plan-20261231-local-repositories.md) and [tested combinations and limitations](docs/ll-56-acceptance.md).

**Owner memory.** Save a Decision block, open Memory with ⌘/ and press ⌘F. Enter searches saved records. Tab cycles through categories. Select an original with the arrow keys and press ⌘Enter to review scope, summary and optional dependency IDs. Enter confirms. Use ⌘Backspace for withdrawal, ⌘L to locate a source and ⌘, to return. After an upgrade or restore, review historical decisions and confirm them again before sharing.

**Cross-document excerpts are off by default.** Start the [desktop experiment](crates/libraline-desktop/README.md#限时跨文档摘录实验) with `--cross-memory`. In Search memory, select a confirmed decision and press ⌘G. Check the target task ID and revision, write only the rule and scope needed, then approve. Select the excerpt again in the target handoff. Access lasts at most 30 minutes. Withdrawal stops future delivery. See the [phase-three validation record](docs/ll-33-acceptance.md).

**Task handoff is experimental.** Convert a paragraph to a task and save it. Use ⌘/ → Delegate to rehearse locally or Connect agent to [pair in a private terminal](crates/libraline-mcp/README.md). Each connection sees only the saved versions you select. Access starts read-only. Optional writes append reports and proposals. An external model may receive the approved material. Use synthetic tasks first and disable unrelated client tools.

Use Collaboration to compare proposals with the current task and record a decision. Save changed requirements to flag proposals that depend on older versions. Automatic excerpts in Memory stay private. Filtering can miss sensitive text. Use Lock collaboration to disconnect and end prior grants after checking them. In Handoff, select the history to include and preview the Markdown before exporting or authorizing a new connection. Copies already delivered cannot be recalled.

See the [editor plan](docs/plan-20261230-work-note.md), [collaboration plan](docs/plan-20261230-agent-collaboration.md) and [acceptance results](docs/ll-22-acceptance.md). The following sections describe the longer-term product direction.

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
