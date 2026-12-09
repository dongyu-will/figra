# Design System (Figra Runtime SDK · Review Workbench · Demo)

> Visual, semantic-token, and interaction baseline, referenced on demand from [`AGENTS.md`](AGENTS.md).

## 1. Semantic Palette & Tokens

- **Semantic Color Roles** ([`crates/figra-scene/src/style.rs`](crates/figra-scene/src/style.rs), [`web/src/sdk/palette.ts`](web/src/sdk/palette.ts)): Rust core emits `ColorRole` values (`canvas_bg`, `axis`, `grid`, `primary_curve`, `secondary_curve`, `tertiary_curve`, `accent`, `auxiliary`, `shaded_fill`, `point_fill`, `point_stroke`, `label_text`) plus optional `#RGB`/`#RRGGBB`/`#RRGGBBAA` hex overrides validated at the scene boundary. Never hardcode palette tables in components—resolve all scene colors through `resolveColor(spec, theme, overrides)` in [`web/src/sdk/palette.ts`](web/src/sdk/palette.ts).
- **Theme Switching (`light` / `dark`)**: Runtime SDK selects `LIGHT_PALETTE` vs `DARK_PALETTE` from the `theme` attribute/option (`ThemeMode`). Workbench and demo pages mirror light/dark surfaces via `body.dark` CSS custom properties (`--bg`, `--surface`, `--border`, `--text`, `--muted`, `--accent`, `--stem-bg`) in [`web/src/demo/demo.css`](web/src/demo/demo.css).
- **Style Primitives**: Stroke widths, dash presets (`solid`, `dashed`, `dotted`), hatch/dot fill patterns, and point marker defaults (`radius_px: 3.8`) are defined once in [`crates/figra-scene/src/style.rs`](crates/figra-scene/src/style.rs).

## 2. Surface Scope Matrix

| Surface | Condition & Layout | Local Rules & Overrides | Source |
| --- | --- | --- | --- |
| Production SDK (`<figra-diagram>`, `FigraView`) | Responsive host container; Canvas 2D + `.figra-labels` overlay + optional `<dialog class="figra-lightbox">` | Native `dsl` attribute, `ResizeObserver` sizing, `theme="light\|dark\|auto"`, `scroll-guard`, browser SVG/PNG export; inject base stylesheet once via `ensureFigraBaseStyles()` | [`web/src/sdk/styles.ts`](web/src/sdk/styles.ts), [`web/src/sdk/figra-view.ts`](web/src/sdk/figra-view.ts), [`web/src/sdk/figra-element.ts`](web/src/sdk/figra-element.ts), [`web/src/sdk/lightbox.ts`](web/src/sdk/lightbox.ts) |
| M3 Batch Review Workbench | Split pane workspace; single-column stack at `@media (max-width: 1080px)` | Uses host `--bg`/`--surface`/`--border`/`--accent` tokens; AI repair modal sits at `z-index: 50` | [`web/src/workbench/workbench.css`](web/src/workbench/workbench.css), [`web/src/workbench/review-workbench.ts`](web/src/workbench/review-workbench.ts) |
| Local Demo & DSL Studio | Max `1440px` container, sticky topbar (`z-index: 20`), `@media (max-width: 960px)` | 3 topbar tabs (`gallery`, `review`, `dsl`), width presets (`360px`, `500px`, desktop `auto`), theme toggle | [`web/index.html`](web/index.html), [`web/src/demo/demo.css`](web/src/demo/demo.css), [`web/src/demo/main.ts`](web/src/demo/main.ts) |

## 3. Canvas Overlay, Typography & Accessibility

- **Layering & Overlay Hygiene**: `.figra-view` establishes `position: relative; overflow: hidden; user-select: none`. `.figra-labels` sits flush (`inset: 0`) with `pointer-events: none` so canvas hit-testing (`hit_test`) stays unobstructed unless `.figra-label-draggable` is active in workbench mode. `.figra-hud` pins to top-right (`8px`, pill radius `999px`) with a `120ms` opacity transition.
- **Typography & KaTeX Labels**: UI chrome uses system sans-serif stack; `.figra-hud` and DSL editors use monospace stacks (`ui-monospace`). Math strings render through KaTeX (`renderMathText` in [`web/src/sdk/math-text.ts`](web/src/sdk/math-text.ts)) with real DOM metrics fed into [`crates/figra-core/src/placement.rs`](crates/figra-core/src/placement.rs) for 8-direction collision-free placement.
- **Keyboard Focus**: `.figra-view:focus-visible` renders an explicit `2px` focus outline (`outline-offset: 2px`).

## 4. Visual Quality & Verification Floors

- **Deterministic Geometry & Label Floor**: [`crates/figra-core/src/quality.rs`](crates/figra-core/src/quality.rs) enforces zero `fail` ratings across [`fixtures/benchmark/math_suite_16.jsonl`](fixtures/benchmark/math_suite_16.jsonl) (16/16), [`fixtures/benchmark/calculus_26.jsonl`](fixtures/benchmark/calculus_26.jsonl) (26/26), and all JSON fixtures (`Q_EMPTY_SCENE`, `Q_EMPTY_GEOMETRY`, `Q_DEGENERATE_AREA`, `Q_CLIPPED_ANCHOR`, `Q_LABEL_OVERLAP`, `Q_LABEL_CLIPPED`, `Q_LABEL_CURVE_COLLISION`, `Q_ASPECT_DISTORTION`).
- **Live Browser Verification**: After UI or renderer edits, run `pnpm --dir web dev` and inspect light + dark themes across the 3 preset widths (`360px`, `500px`, desktop `auto`); static builds do not replace visual inspection.
