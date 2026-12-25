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
import disciplines12Raw from '../../../fixtures/benchmark/disciplines_12.jsonl?raw';
import geometryTeaching10Raw from '../../../fixtures/benchmark/geometry_teaching_10.jsonl?raw';
import highSchool12Raw from '../../../fixtures/benchmark/high_school_12.jsonl?raw';
import mathSuite16Raw from '../../../fixtures/benchmark/math_suite_16.jsonl?raw';
import stemShowcase8Raw from '../../../fixtures/benchmark/stem_showcase_8.jsonl?raw';
import stemV03Raw from '../../../fixtures/benchmark/stem_v03_4.jsonl?raw';

import type { FigraRuntime, ParamDef, QualityStatus, SceneJson } from 'figra';
import { BENCHMARK_TITLES_ZH, type LocalizedText } from './i18n';

export type GalleryGroupKey =
  | 'highSchool12'
  | 'disciplines12'
  | 'calculus26'
  | 'mathSuite16'
  | 'geometryTeaching10'
  | 'stemShowcase8'
  | 'calculus'
  | 'subjects'
  | 'interactive'
  | 'golden';

interface CardMeta {
  id: string;
  title: string | LocalizedText;
  subtitle?: string | LocalizedText;
  stem?: string | LocalizedText;
  interactive?: boolean;
  dsl?: string;
  qualityStatus?: QualityStatus;
  scene: SceneJson;
}

export type PresetCategory = 'featured' | 'high_school' | 'disciplines' | 'stem' | 'math' | 'geometry';

export interface DslPreset {
  id: string;
  name: string | LocalizedText;
  source: string;
  category: PresetCategory;
  featured?: boolean;
  featuredLabel?: LocalizedText;
}

export interface GalleryDataset {
  getGroup: (key: GalleryGroupKey) => CardMeta[];
  presets: DslPreset[];
}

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
    title: { en: 'Double Integral · Order Swap', zh: '二重积分 · 直角坐标换序' },
    stem: {
      en: 'Domain $D$ and horizontal sweep for $\\int_{\\frac{\\pi}{6}}^{\\frac{\\pi}{2}}\\mathrm{d}x\\int_{\\sin x}^{1}f(x,y)\\,\\mathrm{d}y$.',
      zh: '考察二重积分 $\\int_{\\frac{\\pi}{6}}^{\\frac{\\pi}{2}}\\mathrm{d}x\\int_{\\sin x}^{1}f(x,y)\\,\\mathrm{d}y$ 对应的积分区域 $D$ 与水平穿线换序示意。',
    },
    scene: calc01 as SceneJson,
  },
  {
    id: 'c02',
    title: { en: 'Double Integral · Polar Lune', zh: '二重积分 · 月牙形极直互换' },
    stem: {
      en: 'Polar domain $\\frac{\\pi}{2} \\ge \\theta \\ge 0,\\ 2\\cos\\theta \\le r \\le 2$ with radial sweep arrow and angle arc.',
      zh: '绘制极坐标区域 $\\frac{\\pi}{2} \\ge \\theta \\ge 0,\\ 2\\cos\\theta \\le r \\le 2$（月牙形域）的极径穿线与极角示意。',
    },
    scene: calc02 as SceneJson,
  },
  {
    id: 'c03',
    title: { en: 'Double Integral · Two Disks Lens', zh: '二重积分 · 双圆交集写极坐标' },
    stem: {
      en: 'Intersection $D=\\{(x,y)\\mid x^{2}+y^{2}\\le 2x,\\ x^{2}+y^{2}\\le 2y\\}$ split along $\\theta=\\frac{\\pi}{4}$.',
      zh: '考察区域 $D=\\{(x,y)\\mid x^{2}+y^{2}\\le 2x,\\ x^{2}+y^{2}\\le 2y\\}$ 在射线 $\\theta=\\frac{\\pi}{4}$ 两侧的分片极坐标边界。',
    },
    scene: calc03 as SceneJson,
  },
  {
    id: 'c04',
    title: { en: 'Double Integral · Composite Domain', zh: '二重积分 · 四分之一圆与三角形拼域' },
    stem: {
      en: 'Composite domain $D=\\{(x,y)\\mid 0\\le y\\le 1,\\ -\\sqrt{1-y^{2}}\\le x\\le 1-y\\}$ with horizontal sweep.',
      zh: '绘制积分区域 $D=\\{(x,y)\\mid 0\\le y\\le 1,\\ -\\sqrt{1-y^{2}}\\le x\\le 1-y\\}$ 的极直复合拼接与水平穿线示意。',
    },
    scene: calc04 as SceneJson,
  },
  {
    id: 'c05',
    title: { en: 'Definite Integral · Damped Sine Area', zh: '一元积分 · 阻尼正弦三段面积' },
    stem: {
      en: 'Signed area between $y = e^{-x}\\sin x$ and the $x$-axis on $[0,\\pi], [\\pi,2\\pi], [2\\pi,3\\pi]$.',
      zh: '展示阻尼正弦曲线 $y = e^{-x}\\sin x\\ (0\\le x\\le 3\\pi)$ 与 $x$ 轴在 $[0,\\pi],\\ [\\pi,2\\pi],\\ [2\\pi,3\\pi]$ 上围成的正负分段面积。',
    },
    scene: calc05 as SceneJson,
  },
];

const INTERACTIVE_FIGURES: CardMeta[] = [
  {
    id: 'i01',
    title: { en: 'Draggable Triangle · Altitude & Circumcircle', zh: '可拖拽三角形 + 高线垂足 + 外接圆' },
    subtitle: { en: 'Drag vertices A, B, or C to update altitude and circumcircle', zh: '拖动顶点 A / B / C，高线垂足与外接圆实时联动' },
    interactive: true,
    scene: inter01 as SceneJson,
  },
  {
    id: 'i02',
    title: { en: 'Draggable Tangent Point', zh: '可拖动切点 P 与动态切线' },
    subtitle: { en: 'Drag point P along the curve to update tangent and foot', zh: '拖动 P 沿曲线滑动，自动重算切线与垂足' },
    interactive: true,
    scene: inter02 as SceneJson,
  },
  {
    id: 'i03',
    title: { en: 'ε-δ Limit Bands & Removable Discontinuity', zh: '函数极限 ε-δ 误差带与可去间断点' },
    subtitle: { en: 'Slide ε to shrink the horizontal band and δ neighborhood', zh: '拖动 ε 滑块收缩水平带宽与去心 δ 邻域' },
    interactive: true,
    scene: inter03 as SceneJson,
  },
  {
    id: 'i04',
    title: { en: 'Folium of Descartes x³ + y³ = 3axy', zh: '笛卡尔叶形线 x³ + y³ = 3axy 与斜渐近线' },
    subtitle: { en: 'Adjust parameter a to update the implicit curve and asymptote', zh: '拖动参数 a 实时更新隐函数曲线与渐近线' },
    interactive: true,
    scene: inter04 as SceneJson,
  },
  {
    id: 'i05',
    title: { en: 'Normal Distribution (μ, σ)', zh: '正态分布均值 μ 与标准差 σ 联动' },
    subtitle: { en: 'Adjust μ and σ sliders to update the curve and 1σ band', zh: '调节 μ / σ 滑块实时更新密度曲线与 1σ 区间' },
    interactive: true,
    scene: fig06 as SceneJson,
  },
];

const GOLDEN_FIGURES: CardMeta[] = [
  {
    id: '01',
    title: { en: 'Monotonicity, Extrema & Tangent', zh: '函数单调性、极值点与切线' },
    subtitle: { en: 'Extrema · Drop lines · Tangent line', zh: '极值定位 · 垂足虚线 · 切线' },
    scene: fig01 as SceneJson,
  },
  {
    id: '02',
    title: { en: 'Area Between Two Curves', zh: '定积分夹逼阴影面积' },
    subtitle: { en: 'Curve intersection · Shaded region', zh: '曲线求交 · 封闭区域阴影' },
    scene: fig02 as SceneJson,
  },
  {
    id: '03',
    title: { en: 'Asymptote-Safe Curve Split', zh: '含渐近线函数自适应断笔' },
    subtitle: { en: 'Clean break at x = 1 pole without spurious chords', zh: 'x = 1 奇点自动分段不连斜线' },
    scene: fig03 as SceneJson,
  },
  {
    id: '04',
    title: { en: 'Polar Cardioid', zh: '极坐标心形线' },
    subtitle: { en: '1:1 aspect lock · Radius & angle arc', zh: '1:1 等比锁定 · 极径与极角弧' },
    scene: fig04 as SceneJson,
  },
  {
    id: '05',
    title: { en: 'Euclidean Geometry', zh: '平面几何综合' },
    subtitle: { en: 'Altitude foot · Right angle · Circumcircle', zh: '高线垂足 · 直角记号 · 外接圆' },
    scene: fig05 as SceneJson,
  },
  {
    id: '06',
    title: { en: 'Normal Distribution & 1σ Interval', zh: '正态分布与置信区间' },
    subtitle: { en: 'Parameter sliders · 1σ fill · Symbolic ticks', zh: '参数联动 · 1σ 阴影 · 符号刻度' },
    scene: fig06 as SceneJson,
  },
];

const SUBJECT_FIGURES: CardMeta[] = [
  {
    id: 's01',
    title: { en: 'Linear Programming Region & Braces', zh: '线性规划可行域 + 斜线填充 + 大括号' },
    subtitle: { en: 'Half-plane clip · 45° hatch fill · Brace dimension', zh: '半平面裁剪 · 45° 斜线阴影 · 大括号标注' },
    scene: subj01 as SceneJson,
  },
  {
    id: 's02',
    title: { en: 'Piecewise Function & Discontinuities', zh: '分段函数与跳跃 / 可去间断点' },
    subtitle: { en: 'Multi-branch plot · Hollow & solid endpoints', zh: '多段定义 · 自动空心/实心端点标记' },
    scene: subj02 as SceneJson,
  },
  {
    id: 's03',
    title: { en: 'Number Line & Unbounded Intervals', zh: '一维数轴与无穷区间解集' },
    subtitle: { en: 'Number line · Ray arrows · Open/closed bounds', zh: '数轴模式 · 射线箭头 · 开闭端点' },
    scene: subj03 as SceneJson,
  },
  {
    id: 's04',
    title: { en: 'First-Order ODE Slope Field y′ = y − x', zh: '一阶 ODE 斜率场 y′ = y − x' },
    subtitle: { en: 'Direction field · Solution slider C', zh: '斜率方向场 · 参数 C 通解曲线滑块' },
    interactive: true,
    scene: subj04 as SceneJson,
  },
  {
    id: 's05',
    title: { en: 'Cube & Cross-Section Triangle MNP', zh: '正方体与截面三角形 MNP' },
    subtitle: { en: 'Perspective projection · Hidden dashed edges', zh: '透视投影 · 被遮挡棱自动虚线化' },
    interactive: true,
    scene: subj05 as SceneJson,
  },
  {
    id: 's06',
    title: { en: 'Square Pyramid, Cylinder & Cone', zh: '正四棱锥 + 圆柱 + 圆锥' },
    subtitle: { en: 'Orthographic projection · Hidden back arcs', zh: '正交投影 · 轮廓线与背面底弧虚线化' },
    interactive: true,
    scene: subj06 as SceneJson,
  },
];

interface JsonlBenchmarkRow {
  id: string;
  subject?: string;
  dsl: string;
}

interface ParsedBenchmarkRow extends JsonlBenchmarkRow {
  title: string | LocalizedText;
}

type JsonlGroupKey =
  | 'highSchool12'
  | 'disciplines12'
  | 'calculus26'
  | 'mathSuite16'
  | 'geometryTeaching10'
  | 'stemShowcase8';

const STATIC_GROUPS: Partial<Record<GalleryGroupKey, CardMeta[]>> = {
  calculus: CALCULUS_FIGURES,
  subjects: SUBJECT_FIGURES,
  interactive: INTERACTIVE_FIGURES,
  golden: GOLDEN_FIGURES,
};

function parseJsonlRows(raw: string): ParsedBenchmarkRow[] {
  const out: ParsedBenchmarkRow[] = [];
  for (const line of raw.split('\n')) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const row = JSON.parse(trimmed) as JsonlBenchmarkRow;
    const enTitle = row.subject ?? row.id;
    const zhTitle = BENCHMARK_TITLES_ZH[row.id];
    out.push({
      ...row,
      title: zhTitle ? { en: enTitle, zh: zhTitle } : enTitle,
    });
  }
  return out;
}

function buildJsonlCards(runtime: FigraRuntime, rows: ParsedBenchmarkRow[]): CardMeta[] {
  const out: CardMeta[] = [];
  for (const row of rows) {
    const audited = runtime.wasm.auditDsl(row.dsl);
    if (!audited.compile.ok || !audited.compile.scene) continue;
    const scene = audited.compile.scene;
    const isInteractive = Boolean(scene.camera3d || extractParams(scene).length > 0);
    out.push({
      id: row.id,
      title: row.title,
      interactive: isInteractive,
      dsl: row.dsl,
      qualityStatus: audited.quality?.status,
      scene,
    });
  }
  return out;
}

const TEACHING_PRESETS: DslPreset[] = [
  {
    id: 'step_tangent_demo',
    category: 'featured',
    featured: true,
    featuredLabel: { en: 'Step-by-Step Teaching', zh: '分步教学' },
    name: {
      en: 'Teaching Steps · Derivative & Tangent',
      zh: '分步教学 · 导数与切线构造',
    },
    source: [
      'range x -1.2..3.6 y -0.8..5.5',
      'axes xy',
      'step 1 "Draw curve f(x)" focus=f',
      'step 2 "Pick point P on f" focus=P',
      'step 3 "Draw tangent T at P" focus=P,T',
      'step 4 "Shade area under f" focus=D',
      'param x0 = 1.6 in 0.4..2.4 step 0.05',
      'f(x) = 0.5*x^2 + 0.4, c=primary, "f(x)", step=1',
      'point P = on(f, x0), c=accent, interactive, drops=xy, "P", pos=nw, step=2',
      'tangent T of f at P, span=1.1, c=secondary, "T", step=3',
      'area D of f on 0..2, f=shaded, fop=0.28, "D", step=4',
    ].join('\n'),
  },
];

const FEATURED_BADGES: Record<string, LocalizedText> = {
  calc_15_damped_sine_area: { en: '2D Calculus', zh: '2D 微积分' },
  ms_09_surface3d_projection: { en: '3D Surface', zh: '3D 曲面' },
  stem_01_inclined_plane_fbd: { en: 'Physics · Mechanics', zh: '物理力学' },
  stem_04_am_modulation: { en: 'Signal Processing', zh: '信号处理' },
  stem_11_experimental_fit: { en: 'Experimental Data', zh: '实验数据' },
  disc_10_lotka_volterra: { en: 'Biology · ODE Orbits', zh: '生物动力 · ODE 轨线' },
  disc_04_activation_energy: { en: 'Chemistry · Reaction', zh: '化学反应 · 势能曲线' },
  hs_01_double_median_aux: { en: 'Geometry · Double Median', zh: '几何辅助线 · 倍长中线' },
  hs_07_charged_particle_bfield: { en: 'Physics · Lorentz Orbit', zh: '高中物理 · 磁场偏转' },
};

const FEATURED_ORDER = [
  'calc_15_damped_sine_area',
  'ms_09_surface3d_projection',
  'stem_01_inclined_plane_fbd',
  'stem_04_am_modulation',
  'stem_11_experimental_fit',
  'disc_10_lotka_volterra',
  'disc_04_activation_energy',
  'hs_01_double_median_aux',
  'hs_07_charged_particle_bfield',
];

export function buildGalleryDataset(runtime: FigraRuntime): GalleryDataset {
  const highSchool12Rows = parseJsonlRows(highSchool12Raw);
  const disciplines12Rows = parseJsonlRows(disciplines12Raw);
  const calculus26Rows = parseJsonlRows(calculus26Raw);
  const mathSuite16Rows = parseJsonlRows(mathSuite16Raw);
  const geometryTeaching10Rows = parseJsonlRows(geometryTeaching10Raw);
  const stemShowcase8Rows = [
    ...parseJsonlRows(stemShowcase8Raw),
    ...parseJsonlRows(stemV03Raw),
  ];

  const jsonlGroupRows: Record<JsonlGroupKey, ParsedBenchmarkRow[]> = {
    highSchool12: highSchool12Rows,
    disciplines12: disciplines12Rows,
    calculus26: calculus26Rows,
    mathSuite16: mathSuite16Rows,
    geometryTeaching10: geometryTeaching10Rows,
    stemShowcase8: stemShowcase8Rows,
  };

  const rowById = new Map<string, ParsedBenchmarkRow>();
  for (const row of [
    ...highSchool12Rows,
    ...disciplines12Rows,
    ...calculus26Rows,
    ...stemShowcase8Rows,
    ...mathSuite16Rows,
    ...geometryTeaching10Rows,
  ]) {
    rowById.set(row.id, row);
  }

  const featuredCards: DslPreset[] = FEATURED_ORDER.flatMap((id) => {
    const row = rowById.get(id);
    if (!row?.dsl) return [];
    return [
      {
        id: row.id,
        name: row.title,
        source: row.dsl,
        category: 'featured' as const,
        featured: true,
        featuredLabel: FEATURED_BADGES[id],
      },
    ];
  });

  const seenIds = new Set<string>([...TEACHING_PRESETS, ...featuredCards].map((p) => p.id));
  const mapGroup = (rows: ParsedBenchmarkRow[], category: PresetCategory): DslPreset[] =>
    rows.flatMap((row) => {
      if (!row.dsl || seenIds.has(row.id)) return [];
      seenIds.add(row.id);
      return [{ id: row.id, name: row.title, source: row.dsl, category }];
    });

  const presets: DslPreset[] = [
    ...TEACHING_PRESETS,
    ...featuredCards,
    ...mapGroup(highSchool12Rows, 'high_school'),
    ...mapGroup(disciplines12Rows, 'disciplines'),
    ...mapGroup(stemShowcase8Rows, 'stem'),
    ...mapGroup(mathSuite16Rows, 'math'),
    ...mapGroup(geometryTeaching10Rows, 'geometry'),
  ];

  const groupCache = new Map<GalleryGroupKey, CardMeta[]>();

  function getGroup(key: GalleryGroupKey): CardMeta[] {
    const cached = groupCache.get(key);
    if (cached) return cached;

    const staticCards = STATIC_GROUPS[key];
    if (staticCards) {
      groupCache.set(key, staticCards);
      return staticCards;
    }

    const cards = buildJsonlCards(runtime, jsonlGroupRows[key as JsonlGroupKey]);
    groupCache.set(key, cards);
    return cards;
  }

  return {
    getGroup,
    presets,
  };
}
