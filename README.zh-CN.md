# Figra

### Mermaid for Math & STEM

`Open Source (MIT / Apache-2.0)` · `Rust / WASM` · `AI-native` · `Interactive 2D / 3D`

> **面向 AI 时代的开源数学与科学绘图引擎。**
>
> 用几行声明式文本，将数学公式、几何关系和科学原理转换为可交互、可验证的 2D / 3D 图形。

[**在线体验 Playground**](https://dongyu-will.github.io/figra/) · [**Release 下载 (v0.3.0)**](https://github.com/dongyu-will/figra/releases/tag/v0.3.0) · [English README](./README.md) · [完整绘图语法](./docs/AI_DSL_SPEC.md) · [生态集成指南](./docs/INTEGRATIONS.md) · [评测基准](./benchmarks/README.md) · [`llms.txt`](./llms.txt)

---

## 图形效果展示

<table>
  <tr>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/damped-sine-dark.svg" />
        <img src="./docs/assets/damped-sine-light.svg" alt="2D 微积分：阻尼正弦正负积分面积" />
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
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/step-teaching-dark.svg" />
        <img src="./docs/assets/step-teaching-light.svg" alt="分步教学：导数、切线与定积分构造" />
      </picture>
      <br /><sub><b>分步教学</b> · 渐进式构造演示</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/inclined-plane-fbd-dark.svg" />
        <img src="./docs/assets/inclined-plane-fbd-light.svg" alt="物理力学：斜面受力分析图" />
      </picture>
      <br /><sub><b>物理力学</b> · 参数化斜面受力分析</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/am-modulation-dark.svg" />
        <img src="./docs/assets/am-modulation-light.svg" alt="信号处理：调幅载波与包络线" />
      </picture>
      <br /><sub><b>信号处理</b> · AM 载波与调制包络</sub>
    </td>
    <td align="center" width="33%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="./docs/assets/experimental-fit-dark.svg" />
        <img src="./docs/assets/experimental-fit-light.svg" alt="实验数据：指数衰减拟合与误差棒" />
      </picture>
      <br /><sub><b>实验数据</b> · 衰减拟合与误差棒</sub>
    </td>
  </tr>
</table>

*以上 6 组亮/暗双主题展示图均直接由 Figra DSL 通过 `figra-cli render --strict` 无头渲染生成。*

---

## 为什么开发 Figra？

大模型写代码远比直接画精准的数学图片更可靠；但传统绘图工具要么生成无法二次编辑的静态位图，要么依赖繁琐的 LaTeX 宏、笨重的 Python 运行时，或封闭的图形界面。

**Figra 让数学与科学图形像代码一样可以编写、生成、验证、修改和交互。**

| 能力维度 | Figra 的特点 |
| --- | --- |
| **绘图方式** | 声明式文本（` ```figra `），而非手动拖拽或冗长样板代码 |
| **AI 生成** | 针对大模型优化的容错语法（`x**2`、`|x|`、`π`、`\frac`、隐式乘法）与自动视口 |
| **图形质量** | 自动排版避让 + 确定性 8 项质检门禁与 `self_correction_prompt` 纠错提示 |
| **数学计算** | 基于真实符号表达式、导数、积分、交点与几何约束求值 |
| **交互能力** | 图形不是静态图片：支持 2D 缩放平移、3D 旋转、滑块、拖拽与分步演示 |
| **集成方式** | 不绑定特定前端框架，提供标准 Web Component、Markdown 插件与无头 SVG |
| **部署方式** | 基于 Rust / WASM 在浏览器或本地运行，无需后端服务 |

| 工具 | 声明式文本 | 浏览器端交互 (2D/3D) | AI 友好与自纠错 | 数理与理工科图元 |
| --- | --- | --- | --- | --- |
| **Mermaid** | 是 | 流程图 / 时序图 | 是 | 否 |
| **TikZ / Asymptote** | 语法冗长 | 静态 PDF / SVG | 对大模型易出错 | 强 |
| **Desmos / GeoGebra** | 封闭 GUI / JSON | 是 | 无开放质检闭环 | 强 |
| **Matplotlib** | Python 脚本 | 静态位图 | 依赖 Python 运行时 | 通用 |
| **Figra** | **紧凑 DSL** | **是（Rust / WASM）** | **编译器 + 8 项确定性质检** | **微积分、几何、物理、3D、信号** |

---

## 30 秒快速体验

只需几行文本，即可描述函数曲线、定积分区域或三维曲面；坐标范围、相机取景与不重叠的 KaTeX 公式标注均由引擎自动完成：

```figra
size 540 360
range x 0..3*pi y auto
axes grid=true x="x" y="y" origin="O"

f(x) = e^{-x}\sin x on 0..3*pi, color=primary_curve, label="y=e^{-x}\\sin x", param=1.1
area A1 between f and 0 on 0..pi, fill=shaded_fill, fill_opacity=0.28
area A2 between 0 and f on pi..2*pi, fill=accent, fill_opacity=0.28
area A3 between f and 0 on 2*pi..3*pi, fill=shaded_fill, fill_opacity=0.28
```

3D 曲面、坐标面投影与理工科示意图同样简洁：

```figra
size 540 380
camera auto yaw=-52 pitch=25 proj=persp(10) axes=true axis_len=2.2

surface3d par: z = x^2 + y^2 on -1.2..1.2, grid=12x12, color=primary_curve, fill=primary_curve, fill_opacity=0.16, label="z=x^2+y^2"
projection3d Dxy of par onto xy, coord=0, drops=4, color=secondary_curve, fill=shaded_fill, fill_opacity=0.24, label="D_{xy}"
```

打开 [**在线 Playground**](https://dongyu-will.github.io/figra/) 即可实时修改这些示例，并体验物理力学、光学折射、信号包络、机器学习与分步教学场景。

---

## 核心特性

- **声明式与 AI 友好**：精简的行级 DSL 自动容错大模型常见数学写法，自动推导 `range auto` / `camera auto`，按需渲染 KaTeX 公式并在 8 个方位自动避让曲线与标注。
- **交互式 2D / 3D 与分步教学**：同一套引擎同时支持参数滑块（`param`）、拖拽约束几何点、2D 平移缩放、3D 轨道视角、点击高亮以及 `step` 渐进式教学回放。
- **确定性验证与 AI 自纠错**：单次编译返回多错误行号诊断与拼写建议（`suggestions`），配合 8 项几何与排版质检自动生成 `self_correction_prompt` 驱动大模型自愈重试。
- **零后端随处嵌入**：纯客户端 WASM 即可嵌入网页、文档站与笔记工具，也可通过 CLI / MCP 在本地或 CI 中无头导出亮/暗主题 SVG。

---

## 安装与生态接入

### Web SDK（`<figra-diagram>` 与 `figra/markdown`）

通过 [GitHub Releases (`v0.3.0`)](https://github.com/dongyu-will/figra/releases/tag/v0.3.0) 直接安装已校验的发行版包：

```bash
npm install https://github.com/dongyu-will/figra/releases/download/v0.3.0/figra-0.3.0.tgz
```

> [!NOTE]
> `npm install figra` 与 CDN 快捷引入（`esm.sh/figra`）将在正式发布至 npmjs.com 公共仓库后启用；当前请直接使用上方的 GitHub Release 压缩包地址安装。

在项目中注册 `<figra-diagram>` 自定义元素（内置 WASM 自动定位，无需手动拷贝文件）：

```ts
import 'katex/dist/katex.min.css';
import { registerFigraElement } from 'figra';

registerFigraElement();
```

```html
<figra-diagram
  dsl="range auto&#10;axes xy&#10;f(x) = x^2 on -2..2, color=primary_curve, label=&quot;y=x^2&quot;"
  theme="auto"
  responsive
  lightbox
  scroll-guard
></figra-diagram>
```

完整 SDK API（`exportSvg`、`exportPng`、`setStep`、`setHighlightedNodes` 与运行时配置）请见 [`packages/figra/README.md`](./packages/figra/README.md)。

### 生态集成

- **Markdown 与前端框架（`figra/markdown`）**：提供 `markdownItFigra`、`remarkFigra` 与流式 AI Markdown 渲染支持，覆盖 VitePress、Astro、React、Vue、Svelte 等框架——详见 [`docs/INTEGRATIONS.md`](./docs/INTEGRATIONS.md)。
- **CLI 与 MCP 预编译二进制**：从 [GitHub Releases (v0.3.0)](https://github.com/dongyu-will/figra/releases/tag/v0.3.0) 下载 Linux / macOS / Windows 平台的 `figra-cli`（批量质检、语义评测、无头 SVG 渲染）与 `figra-mcp`（AI Agent 标准输入输出 MCP Server）。
- **AI Agent 工具链**：大模型快速语法参考 [`llms.txt`](./llms.txt)、完整 DSL 规范 [`docs/AI_DSL_SPEC.md`](./docs/AI_DSL_SPEC.md)，以及编译-质检-自纠错工作流 [`skills/figra/SKILL.md`](./skills/figra/SKILL.md)。
- **Obsidian 离线插件**：在本地笔记库零网络渲染 ```` ```figra ```` 代码块——详见 [`integrations/obsidian-figra/README.md`](./integrations/obsidian-figra/README.md)。

---

## 性能与可信度

以下均为 **v0.3.0** 实测可复现数据（完整评测方法见 [`benchmarks/README.md`](./benchmarks/README.md)）：

- **2 ms 内完成无头质检与渲染**：在 64 个标准场景 × 5 轮压测下（Apple M5 Release 版 CLI），`figra-cli audit` 平均耗时 **1.63 ms**（P95 **1.88 ms**），`figra-cli render` 平均耗时 **1.72 ms**（P95 **2.09 ms**）。
- **38/38 语义基准断言全绿**：覆盖 `math_suite_16`（16 题）、`geometry_teaching_10`（10 题）与 `stem_12`（12 题）数值与几何语义校验。
- **单一紧凑 WASM 运行时**：`wasm-release` gzip 体积约 **483 KiB**，已通过 **Chromium、WebKit、Firefox** 三浏览器端到端兼容测试。

---

## 开源协议与贡献指南

本项目采用 Rust 生态标准双开源协议（任选其一）：

- **MIT License**（[`LICENSE-MIT`](./LICENSE-MIT)）
- **Apache License, Version 2.0**（[`LICENSE-APACHE`](./LICENSE-APACHE)）

### 本地开发与校验

```bash
./scripts/check.sh   # 运行 Rust + WASM + SDK + Playground + Obsidian + knip 全量门禁
pnpm dev             # 启动本地 Playground 与基准画廊
pnpm test:e2e        # 运行三浏览器 Playwright E2E 与渲染一致性测试
```

维护者与贡献者参考文档：[`CONTRIBUTING.md`](./CONTRIBUTING.md) · [`CHANGELOG.md`](./CHANGELOG.md) · [`ROADMAP.md`](./ROADMAP.md) · [`SECURITY.md`](./SECURITY.md) · [`RELEASING.md`](./RELEASING.md) · [`docs/PROTOCOL.md`](./docs/PROTOCOL.md) · [`docs/SAFETY_LIMITS.md`](./docs/SAFETY_LIMITS.md) · [`PRODUCT.md`](./PRODUCT.md)（产品定位与核心能力） · [`AGENTS.md`](./AGENTS.md)（架构约束与工程规范） · [`DESIGN.md`](./DESIGN.md)（视觉语义 Token 与排版设计）。
