# Figra

> **AI 原生声明式数理与理工科科学绘图语言与纯 Rust / WASM 引擎——「AI 时代的数理与理工科版 Mermaid」。**

[**在线 Playground**](https://dongyu-will.github.io/figra/) · [English README](./README.md) · [AI 出图规范](./docs/AI_DSL_SPEC.md) · [生态集成指南](./docs/INTEGRATIONS.md) · [LLM 评测基准](./benchmarks/README.md) · [LLM 速查 (`llms.txt`)](./llms.txt) · [产品路线图](./PRODUCT.md)

Figra 能把紧凑、人类与大模型都易读易写的科学绘图 DSL（```` ```figra ````）实时渲染为网页端可交互的 2D / 3D 理工科图形——覆盖微积分、几何、物理力学/光学/电磁、信号与控制、机器学习与天体轨道——原生集成 KaTeX 公式标注、自动视口推导，并内置**确定性出图质检门禁**以驱动大模型自愈重试闭环。

<table>
  <tr>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/damped-sine-dark.svg" />
        <img src="./docs/assets/damped-sine-light.svg" alt="阻尼正弦正负面积" />
      </picture>
      <br /><sub><b>2D 微积分</b> · 分段积分面积与自动视口</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/paraboloid-proj-dark.svg" />
        <img src="./docs/assets/paraboloid-proj-light.svg" alt="3D 抛物面与坐标面投影" />
      </picture>
      <br /><sub><b>3D 曲面与投影</b> · 自动取景相机</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/polar-lune-dark.svg" />
        <img src="./docs/assets/polar-lune-light.svg" alt="极坐标月牙形积分域" />
      </picture>
      <br /><sub><b>极坐标区域</b> · 极径穿线与极角弧</sub>
    </td>
  </tr>
</table>

## 核心特性

1. **面向 LLM 容错的声明式 DSL**：自动规范化大模型常见书写习惯（`x**2`、`|x|`、`π`、`\frac`、`\sqrt`、`e^{-x}`、上标 `x²`、隐式乘法及函数别名），并通过 `range auto` / `camera auto` 自动推导最佳视野。
2. **确定性质检与自愈闭环**：单次编译返回全量行号/列号诊断与编辑距离拼写建议（`suggestions`），并同步执行 8 类几何与排版质检（[`crates/figra-core/src/quality.rs`](./crates/figra-core/src/quality.rs)），自动生成 `self_correction_prompt`。
3. **纯 Rust `#![forbid(unsafe_code)]` 统一内核**：静态配图与动态交互（参数滑块 `param`、拖拽几何点、2D 平移缩放、3D 轨道旋转）共用同一套拓扑 DAG 求值器与平台无关 `DisplayList`。
4. **KaTeX 真实度量 + 8 方向避让标注**：通过极薄 `LabelMeasurer` 接口读取真实公式宽高，在 8 个方位自动寻找无遮挡位置放置标注。

## 快速示例

```figra
size 540 360
range x 0..3*pi y auto
axes grid=true x="x" y="y" origin="O"

f(x) = e^{-x}\sin x on 0..3*pi, color=primary_curve, label="y=e^{-x}\\sin x", param=1.1
area A1 between f and 0 on 0..pi, fill=shaded_fill, fill_opacity=0.28
area A2 between 0 and f on pi..2*pi, fill=accent, fill_opacity=0.28
area A3 between f and 0 on 2*pi..3*pi, fill=shaded_fill, fill_opacity=0.28
```

3D 曲面、旋转体与空间向坐标面投影同样只需几行文本：

```figra
size 540 380
range x -2..2 y -2..2 aspect=lock
axes off
camera auto yaw=-52 pitch=25 proj=persp(10) axes=true axis_len=2.2

surface3d par: z = x^2 + y^2 on x=-1.2..1.2, y=-1.2..1.2, grid=12x12, color=primary_curve, fill=primary_curve, fill_opacity=0.16, label="z=x^2+y^2"
projection3d Dxy of par onto xy, coord=0, drops=4, color=secondary_curve, fill=shaded_fill, fill_opacity=0.24, label="D_{xy}"
```

*顶部展示图即直接由上述两段 DSL（以及 [`02_polar_lune.json`](./fixtures/calculus/02_polar_lune.json)）通过 `figra-cli render --strict` 生成。*

## 仓库结构

| Crate / 目录 | 职责说明 |
| --- | --- |
| [`crates/figra-scene`](./crates/figra-scene) | `Scene` IR、39 种 `NodeKind` 图元定义、单一事实源遍历与边界校验 |
| [`crates/figra-expr`](./crates/figra-expr) | LLM 容错表达式规范化、AST 求值、导数/积分与渐近线安全采样 |
| [`crates/figra-core`](./crates/figra-core) | 拓扑 DAG 求值、自动视口、8 方向标注避让、3D 投影、`DisplayList` 与 `QualityReport` |
| [`crates/figra-dsl`](./crates/figra-dsl) | 行级 DSL 编译器、语法糖脱糖、批量诊断与纠错建议 |
| [`crates/figra-wasm`](./crates/figra-wasm) | 单包全量 WASM FFI 适配层（暴露 `SceneSession`、`compile_dsl` 与 `audit_dsl`） |
| [`crates/figra-svg`](./crates/figra-svg) | 纯 Rust 无头 SVG 渲染器（消费 `DisplayList` / `Scene`，支持亮/暗主题与图案填充） |
| [`crates/figra-cli`](./crates/figra-cli) | 无头命令行 `figra-cli audit` / `eval` / `render` 批量评测、自愈提示与 SVG 导出 |
| [`crates/figra-mcp`](./crates/figra-mcp) | 纯 Rust 标准输入输出 MCP Server（`figra_compile` / `figra_audit` / `figra_render_svg` / `figra_dsl_spec`） |
| [`packages/figra/`](./packages/figra) | 独立发布的 `<figra-diagram>` Web SDK（`figra`、`figra/markdown`、`wasm/figra.wasm`） |
| [`apps/playground/`](./apps/playground) | 在线 Playground 与基准画廊应用 |
| [`integrations/obsidian-figra/`](./integrations/obsidian-figra) | 离线 WASM 版 Obsidian 插件，在笔记中直接渲染 ```` ```figra ```` 代码块 |
| [`skills/figra/`](./skills/figra/SKILL.md) & [`benchmarks/`](./benchmarks/README.md) | 官方 Agent Skill 与可复现 LLM 数学出图评测框架 |

## 分发形态与演进方向

- **npm 包（`figra`，v0.3.0 公开预览）**：
  - `figra` — `<figra-diagram>` 自定义元素（原生支持 `dsl`、`scene`、`theme="light|dark|auto"`、`transparent`、`labels="all|axes|none"`、`interactive`、`responsive`、`lightbox`、`scroll-guard`、`step`、`highlight`、`step-controls`、`click-highlight` 及 `exportSvg()`、`exportPng()`、`setStep()`、`setHighlightedNodes()`、`setNodeVisible()`、`getTeachingState()`）、`FigraView`、`displayListToSvg` 与 `FigraWasm` / `configureFigraRuntime`。
  - `figra/markdown` — `markdownItFigra`、`remarkFigra`、`renderFigraBlockHtml`、`detectStreamingFigraFence`、`hydrateFigraMarkdown`。
  - `figra/wasm/figra.wasm` — 单一完整 Rust/WASM 运行时（`wasm-release` gzip 约 `483 KiB`，经 `wasm-opt` 后更小），通过 `import.meta.url` 自动定位，在 Vite / Astro / VitePress / Webpack 与 CDN 中零拷贝开箱即用，已通过 Chromium / WebKit / Firefox 三浏览器兼容验证。
- **GitHub Release 与 AI Agent 生态**：
  - 预编译 `figra-cli` 与 `figra-mcp` 二进制（Linux / macOS / Windows）、官方 Agent Skill（[`skills/figra/SKILL.md`](./skills/figra/SKILL.md)）与公开 LLM 评测基准（[`benchmarks/`](./benchmarks/README.md)，覆盖 64 个场景与 38 组数值/几何语义断言）；
  - 离线 `integrations/obsidian-figra` 插件（插件市场上架列入后续阶段）与 VitePress / Astro / Web 集成指南（[`docs/INTEGRATIONS.md`](./docs/INTEGRATIONS.md)）。
- **产品路线**：
  - **v0.3.0 · 公开预览**：稳定性、跨浏览器兼容、独立分发与外部开发者接入；
  - **v0.4.0 · 真实反馈驱动**：解决实际使用问题，完善 AI 绘图体验；
  - **v0.5.0 – v0.9.0 · 生态成熟**：按真实需求扩展能力，收敛 API；
  - **v1.0.0 · 稳定版本**：冻结 DSL 规范与公共 API，承诺向后兼容。

完整规划见 [`PRODUCT.md`](./PRODUCT.md)。

## 本地开发与校验

```bash
# 运行完整质量门禁（cargo fmt、clippy/-D warnings、workspace 测试、wasm + sdk + playground + obsidian + knip）
./scripts/check.sh

# 运行三浏览器（Chromium / WebKit / Firefox）E2E 与渲染一致性测试
pnpm test:e2e

# 运行独立消费者项目打包安装、Node ESM、TypeScript、Vite 与三浏览器分发验证
pnpm verify:pack

# 运行 64 场景无头基准集评测、38 组语义断言与性能基线
cargo run -p figra-cli -- eval fixtures/benchmark/calculus_26.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/math_suite_16.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/geometry_teaching_10.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/stem_showcase_8.jsonl --strict
cargo run -p figra-cli -- eval fixtures/benchmark/stem_v03_4.jsonl --strict
node benchmarks/run_benchmark.mjs --prompts benchmarks/prompts_stem_12.jsonl --mock-jsonl fixtures/benchmark/stem_showcase_8.jsonl --mock-jsonl fixtures/benchmark/stem_v03_4.jsonl
node benchmarks/run_benchmark.mjs --perf

# 通过标准输入校验单份 DSL
cargo run -p figra-cli -- audit - --json < my_diagram.figra

# 无头渲染 .figra 或 .json 为 SVG
cargo run -p figra-cli -- render - -o diagram.svg --theme dark --strict < my_diagram.figra

# 启动本地 Playground 与基准画廊
pnpm dev
```

## 开源许可

本项目采用 Rust 生态标准双许可（任选其一）：

- MIT License（[`LICENSE-MIT`](./LICENSE-MIT)）
- Apache License, Version 2.0（[`LICENSE-APACHE`](./LICENSE-APACHE)）
