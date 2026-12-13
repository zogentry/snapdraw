# SnapDraw

> **Part of a larger chemistry ELN project:** `snapdraw` and its companion procedure compiler [`chem-protocol-dsl`](https://github.com/zogentry/chem-protocol-dsl) are two standalone open-source building blocks extracted from a larger chemistry ELN codebase. This `v1` release is focused on making chemical drawing feel intuitive with minimal UI clutter, while serving as the native embeddable editor for upcoming public electronic lab notebooks.

An offline, browser-first chemical structure drawing editor compiled completely to **Rust + WebAssembly** (`~977 KB` self-contained single-file `dist/index.html`). Zero JavaScript chemistry canvas frameworks, zero TypeScript runtime dependencies, and zero backend/network calls—just Canvas2D vector rendering, SMARTS functional-group perception, automatic 2D coordinate cleanup, and publication-grade chemical file export.

**Live Demo:** [https://zogentry.github.io/snapdraw/](https://zogentry.github.io/snapdraw/)

## Highlights

- **Pure-Rust Chemical Engine in the Browser:** Graph editing, ring/spiro/fused placement planners, stereochemistry (`R`/`S`, `E`/`Z`), SMARTS naming/substructure search, 2D coordinate cleanup, and rendering run deterministically inside one WASM binary.
- **Publication-Grade Label & Bond Geometry:** Clash-aware atom labels (`CO2Et`/`EtO2C`, `SO3H`/`HO3S`, stacked ring `NH`, compact `O⁻`/`N⁺`/`H3N⁺` superscripts), optically centered Canvas2D baselines, flush diagonal double/triple bond clipping, and WCAG AA contrast-verified CPK palettes across Light, Dark, Mocha, Nord, and System themes.
- **Zero-Install Portability:** Builds into a single static `dist/index.html` (`< 1 MB`) that opens offline, auto-saves to `localStorage`, and supports named `.snapdraw` project save/open.

## Architecture

See [DESIGN.md](DESIGN.md) for the state-machine, immediate-mode Canvas2D, and zero-framework architecture.

```text
  Browser DOM + Canvas2D (index.html + src/boot.js)
         │
         ▼  (single WASM module)
  engine/wasm-app          Standalone bootstrap, curated examples, named .snapdraw I/O, theme switcher
    └── engine/drawer      Pure-Rust InteractionState FSM, RenderCache, undo/redo, Canvas2D + SVG/PNG/MOL/SDF/CDXML export
          ├── engine/chem-core         Scene graph, ring planners, valence checks, stereo, parsers, 2D clean
          ├── engine/web-ui            Atom-label solver, Canvas2D viewport, SMARTS naming, ring catalog
          ├── engine/bond-geometry     Bond stroke geometry, wedges/hashes, double/triple offsets
          ├── engine/rotation-gesture  Pivot-aware continuous dial & 15° angular snapping
          └── engine/ui-primitives     Shared controls, Phosphor SVG icons, semantic theme tokens
```

## Key Gestures & Shortcuts

- **Hover Preview:** Hover any atom or bond midpoint to preview the exact bond extension, spiro vertex sharing, bond-centered ring fusion, or next double/triple cycle step before clicking.
- **Ring Placement:** Keys `3`–`8` or the ring palette; clicking a vertex shares one atom (spiro), while clicking a bond midpoint fuses cleanly along that bond as a single undoable edit.
- **Selection & Transforms:** Box marquee or freeform lasso selection, `Shift+Click` modifier toggles, double-click component selection, smooth rotation dial drag, `15°` click/arrow rotation, and horizontal/vertical mirror flips. Active selection clears cleanly on the first non-selection drawing action.
- **Atom Labels & Counterions:** Hover any atom and press `H/C/N/O/S/P/F/L/B/I` for instant assignment, `+`/`-` for formal charge (with live hypervalence highlighting), or `Space` to search functional groups and inorganic counterions.
- **Clipboard & Files:** `⌘V` / `Ctrl+V` pastes SMILES, MOL, or `.snapdraw` JSON directly onto the canvas; `Copy → PNG` writes a transparent light-mode PNG directly to the clipboard; right-click any atom or bond for context actions.

## Supported Formats

| Direction | Formats |
| --- | --- |
| **Import / Paste** | SMILES, MOL V2000, SDF, CDXML, `.snapdraw` JSON |
| **Export / Copy** | Vector SVG, Transparent Light-Mode PNG, SMILES, MOL V2000, SDF, CDXML, `.snapdraw` JSON |

## Local Build, Test & Preview

Prerequisites: Rust toolchain with `wasm32-unknown-unknown` target, `clippy`, `rustfmt`, Node.js 20+ (`esbuild` + `playwright`), and `wasm-opt` (`binaryen`).

```bash
# Install Node build & Playwright dependencies
npm ci

# Lint Rust (native + wasm32) with -D warnings
npm run lint:rust

# Run all 106 native Rust unit & integration tests
npm run test:rust

# Build self-contained single-file dist/index.html (~977 KB)
npm run build

# Serve locally on http://127.0.0.1:4173
npm run preview

# Run Playwright Chromium E2E & atom-label spatial geometry suites
npm run test:e2e

# Or run the full verification suite (lint + Rust tests + build + E2E)
npm test
```

## Contributing

Read [AGENTS.md](AGENTS.md) and [DESIGN.md](DESIGN.md) for architecture rules, PR conventions ([`.agents/skills/`](.agents/skills)), and local verification steps. You can also opt into the local pre-commit check with `git config core.hooksPath .githooks`.

## License

[MIT](LICENSE)
