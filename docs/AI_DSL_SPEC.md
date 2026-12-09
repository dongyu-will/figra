# Figra DSL — 数学 AI 自动出图规范

> 本文档面向大模型（LLM）、AI Agent 与批量配图管线，定义精简高通过率的 Figra DSL 语法、配图决策规则、默认视口/审美约定以及报错自愈提示格式。精简英文速查见 [../llms.txt](../llms.txt)。

## 1. 配图决策规则（何时画图 / 何时不画）

- **必须配图**：
  - 涉及函数单调性、极值/拐点、凹凸性、渐近线、切线/法线几何直观；
  - 涉及定积分求面积、旋转体体积、二重积分区域/换序/极直互换、三重积分/曲面积分在坐标面上的投影域 $D_{xy}$；
  - 涉及空间立体几何/解析几何（曲面、截面、空间曲线、向量夹角/投影/垂足）；
  - 涉及常见概率密度曲线（如正态分布/指数分布）或离散分布律（PMF）/ 分布函数（CDF）；
  - 涉及分段函数间断点、不等式可行域或微分方程积分曲线族。
- **不要强行画图**：
  - 纯抽象代数计算/行列式化简/矩阵秩证明；
  - 无具体函数或区域的纯中值定理/级数收敛性符号证明。

## 2. AI 出图黄金规则（最大化一次通过率）

1. **优先使用 `range auto` 或半自动 `range x <已知定义域> y auto`**：
   - 不要心算函数值域。例如画 $y = e^{-x}\sin x\ (0 \le x \le 3\pi)$ 时直接写 `range x 0..3*pi y auto`。
   - 3D 场景直接写 `axes off` + `camera auto yaw=-52 pitch=24 axes=true`。
2. **凡含圆、极坐标、直角记号或向量垂直关系，必加 `aspect=lock`**：
   - 例如：`range auto aspect=lock` 或 `range x -1..3 y -1..3 aspect=lock`。
3. **几何锚点先声明、后引用（拓扑序）**：
   - 先定义曲线/区域/点，再定义 `intersect`、`foot`、`tangent`、`scan_arrow`、`projection3d`、`segment`。
4. **3D 投影与旋转体用专用关键字，不要手推多边形顶点**：
   - 旋转体：`revolve3d S: sqrt(x) on 0..4 around x`
   - 显式曲面：`surface3d P: z = x^2 + y^2 on x=-1.5..1.5, y=-1.5..1.5`
   - 坐标面投影：`projection3d Dxy of P onto xy`
5. **默认保持教材级简洁（`scan_arrow` 与 `slice` 按需使用）**：
   - 二重积分图默认只画清晰边界曲线、阴影区域与关键交点；`scan_arrow` 穿线箭头和 `slice` 微元属于教学讲解辅助元素，不要每题默认都加，仅在明确演示换序/穿线方向或微元拆分时按需声明（如 `scan_arrow arr in D, dir=horizontal, at=0.55`），避免手算坐标拼线段。
6. **标注按需显式声明（默认零文字）**：
   - Figra DSL 默认不自动输出坐标轴字母（`x`/`y`/`O`）与数字刻度，画布保持纯几何图形；仅当你显式写 `x="x" y="y" origin="O"`、`ticks=auto`（或自定义刻度 `xticks=(1:"a", 3:"b")`）以及节点的 `label="..."` 时才渲染文字。
   - `label="..."` 内使用标准 LaTeX（无需外层 `$`），如 `label="y = x^2"`、`label="A(1,1)"`、`label="D_{xy}"`。
   - 渲染端可通过 `<figra-diagram labels="all|axes|none">`、`figra-cli render --labels` 或 `figra_render_svg` 的 `labels` 参数统一过滤或关闭所有文字。

## 3. 紧凑 DSL 速查表

### 3.1 全局指令
```text
size 540 360
range auto                       # 或 range x 0..3*pi y auto aspect=lock
axes grid=true x="x" y="y" origin="O" ticks=auto   # 默认无轴字与数字刻度，按需开启；支持 xticks=pi / step(pi/2)，以及 axes polar / axes numberline / axes off
camera auto yaw=-52 pitch=24 proj=persp(10) axes=true
param a = 1.0 in -2..2 step 0.05
```

### 3.2 2D 曲线、区域与微元
```text
f(x) = x^2 on -2..2, color=primary_curve, label="y=x^2", param=1.4
piecewise pw(x) = { x + 1 on [-2..0); x^2 on [0..2] }, color=primary_curve
parametric c(t) = (cos(t), sin(t)) on 0..2*pi
polar r(theta) = 1 + cos(theta) on 0..2*pi
implicit imp: x^3 + y^3 - 3*x*y = 0

area D between g and f on -1..2, fill=shaded_fill, fill_opacity=0.28, label="D"
polar_area L between 2 and 2*cos(theta) on 0..pi/2, fill=shaded_fill, fill_opacity=0.28
region R: x >= 0, y >= 0, x + y <= 4, fill=shaded_fill, pattern=hatch(45,7), border=primary_curve
scan_arrow s in D, dir=horizontal, at=0.6, color=accent
slice dx between g and f on 0.45..0.6, fill=accent, fill_opacity=0.38
polar_slice dth of r on 0.5..0.75, fill=accent, fill_opacity=0.38
riemann R of f on 0..2, n=6, mode=mid, fill=shaded_fill, fill_opacity=0.25   # mode=left|right|mid|trapezoid；of 前 ID 可省略
normal N of f at P, span=local(0.7, 0.7), color=secondary_curve            # 曲线法线（tangent 的 normal=true 简写）
vector_field vf: (-y, x), grid=11x11, normalize=false, scale=0.72          # 2D 向量场（支持 normalize=true 等长方向场）
```

### 3.3 2D 几何、概率与向量
```text
point P = (1, 1), label="P", pos=ne, radius=4.5, drops=xy   # drops=x|y|xy 自动生成向坐标轴的虚线垂线
point Q = on(f, a), color=accent
point I = intersect(f, g, nearest(2, 3)), label="I"        # unique|leftmost|rightmost|topmost|bottommost|index(i)|bracket(lo..hi)|nearest(x,y)
point H = foot(P, x_axis), marker=hollow
point M = lerp(A, B, 0.3)                                  # 或 mid(A,B) / polar([O,] r, theta) / reflect(P, line) / rotate(P, C, ang)
point G = centroid(A, B, C)                                # 支持 centroid / circumcenter / incenter / orthocenter
tangent T of f at Q, span=local(0.8, 0.8), color=accent
segment A -- B, ticks=2, parallel=1                        # ID 可省略；支持 arrow=true/7.5, ticks=1..3, parallel=1..2
circle C = incircle(A, B, C)                               # 支持 center_radius / through / diameter / circumcircle / incircle；ID 可省略
arc a1 = (O, 2, 0..pi/2), arrow=true, fill=accent, label="\\theta"
ellipse E = ((0, 0), 3, 1.5), rot=pi/6, fill=shaded_fill   # 支持旋转椭圆，支持 on(E, t) 与 inline 坐标 (x,y)
asymptote x = 1                                            # 装饰节点（asymptote/segment/circle/arc/ellipse/polygon/angle/right_angle/brace/label/callout）均可省略 ID
angle (A, B, C), marks=2, radius=24                        # 1..3 道等角弧线
right_angle (P, H, O), size=11
brace (O, H), side=right, offset=12, label="x"
callout at P "极值点", pos=ne, offset=28                   # 带引线与箭头的教学注释；支持 from=(x,y) 显式指定文本框位置

pmf dist = [(0, 0.25), (1, 0.5), (2, 0.25)], color=primary_curve, label="P(X=k)"
cdf F = [(0, 0.25), (1, 0.75), (2, 1.0)] on -1..3, color=secondary_curve, label="F(x)"
vector v = (0, 0) -> (3, 2), color=accent, label="\\vec{a}"
slope_field sf: dy/dx = y - x, grid=14x12, color=auxiliary
interval iv: [0..2), level=0.7, color=primary_curve
```

### 3.4 3D 曲面、旋转体、空间曲线与向量
```text
surface3d par: z = x^2 + y^2 on x=-1.4..1.4, y=-1.4..1.4, grid=14x14, label="z=x^2+y^2"
revolve3d rev: sqrt(x) on 0..4 around x, grid=14x18, caps=true, label="V_x"
curve3d helix(t) = (cos(t), sin(t), 0.25*t) on 0..4*pi, res=96, arrow=7.5
projection3d Dxy of par onto xy, coord=0, drops=4, drop_dash=dashed, label="D_{xy}"
solid box1 = box((0,0,0), (1,1,1)), hidden_dash=dashed
solid pyr = pyramid(base=[A, B, C], apex=S), fill=primary_curve, fill_opacity=0.22    # prism/pyramid 支持引用 point3d
solid tet = polyhedron(verts=[A, B, C, S], faces=[[0,1,2],[0,1,3],[1,2,3],[2,0,3]])
point3d A = (1, 0, 1), label="A"
segment3d s3 = O -- A, dash=dashed
polygon3d sec = (A, B, C), fill=accent, fill_opacity=0.25
right_angle3d (S, M, A), color=accent, hidden_dash=dashed                            # 空间直角记号，自动参与背面遮挡裁剪
vector3d n = (0, 0, 0) -> (1, 1, 2), color=accent, label="\\vec{n}"
```

## 4. 语义色与常用属性

- 语义色：`primary_curve`、`secondary_curve`、`tertiary_curve`、`accent`、`auxiliary`、`shaded_fill`、`axis`、`label_text`（或 `#RRGGBB`）。
- 方位 `pos`：`n`、`ne`、`e`、`se`、`s`、`sw`、`w`、`nw`。

## 5. 批量自愈流程（Self-Correction）

1. **CLI 批量评测 / 单图审计**（`figra-cli eval <batch.jsonl> --strict` 或 `figra-cli audit <file.figra | -> --json`，返回 `EvalItemReport`）：
   - 检查 `compile_ok`、`runtime_ok` 与 `quality_status`（`"pass" | "warn" | "fail"`）；
   - 若 `compile_ok == false`、`runtime_ok == false` 或 `quality_status == "fail"`，可直接将 `self_correction_prompt`（或 `compile.errors` / `quality.issues`）回传 LLM 修正后重跑；
   - `quality_status == "pass"` 直接入库；`"warn"` 视阈值直接入库或进入人工复核队列。
2. **浏览器端 WASM 审计**（`wasm.auditDsl(dsl)`，返回 `AuditDslResult`）：
   - 检查 `compile.ok`、`runtime_error` 与 `quality?.status`（WASM 端不生成 `self_correction_prompt`）；
   - 若 `compile.ok == false`：把 `compile.errors`（含 `line`、`code`、`snippet`、`hint`、`suggestions`）回传 LLM 修正；
   - 若 `runtime_error` 存在或 `quality?.status == "fail"`：把 `runtime_error` / `quality.issues`（如 `Q_EMPTY_GEOMETRY`、`Q_CLIPPED_ANCHOR`、`Q_LABEL_OVERLAP`）回传 LLM，引导改为 `range auto` / `camera auto` 或调整 `pos` / 定义域。
