# Figra — 开源产品规划与能力边界

> 开源项目定位、核心能力与演进方向规范；工程架构与校验门禁见 [AGENTS.md](./AGENTS.md)，视觉与交互基准见 [DESIGN.md](./DESIGN.md)，AI 出图语法规范见 [docs/AI_DSL_SPEC.md](./docs/AI_DSL_SPEC.md)。

## 1. 产品定位与开源生态

- **核心定位**：**AI 时代的数学版 Mermaid**（AI-native declarative math diagram language & pure Rust/WASM engine），采用 Rust 生态标准 **`MIT OR Apache-2.0`** 双许可。
- **双轨增长引擎**：
  1. **AI Agent / 对话绘图**：通过 [`llms.txt`](./llms.txt)、`figra-mcp`、Agent Skill（[`skills/figra/SKILL.md`](./skills/figra/SKILL.md)）与公开评测集（[`benchmarks/`](./benchmarks/README.md)），打通「生成 → 编译/质检 → 自愈修正」闭环；
  2. **理科写作 / 博客笔记**：通过单包多入口 npm 库（`figra`、`figra/markdown`、`figra/solid`、`figra/wasm`）、纯 Rust SVG 导出（`figra-svg`）与离线 Obsidian 插件（[`integrations/obsidian-figra/`](./integrations/obsidian-figra/README.md)），服务技术博客、在线教材与科研笔记。
- **0 号标杆宿主**：**`daguan-2.0`（SolidJS 2.0 + Markdown）** 作为下游生产宿主直接消费开源包 `figra`，以真实题库与线上流量反向打磨内核稳定性与渲染体验；业务专属题库与运营流水线留在下游，不进入开源仓库。
- **统一内核原则**：静态配图（首帧求值）与动态画板（拖拽/缩放后 DAG 增量重算 + `hit_test`）共享同一套 `#![forbid(unsafe_code)]` 纯 Rust 求值与 `DisplayList` 输出；LaTeX 排版通过极薄 `LabelMeasurer` 接口外置给 KaTeX（内核内置启发式度量兜底）。

## 2. 当前核心能力

- **DSL 与表达式内核**：支持 LLM 容错数学表达式规范化（`x**2`、`|x|`、`π`、`\frac`、`\sqrt`、`e^{-x}`、上标、隐式乘法与函数别名）、2D/3D 声明式语法糖脱糖、批量多错误收集与编辑距离纠错建议。
- **2D/3D 求值与确定性质检**：覆盖 34 类图元（显式/隐式/极坐标/参数/分段函数、微分切线、定/二重/极坐标积分区域、旋转体与空间曲面/投影、离散 PMF/阶梯 CDF、ODE 方向场与几何构造），支持 `range auto` / `camera auto` 与 8 类几何/标注质检门禁（[`crates/figra-core/src/quality.rs`](./crates/figra-core/src/quality.rs)），并同步生成 `self_correction_prompt`。
- **多形态分发与审阅工作台**：提供 `<figra-diagram>` Web SDK、Markdown / SolidJS 2.0 包装、Browser 端 SVG/PNG 导出与无头 `figra-cli render`、在线 Playground & 画廊，以及内置批量审阅与画布微调回写 DSL 的工作台。

## 3. 后续重点（迈向 v1.0）

- **标杆宿主实战打磨（`daguan-2.0`）**：在真实题库与流量中收口布局避让、端到端渲染与交互细节；DSL 保持纯静态声明（不引入状态机语法），仅在宿主确有需求时提供极薄的按节点 `id` 高亮/显隐运行时钩子。
- **平面几何与 3D 渲染深化**：等长/等角标记、圆弧标注、更多几何约束及更精细的 3D 遮挡消隐。
- **DSL Spec v1.0 锁定与公开评测发布**：稳定语法与语义向后兼容性，并发布多模型实测 Benchmark 对比数据。

## 4. 明确非目标（Non-Goals）

- **不自研 LaTeX 公式解析或排版引擎**：内核只认标准 LaTeX 字符串与 `LabelMeasurer` 接口。
- **Rust 内核层不做 UI 控件库或窗口框架**：核心 Crate 只输出平台无关 `DisplayList` 与交互命中结果。
- **不做通用商业 BI 图表**：聚焦数理教育与几何表达，不做常规柱状图、饼图或商业仪表盘。
