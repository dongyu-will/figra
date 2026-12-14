# Figra DSL — 数理与理工科 AI 自动出图规范

> 本文档面向大模型（LLM）、AI Agent 与批量配图管线，定义精简高通过率的 Figra DSL 语法、配图决策规则、默认视口/审美约定以及报错自愈提示格式。精简英文速查见 [../llms.txt](../llms.txt)。

## 1. 配图决策规则（何时画图 / 何时不画）

- **必须配图**：
  - 涉及函数单调性、极值/拐点、凹凸性、渐近线、切线/法线几何直观；
  - 涉及定积分求面积、旋转体体积、二重积分区域/换序/极直互换、三重积分/曲面积分在坐标面上的投影域 $D_{xy}$；
  - 涉及空间立体几何/解析几何（曲面、截面、空间曲线、向量夹角/投影/垂足）；
  - 涉及常见概率密度曲线（如正态分布/指数分布）或离散分布律（PMF）/ 分布函数（CDF）；
  - 涉及分段函数间断点、不等式可行域或微分方程积分曲线族；
  - 涉及高中与大学物理、化学、生物、地理与工程示意：斜面受力与滑轮连接体（`pulley` + `polygon` + `vector`）、有界匀强磁场偏转（`mag_field` + `arc`）、基础串联电路（`battery` / `resistor` / `capacitor` / `ground`）、电磁场与流场（`vector_field` + `implicit` + `contour`）、几何光学折射/反射与薄透镜光路（`lens`）、化学反应势垒与滴定/平衡移动（`spline` / `piecewise`）、晶体晶胞（`solid box` + `point3d`）、光合曲线与气候降水气温图（`bar` + `spline`）及天体椭圆轨道（`ellipse`）；
  - 涉及中学平面/立体几何作图与辅助线：高线（`altitude`）、中线（`median`）、角平分线（`bisector`）、垂直平分线（`perp_bisector`）、倍长/延长线（`extend ... by k`）、空间垂足高线（`altitude3d`）及圆外一点切点（`tangent_pt`），可配合 `step=<n>` 分步展示辅助线构造；
  - 涉及化学、经济学、统计学与生物动力学：反应活化能势垒与酸碱滴定曲线（`spline`）、分子势能曲线、供需均衡与无差异曲线族（`area between` + `contour`）、经验直方图（`bar` + `function_plot`）、捕食者-被捕食者 / SIR 传染病数值轨线（`ode`）与酶动力学曲线；
  - 涉及信号、控制与机器学习：调制信号与包络线、阻尼振子相平面（`vector_field` + `ode` / `parametric`）、三维损失曲面与梯度下降（`surface3d` + `curve3d` + `projection3d`）、线性 SVM 决策边界与间隔（`region` + `brace`）。
- **不要强行画图**：
  - 纯抽象代数计算/行列式化简/矩阵秩证明；
  - 无具体函数或区域的纯中值定理/级数收敛性符号证明；
  - 拓扑自动布线类图（系统架构图、流程图、状态机、复杂大规模电路网表，应交给 Mermaid / Graphviz / Circuitikz）；
  - 强专有符号库图（复杂有机合成路线、生物代谢通路，除非宿主通过 TS SDK `registerFigraPlugin` / `createMacroPlugin` 扩展了对应宏）与常规商业 BI 仪表盘。

## 2. AI 出图黄金规则（最大化一次通过率）

1. **优先使用 `range auto` 或半自动 `range x=0..3*pi y=auto`**：
   - 不要心算函数值域；省略 `size` 时默认 `560x360`。
   - 3D 场景只要包含 3D 图元即自动启用 `camera auto axes=true` 并自动关闭 2D 坐标轴，无需反复手写 `axes off` 与 `camera auto`；如需自定义视角再写 `camera auto yaw=-52 pitch=24`。
2. **凡含圆、极坐标、直角记号或向量垂直关系，必加 `aspect=lock`（简写 `lock`）**：
   - 例如：`range auto lock` 或 `range x=-1..3 y=-1..3 lock`。
3. **几何锚点先声明、后引用（拓扑序）**：
   - 先定义曲线/区域/点，再定义 `intersect`、`foot`、`tangent`、`scan_arrow`、`projection3d`、`segment`。
4. **3D 投影与旋转体用专用关键字，不要手推多边形顶点**：
   - 旋转体：`revolve3d S: sqrt(x) on 0..4 around x`
   - 显式曲面：`surface3d P: z = x^2 + y^2 on x=-1.5..1.5, y=-1.5..1.5`
   - 坐标面投影：`projection3d Dxy of P onto xy`
5. **默认保持教材级简洁（`scan_arrow` 与 `slice` 按需使用）**：
   - 二重积分图默认只画清晰边界曲线、阴影区域与关键交点；`scan_arrow` 穿线箭头和 `slice` 微元属于教学讲解辅助元素，不要每题默认都加，仅在明确演示换序/穿线方向或微元拆分时按需声明（如 `scan_arrow arr in D, dir=horizontal, at=0.55`），避免手算坐标拼线段。
   - **复杂推导优先拆成多帧分镜（Storyboard）**：当题解包含“分类讨论”、“辅助线先画后隐去”或“局部放大/换角观察”时，用 `step 1..N` 定义单源多帧场景（`set param=...` 触发联合 `range auto` 锁定稳定坐标系），并用 `<figra-diagram layout="storyboard">`、```` ```figra storyboard ```` 或 `figra_render_svg(storyboard=true)` 展开成 2～4 格低信息密度对比图。
6. **标注按需显式声明（默认零文字）**：
   - Figra DSL 默认不自动输出坐标轴字母与刻度，保持纯几何画布；需要 `x/y/O` 时可写精简预设 `axes xy`（或 `axes xy ticks`，以及 `nogrid`/`noticks`/`noarrows`、`xticks=pi`、`xticks=(1:"a", 3:"b")`）。
   - 节点文本支持简写裸引号 `"..."`（无需 `label=`），内容直接写 LaTeX（不含外层 `$`），如 `"y = x^2"`、`"D_{xy}"`。
   - 渲染端可通过 `<figra-diagram labels="all|axes|none">`、`figra-cli render --labels` 或 `figra_render_svg` 的 `labels` 参数统一过滤或关闭所有文字。

## 3. 紧凑 DSL 速查表

### 3.1 全局指令
```text
range auto                       # 省略 size 默认 560x360；或 range x=0..3*pi y=auto lock
axes xy ticks                    # `xy` 显式开启 x/y/O；支持 `nogrid`/`noticks`/`noarrows`、`xticks=pi`、`axes polar`、`axes semilogx|semilogy|loglog`、`axes numberline [xy]`、`axes off`
camera auto yaw=-52 pitch=24     # 3D 场景可省略（有 3D 图元自动开启 `camera auto axes=true` 与 `axes off`）；支持 `ortho`/`persp`、`axes`/`noaxes`
param a = 1.0 in -2..2 step 0.05
step 1 "a < 0：无实根" set a=-1 focus=f             # 分步/多帧指令：支持 `"标题"`、`set param=val`、`range x=.. y=..`、`camera yaw=.. pitch=.. zoom=..`、`focus=a,b`
```

### 3.2 2D 曲线、区域与微元
```text
y = x^2 on -2..2, "y=x^2"                              # 匿名函数简写（被后续节点引用时写 f(x) = x^2 on -2..2, c=primary, param=1.4）
piecewise pw(x) = { x + 1 on [-2..0); x^2 on [0..2] }
parametric c(t) = (cos(t), sin(t)) on 0..2*pi
polar r(theta) = 1 + cos(theta) on 0..2*pi
implicit x^3 + y^3 - 3*x*y = 0

area of f on 0..2, f=shaded, fop=0.28, "D"             # 简写 `area of` 以下界 0；双曲线区间写 area [D] between g and f on -1..2
polar_area of r on 0..pi/2, f=shaded, fop=0.28
region x >= 0, y >= 0, x + y <= 4, pattern=hatch(45,7), border=primary
scan_arrow in D, dir=horizontal, at=0.6
slice of f on 0.45..0.6, f=accent, fop=0.38
polar_slice of r on 0.5..0.75, f=accent, fop=0.38
riemann of f on 0..2, n=6, mode=mid                    # mode=left|right|mid|trapezoid
normal of f at P, span=0.7, c=secondary                # 对称跨度 `span=0.7` / `span=local(0.7)` / `span=inf`
vector_field vf: (-y, x), grid=11x11, normalize
ode orb: (1.1*x - 0.4*x*y, 0.1*x*y - 0.4*y) from (6, 2.75) on 0..10.5, steps=260, arrow
contour psi: x*y, levels=[6, 12, 16, 24], grid=72x72, c=primary   # 或 levels=lo..hi, n=5
```

### 3.3 2D 几何、概率与向量
```text
point P = (1, 1), "P", pos=ne, radius=4.5, drops=xy    # 裸旗标: dashed|dotted|hollow|nomarker|cross|plus|square|otimes|odot|arrow|interactive|caps|nocaps|wireframe|nowireframe|normalize
point Q = on(f, a), c=accent
point I = intersect(f, g, nearest(2, 3)), "I"          # unique|leftmost|rightmost|topmost|bottommost|index(i)|bracket(lo..hi)|nearest(x,y)
point H = foot(P, x_axis), hollow
point M = lerp(A, B, 0.3)                              # 或 mid(A,B) / polar([O,] r, theta) / reflect(P, line) / rotate(P, C, ang)
point G = centroid(A, B, C)                            # centroid / circumcenter / incenter / orthocenter
point T = tangent_pt(P, C, 1)                          # 圆外一点作切线切点（side=1|-1）；内角平分线垂足 bisector(A, V, B)
altitude H = from C to A -- B, "H", step=2             # 平面辅助线（自动生成垂足+虚线+直角记号，并同步继承 step=）
median M = from C to A -- B, ticks=1, "M", step=2      # 中线辅助线（中点+虚线+可选等分标记）
bisector D = of (A, C, B), marks=1, "D", step=2        # 角平分线辅助线（垂足+虚线+等角弧标记）
perp_bisector M = of A -- B, "M", step=2               # 垂直平分线辅助线（中点+虚直线+直角记号）
extend E = A -- M by 1, "E", step=2                    # 延长/倍长辅助线（by 1 即倍长中线）
tangent of f at Q, span=0.8, c=accent                  # 装饰或单次使用节点均可省略 ID
segment A -- B, ticks=2, parallel=1                        # 支持 `--` / `->` / `<-` / `<->` 双向箭头
circle incircle(A, B, C)
arc (O, 2, 0..pi/2), arrow, f=accent, "\\theta"
ellipse ((0, 0), 3, 1.5), rot=pi/6, f=shaded
asymptote x = 1, dashed
angle (A, B, C), marks=2, radius=24
right_angle (P, H, O), size=11
brace (O, H), side=right, offset=12, "x"
callout at P "极值点", pos=ne, offset=28

pmf [(0, 0.25), (1, 0.5), (2, 0.25)], "P(X=k)"
cdf [(0, 0.25), (1, 0.75), (2, 1.0)] on -1..3, "F(x)"
scatter [(0.5, 4.1, 0.3), (1.0, 3.2, 0.25)], square, c=accent    # 通用散点（可选第 3 项为 y 误差棒）
polyline [(0.01, 0), (1, 0), (100, -40)], dashed, c=aux            # 通用折线（支持 smooth/closed/f=/marker=）
spline [(0.4, 1.8), (2.2, 3.2), (3.0, 4.4), (5.6, 0.9)], c=primary # 保形样条（支持 closed 与 f= 填充）
bar [(-1.5, 0.11), (-0.5, 0.34), (0.5, 0.36)], bw=0.88, f=primary  # 直方图柱状简写
spring Wall -- Mass, coils=7, amp=0.18, c=primary                  # 物理弹簧简写（支持 param 动态端点）
ground (-0.1, 0) -- (4.0, 0), n=10, side=right                     # 墙壁/地面斜线支撑简写
resistor (0, 3) -- (4, 3), n=6, amp=0.2, c=primary                 # 电路电阻简写
capacitor (4, 3) -- (4, 0), amp=0.32, c=secondary                  # 电路电容简写
battery (0, 0) -- (0, 3), amp=0.32, c=accent                       # 直流电源简写
lens (0, -1.7) -- (0, 1.7), mode=convex, amp=0.2, f=shaded         # 光学薄透镜简写（convex|concave）
pulley P = (3.8, 2.7), radius=0.28, c=axis                         # 物理定滑轮/动滑轮简写
mag_field B = (0, 0)..(3.6, 2.6), grid=6x4, mode=in, c=aux         # 有界匀强磁场简写（mode=in 叉 / mode=out 点）
vector (3, 2), "\\vec{a}"                              # 或 vector [v =] A -> B
slope_field dy/dx = y - x, grid=14x12, c=aux
interval [0..2), level=0.7
```

### 3.4 3D 曲面、旋转体、空间曲线与向量
```text
surface3d z = x^2 + y^2 on -1.4..1.4, grid=14x14, "z=x^2+y^2"       # 单一 `on a..b` 自动应用到 x 与 y
revolve3d sqrt(x) on 0..4 around x, grid=14x18, caps, "V_x"
curve3d helix(t) = (cos(t), sin(t), 0.25*t) on 0..4*pi, res=96, arrow
projection3d of par onto xy, drops=4, drop_dash=dashed, "D_{xy}"
solid box((0,0,0), (1,1,1)), hidden_dash=dashed
solid pyramid(base=[A, B, C], apex=S), f=primary, fop=0.22
solid polyhedron(verts=[A, B, C, S], faces=[[0,1,2],[0,1,3],[1,2,3],[2,0,3]])
point3d A = (1, 0, 1), "A"
segment3d O -- A, dashed
polygon3d (A, B, C), f=accent, fop=0.25
right_angle3d (S, M, A), c=accent, hidden_dash=dashed
altitude3d O = from S to (A, B, C), c=accent, "O", step=2          # 空间高线辅助线（支持平面 (A,B,C) 或棱 A -- B）
vector3d (1, 1, 2), "\\vec{n}"
```

## 4. 语义色与精简属性速查

- 语义色（`color=` / `c=`）：`primary`（`primary_curve`）、`secondary`（`secondary_curve`）、`tertiary`（`tertiary_curve`）、`accent`、`aux`（`auxiliary`）、`shaded`（`shaded_fill`）、`axis`、`text`（`label_text`）、`bg`（`canvas_bg`）或 `#RRGGBB`。
- 短属性别名：`c=`（`color`）、`f=`（`fill`）、`op=`（`opacity`）、`fop=`（`fill_opacity`）、`w=`（`width`）、`lbl=`（`label`）、`step=<n>` / `step=<a>..<b>` / `only=<n>`、`visible=false`，以及裸引号 `"..."` 与裸旗标（`dashed`、`dotted`、`hollow`、`nomarker`、`hidden`、`arrow`、`interactive`、`caps`/`nocaps`、`wireframe`/`nowireframe`、`normalize`）。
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
