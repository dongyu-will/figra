import type { GalleryGroupKey } from './gallery-data';

export type Locale = 'en' | 'zh';

export interface LocalizedText {
  en: string;
  zh: string;
}

const LOCALE_STORAGE_KEY = 'figra.playground.locale';

export const SUN_ICON_SVG =
  '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/></svg>';

export const MOON_ICON_SVG =
  '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>';

export function detectInitialLocale(): Locale {
  const queryLang = new URLSearchParams(window.location.search).get('lang');
  if (queryLang === 'en' || queryLang === 'zh') {
    return queryLang;
  }
  try {
    const saved = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    if (saved === 'en' || saved === 'zh') {
      return saved;
    }
  } catch {
  }
  return 'en';
}

export function saveLocale(locale: Locale): void {
  document.documentElement.lang = locale === 'zh' ? 'zh-CN' : 'en';
  try {
    window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  } catch {
  }
}

export function resolveText(text: string | LocalizedText, locale: Locale): string {
  return typeof text === 'string' ? text : text[locale];
}

export const BENCHMARK_TITLES_ZH: Record<string, string> = {
  ms_01_extrema_tangent: '微积分 · 极值与切线',
  ms_02_integral_slice: '微积分 · 积分面积与微元',
  ms_03_asymptote_break: '微积分 · 渐近线断笔',
  ms_04_piecewise_jumps: '微积分 · 分段函数间断点',
  ms_05_double_integral_scan: '微积分 · 二重积分穿线箭头',
  ms_06_polar_lune_scan: '微积分 · 极坐标月牙与微元',
  ms_07_ode_slope_field: '微分方程 · 斜率场与解曲线族',
  ms_08_revolve3d_volume: '3D · 旋转体曲面',
  ms_09_surface3d_projection: '3D · 抛物面与 xy 投影',
  ms_10_curve3d_helix_proj: '3D · 空间螺旋线与投影',
  ms_11_vector3d_plane: '3D · 平面与法向量',
  ms_12_vector2d_projection: '线性代数 · 二维向量投影',
  ms_13_pmf_cdf: '概率论 · 离散分布律与分布函数',
  ms_14_normal_distribution: '概率论 · 正态分布',
  ms_15_lp_hatch_brace: '最优化 · 可行域与大括号',
  ms_16_numberline_intervals: '代数 · 数轴区间',
  gt_01_trig_pi_ticks: '三角函数 · π 刻度与相位差',
  gt_02_polar_grid_rose: '极坐标 · 极坐标网格与玫瑰线扇叶',
  gt_03_triangle_incircle: '平面几何 · 内心内切圆与等长等角记号',
  gt_04_ellipse_drops: '解析几何 · 旋转椭圆、垂足线与扇形弧',
  gt_05_riemann_midpoint: '微积分 · 中点黎曼和',
  gt_06_tangent_normal_callout: '微积分 · 切线、法线与引线标注',
  gt_07_vector_field_circle: '向量微积分 · 旋转二维向量场',
  gt_08_pyramid_right_angle3d: '立体几何 · 棱锥高线与 3D 直角记号',
  gt_09_polyhedron_prism_point3d: '立体几何 · 三维多面体与棱锥构造',
  gt_10_nearest_intersection_reflection: '平面几何 · 最近交点与轴对称反射',
  stem_01_inclined_plane_fbd: '物理 · 斜面滑块受力分析',
  stem_02_dipole_electric_field: '电磁学 · 电偶极子电场矢量场',
  stem_03_snell_refraction: '光学 · 斯涅尔折射与反射光路',
  stem_04_am_modulation: '信号处理 · 调幅信号与包络线',
  stem_05_damped_phase_portrait: '控制与动力学 · 阻尼振子相平面',
  stem_06_ml_loss_landscape_3d: '机器学习 · 三维损失曲面与梯度下降',
  stem_07_svm_margin: '机器学习 · 线性 SVM 决策边界与间隔',
  stem_08_kepler_orbit: '天体物理 · 开普勒椭圆轨道',
  stem_09_bode_lowpass: '控制与电路 · 一阶低通波特图 (semilogx)',
  stem_10_pole_zero_map: '控制理论 · s 平面零极点图',
  stem_11_experimental_fit: '实验科学 · 数据拟合与误差棒',
  stem_12_spring_mass_oscillator: '力学 · 弹簧振子与墙壁地面',
  calc_01_order_swap: '微积分 · 二重积分换序',
  calc_02_polar_circle: '微积分 · 极坐标圆域',
  calc_03_piecewise_order_swap: '微积分 · 分段积分区域',
  calc_04_octant_disk: '微积分 · 八分圆扇形域',
  calc_05_polar_lune: '微积分 · 极坐标月牙域',
  calc_06_upper_polar_circle: '微积分 · 上半极坐标圆扇形',
  calc_07_quarter_disk_triangle: '微积分 · 四分之一圆与三角形',
  calc_08_two_circles_lens: '微积分 · 双圆交集区域',
  calc_09_offset_disk: '微积分 · 偏心圆不等式域',
  calc_10_parabola_region: '微积分 · 抛物线围成区域',
  calc_11_semicircle_abs: '微积分 · 半圆与绝对值函数',
  calc_12_two_circles_r2: '微积分 · 双圆交集 (r=2)',
  calc_13_parabola_leaf: '微积分 · 抛物线叶形域',
  calc_14_triangle_order_swap: '微积分 · 三角形积分域',
  calc_15_damped_sine_area: '微积分 · 阻尼正弦分段面积',
  calc_16_convexity_integral: '微积分 · 凹凸性与定积分',
  calc_17_piecewise_integral: '微积分 · 分段连续曲线',
  calc_18_jump_discontinuity: '微积分 · 跳跃间断点',
  calc_19_abs_sine_integral: '微积分 · 周期绝对正弦面积',
  calc_20_higher_derivative_abs: '微积分 · 光滑性与绝对值',
  calc_21_odd_monotone_cubic: '微积分 · 单调奇次函数',
  calc_22_ode_particular_area: '微积分 · 指数衰减面积',
  calc_23_bivariate_extrema_surface: '3D · 二元曲面与极值',
  calc_24_uniform_geometric_prob: '概率论 · 二维均匀几何概型',
  calc_25_three_planes_prism: '线性代数 · 三平面相交',
  calc_26_cylinder_projection: '3D · 柱面与 xy 投影',
};

export interface PlaygroundMessages {
  docTitle: string;
  tagline: string;
  docsLink: string;
  featuredLabel: string;
  editorHeading: string;
  previewHeading: string;
  tabPlayground: string;
  tabGallery: string;
  tabAria: string;
  widthAria: string;
  galleryGroupAria: string;
  widthAuto: string;
  langToggleLabel: string;
  langToggleAria: string;
  themeToDark: string;
  themeToLight: string;
  initFailed: (msg: string) => string;
  reset: string;
  hint3d: string;
  hint2d: string;
  edit: string;
  presetAria: string;
  editorAria: string;
  share: string;
  copyMd: string;
  copySvg: string;
  copyDsl: string;
  json: string;
  hideJson: string;
  saveSvg: string;
  savePng: string;
  copied: string;
  copyFailed: string;
  copyManual: string;
  galleryImport: (id: string) => string;
  compileErrors: (n: number) => string;
  auditSummary: (nodes: number, labels: number, overlaps: number) => string;
  nodeCount: (n: number) => string;
  suggestionInline: (list: string[]) => string;
  hintInline: (hint: string) => string;
  issueSuggestion: (s: string) => string;
  qualityStatus: Record<'pass' | 'warn' | 'fail', string>;
  statusOk: string;
  statusError: string;
  statusCompileErr: string;
  statusRuntimeErr: string;
  nodesHeading: string;
  clearHighlight: string;
  showAllNodes: string;
  toggleVisibilityAria: (id: string) => string;
  highlightNodeAria: (id: string) => string;
  presetGroups: Record<'featured' | 'stem' | 'math' | 'geometry', string>;
  groups: Record<GalleryGroupKey, string>;
}

const MESSAGES: Record<Locale, PlaygroundMessages> = {
  en: {
    docTitle: 'Figra — Mermaid for Math & STEM',
    tagline: 'Mermaid for Math & STEM',
    docsLink: 'Docs',
    featuredLabel: 'Try an example',
    editorHeading: 'Figra DSL',
    previewHeading: 'Live Preview',
    tabPlayground: 'Playground',
    tabGallery: 'Gallery',
    tabAria: 'View switch',
    widthAria: 'Canvas width presets',
    galleryGroupAria: 'Gallery categories',
    widthAuto: 'Auto',
    langToggleLabel: '中文',
    langToggleAria: '切换为中文',
    themeToDark: 'Switch to dark mode',
    themeToLight: 'Switch to light mode',
    initFailed: (msg) => `Init failed: ${msg}`,
    reset: 'Reset',
    hint3d: 'Drag to orbit · Scroll to zoom · Double-click to reset',
    hint2d: 'Drag · Scroll to zoom · Double-click to reset',
    edit: 'Edit',
    presetAria: 'DSL preset',
    editorAria: 'Figra DSL editor',
    share: 'Share',
    copyMd: 'Copy MD',
    copySvg: 'Copy SVG',
    copyDsl: 'Copy DSL',
    json: 'JSON',
    hideJson: 'Hide JSON',
    saveSvg: 'Save SVG',
    savePng: 'Save PNG',
    copied: 'Copied',
    copyFailed: 'Failed',
    copyManual: 'Copy manually',
    galleryImport: (id) => `Gallery: ${id}`,
    compileErrors: (n) => `${n} compile errors`,
    auditSummary: (nodes, labels, overlaps) =>
      `${nodes} nodes · ${labels} labels${overlaps > 0 ? ` · ${overlaps} overlap` : ''}`,
    nodeCount: (n) => `${n} nodes`,
    suggestionInline: (list) => ` · Try: ${list.join(', ')}`,
    hintInline: (hint) => ` (${hint})`,
    issueSuggestion: (s) => ` (${s})`,
    qualityStatus: { pass: 'PASS', warn: 'WARN', fail: 'FAIL' },
    statusOk: 'OK',
    statusError: 'ERROR',
    statusCompileErr: 'COMPILE ERR',
    statusRuntimeErr: 'RUNTIME ERR',
    nodesHeading: 'Nodes',
    clearHighlight: 'Clear highlight',
    showAllNodes: 'Show all',
    toggleVisibilityAria: (id) => `Toggle visibility for ${id}`,
    highlightNodeAria: (id) => `Highlight ${id}`,
    presetGroups: {
      featured: 'Featured & Teaching',
      stem: 'STEM Showcase',
      math: 'Math Suite',
      geometry: 'Geometry & Teaching',
    },
    groups: {
      stemShowcase8: 'STEM Showcase (12)',
      mathSuite16: 'Math Suite (16)',
      geometryTeaching10: 'Geometry & Teaching (10)',
      interactive: 'Interactive (5)',
      calculus26: 'Calculus (26)',
      subjects: '2D/3D Topics (6)',
      calculus: 'Calculus Picks (5)',
      golden: 'Core Examples (6)',
    },
  },
  zh: {
    docTitle: 'Figra — 面向 AI 时代的数理与理工科版 Mermaid',
    tagline: '数理与理工科版 Mermaid',
    docsLink: '文档',
    featuredLabel: '精选示例',
    editorHeading: 'Figra DSL',
    previewHeading: '实时预览',
    tabPlayground: '演练场',
    tabGallery: '画廊',
    tabAria: '视图切换',
    widthAria: '画布宽度预设',
    galleryGroupAria: '画廊分类',
    widthAuto: '自适应',
    langToggleLabel: 'EN',
    langToggleAria: 'Switch to English',
    themeToDark: '切换深色模式',
    themeToLight: '切换浅色模式',
    initFailed: (msg) => `初始化失败：${msg}`,
    reset: '复位',
    hint3d: '拖拽旋转 · 滚轮缩放 · 双击复位',
    hint2d: '拖拽 · 滚轮缩放 · 双击复位',
    edit: '编辑',
    presetAria: 'DSL 模板选择',
    editorAria: 'Figra DSL 编辑器',
    share: '分享',
    copyMd: '复制 MD',
    copySvg: '复制 SVG',
    copyDsl: '复制 DSL',
    json: 'JSON',
    hideJson: '收起 JSON',
    saveSvg: '下载 SVG',
    savePng: '下载 PNG',
    copied: '已复制',
    copyFailed: '复制失败',
    copyManual: '请手动复制',
    galleryImport: (id) => `画廊导入：${id}`,
    compileErrors: (n) => `${n} 个编译错误`,
    auditSummary: (nodes, labels, overlaps) =>
      `${nodes} 节点 · ${labels} 标注${overlaps > 0 ? ` · 重叠 ${overlaps}` : ''}`,
    nodeCount: (n) => `${n} 个节点`,
    suggestionInline: (list) => ` · 建议：${list.join(', ')}`,
    hintInline: (hint) => `（${hint}）`,
    issueSuggestion: (s) => `（建议：${s}）`,
    qualityStatus: { pass: '通过', warn: '警告', fail: '失败' },
    statusOk: '正常',
    statusError: '错误',
    statusCompileErr: '编译错误',
    statusRuntimeErr: '运行错误',
    nodesHeading: '图元控制',
    clearHighlight: '清除高亮',
    showAllNodes: '全部显示',
    toggleVisibilityAria: (id) => `切换 ${id} 显隐`,
    highlightNodeAria: (id) => `高亮 ${id}`,
    presetGroups: {
      featured: '精选与分步教学',
      stem: '理工科示范',
      math: '综合数学',
      geometry: '几何与教学专题',
    },
    groups: {
      stemShowcase8: '理工科示范 (12)',
      mathSuite16: '综合数学 (16)',
      geometryTeaching10: '几何与教学专题 (10)',
      interactive: '交互实验 (5)',
      calculus26: '微积分 (26)',
      subjects: '2D/3D 专题 (6)',
      calculus: '微积分精选 (5)',
      golden: '基础示例 (6)',
    },
  },
};

export function getMessages(locale: Locale): PlaygroundMessages {
  return MESSAGES[locale];
}
