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

## 3. 演进路线图与分发策略

> Figra 现阶段已从 AI 驱动开发逐步转向**真实用户反馈驱动开发**。v0.3.0 起暂时冻结新图元与 DSL 关键字，优先聚焦稳定性、外部接入与真实分发体验。

### 阶段规划

- **v0.3.0 · 公开预览（当前收敛版本）**
  - **稳定性与兼容性**：资源硬上限、三浏览器（Chromium / WebKit / Firefox）E2E 与跨渲染器一致性（Canvas / TS SVG / Rust `figra-svg` / PNG）、64 场景性能基线与 38 组数学/STEM 语义回归校验。
  - **理工科与教学能力已落地**：对数/半对数坐标轴（`semilogx` / `semilogy` / `loglog`）、工程点标记扩展（`cross` / `plus` / `square` / `otimes` / `odot`）、通用离散数据序列（`DataSeries`：`scatter` / `polyline` + 误差棒）、物理工程语法糖（`spring` / `ground`）、紧凑 DSL 简写与渐进式教学交互（`step` / `highlight` / 显隐控制）。
  - **首批分发与自动化流水线**：版本统一为 `0.3.0`，支持版本标签触发的 GitHub Actions 构建与发布（GitHub Release 预编译 `figra-cli` / `figra-mcp` 二进制、npm `figra` SDK + `figra/markdown` + WASM、GitHub Pages Playground 与官方 Agent Skill），并通过独立消费者项目验证安装、导入与 WASM 自动加载。
- **v0.4.0 · 真实反馈驱动**
  - 解决外部开发者与笔记用户的实际使用问题，完善 AI 绘图工作流与公开多模型实测基线（基于实测 API 数据，不宣称未经验证的模型成功率）。
- **v0.5.0 – v0.9.0 · 生态成熟**
  - 按真实需求扩展能力，逐步开放 crates.io Rust 原生开发库与 Obsidian 插件市场分发，并收敛公共 API。
- **v1.0.0 · 稳定版本**
  - 冻结 DSL 规范与公共 API，承诺向后兼容。

### 分发渠道优先级

| 渠道 | 发布内容 | 优先级 |
| --- | --- | --- |
| GitHub Release | `figra-cli`、`figra-mcp` 预编译二进制 | 首批 |
| npm（`figra`） | Web SDK、Markdown 插件、WASM | 首批 |
| GitHub Pages | Playground、案例展示 | 已有 |
| Agent Skill | [`skills/figra/SKILL.md`](./skills/figra/SKILL.md) AI 绘图能力 | 首批 |
| crates.io | Rust 原生开发库 | 后续 |
| Obsidian 插件市场 | 离线笔记绘图插件 | 后续 |

## 4. 明确非目标（Non-Goals）

- **不自研 LaTeX 公式解析或排版引擎**：内核只认标准 LaTeX 字符串与 `LabelMeasurer` 接口。
- **Rust 内核层不做 UI 控件库或窗口框架**：核心 Crate 只输出平台无关 `DisplayList` 与交互命中结果。
- **不做通用商业 BI 图表**：聚焦数理与理工科科学表达，不做常规多维柱状图、饼图或商业仪表盘。
- **不做拓扑自动布线图或强专有符号库图**：架构图/流程图/状态机/复杂电路网表自动布线交给 Mermaid / Graphviz / Circuitikz，有机化学分子式与生物代谢通路交给 RDKit 等领域引擎；Figra 严守“坐标系 + 解析表达式 + 几何约束 + 矢量/场 + 3D 投影”的科学绘图边界。
