---
name: testing-guidance
description: Rust unit/integration and Playwright Chromium E2E testing standards for SnapDraw (lightest real path, mutation-killing assertions, offline determinism).
---
# SnapDraw Testing Guidance

Keep SnapDraw's test suite fast, offline, deterministic, and focused on real user and API boundaries.

## Where to Put Tests

1. **Pure logic & FSM behavior -> headless Rust (`npm run test:rust`):**
   - Exercise [`DrawerSession`](../../engine/drawer/src/session/mod.rs) and [`SnapChemDrawer`](../../engine/drawer/src/drawer.rs) directly for pointer sequences, hover previews, bond cycling, undo/redo, valence validation, selection clearing, fragment ownership, and SVG/MOL/SDF/CDXML/v3 export math.
   - Pure Rust tests run across `106+` cases in under 1 second without launching a browser.
2. **Canvas2D painting, DOM overlays, clipboard & persistence -> Playwright Chromium (`npm run test:e2e`):**
   - Extend [tests/drawer-e2e.mjs](../../tests/drawer-e2e.mjs) or [tests/atom-label-spatial-e2e.mjs](../../tests/atom-label-spatial-e2e.mjs) against the real compiled single-file `dist/index.html`.
   - Use pixel inspection, SVG/PNG export geometry checks, and `window.snapdraw` state inspection rather than fragile CSS selector polling.

## Assertion Strength Rules

- **Mutation check:** Ask what real regression would fail the test (flipped boundary, skipped `clear_selection()`, broken theme token, overlapping bond-to-label gap). If a trivial `true` return would still pass, strengthen the assertion.
- **Test real boundaries:** Compare against domain invariants (e.g., orthogonal label clearance, transparent `alpha == 0` background + dark strokes on light-mode PNG copy, valid valence charge resolution) rather than mirroring internal implementation steps.
- **No hangs or network dependencies:** All tests must pass 100% offline with bounded Playwright timeouts and zero external hosts.
- **Both `lint:rust` targets required:** Always run native and `wasm32-unknown-unknown` Clippy with `-D warnings` (`npm run lint:rust`).
