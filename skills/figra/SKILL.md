---
name: figra
description: |
  Write, audit, self-correct, and render 2D/3D math & STEM scientific diagrams in Figra DSL ("Mermaid for Math & STEM").
  Use whenever a task involves plotting functions, calculus/geometry, physics free-body/optics/electromagnetic fields, signal envelopes, control phase portraits, ML loss surfaces/SVM margins, 3D surfaces/projections, ODE slope fields, probability distributions, or embedding ```figra blocks in Markdown/HTML/SVG.
---

# Figra Math & STEM Diagram Skill

Figra compiles compact declarative math & STEM DSL blocks (```` ```figra ````) into interactive Web `<figra-diagram>` scenes or standalone SVGs via a deterministic Rust compiler and 8-check quality audit gate.

## 1. When to Draw vs Skip

- **Draw**: calculus, geometry, probability, linear algebra, ODE slope fields, and STEM diagrams driven by coordinates, curves, vectors, fields, or 3D projections (physics free-body diagrams, dipole/vector fields, Snell refraction rays, AM/signal modulation, phase portraits, 3D loss surfaces, SVM margins, elliptical orbits).
- **Skip**: purely algebraic simplifications or abstract proofs with no concrete geometry; auto-routed topology diagrams (flowcharts, UML, system architecture, complex circuit netlists); domain-symbol diagrams (organic chemistry structures, bio pathways); and commercial BI charts.

## 2. Golden Rules for First-Pass Success

1. **Let the kernel infer ranges**: Prefer `range auto` or semi-auto `range x=<lo>..<hi> y=auto` (omitting `size` defaults to `560 360`). Never hand-compute y-bounds for oscillating or exponential curves.
2. **Use auto 3D framing**: 3D nodes automatically enable `camera auto axes=true` and turn off 2D axes (override view with `camera auto yaw=-52 pitch=24`, or opt back into 2D axes with `axes on`).
3. **Lock aspect ratio for circles & angles**: Add `lock` (`aspect=lock`) whenever circles, polar curves, vectors, or `right_angle` marks appear.
4. **Declare dependencies in topological order**: Define named curves/points (`f(x) = ...`, `point P = ...`) first when referenced later; for standalone items, omit IDs (`y = ...`, `area of f on ...`, `surface3d z = ... on -1..1`, `vector (1,2)`). Use compact flags (`dashed`, `dotted`, `hollow`, `nomarker`, `cross`, `plus`, `square`, `otimes`, `odot`, `arrow`, `caps`/`nocaps`, `wireframe`/`nowireframe`, `normalize`), short attr keys (`c=`, `f=`, `op=`, `fop=`, `w=`), color aliases (`primary`, `secondary`, `tertiary`, `aux`, `shaded`, `text`, `bg`), bare `"label"`, symmetric `span=0.7`, and v0.3 STEM shorthands (`scatter`/`polyline` with optional error bars, `spring A -- B`, `ground A -- B`).
5. **Keep calculus diagrams textbook-clean**: Add `scan_arrow` or `slice` only when illustrating sweep order or infinitesimal elements; labels and ticks remain opt-in (use `axes xy` or `axes xy ticks` for quick standard axes labels/ticks, `xticks=pi` for trig, `axes polar` for polar, `axes semilogx|semilogy|loglog` / `xscale=log10` / `yscale=log10` for log/Bode plots).
6. **Labels are opt-in**: Explicitly add `axes xy`, `x="x" y="y" origin="O"`, `ticks=auto`, or `"latex"` (standard LaTeX without outer `$`, e.g. `"y=e^{-x}\\sin x"`) only when text should be displayed. Pass `labels: "all" | "axes" | "none"` at render time to filter labels without changing DSL.

Read [`llms.txt`](../../llms.txt) for the compact syntax cheat sheet or [`docs/AI_DSL_SPEC.md`](../../docs/AI_DSL_SPEC.md) for the full specification.

## 3. Deterministic Self-Correction Workflow

Never emit unverified `figra` DSL when a Figra tool is available. Always run a compile + quality loop before finalizing:

### Option A: Via `figra-mcp` (MCP Server)
1. Call `figra_dsl_spec` if you need a syntax reminder for 2D/3D primitives.
2. Write the ```figra DSL block and call `figra_audit` (or `figra_render_svg` with `strict: true` when an SVG artifact is needed).
3. If `isError: true` or `quality_status == "fail"`:
   - Read `self_correction_prompt`, `compile.errors`, and `quality.issues` (such as `Q_EMPTY_GEOMETRY` or `Q_LABEL_OVERLAP`).
   - Fix the root cause (switch to `range auto` / `camera auto`, fix typos from `suggestions`, declare missing IDs, or adjust `pos`), then re-run `figra_audit` / `figra_render_svg`.

### Option B: Via `figra-cli` (Shell)
Use the prebuilt `figra-cli` binary from GitHub Releases (or `cargo run -q -p figra-cli --` inside the repo):
```bash
# Audit DSL from stdin and inspect self_correction_prompt
figra-cli audit - --json <<'EOF'
size 540 360
range auto
f(x) = x^2 on -2..2, color=primary_curve, label="y=x^2"
EOF

# Render verified standalone SVG (light or dark theme)
figra-cli render - -o diagram.svg --theme light --strict < diagram.figra

# Render a multi-frame storyboard SVG grid (or individual step-<n>.svg files)
figra-cli render - --storyboard --cols 3 -o storyboard.svg --strict < diagram.figra
```

## 4. Embedding in Web / Markdown

- In Markdown (VitePress, Astro, `markdown-it`, `remark`), emit a standard ```` ```figra ```` fenced block (or ```` ```figra storyboard cols=2 ```` / ```` ```figra step=2 ````); downstream `figra/markdown` plugins render `<figra-diagram>` with automatic theme sync, scroll guard, and Lightbox zoom.
- In web apps, render the `<figra-diagram dsl="..." theme="auto" lightbox scroll-guard click-highlight></figra-diagram>` Custom Element after calling `registerFigraElement()`.
- For multi-frame explanations & progressive teaching demos, annotate steps with `step=<n>`, `step=<a>..<b>`, `only=<n>`, `hidden` / `visible=false`, and `step <n> "Caption" [set a=-1] [range x=.. y=..] [camera yaw=.. pitch=..] focus=id1,id2`; display either as a side-by-side grid (`layout="storyboard" columns="2"`, or `figra_render_svg(storyboard=true)`) or step-by-step playback (`step`, `highlight`, `step-controls`, and `setStep()` / `setHighlightedNodes()` / `setNodeVisible()`).
