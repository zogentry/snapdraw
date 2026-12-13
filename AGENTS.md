# SnapDraw Agent & Contributor Guide

SnapDraw is built to make chemical structure drawing feel intuitive and uncluttered compared to heavy legacy desktop editors, while serving as the native, zero-framework drawing component for upcoming open-source electronic lab notebooks (ELNs).

Start with [DESIGN.md](DESIGN.md) before modifying architecture, canvas painting, or host bindings.

## Architecture Invariants

- **Unidirectional State Ownership:** [`DrawerSession`](engine/drawer/src/session/mod.rs) (`pure Rust, 0 DOM`) owns `SceneSnapshot` and `UndoHistory`. Modal gestures live inside the exclusive `InteractionState` enum so overlapping drags, rotations, or selections are unrepresentable.
- **Immediate-Mode Canvas2D Projection:** Never reintroduce a retained-mode JS canvas scene graph. Every dirty frame clears and paints top-to-bottom in deterministic passes via `CanvasViewport`, backed lazily by revision-keyed `RenderCache`.
- **Single Action Entry & Exit Gates:** Unified `HoverPlan` plans both ghost previews and atomic clicks; `SnapChemDrawer::flush_sync_and_notify` projects DOM/canvas and drops all `RefCell` borrows before notifying host listeners.
- **Strict Rust Safety & Isolation:** Every crate in `engine/` enforces `#![forbid(unsafe_code)]` and `#![deny(clippy::all)]`. Core crates (`chem-core`, `drawer::session`) stay headless and offline with zero network calls.

## Agile Workflow & Git Discipline

- Work on short-lived, focused branches off `main` (`feat/...`, `fix/...`, `docs/...`), keeping `behavior-neutral` refactors separate from `behavior-changing` PRs.
- Use Conventional Commits with raw diff stats from `git diff --cached --numstat`:

  ```text
  <type>(scope): <intent within the broader change>

  Files:
  - `path/to/file.rs` (+X/-Y): <what changed and why>.
  ```

- Commit **PNG** figures only under `docs/figures/<name>.png` (never commit SVGs for PR figures) and embed them in PR descriptions with commit-pinned blob URLs (`?raw=true`).
- Before opening PRs, authoring tests, or creating figures, read the matching repo skill under `.agents/skills/`:
  - **PR taxonomy, format, and `<= 500`-word cap:** `.agents/skills/pr-template/SKILL.md`
  - **Screenshots, diagrams, and PNG hygiene:** `.agents/skills/visual-proof/SKILL.md`
  - **Rust integration & Playwright E2E standards:** `.agents/skills/testing-guidance/SKILL.md`

## Local Verification & Optional Git Hooks

Run the full check suite before pushing any change:

```bash
cargo fmt --all -- --check
npm run lint:rust       # native + wasm32 clippy (-D warnings)
npm run test:rust       # 106 native Rust unit & integration tests
npm run build           # ~977 KB single-file dist/index.html
npm run test:e2e        # Playwright Chromium E2E + spatial atom-label suite
```

Optional local pre-commit guard (`cargo fmt --check`, `npm run lint:rust`, blocks `.svg` files in `docs/figures/`):

```bash
git config core.hooksPath .githooks
```
