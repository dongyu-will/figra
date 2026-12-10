# Figra — 开源产品规划与能力边界

> 开源项目定位、核心能力与演进方向规范；工程架构与校验门禁见 [AGENTS.md](./AGENTS.md)，视觉与交互基准见 [DESIGN.md](./DESIGN.md)，AI 出图语法规范见 [docs/AI_DSL_SPEC.md](./docs/AI_DSL_SPEC.md)。

## 1. 产品定位与开源生态

- **核心定位**：**AI 时代的数理与理工科科学绘图引擎**（AI-native declarative STEM & scientific diagram language & pure Rust/WASM engine — *"Mermaid for Math & STEM"*），采用 Rust 生态标准 **`MIT OR Apache-2.0`** 双许可。覆盖数学、物理（力学/电磁/光学/热学）、信号处理、控制动力学、机器学习/最优化与天体/工程力学中的定量与解析几何图形。
- **双轨增长引擎**：
  1. **AI Agent / 对话绘图**：通过 [`llms.txt`](./llms.txt)、`figra-mcp`、Agent Skill（[`skills/figra/SKILL.md`](./skills/figra/SKILL.md)）与公开评测集（[`benchmarks/`](./benchmarks/README.md)），打通「生成 → 编译/质检 → 自愈修正」闭环；
  2. **理科写作 / 博客笔记**：通过标准化 npm 包（`figra`、`figra/markdown` 与 `./wasm/figra.wasm`）、纯 Rust SVG 导出（`figra-svg`）、在线 Playground（[`apps/playground/`](./apps/playground)）与离线 Obsidian 插件（[`integrations/obsidian-figra/`](./integrations/obsidian-figra/README.md)），服务技术博客、在线教材与科研笔记。
- **统一内核原则**：静态配图（首帧求值）与动态画板（拖拽/缩放后 DAG 增量重算 + `hit_test`）共享同一套 `#![forbid(unsafe_code)]` 纯 Rust 求值与 `DisplayList` 输出；LaTeX 排版通过极薄 `LabelMeasurer` 接口外置给 KaTeX（内核内置启发式度量兜底）。

## 2. 当前核心能力

- **DSL 与表达式内核**：支持 LLM 容错数学表达式规范化（`x**2`、`|x|`、`π`、`\frac`、`\sqrt`、`e^{-x}`、上标、隐式乘法与函数别名）、2D/3D 声明式语法糖脱糖、批量多错误收集与编辑距离纠错建议。
- **2D/3D 求值与确定性质检**：覆盖 39 类图元（显式/隐式/极坐标/参数/分段函数、微分切线/法线、定/二重/极坐标积分区域、黎曼和、2D 向量场、旋转体与空间曲面/投影、离散 PMF/阶梯 CDF/通用数据序列与误差棒、ODE 方向场与平面/立体几何构造，含圆弧/椭圆、垂足/重心/内心/垂心/外接圆/内切圆、对称/旋转、等长/平行/等角标记、3D 直角记号、引线 Callout、极坐标/π 刻度/对数坐标轴及扩展工程点标记），已通过 [`fixtures/benchmark/stem_showcase_8.jsonl`](./fixtures/benchmark/stem_showcase_8.jsonl)（8/8 `PASS`）与 [`fixtures/benchmark/stem_v03_4.jsonl`](./fixtures/benchmark/stem_v03_4.jsonl)（4/4 `PASS`）验证跨学科理工科出图，支持 `range auto` / `camera auto` 与 8 类几何/标注质检门禁（[`crates/figra-core/src/quality.rs`](./crates/figra-core/src/quality.rs)），并同步生成 `self_correction_prompt` 与数值/几何语义校验报告。
- **轻量多形态分发**：提供 `<figra-diagram>` Web Component SDK、`markdown-it` / `remark` 插件（支持 AI 流式 Markdown 占位）、浏览器 SVG/PNG 导出、无头 `figra-cli render`、离线 Obsidian 插件与可分享在线 Playground。

## 3. 演进路线图

### v0.2 · 产品稳定化阶段

> 核心稳定性基座、教学交互（P1-2）与 v0.3 理工科增量已落地；剩余稳定化项聚焦 AI 多模型实测基线与正式多渠道分发：

- **P0 · 核心稳定性基座**
  - **资源限制**：为 DSL、表达式 AST/求值、场景节点与浏览器导出建立确定性硬上限与错误诊断，防止异常 DSL 导致内存溢出、栈溢出或页面卡死。
  - **浏览器 E2E**：覆盖桌面与移动端视口下的拖拽重算、滚轮/双指缩放、3D 轨道旋转、`light/dark` 主题切换与零 console error 门禁。
  - **跨渲染器一致性**：建立覆盖全图元、填充图案与明暗主题的共享夹具，对齐 Canvas、TS SVG、Rust SVG 与 PNG 导出输出。
- **P1 · AI 易用性与教学交互**
  - **DSL 精简**：结合多模型评测基线，在不破坏向后兼容性的前提下压低高频语法的 token 消耗与出错率。
  - **教学交互**：保持 DSL 纯静态声明，按节点 `id` 提供极薄的运行时高亮/显隐/分步演示接口。
  - **多模型实测**：基于公开评测集运行多模型生成与自纠错闭环对比并发布实测基线。
- **P2 · 正式分发**
  - **多渠道发布**：完成 `0.2.0` 版本对齐、Cargo 元数据补齐与 npm / crates.io / GitHub Release 自动化发布流水线。

### v0.3 · 理工科增强增量（已落地）

> 严守“解析/定量科学绘图内核”定位，通过最小正交原语补齐高频工科与实验科学场景：

- **P0 · 对数与半对数坐标轴（`semilogx` / `semilogy` / `loglog`）** — ✅ 已实现
  - 在 `figra-scene`（[`axes.rs`](./crates/figra-scene/src/axes.rs)）引入 `AxisScale { Linear, Log10 }` 与 `AxesConfig::{x_scale, y_scale}`，在 `figra-core` 的视口映射（[`viewport.rs`](./crates/figra-core/src/viewport.rs)）、曲线采样器、Web 交互平移缩放与坐标轴生成中支持对数空间等距采样、$10^k$ 主刻度/对数次网格及边界正域校验（`range > 0`），直接解锁控制 Bode 图、电路频响、算法复杂度与材料 S-N 曲线。
- **P1 · 工程与物理点标记扩展（`PointMarker`）** — ✅ 已实现
  - 在 [`style.rs`](./crates/figra-scene/src/style.rs)、`figra-svg`、Canvas 2D 与 TS SVG 导出器中同步扩展 `PointMarker`（`Cross` `×`、`Plus` `+`、`Square`、`CircleCross` `⊗`、`CircleDot` `⊙`），并纳入渲染一致性测试，解锁控制零极点图（`○`/`×`）与电磁场穿入/穿出符号（`⊗`/`⊙`）。
- **P1 · 通用离散数据序列（`NodeKind::DataSeries`）** — ✅ 已实现
  - 新增单一 IR 节点 `DataSeries`（由 `scatter` / `polyline` DSL 关键字脱糖生成），支持 `points`、可选误差棒 `y_err`、`connect: bool` 与点标记样式，覆盖实验数据拟合对比、ROC 曲线与训练收敛曲线。
- **P2 · 纯 DSL 层物理/工程语法糖（零 `NodeKind` 膨胀）** — ✅ 已实现
  - 遵循 [`AGENTS.md`](./AGENTS.md) 单一事实源原则，在 `figra-dsl` 解析阶段将 `spring A -- B`（弹簧线圈路径）、`ground A -- B`（墙面/地面斜线支撑）等工程简写脱糖为 `DataSeries` / `Segment` 组合，支持静态与 `param` 动态端点，不增加底层内核复杂度。

## 4. 明确非目标（Non-Goals）

- **不自研 LaTeX 公式解析或排版引擎**：内核只认标准 LaTeX 字符串与 `LabelMeasurer` 接口。
- **Rust 内核层不做 UI 控件库或窗口框架**：核心 Crate 只输出平台无关 `DisplayList` 与交互命中结果。
- **不做通用商业 BI 图表**：聚焦数理与理工科科学表达，不做常规多维柱状图、饼图或商业仪表盘。
- **不做拓扑自动布线图或强专有符号库图**：架构图/流程图/状态机/复杂电路网表自动布线交给 Mermaid / Graphviz / Circuitikz，有机化学分子式与生物代谢通路交给 RDKit 等领域引擎；Figra 严守“坐标系 + 解析表达式 + 几何约束 + 矢量/场 + 3D 投影”的科学绘图边界。
