import fig01 from '../../../fixtures/golden/01_extrema_tangent.json';
import fig02 from '../../../fixtures/golden/02_integral_area.json';
import fig03 from '../../../fixtures/golden/03_asymptote_break.json';
import fig04 from '../../../fixtures/golden/04_polar_cardioid.json';
import fig05 from '../../../fixtures/golden/05_triangle_circumcircle.json';
import fig06 from '../../../fixtures/golden/06_normal_distribution.json';

import calc01 from '../../../fixtures/calculus/01_double_integral_order_swap.json';
import calc02 from '../../../fixtures/calculus/02_polar_lune.json';
import calc03 from '../../../fixtures/calculus/03_two_circles_lens.json';
import calc04 from '../../../fixtures/calculus/04_quarter_circle_triangle.json';
import calc05 from '../../../fixtures/calculus/05_damped_sine_area.json';

import inter01 from '../../../fixtures/interactive/01_draggable_triangle.json';
import inter02 from '../../../fixtures/interactive/02_draggable_tangent.json';
import inter03 from '../../../fixtures/interactive/03_epsilon_delta_limit.json';
import inter04 from '../../../fixtures/interactive/04_implicit_folium.json';

import subj01 from '../../../fixtures/subjects/01_inequality_hatch_brace.json';
import subj02 from '../../../fixtures/subjects/02_piecewise_discontinuity.json';
import subj03 from '../../../fixtures/subjects/03_numberline_intervals.json';
import subj04 from '../../../fixtures/subjects/04_slope_and_vector_field.json';
import subj05 from '../../../fixtures/subjects/05_3d_cube_section.json';
import subj06 from '../../../fixtures/subjects/06_3d_pyramid_and_solids.json';
import calculus26Raw from '../../../fixtures/benchmark/calculus_26.jsonl?raw';
import mathSuite16Raw from '../../../fixtures/benchmark/math_suite_16.jsonl?raw';

import type { FigraRuntime } from '../sdk/figra-element';
import type { ParamDef, QualityStatus, SceneJson } from '../sdk/types';

export type GalleryGroupKey =
  | 'calculus26'
  | 'mathSuite16'
  | 'calculus'
  | 'subjects'
  | 'interactive'
  | 'golden';

interface CardMeta {
  id: string;
  source?: string;
  title: string;
  subtitle: string;
  stem?: string;
  interactive?: boolean;
  dsl?: string;
  qualityStatus?: QualityStatus;
  scene: SceneJson;
}

export interface DslPreset {
  id: string;
  name: string;
  description: string;
  source: string;
}

export interface GalleryDataset {
  calculus26: CardMeta[];
  mathSuite16: CardMeta[];
  calculus: CardMeta[];
  subjects: CardMeta[];
  interactive: CardMeta[];
  golden: CardMeta[];
  presets: DslPreset[];
}

export const GALLERY_GROUP_LABELS: Record<GalleryGroupKey, string> = {
  calculus26: '微积分基准压测（26 题）',
  mathSuite16: '通用数学全套（16 题）',
  calculus: '微积分精选场景（5 题）',
  subjects: '学科拓展（2D/3D · 6 张）',
  interactive: '互动图解实验室（Phase 2 · 5 张）',
  golden: '基础基准图（6 张）',
};

export { calculus26Raw, mathSuite16Raw };

export function extractParams(scene: SceneJson): ParamDef[] {
  const out: ParamDef[] = [];
  for (const raw of scene.nodes) {
    if (typeof raw === 'object' && raw !== null && (raw as { kind?: string }).kind === 'param') {
      out.push(raw as ParamDef);
    }
  }
  return out;
}

const CALCULUS_FIGURES: CardMeta[] = [
  {
    id: 'c01',
    source: 'Calculus · Double Integral',
    title: '二重积分 · 直角坐标换序',
    subtitle: '区域 D + 水平穿线箭头 + 显式 π/6, π/2 刻度',
    stem: '考察二重积分 $\\int_{\\frac{\\pi}{6}}^{\\frac{\\pi}{2}}\\mathrm{d}x\\int_{\\sin x}^{1}f(x,y)\\,\\mathrm{d}y$ 对应的积分区域 $D$ 与水平穿线换序示意。',
    scene: calc01 as SceneJson,
  },
  {
    id: 'c02',
    source: 'Calculus · Polar Integral',
    title: '二重积分 · 月牙形极直互换',
    subtitle: 'PolarArea(r=2 与 r=2cosθ) + 极径穿线箭头 + 极角弧',
    stem: '绘制极坐标区域 $\\frac{\\pi}{2} \\ge \\theta \\ge 0,\\ 2\\cos\\theta \\le r \\le 2$（月牙形域）的极径穿线与极角示意。',
    scene: calc02 as SceneJson,
  },
  {
    id: 'c03',
    source: 'Calculus · Two Disks Intersection',
    title: '二重积分 · 双圆交集写极坐标',
    subtitle: '圆圆自动求交 A(1,1) + π/4 分区角 + 两片 PolarArea',
    stem: '考察区域 $D=\\{(x,y)\\mid x^{2}+y^{2}\\le 2x,\\ x^{2}+y^{2}\\le 2y\\}$ 在射线 $\\theta=\\frac{\\pi}{4}$ 两侧的分片极坐标边界。',
    scene: calc03 as SceneJson,
  },
  {
    id: 'c04',
    source: 'Calculus · Composite Domain',
    title: '二重积分 · 四分之一圆与三角形拼域',
    subtitle: '第二象限 PolarArea + 第一象限 Polygon + 水平穿线箭头',
    stem: '绘制积分区域 $D=\\{(x,y)\\mid 0\\le y\\le 1,\\ -\\sqrt{1-y^{2}}\\le x\\le 1-y\\}$ 的极直复合拼接与水平穿线示意。',
    scene: calc04 as SceneJson,
  },
  {
    id: 'c05',
    source: 'Calculus · Signed Area',
    title: '一元积分 · 阻尼正弦三段面积',
    subtitle: '正/负/正三段分色 AreaBetween + π, 2π, 3π 符号刻度',
    stem: '展示阻尼正弦曲线 $y = e^{-x}\\sin x\\ (0\\le x\\le 3\\pi)$ 与 $x$ 轴在 $[0,\\pi],\\ [\\pi,2\\pi],\\ [2\\pi,3\\pi]$ 上围成的正负分段面积。',
    scene: calc05 as SceneJson,
  },
];

const INTERACTIVE_FIGURES: CardMeta[] = [
  {
    id: 'i01',
    source: 'Phase 2 · 动态几何',
    title: '可拖拽三角形 + 高线垂足 + 外接圆',
    subtitle: '直接拖动红色顶点 A / B / C，高线垂足 H 与外接圆 O 实时 DAG 联动',
    interactive: true,
    scene: inter01 as SceneJson,
  },
  {
    id: 'i02',
    source: 'Phase 2 · 曲线吸附拖拽',
    title: '可拖动切点 P 与动态切线',
    subtitle: '拖动红点 P 沿三次曲线滑动，自动重算斜率切线与到 x 轴垂足',
    interactive: true,
    scene: inter02 as SceneJson,
  },
  {
    id: 'i03',
    source: '高数 · ε-δ 极限定义',
    title: '函数极限 ε-δ 误差带与可去间断点',
    subtitle: '拖动 ε 滑块实时收缩水平带宽与去心 δ 邻域（含空心洞与孤立点）',
    interactive: true,
    scene: inter03 as SceneJson,
  },
  {
    id: 'i04',
    source: '高数 · 隐函数 Marching Squares',
    title: '笛卡尔叶形线 x³ + y³ = 3axy 与斜渐近线',
    subtitle: '纯 Rust Marching Squares 实时追踪隐式曲线与渐近线联动',
    interactive: true,
    scene: inter04 as SceneJson,
  },
  {
    id: 'i05',
    source: '概率 · 参数滑块联动',
    title: '正态分布均值 μ 与标准差 σ 联动',
    subtitle: '调节 μ / σ 滑块实时联动曲线、1σ 置信阴影与符号刻度',
    interactive: true,
    scene: fig06 as SceneJson,
  },
];

const GOLDEN_FIGURES: CardMeta[] = [
  {
    id: '01',
    title: '图 1 · 函数单调性、极值点与切线',
    subtitle: '极大/极小值点定位 + 垂足虚线 + 切点切线',
    scene: fig01 as SceneJson,
  },
  {
    id: '02',
    title: '图 2 · 定积分夹逼阴影面积',
    subtitle: '双曲线自动求交 + 封闭区域阴影 + 公式标注',
    scene: fig02 as SceneJson,
  },
  {
    id: '03',
    title: '图 3 · 含渐近线函数自适应断笔',
    subtitle: 'x = 1 奇点自动分段，不跨渐近线连斜线',
    scene: fig03 as SceneJson,
  },
  {
    id: '04',
    title: '图 4 · 极坐标心形线',
    subtitle: 'aspect_lock 1:1 等比锁定 + 极径与极角弧标',
    scene: fig04 as SceneJson,
  },
  {
    id: '05',
    title: '图 5 · 平面几何综合（无坐标轴）',
    subtitle: '三角形高线垂足 + 直角方框 + 外接圆 + 角度弧',
    scene: fig05 as SceneJson,
  },
  {
    id: '06',
    title: '图 6 · 正态分布与置信区间',
    subtitle: 'Param 参数联动 + 1σ 阴影 + μ±σ 符号刻度',
    scene: fig06 as SceneJson,
  },
];

const SUBJECT_FIGURES: CardMeta[] = [
  {
    id: 's01',
    source: '2D · 不等式可行域 + Hatching',
    title: '线性规划可行域 + 斜线阴影 + 大括号维度',
    subtitle: 'AST 线性检测 + 半平面精确裁剪 + 45° 教材斜线纹理 + 贝塞尔大括号',
    scene: subj01 as SceneJson,
  },
  {
    id: 's02',
    source: '2D · 分段函数',
    title: '分段函数与跳跃 / 可去间断点',
    subtitle: 'PiecewisePlot 多段定义 + 自动空心/实心间断点标记',
    scene: subj02 as SceneJson,
  },
  {
    id: 's03',
    source: '2D · 数轴区间',
    title: '一维数轴模式与无穷区间解集',
    subtitle: 'AxesMode::NumberLine + (-∞, -1.5) 射线箭头 + 开闭端点',
    scene: subj03 as SceneJson,
  },
  {
    id: 's04',
    source: '2D · 微分方程斜率场',
    title: '一阶 ODE 斜率场 y′ = y − x 与通解滑块',
    subtitle: '像素等比斜率短线 + 参数 C 滑块实时联动积分曲线',
    interactive: true,
    scene: subj04 as SceneJson,
  },
  {
    id: 's05',
    source: '3D · 立体几何截面',
    title: '正方体与截面三角形 MNP（可鼠标拖拽旋转）',
    subtitle: '透视投影 + 自动面遮挡虚实线切分 + 截面穿插遮挡判定',
    interactive: true,
    scene: subj05 as SceneJson,
  },
  {
    id: 's06',
    source: '3D · 组合体与高线',
    title: '正四棱锥 + 圆柱 + 圆锥（可鼠标拖拽旋转）',
    subtitle: '正交投影 + 旋转体轮廓生成线 + 背面底圆弧自动转虚线',
    interactive: true,
    scene: subj06 as SceneJson,
  },
];

interface JsonlBenchmarkRow {
  id: string;
  source?: string;
  subject?: string;
  dsl: string;
}

function buildJsonlCards(runtime: FigraRuntime, raw: string): CardMeta[] {
  const out: CardMeta[] = [];
  for (const line of raw.split('\n')) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const row = JSON.parse(trimmed) as JsonlBenchmarkRow;
    const audited = runtime.wasm.auditDsl(row.dsl);
    if (!audited.compile.ok || !audited.compile.scene) continue;
    const scene = audited.compile.scene;
    const isInteractive = Boolean(scene.camera3d || extractParams(scene).length > 0);
    const firstLine = row.dsl
      .split('\n')
      .filter(
        (l) => !l.trim().startsWith('#') && !l.trim().startsWith('size') && !l.trim().startsWith('axes'),
      )
      .slice(0, 2)
      .join(' · ');
    out.push({
      id: row.id,
      source: row.source ? `${row.source} · ${row.id}` : row.id,
      title: row.subject ?? row.id,
      subtitle: firstLine,
      interactive: isInteractive,
      dsl: row.dsl,
      qualityStatus: audited.quality?.status,
      scene,
    });
  }
  return out;
}

export function buildGalleryDataset(runtime: FigraRuntime): GalleryDataset {
  const calculus26 = buildJsonlCards(runtime, calculus26Raw);
  const mathSuite16 = buildJsonlCards(runtime, mathSuite16Raw);
  const presets: DslPreset[] = mathSuite16.map((card) => ({
    id: card.id,
    name: card.title,
    description: card.subtitle,
    source: card.dsl ?? '',
  }));

  return {
    calculus26,
    mathSuite16,
    calculus: CALCULUS_FIGURES,
    subjects: SUBJECT_FIGURES,
    interactive: INTERACTIVE_FIGURES,
    golden: GOLDEN_FIGURES,
    presets,
  };
}
