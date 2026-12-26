import {
  applyFigraPluginsToDsl,
  applyFigraPluginsToScene,
  hasFigraScenePlugins,
} from './plugins.js';
import type {
  AuditDslResult,
  DisplayList,
  HitResult,
  LabelRequest,
  MeasuredLabelInput,
  QualityReport,
  SceneJson,
  TeachingState,
  ThemeMode,
  ViewportConfig,
} from './types.js';

interface FigraWasmExports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  dealloc(ptr: number, len: number): void;
  figra_session_create(ptr: number, len: number): bigint;
  figra_session_set_metrics(handle: number, ptr: number, len: number): bigint;
  figra_session_set_viewport(handle: number, ptr: number, len: number): bigint;
  figra_session_set_theme(handle: number, themeCode: number): number;
  figra_session_set_param_raw(handle: number, idPtr: number, idLen: number, value: number): number;
  figra_session_set_free_point_raw(
    handle: number,
    idPtr: number,
    idLen: number,
    x: number,
    y: number,
  ): number;
  figra_session_render(handle: number): bigint;
  figra_session_export_svg?(handle: number, ptr: number, len: number): bigint;
  figra_session_hit_test_filtered(
    handle: number,
    x: number,
    y: number,
    radiusPx: number,
    includeLabels: number,
  ): bigint;
  figra_session_destroy(handle: number): void;
  figra_session_set_camera3d_raw(
    handle: number,
    yawDeg: number,
    pitchDeg: number,
    zoom: number,
  ): number;
  figra_session_set_node_visible?(handle: number, ptr: number, len: number): bigint;
  figra_session_reset_visibility?(handle: number): bigint;
  figra_session_set_highlighted_nodes?(handle: number, ptr: number, len: number): bigint;
  figra_session_set_active_step?(handle: number, ptr: number, len: number): bigint;
  figra_session_get_teaching_state?(handle: number): bigint;
  figra_compile_dsl(ptr: number, len: number): bigint;
  figra_audit_dsl(ptr: number, len: number): bigint;
  figra_audit_scene(ptr: number, len: number): bigint;
  figra_render_display_list_svg?(ptr: number, len: number): bigint;
  figra_storyboard_create(ptr: number, len: number): bigint;
  figra_storyboard_push_frame(handle: number, ptr: number, len: number): bigint;
  figra_storyboard_push_session_frame?(
    storyboardHandle: number,
    sessionHandle: number,
    ptr: number,
    len: number,
  ): bigint;
  figra_storyboard_finish(handle: number): bigint;
  figra_storyboard_destroy(handle: number): void;
  figra_latex_to_unicode?(ptr: number, len: number): bigint;
  figra_free_result(packed: bigint): void;
}

const REQUIRED_WASM_FUNCTION_EXPORTS = [
  'alloc',
  'dealloc',
  'figra_session_create',
  'figra_session_set_metrics',
  'figra_session_set_viewport',
  'figra_session_set_theme',
  'figra_session_set_param_raw',
  'figra_session_set_free_point_raw',
  'figra_session_render',
  'figra_session_hit_test_filtered',
  'figra_session_destroy',
  'figra_session_set_camera3d_raw',
  'figra_compile_dsl',
  'figra_audit_dsl',
  'figra_audit_scene',
  'figra_storyboard_create',
  'figra_storyboard_push_frame',
  'figra_storyboard_finish',
  'figra_storyboard_destroy',
  'figra_free_result',
] as const;

function validateWasmExports(exports: WebAssembly.Exports): FigraWasmExports {
  const missing: string[] = [];
  if (!(exports.memory instanceof WebAssembly.Memory)) {
    missing.push('memory');
  }
  for (const name of REQUIRED_WASM_FUNCTION_EXPORTS) {
    if (typeof exports[name] !== 'function') {
      missing.push(name);
    }
  }
  if (missing.length > 0) {
    throw new Error(
      `Incompatible Figra WASM binary: missing required export(s): ${missing.join(', ')}`,
    );
  }
  return exports as unknown as FigraWasmExports;
}

type Envelope<T> = { ok: T } | { error: string };

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const MAX_WASM_INPUT_BYTES = 512 * 1024;
const MAX_WASM_SVG_INPUT_BYTES = 8 * 1024 * 1024;

let defaultLoadedWasm: FigraWasm | null = null;

export function getLoadedFigraWasm(): FigraWasm | null {
  return defaultLoadedWasm;
}

export class FigraSession {
  private readonly wasm: FigraWasm;
  private handle: number;
  private disposed = false;

  constructor(wasm: FigraWasm, handle: number) {
    this.wasm = wasm;
    this.handle = handle;
  }

  private ensureActive(): number {
    if (this.disposed || this.handle === 0) {
      throw new Error('FigraSession has been disposed');
    }
    return this.handle;
  }

  setMetrics(metrics: MeasuredLabelInput[]): void {
    if (metrics.length === 0) return;
    const h = this.ensureActive();
    this.wasm._callJsonWithBytes<boolean>(
      (p, l) => this.wasm._exports.figra_session_set_metrics(h, p, l),
      metrics,
    );
  }

  setViewport(viewport: ViewportConfig): LabelRequest[] {
    const h = this.ensureActive();
    return this.wasm._callJsonWithBytes<LabelRequest[]>(
      (p, l) => this.wasm._exports.figra_session_set_viewport(h, p, l),
      viewport,
    );
  }

  setTheme(theme: ThemeMode): void {
    const h = this.ensureActive();
    const ok = this.wasm._exports.figra_session_set_theme(h, theme === 'dark' ? 1 : 0);
    if (ok === 0) {
      throw new Error(`Invalid session handle ${h}`);
    }
  }

  setParam(id: string, value: number): void {
    const h = this.ensureActive();
    const ok = this.wasm._withUtf8Bytes(id, (p, l) =>
      this.wasm._exports.figra_session_set_param_raw(h, p, l, value),
    );
    if (ok === 0) {
      throw new Error(`Failed to set param "${id}" on session handle ${h}`);
    }
  }

  setFreePoint(id: string, x: number, y: number): void {
    const h = this.ensureActive();
    const ok = this.wasm._withUtf8Bytes(id, (p, l) =>
      this.wasm._exports.figra_session_set_free_point_raw(h, p, l, x, y),
    );
    if (ok === 0) {
      throw new Error(`Failed to set free point "${id}" on session handle ${h}`);
    }
  }

  setCamera3D(yawDeg: number, pitchDeg: number, zoom: number): void {
    const h = this.ensureActive();
    const ok = this.wasm._exports.figra_session_set_camera3d_raw(h, yawDeg, pitchDeg, zoom);
    if (ok === 0) {
      throw new Error(`Failed to set camera3d on session handle ${h}`);
    }
  }

  _getActiveHandle(): number | null {
    return this.disposed || this.handle === 0 ? null : this.handle;
  }

  _getWasm(): FigraWasm {
    return this.wasm;
  }

  _belongsTo(wasm: FigraWasm): boolean {
    return this.wasm === wasm;
  }

  supportsDirectSvgExport(): boolean {
    return (
      !this.disposed &&
      this.handle !== 0 &&
      typeof this.wasm._exports.figra_session_export_svg === 'function'
    );
  }

  exportSvg(payload: {
    title?: string;
    background?: boolean;
    labels?: 'all' | 'axes' | 'none';
    raw_latex?: boolean;
    id_prefix?: string;
    label_overrides?: Record<number, string>;
  }): string {
    const fn = this.wasm._exports.figra_session_export_svg;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_session_export_svg`');
    }
    const h = this.ensureActive();
    return this.wasm._callJsonWithBytes<string>(
      (p, l) => fn(h, p, l),
      payload,
      MAX_WASM_SVG_INPUT_BYTES,
    );
  }

  hasTeachingSupport(): boolean {
    const e = this.wasm._exports;
    return Boolean(
      e.figra_session_get_teaching_state &&
        e.figra_session_set_active_step &&
        e.figra_session_set_highlighted_nodes &&
        e.figra_session_set_node_visible &&
        e.figra_session_reset_visibility,
    );
  }

  setNodeVisible(id: string, visible: boolean): void {
    const fn = this.wasm._exports.figra_session_set_node_visible;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_session_set_node_visible`');
    }
    const h = this.ensureActive();
    this.wasm._callJsonWithBytes<boolean>((p, l) => fn(h, p, l), { id, visible });
  }

  resetVisibility(): void {
    const fn = this.wasm._exports.figra_session_reset_visibility;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_session_reset_visibility`');
    }
    const h = this.ensureActive();
    this.wasm._decodePacked<boolean>(fn(h));
  }

  setHighlightedNodes(ids: string[]): void {
    const fn = this.wasm._exports.figra_session_set_highlighted_nodes;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_session_set_highlighted_nodes`');
    }
    const h = this.ensureActive();
    this.wasm._callJsonWithBytes<boolean>((p, l) => fn(h, p, l), { ids });
  }

  setActiveStep(step: number | null, autoHighlight = true): void {
    const fn = this.wasm._exports.figra_session_set_active_step;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_session_set_active_step`');
    }
    const h = this.ensureActive();
    this.wasm._callJsonWithBytes<boolean>((p, l) => fn(h, p, l), {
      step,
      auto_highlight: autoHighlight,
    });
  }

  getTeachingState(): TeachingState {
    const fn = this.wasm._exports.figra_session_get_teaching_state;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_session_get_teaching_state`');
    }
    const h = this.ensureActive();
    return this.wasm._decodePacked<TeachingState>(fn(h));
  }

  render(): DisplayList {
    const h = this.ensureActive();
    return this.wasm._decodePacked<DisplayList>(this.wasm._exports.figra_session_render(h));
  }

  hitTest(x: number, y: number, radiusPx = 10, includeLabels = true): HitResult | null {
    const h = this.ensureActive();
    const packed = this.wasm._exports.figra_session_hit_test_filtered(
      h,
      x,
      y,
      radiusPx,
      includeLabels ? 1 : 0,
    );
    return this.wasm._decodePacked<HitResult | null>(packed);
  }

  dispose(): void {
    if (!this.disposed && this.handle !== 0) {
      this.disposed = true;
      const h = this.handle;
      this.handle = 0;
      this.wasm._exports.figra_session_destroy(h);
    }
  }
}

export type FigraWasmSource = string | URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module;

export function resolveBundledWasmUrl(): string {
  try {
    const candidate: string = '__FIGRA_BUNDLED_WASM_URL__';
    if (!candidate.includes('FIGRA_BUNDLED_WASM')) {
      return candidate;
    }
  } catch {
  }
  return '/figra.wasm';
}

export class FigraWasm {
  readonly _exports: FigraWasmExports;

  private constructor(exports: FigraWasmExports) {
    this._exports = exports;
  }

  static async load(source: FigraWasmSource = resolveBundledWasmUrl()): Promise<FigraWasm> {
    let instance: WebAssembly.Instance;
    if (source instanceof WebAssembly.Module) {
      instance = await WebAssembly.instantiate(source, {});
    } else if (source instanceof ArrayBuffer) {
      const res = await WebAssembly.instantiate(source, {});
      instance = res.instance;
    } else if (ArrayBuffer.isView(source)) {
      const view = new Uint8Array(source.buffer, source.byteOffset, source.byteLength);
      const copy = new Uint8Array(view.byteLength);
      copy.set(view);
      const res = await WebAssembly.instantiate(copy, {});
      instance = res.instance;
    } else {
      const urlStr = typeof source === 'string' ? source : source.toString();
      const resp = await fetch(source);
      if (!resp.ok) {
        throw new Error(`Failed to fetch ${urlStr}: ${resp.status} ${resp.statusText}`);
      }
      if ('instantiateStreaming' in WebAssembly) {
        try {
          const res = await WebAssembly.instantiateStreaming(resp.clone(), {});
          instance = res.instance;
        } catch {
          const bytes = await resp.arrayBuffer();
          const res = await WebAssembly.instantiate(bytes, {});
          instance = res.instance;
        }
      } else {
        const bytes = await resp.arrayBuffer();
        const res = await WebAssembly.instantiate(bytes, {});
        instance = res.instance;
      }
    }
    const exports = validateWasmExports(instance.exports);
    const wasm = new FigraWasm(exports);
    if (!defaultLoadedWasm || wasm.supportsSvgExport()) {
      defaultLoadedWasm = wasm;
    }
    return wasm;
  }

  supportsSvgExport(): boolean {
    return typeof this._exports.figra_render_display_list_svg === 'function';
  }

  _decodePacked<T>(packed: bigint): T {
    try {
      const resPtr = Number(packed >> 32n);
      const resLen = Number(packed & 0xffff_ffffn);
      const slice = new Uint8Array(this._exports.memory.buffer, resPtr, resLen);
      const parsed = JSON.parse(decoder.decode(slice)) as Envelope<T>;
      if ('error' in parsed) {
        throw new Error(parsed.error);
      }
      return parsed.ok;
    } finally {
      this._exports.figra_free_result(packed);
    }
  }

  _callJsonWithBytes<T>(
    fn: (ptr: number, len: number) => bigint,
    payload: unknown,
    maxInputBytes = MAX_WASM_INPUT_BYTES,
  ): T {
    const bytes = encoder.encode(JSON.stringify(payload));
    if (bytes.length > maxInputBytes) {
      throw new Error(`input payload ${bytes.length} bytes exceeds limit (${maxInputBytes})`);
    }
    const ptr = bytes.length > 0 ? this._exports.alloc(bytes.length) : 0;
    try {
      if (bytes.length > 0) {
        new Uint8Array(this._exports.memory.buffer, ptr, bytes.length).set(bytes);
      }
      return this._decodePacked<T>(fn(ptr, bytes.length));
    } finally {
      if (bytes.length > 0 && ptr !== 0) {
        this._exports.dealloc(ptr, bytes.length);
      }
    }
  }

  _withUtf8Bytes<T>(text: string, fn: (ptr: number, len: number) => T): T {
    const bytes = encoder.encode(text);
    if (bytes.length > MAX_WASM_INPUT_BYTES) {
      throw new Error(`input payload ${bytes.length} bytes exceeds limit (${MAX_WASM_INPUT_BYTES})`);
    }
    const ptr = bytes.length > 0 ? this._exports.alloc(bytes.length) : 0;
    try {
      if (bytes.length > 0) {
        new Uint8Array(this._exports.memory.buffer, ptr, bytes.length).set(bytes);
      }
      return fn(ptr, bytes.length);
    } finally {
      if (bytes.length > 0 && ptr !== 0) {
        this._exports.dealloc(ptr, bytes.length);
      }
    }
  }

  _callRawText<T>(fn: (ptr: number, len: number) => bigint, text: string): T {
    return this._withUtf8Bytes(text, (ptr, len) => this._decodePacked<T>(fn(ptr, len)));
  }

  compileDsl(source: string): SceneJson {
    const transformed = applyFigraPluginsToDsl(source);
    const scene = this._callRawText<SceneJson>(
      (p, l) => this._exports.figra_compile_dsl(p, l),
      transformed,
    );
    return applyFigraPluginsToScene(scene);
  }

  auditDsl(
    dsl: string,
    options?: {
      theme?: ThemeMode;
      metrics?: MeasuredLabelInput[];
    },
  ): AuditDslResult {
    const transformed = applyFigraPluginsToDsl(dsl);
    if (!hasFigraScenePlugins()) {
      return this._callJsonWithBytes<AuditDslResult>(
        (p, l) => this._exports.figra_audit_dsl(p, l),
        {
          dsl: transformed,
          theme: options?.theme,
          metrics: options?.metrics,
        },
      );
    }
    const dslAudit = this._callJsonWithBytes<AuditDslResult>(
      (p, l) => this._exports.figra_audit_dsl(p, l),
      {
        dsl: transformed,
        theme: options?.theme,
        metrics: options?.metrics,
        skip_render: true,
      },
    );
    if (!dslAudit.compile.ok || !dslAudit.compile.scene) {
      return dslAudit;
    }
    let transformedScene: SceneJson;
    try {
      transformedScene = applyFigraPluginsToScene(dslAudit.compile.scene);
    } catch (err) {
      return {
        compile: dslAudit.compile,
        runtime_error: err instanceof Error ? err.message : String(err),
      };
    }
    const sceneAudit = this._callJsonWithBytes<{
      display_list?: DisplayList;
      quality?: QualityReport;
      runtime_error?: string;
    }>((p, l) => this._exports.figra_audit_scene(p, l), {
      scene: transformedScene,
      theme: options?.theme,
      metrics: options?.metrics,
    });
    return {
      compile: {
        ...dslAudit.compile,
        scene: transformedScene,
      },
      ...sceneAudit,
    };
  }

  renderDisplayListSvg(payload: {
    display_list: DisplayList;
    title?: string;
    background?: boolean;
    labels?: 'all' | 'axes' | 'none';
    raw_latex?: boolean;
    id_prefix?: string;
    label_overrides?: Record<number, string>;
  }): string {
    const fn = this._exports.figra_render_display_list_svg;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_render_display_list_svg`');
    }
    return this._callJsonWithBytes<string>((p, l) => fn(p, l), payload, MAX_WASM_SVG_INPUT_BYTES);
  }

  renderStoryboardSvg(payload: {
    frames: Array<{
      step: number;
      title?: string | null;
      display_list: DisplayList;
      label_overrides?: Record<number, string>;
      session?: FigraSession;
    }>;
    columns?: number;
    gap_px?: number;
    outer_padding_px?: number;
    header_height_px?: number;
    panel_radius_px?: number;
    show_step_badges?: boolean;
    title?: string;
    background?: boolean;
    labels?: 'all' | 'axes' | 'none';
    raw_latex?: boolean;
    id_prefix?: string;
  }): string {
    const { frames, ...initOptions } = payload;
    const pushSessionFn = this._exports.figra_storyboard_push_session_frame;
    let handle = this._callJsonWithBytes<number>(
      (p, l) => this._exports.figra_storyboard_create(p, l),
      initOptions,
    );
    try {
      for (const frame of frames) {
        const sessionHandle =
          pushSessionFn &&
          frame.session &&
          typeof frame.session._belongsTo === 'function' &&
          frame.session._belongsTo(this)
            ? frame.session._getActiveHandle()
            : null;
        if (sessionHandle !== null && pushSessionFn) {
          this._callJsonWithBytes<boolean>(
            (p, l) => pushSessionFn(handle, sessionHandle, p, l),
            {
              step: frame.step,
              title: frame.title,
              label_overrides: frame.label_overrides,
            },
            MAX_WASM_SVG_INPUT_BYTES,
          );
        } else {
          this._callJsonWithBytes<boolean>(
            (p, l) => this._exports.figra_storyboard_push_frame(handle, p, l),
            {
              step: frame.step,
              title: frame.title,
              display_list: frame.display_list,
              label_overrides: frame.label_overrides,
            },
            MAX_WASM_SVG_INPUT_BYTES,
          );
        }
      }
      const finishedHandle = handle;
      handle = 0;
      return this._decodePacked<string>(this._exports.figra_storyboard_finish(finishedHandle));
    } finally {
      if (handle !== 0) {
        this._exports.figra_storyboard_destroy(handle);
      }
    }
  }

  latexToUnicode(latex: string): string {
    const fn = this._exports.figra_latex_to_unicode;
    if (!fn) {
      throw new Error('This WASM build does not support `figra_latex_to_unicode`');
    }
    return this._callRawText<string>((p, l) => fn(p, l), latex);
  }

  createSession(
    scene: SceneJson,
    options?: {
      viewport?: ViewportConfig;
      theme?: ThemeMode;
      metrics?: MeasuredLabelInput[];
    },
  ): { session: FigraSession; labels: LabelRequest[] } {
    const created = this._callJsonWithBytes<{ handle: number; labels: LabelRequest[] }>(
      (p, l) => this._exports.figra_session_create(p, l),
      {
        scene,
        viewport: options?.viewport,
        theme: options?.theme,
        metrics: options?.metrics,
      },
    );
    return {
      session: new FigraSession(this, created.handle),
      labels: created.labels,
    };
  }
}
