---
name: figra
description: |
  Write, audit, self-correct, and render 2D/3D mathematical diagrams in Figra DSL ("Mermaid for Math").
  Use whenever a task involves plotting functions, derivatives/tangents, definite or double integrals, polar curves, solids of revolution, 3D surfaces/projections, ODE slope fields, discrete/normal probability distributions, inequalities, or embedding ```figra blocks in Markdown/HTML/SVG.
---

# Figra Math Diagram Skill

Figra compiles compact declarative math DSL blocks (```` ```figra ````) into interactive Web `<figra-diagram>` scenes or standalone SVGs via a deterministic Rust compiler and 8-check quality audit gate.

## 1. When to Draw vs Skip

- **Draw**: function monotonicity, extrema/inflection, tangents/normals, asymptotes, definite/double/polar integral regions, solids of revolution, 3D surfaces & coordinate-plane projections, space curves/vectors, PMF/CDF, normal curves, ODE slope fields, linear-programming regions, piecewise discontinuities.
- **Skip**: purely algebraic simplifications, determinant expansions, or abstract proofs with no concrete function, curve, region, or geometric figure.

## 2. Golden Rules for First-Pass Success

1. **Let the kernel infer ranges**: Prefer `range auto` or semi-auto `range x <lo>..<hi> y auto`. Never hand-compute y-bounds for oscillating or exponential curves.
2. **Use auto 3D framing**: For 3D scenes, write `axes off` + `camera auto yaw=-52 pitch=24 proj=persp(10) axes=true`.
3. **Lock aspect ratio for circles & angles**: Add `aspect=lock` whenever circles, polar curves, vectors, or `right_angle` marks appear.
4. **Declare dependencies in topological order**: Define curves/points first, then `intersect(a, b [, selector])`, `foot`, `tangent`/`normal`, `area`, `riemann`, `scan_arrow`, `projection3d`, or `segment`. Plane geometry helpers include `centroid`/`incenter`/`orthocenter`/`circumcenter`, `incircle`/`diameter`, `lerp`/`polar`/`reflect`/`rotate`, `ellipse`, `arc`, `drops=xy`, `vector_field`, `callout`, segment `ticks`/`parallel`, multi-arc `angle marks=2`, inline `(x,y)` coordinates, and optional anonymous IDs on decorative nodes (`asymptote`, `segment`, `circle`, `arc`, `ellipse`, `polygon`, `angle`, `right_angle`, `brace`, `label`, `callout`). 3D `prism`/`pyramid`/`polyhedron` accept `point3d` IDs and `right_angle3d` draws occluded 3D right-angle squares.
5. **Keep calculus diagrams textbook-clean**: Add `scan_arrow` or `slice` only when illustrating sweep order or infinitesimal elements; because DSL labels and numeric ticks are strictly opt-in (off by default), omit `ticks=auto` on symbolic-interval proofs (`[a, b]`) or write `xticks=(1:"a", 3:"b")`. For trig curves use `xticks=pi` or `xticks=step(pi/2)`; for polar plots use `axes polar`.
6. **Labels are opt-in**: Explicitly add `x="x" y="y" origin="O"`, `ticks=auto`, or `label="..."` (standard LaTeX without outer `$`, e.g. `label="y=e^{-x}\\sin x"`) only when text should be displayed. Pass `labels: "all" | "axes" | "none"` at render time to filter labels without changing DSL.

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
```bash
# Audit DSL from stdin and inspect self_correction_prompt
cargo run -q -p figra-cli -- audit - --json <<'EOF'
size 540 360
range auto
f(x) = x^2 on -2..2, color=primary_curve, label="y=x^2"
EOF

# Render verified standalone SVG (light or dark theme)
cargo run -q -p figra-cli -- render - -o diagram.svg --theme light --strict < diagram.figra
```

## 4. Embedding in Web / Markdown

- In Markdown (VitePress, Astro, `markdown-it`, `remark`), emit a standard ```` ```figra ```` fenced block; downstream `figra/markdown` plugins render `<figra-diagram>` with automatic theme sync, scroll guard, and Lightbox zoom.
- In web apps, render the `<figra-diagram dsl="..." theme="auto" lightbox scroll-guard></figra-diagram>` Custom Element after calling `registerFigraElement()`.
