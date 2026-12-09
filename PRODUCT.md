# Figra — 开源产品规划、能力边界与路线图

> 开源项目定位、演进阶段与能力边界规范；工程架构与校验门禁见 [AGENTS.md](./AGENTS.md)，视觉与交互基准见 [DESIGN.md](./DESIGN.md)，AI 出图语法规范见 [docs/AI_DSL_SPEC.md](./docs/AI_DSL_SPEC.md)。

## 1. 产品定位与开源生态策略

- **核心定位**：**AI 时代的数学版 Mermaid**（AI-native declarative math diagram language & pure Rust/WASM engine），采用 Rust 生态标准 **`MIT OR Apache-2.0`** 双许可。
- **双轨冷启动与增长引擎**：
  1. **AI Agent / 对话绘图线**：通过 [`llms.txt`](./llms.txt)、MCP Server、Agent Skill 与公开 **LLM Math-Diagram Benchmark**，解决大模型生成数学配图易出错、无自愈、难验证的痛点；
  2. **理科写作 / 博客笔记线**：通过单包多入口 npm 库（`figra`、`figra/markdown`、`figra/solid`、`figra/wasm`）、原生 SVG 导出与 **Obsidian 插件**，服务技术博客、在线教材与科研笔记。
- **0 号标杆宿主**：**`daguan-2.0`（SolidJS 2.0 + Markdown）** 作为下游生产宿主直接消费开源包 `figra`，以真实题库和线上流量持续反向打磨内核稳定性与渲染体验；业务专属题库与运营流水线留在下游，不进入开源仓库。
- **核心技术原则（单一事实源与统一内核）**：静态配图（首帧求值）与动态画板（拖拽/缩放后 DAG 增量重算 + `hit_test`）共享同一套 `#![forbid(unsafe_code)]` 纯 Rust 求值与 `DisplayList` 输出；LaTeX 渲染通过极薄 `LabelMeasurer` 接口外置给 KaTeX（内核内置启发式度量兜底）。详见 [AGENTS.md](./AGENTS.md) 与 [`./scripts/check.sh`](./scripts/check.sh)。

## 2. 已完成基石能力（Core M1 ~ M3）

### Core M1：AI 出图稳定性内核底座（✅ 已完成）
1. **LLM 友好表达式规范化与容错（`figra-expr`）**：兼容 `x**2`、`|x|`、`π`、`−`/`·`/`×`/`÷`、上标 `x²`、常见 LaTeX 片段（`\frac`/`\sqrt`/`\pi`/`\sin`/`\ln`/`e^{-x}`/`^{\circ}`）、无括号一元函数及常用函数别名（`tg`/`ctg`/`sh`/`ch`/`th`/`lg`/`sgn`/`arcsin`/`arccos`/`arctan`）。
2. **智能视口 `range auto` 与 `camera auto`**：支持全自动、半自动 `range x 0..3*pi y auto`、常量数学表达式边界，自动剔除渐近线发散点并反推 2D/3D 视野留白。
3. **批量多错误收集与自愈诊断**：单次编译返回全量 `line`、`column`、`code`、`snippet`、`hint` 与编辑距离 `suggestions`。
4. **确定性出图质检门禁 `QualityReport`**：同步产出 `pass | warn | fail` 及 8 类质检告警（空场景/空几何/退化面积/锚点裁切/标注重叠/标注裁切/曲线压字/纵横比畸变）。

### Core M2：高等数学 2D/3D 全图元 + 批量评测闭环（✅ 已完成）
1. **3D 曲面、旋转体与空间投影**：`surface3d`、`revolve3d`、`curve3d` 与 `projection3d`（向 $xOy$ 投影阴影与虚线）。
2. **积分微元、区域穿线与概率/线代语法**：`slice`/`polar_slice`、`scan_arrow`、离散分布竖棍图（`pmf`）、阶梯分布函数（`cdf`）及 2D/3D 向量（`vector`/`vector3d`）。
3. **AI 出图规范与无头评测 Runner**：[`docs/AI_DSL_SPEC.md`](./docs/AI_DSL_SPEC.md) + `fixtures/benchmark/`，`figra-cli` 产出 `self_correction_prompt` 驱动 LLM 1–2 轮自愈闭环。

### Core M3：轻量人工复核与画布微调台（✅ 已完成）
- Web 端 **Batch Review 模式**：左侧对照文案/质检告警/DSL，右侧实时出图，支持节点属性面板微调与 AI 诊断一键修复；
- **画布微调回写 DSL**：拖动视口写回 `range`、拖动标注写回 `pos/offset`、旋转 3D 视角写回 `camera`，支持快捷键流转与 JSONL 导出。

## 3. 开源推进路线图（Phase 1 → v1.0）

### Phase 1：开源基础与资产脱敏（✅ 已完成）
- 启用 `MIT OR Apache-2.0` 双许可，补齐英文主版 `README.md`、`README.zh-CN.md` 与 `llms.txt`；
- 清理涉版权题干与内部来源编号，保留全部 42 组基准与 21 组场景夹具并通过全量门禁。

### Phase 2：单包多入口 SDK 生产化 + `daguan-2.0` 接入（✅ 已完成）
- **生产化 npm 包 `figra`**：提供多入口导出（`figra`、`figra/markdown`、`figra/solid`、`figra/wasm` 与 `./wasm/*.wasm`），将 `workbench/` 与 `demo/` 彻底隔离在发布产物之外；
- **`<figra-diagram>` 生产特性**：原生直吃 `dsl` 属性、共享 WASM 与 KaTeX 测量缓存、`ResizeObserver` 自适应、`theme="light|dark|auto"`、默认防滚动劫持（`scroll-guard` + 按需交互 / 原生 `<dialog>` Lightbox 放大）、浏览器端导出 PNG / SVG；
- **多宿主包装**：SolidJS 2.0 `<FigraDiagram />`（compute/apply 分离 + `onSettled` 清理返回值，零 reactivity diagnostics 警告）与 Markdown ```` ```figra ```` 插件（`markdownItFigra` / `remarkFigra` / `hydrateFigraMarkdown`，支持 AI 流式未闭合占位与错误降级）。

### Phase 3：无头矢量导出 + 公开在线 Playground（✅ 已完成）
- **Rust 原生无头渲染（`figra-svg` + `figra-cli render`）**：消费平台无关 `DisplayList` 直接输出干净 SVG（支持亮/暗主题、透明背景、`UnicodeText` / `RawLatex`、图案填充与裁剪），打通 SSG 博客、GitHub README、LaTeX/Typst 与服务端批量出图；
- **公开 Playground & Gallery**：升级在线演练场为默认入口，支持 `#playground=...` URL 分享、实时质检反馈、一键复制 Markdown/SVG/DSL 与导出 SVG/PNG，画廊支持一键打开至 Playground。

### Phase 4：双渠道生态破圈（v0.2）（✅ 已完成）
- **AI 生态套件**：发布纯 Rust 标准输入输出 MCP Server（`crates/figra-mcp`，暴露 `figra_compile` / `figra_audit` / `figra_render_svg` / `figra_dsl_spec`）、官方 Agent Skill（[`skills/figra/SKILL.md`](./skills/figra/SKILL.md)）及可复现公开评测框架（[`benchmarks/`](./benchmarks/README.md)）；
- **笔记与文档生态**：发布离线 WASM 版 Obsidian 插件（[`integrations/obsidian-figra/`](./integrations/obsidian-figra/README.md)）与 VitePress / Astro / SolidJS 2.0 集成指南（[`docs/INTEGRATIONS.md`](./docs/INTEGRATIONS.md)）。

### Phase 5：宿主实战打磨与 DSL v1.0（v0.5 → v1.0）（🎯 下一阶段）
- **标杆宿主实战打磨（`daguan-2.0`）**：在真实题库与流量中收口布局避让、端到端渲染与交互细节；DSL 保持纯静态声明（不引入 `step`/`layer` 状态机语法），仅在宿主确有需求时提供极薄的按节点 `id` 高亮/显隐运行时钩子；
- **平面几何与 3D 渲染深化**：等长/等角标记、圆弧标注、更多几何约束及更精细的 3D 遮挡消隐；
- **DSL Spec v1.0 锁定与公开评测发布**：稳定语法与语义向后兼容性，并发布多模型实测 Benchmark 对比数据。

## 4. 明确非目标（Non-Goals）

- **不自研 LaTeX 公式解析或排版引擎**：内核只认标准 LaTeX 字符串与 `LabelMeasurer` 接口。
- **Rust 内核层不做 UI 控件库或窗口框架**：核心 Crate 不绑定 egui / iced / SwiftUI / HTML，只输出平台无关 `DisplayList` 与交互命中结果。
- **不做通用商业 BI 图表**：聚焦数理教育与几何表达，不做常规柱状图、饼图、商业仪表盘。
