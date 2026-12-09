# Figra — 开源产品规划与能力边界

> 开源项目定位、核心能力与演进方向规范；工程架构与校验门禁见 [AGENTS.md](./AGENTS.md)，视觉与交互基准见 [DESIGN.md](./DESIGN.md)，AI 出图语法规范见 [docs/AI_DSL_SPEC.md](./docs/AI_DSL_SPEC.md)。

## 1. 产品定位与开源生态

- **核心定位**：**AI 时代的数学版 Mermaid**（AI-native declarative math diagram language & pure Rust/WASM engine），采用 Rust 生态标准 **`MIT OR Apache-2.0`** 双许可。
- **双轨增长引擎**：
  1. **AI Agent / 对话绘图**：通过 [`llms.txt`](./llms.txt)、`figra-mcp`、Agent Skill（[`skills/figra/SKILL.md`](./skills/figra/SKILL.md)）与公开评测集（[`benchmarks/`](./benchmarks/README.md)），打通「生成 → 编译/质检 → 自愈修正」闭环；
  2. **理科写作 / 博客笔记**：通过标准化 npm 包（`figra`、`figra/markdown` 与 `./wasm/figra.wasm`）、纯 Rust SVG 导出（`figra-svg`）、在线 Playground（[`apps/playground/`](./apps/playground)）与离线 Obsidian 插件（[`integrations/obsidian-figra/`](./integrations/obsidian-figra/README.md)），服务技术博客、在线教材与科研笔记。
- **统一内核原则**：静态配图（首帧求值）与动态画板（拖拽/缩放后 DAG 增量重算 + `hit_test`）共享同一套 `#![forbid(unsafe_code)]` 纯 Rust 求值与 `DisplayList` 输出；LaTeX 排版通过极薄 `LabelMeasurer` 接口外置给 KaTeX（内核内置启发式度量兜底）。

## 2. 当前核心能力

- **DSL 与表达式内核**：支持 LLM 容错数学表达式规范化（`x**2`、`|x|`、`π`、`\frac`、`\sqrt`、`e^{-x}`、上标、隐式乘法与函数别名）、2D/3D 声明式语法糖脱糖、批量多错误收集与编辑距离纠错建议。
- **2D/3D 求值与确定性质检**：覆盖 38 类图元（显式/隐式/极坐标/参数/分段函数、微分切线/法线、定/二重/极坐标积分区域、黎曼和、2D 向量场、旋转体与空间曲面/投影、离散 PMF/阶梯 CDF、ODE 方向场与平面/立体几何构造，含圆弧/椭圆、垂足/重心/内心/垂心/外接圆/内切圆、对称/旋转、等长/平行/等角标记、3D 直角记号、引线 Callout 及极坐标/π 刻度网格），支持 `range auto` / `camera auto` 与 8 类几何/标注质检门禁（[`crates/figra-core/src/quality.rs`](./crates/figra-core/src/quality.rs)），并同步生成 `self_correction_prompt` 与数值/几何语义校验报告。
- **轻量多形态分发**：提供 `<figra-diagram>` Web Component SDK、`markdown-it` / `remark` 插件（支持 AI 流式 Markdown 占位）、浏览器 SVG/PNG 导出、无头 `figra-cli render`、离线 Obsidian 插件与可分享在线 Playground。

## 3. 后续重点（迈向 v1.0）

- **平面几何与 3D 渲染深化**：更多几何约束求解与更精细的 3D 遮挡消隐。
- **教学向运行时交互钩子**：在保持 DSL 纯静态声明的前提下，按需提供极薄的按节点 `id` 高亮/显隐运行时接口。
- **DSL Spec v1.0 锁定与公开评测发布**：稳定语法与语义向后兼容性，并在已落地的数值/几何语义验证门禁与 52 场景引擎性能基线基础上，发布公开多模型 API 实测成功率对比数据。

## 4. 明确非目标（Non-Goals）

- **不自研 LaTeX 公式解析或排版引擎**：内核只认标准 LaTeX 字符串与 `LabelMeasurer` 接口。
- **Rust 内核层不做 UI 控件库或窗口框架**：核心 Crate 只输出平台无关 `DisplayList` 与交互命中结果。
- **不做通用商业 BI 图表**：聚焦数理教育与几何表达，不做常规柱状图、饼图或商业仪表盘。
