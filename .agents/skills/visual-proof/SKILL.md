---
name: visual-proof
description: Visual proof rules for SnapDraw PR screenshots, spatial geometry plots, and architecture diagrams (PNG-only under docs/figures/, high contrast, mandatory visual inspection).
---
# Visual Proof Guide

Every PR touching canvas rendering, UX gestures, theme contrast, exports, or architecture documentation should include a visual proof PNG committed on the branch.

## Format & Location

- Save screenshots or figures as **`.png`** (never `.svg`) under `docs/figures/<concise-name>.png`.
- Embed in the PR description using the full 40-character commit SHA so images resolve reliably after merge or branch deletion:

  ```markdown
  <img src="https://github.com/zogentry/snapdraw/blob/<full-40-char-sha>/docs/figures/<name>.png?raw=true" width="760" alt="<description>" />
  ```

## Visual Quality Rules

1. **Always visually inspect every generated `.png`** before committing or opening the PR. Reject clipped text, overlapping labels, crossed arrows, or illegible colors.
2. **High contrast:** Dark text (`#111827`–`#181818`) on light backgrounds (`#FFFFFF` / `#F8FAFC`); verify Dark/Mocha canvas proofs show clear contrast between selection underglow, labels, and skeleton bonds.
3. **Zero baked-in clutter:** Keep raw file paths, `.env` values, raw SMILES dumps, and internal tracker strings out of figures — put detailed metrics or commit hashes in the markdown text around the image.
4. **Architecture & plot figures (`300 dpi`):** Leave generous padding inside rounded boxes, route orthogonal connectors around boxes without crossing unrelated nodes, and export cleanly with `bbox_inches="tight"`.
