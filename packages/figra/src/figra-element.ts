import katex from 'katex';
import { paintDisplayListGeometry } from './canvas-renderer.js';
import {
  resolveStoryboardColumns,
  storyboardFramesToSvg,
  triggerBlobDownload,
  triggerSvgDownload,
} from './export.js';
import { FigraView } from './figra-view.js';
import { KatexMeasurer } from './katex-measurer.js';
import { openFigraLightbox, type FigraLightboxHandle } from './lightbox.js';
import { renderMathText } from './math-text.js';
import { resolveColor } from './palette.js';
import { ensureFigraBaseStyles } from './styles.js';
import { observeHostTheme, resolveHostTheme } from './theme.js';
import { getFigraPluginRevision } from './plugins.js';
import type {
  DiagramLayout,
  DisplayList,
  ExportPngOptions,
  ExportSvgOptions,
  FigraInteractionDetail,
  LabelVisibility,
  ParamDef,
  SceneJson,
  StoryboardFrameInput,
  TeachingState,
  ThemeMode,
  ThemePreference,
} from './types.js';
import { FigraWasm, resolveBundledWasmUrl, type FigraWasmSource } from './wasm.js';

function normalizeLabelVisibility(raw: string | null | undefined): LabelVisibility {
  const val = raw?.trim().toLowerCase();
  if (val === 'none' || val === 'off' || val === 'false') return 'none';
  if (val === 'axes') return 'axes';
  return 'all';
}

function parseStepAttr(raw: string | null): number | null {
  if (raw === null) return null;
  const trimmed = raw.trim().toLowerCase();
  if (trimmed === '' || trimmed === 'all') return null;
  const n = Number.parseInt(trimmed, 10);
  return Number.isFinite(n) && n >= 0 ? n : null;
}

function parseHighlightAttr(raw: string | null): string[] {
  if (!raw) return [];
  return raw
    .split(',')
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
}

function parseStepControlsAttr(raw: string | null): 'auto' | boolean {
  if (raw === null) return 'auto';
  const trimmed = raw.trim().toLowerCase();
  if (trimmed === 'auto') return 'auto';
  return trimmed !== 'false';
}

function parseLayoutAttr(raw: string | null): DiagramLayout {
  return raw?.trim().toLowerCase() === 'storyboard' ? 'storyboard' : 'single';
}

function parseColumnsAttr(raw: string | null): number | null {
  if (raw === null) return null;
  const n = Number.parseInt(raw.trim(), 10);
  return Number.isFinite(n) && n >= 1 ? Math.min(6, n) : null;
}

export interface FigraRuntime {
  wasm: FigraWasm;
  measurer: KatexMeasurer;
}

const runtimeCache = new Map<string, Promise<FigraRuntime>>();
let sharedMeasurer: KatexMeasurer | null = null;
let defaultWasmUrl = resolveBundledWasmUrl();
let defaultWasmSource: FigraWasmSource | null = null;
let defaultSourceVersion = 0;

export function configureFigraRuntime(options: {
  wasmUrl?: string;
  wasmSource?: FigraWasmSource;
}): void {
  if (typeof options.wasmUrl === 'string' && options.wasmUrl.trim().length > 0) {
    const nextUrl = options.wasmUrl.trim();
    if (defaultWasmUrl !== nextUrl && !options.wasmSource) {
      defaultWasmSource = null;
    }
    defaultWasmUrl = nextUrl;
  }
  if (options.wasmSource !== undefined) {
    defaultWasmSource = options.wasmSource;
    defaultSourceVersion += 1;
  }
}

export function getDefaultWasmUrl(): string {
  return defaultWasmUrl;
}

export function getSharedFigraRuntime(
  wasmUrl?: string,
  sourceOverride?: FigraWasmSource,
): Promise<FigraRuntime> {
  if (sourceOverride !== undefined) {
    return FigraWasm.load(sourceOverride).then((wasm) => {
      if (!sharedMeasurer) {
        sharedMeasurer = new KatexMeasurer();
      }
      return { wasm, measurer: sharedMeasurer };
    });
  }

  let cacheKey: string;
  let loadTarget: FigraWasmSource;
  if (typeof wasmUrl === 'string' && wasmUrl.trim().length > 0) {
    const normalized = wasmUrl.trim();
    cacheKey = `url:${normalized}`;
    loadTarget = normalized;
  } else if (defaultWasmSource !== null) {
    cacheKey = `source:${defaultSourceVersion}`;
    loadTarget = defaultWasmSource;
  } else {
    cacheKey = `url:${defaultWasmUrl}`;
    loadTarget = defaultWasmUrl;
  }

  let pending = runtimeCache.get(cacheKey);
  if (!pending) {
    pending = FigraWasm.load(loadTarget).then((wasm) => {
      if (!sharedMeasurer) {
        sharedMeasurer = new KatexMeasurer();
      }
      return { wasm, measurer: sharedMeasurer };
    });
    runtimeCache.set(cacheKey, pending);
  }
  return pending;
}

const BaseHTMLElement = (
  typeof HTMLElement !== 'undefined' ? HTMLElement : class {}
) as typeof HTMLElement;

export class FigraDiagramElement extends BaseHTMLElement {
  static get observedAttributes(): string[] {
    return [
      'theme',
      'width',
      'height',
      'wasm-url',
      'scene',
      'dsl',
      'interactive',
      'label-draggable',
      'pan-zoom-enabled',
      'responsive',
      'lightbox',
      'scroll-guard',
      'transparent',
      'labels',
      'step',
      'highlight',
      'step-controls',
      'click-highlight',
      'layout',
      'columns',
    ];
  }

  private view: FigraView | null = null;
  private viewRuntime: FigraRuntime | null = null;
  private viewScene: SceneJson | null = null;
  private activeRuntime: FigraRuntime | null = null;
  private resolvedScene: SceneJson | null = null;
  private storyboardFrames: StoryboardFrameInput[] | null = null;
  private storyboardColumns: number | null = null;
  private compiledDslCache: {
    runtime: FigraRuntime;
    dsl: string;
    pluginRevision: number;
    scene: SceneJson;
  } | null = null;

  private _scene: SceneJson | null = null;
  private _dsl: string | null = null;
  private _theme: ThemePreference = 'light';
  private _width: number | null = null;
  private _height: number | null = null;
  private _wasmUrl: string | null = null;
  private _interactive = false;
  private _labelDraggable = false;
  private _panZoomEnabled = true;
  private _responsive = true;
  private _lightbox = false;
  private _scrollGuard = false;
  private _transparent = false;
  private _labels: LabelVisibility = 'all';
  private _selectedNode: string | null = null;
  private _step: number | null = null;
  private _highlight: string[] = [];
  private _declarativeStep: number | null = null;
  private _declarativeHighlight: string[] = [];
  private _stepControls: 'auto' | boolean = 'auto';
  private _clickHighlight = false;
  private _layout: DiagramLayout = 'single';
  private _columns: number | null = null;

  private renderSeq = 0;
  private containerMeasuredWidth: number | null = null;
  private resizeObserver: ResizeObserver | null = null;
  private resizeRaf = 0;
  private stopThemeObserver: (() => void) | null = null;
  private stopFontListener: (() => void) | null = null;
  private expandBtn: HTMLButtonElement | null = null;
  private stepBar: HTMLDivElement | null = null;
  private stepBarRefs: {
    prevBtn: HTMLButtonElement;
    caption: HTMLSpanElement;
    nextBtn: HTMLButtonElement;
    allBtn: HTMLButtonElement;
  } | null = null;
  private interactionListenerAttached = false;
  private activeLightbox: FigraLightboxHandle | null = null;

  get scene(): SceneJson | null {
    return this._scene;
  }

  set scene(value: SceneJson | string | null) {
    let nextScene: SceneJson | null;
    if (typeof value === 'string') {
      try {
        nextScene = JSON.parse(value) as SceneJson;
      } catch (err) {
        this.emitError(err);
        return;
      }
    } else {
      nextScene = value;
    }
    const changed = nextScene !== this._scene;
    this._scene = nextScene;
    if (this._scene !== null) {
      this._dsl = null;
    }
    if (changed) {
      this._step = this._declarativeStep;
      this._highlight = [...this._declarativeHighlight];
    }
    void this.scheduleRender();
  }

  get dsl(): string | null {
    return this._dsl;
  }

  set dsl(value: string | null) {
    const next = value === null ? null : String(value);
    if (this._dsl === next && this._scene === null) return;
    if (this._dsl !== next) {
      this._step = this._declarativeStep;
      this._highlight = [...this._declarativeHighlight];
    }
    this._dsl = next;
    if (next !== null) {
      this._scene = null;
    }
    void this.scheduleRender();
  }

  get theme(): ThemePreference {
    return this._theme;
  }

  set theme(value: ThemePreference) {
    const normalized: ThemePreference =
      value === 'dark' ? 'dark' : value === 'auto' ? 'auto' : 'light';
    if (this._theme !== normalized) {
      this._theme = normalized;
      this.syncThemeObserver();
      void this.scheduleRender();
    }
  }

  get width(): number | null {
    return this._width;
  }

  set width(value: number | null) {
    const next = value !== null && Number.isFinite(value) && value > 0 ? value : null;
    if (this._width !== next) {
      this._width = next;
      this.syncResizeObserver();
      void this.scheduleRender();
    }
  }

  get height(): number | null {
    return this._height;
  }

  set height(value: number | null) {
    const next = value !== null && Number.isFinite(value) && value > 0 ? value : null;
    if (this._height !== next) {
      this._height = next;
      void this.scheduleRender();
    }
  }

  get interactive(): boolean {
    return this._interactive;
  }

  set interactive(value: boolean) {
    const next = Boolean(value);
    if (this._interactive !== next) {
      this._interactive = next;
      this.view?.setInteractive(next);
    }
  }

  get labelDraggable(): boolean {
    return this._labelDraggable;
  }

  set labelDraggable(value: boolean) {
    const next = Boolean(value);
    if (this._labelDraggable !== next) {
      this._labelDraggable = next;
      this.view?.setLabelDraggable(next);
    }
  }

  get panZoomEnabled(): boolean {
    return this._panZoomEnabled;
  }

  set panZoomEnabled(value: boolean) {
    const next = Boolean(value);
    if (this._panZoomEnabled !== next) {
      this._panZoomEnabled = next;
      this.view?.setPanZoomEnabled(next);
    }
  }

  get responsive(): boolean {
    return this._responsive;
  }

  set responsive(value: boolean) {
    const next = Boolean(value);
    if (this._responsive !== next) {
      this._responsive = next;
      this.syncResizeObserver();
      void this.scheduleRender();
    }
  }

  get lightbox(): boolean {
    return this._lightbox;
  }

  set lightbox(value: boolean) {
    const next = Boolean(value);
    if (this._lightbox !== next) {
      this._lightbox = next;
      this.syncLightboxButton();
    }
  }

  get scrollGuard(): boolean {
    return this._scrollGuard;
  }

  set scrollGuard(value: boolean) {
    const next = Boolean(value);
    if (this._scrollGuard !== next) {
      this._scrollGuard = next;
      this.view?.setScrollGuard(next);
    }
  }

  get transparent(): boolean {
    return this._transparent;
  }

  set transparent(value: boolean) {
    const next = Boolean(value);
    if (this._transparent !== next) {
      this._transparent = next;
      if (this._layout === 'storyboard') {
        void this.scheduleRender();
      } else {
        this.view?.setTransparent(next);
      }
    }
  }

  get labels(): LabelVisibility {
    return this._labels;
  }

  set labels(value: LabelVisibility) {
    const next = normalizeLabelVisibility(value);
    if (this._labels !== next) {
      this._labels = next;
      if (this._layout === 'storyboard') {
        void this.scheduleRender();
      } else {
        this.view?.setLabels(next);
      }
    }
  }

  get layout(): DiagramLayout {
    return this._layout;
  }

  set layout(value: DiagramLayout) {
    const next: DiagramLayout = value === 'storyboard' ? 'storyboard' : 'single';
    if (this._layout !== next) {
      this._layout = next;
      this.resetViewDom();
      void this.scheduleRender();
    }
  }

  get columns(): number | null {
    return this._columns;
  }

  set columns(value: number | null) {
    const next =
      value !== null && Number.isFinite(value) && value >= 1
        ? Math.min(6, Math.trunc(value))
        : null;
    if (this._columns !== next) {
      this._columns = next;
      if (this._layout === 'storyboard') {
        void this.scheduleRender();
      }
    }
  }

  get selectedNode(): string | null {
    return this._selectedNode;
  }

  set selectedNode(nodeId: string | null) {
    this._selectedNode = nodeId;
    this.view?.setSelectedNode(nodeId);
  }

  get step(): number | null {
    return this._step;
  }

  set step(value: number | null) {
    const next = value !== null && Number.isFinite(value) && value >= 0 ? Math.trunc(value) : null;
    if (this._declarativeStep === next && this._step === next) return;
    this._declarativeStep = next;
    this._step = next;
    if (this.view) {
      const state = this.view.getTeachingState();
      if (!state) return;
      const effectiveStep = next !== null && next <= state.max_step ? next : null;
      this._step = effectiveStep;
      const dl = this.view.setStep(effectiveStep, this._highlight.length === 0);
      if (this._highlight.length === 0 && dl) {
        this._highlight = this.view.getTeachingState()?.highlighted_nodes ?? [];
      }
      this.emitRenderedAndSync(dl);
    }
  }

  get highlight(): string[] {
    return [...this._highlight];
  }

  set highlight(ids: string[]) {
    const next = ids.map((s) => s.trim()).filter((s) => s.length > 0);
    this._declarativeHighlight = [...next];
    this._highlight = next;
    if (this.view) {
      const state = this.view.getTeachingState();
      if (!state) return;
      const validIds = new Set(state.nodes.map((n) => n.id));
      const filtered = next.filter((id) => validIds.has(id));
      this._highlight = filtered;
      const dl = this.view.setHighlightedNodes(filtered);
      this.emitRenderedAndSync(dl);
    }
  }

  get stepControls(): 'auto' | boolean {
    return this._stepControls;
  }

  set stepControls(value: 'auto' | boolean) {
    const next: 'auto' | boolean = value === 'auto' ? 'auto' : Boolean(value);
    if (this._stepControls !== next) {
      this._stepControls = next;
      this.syncStepBar();
    }
  }

  get clickHighlight(): boolean {
    return this._clickHighlight;
  }

  set clickHighlight(value: boolean) {
    const next = Boolean(value);
    if (this._clickHighlight !== next) {
      this._clickHighlight = next;
      this.view?.setClickHighlight(next);
    }
  }

  get wasmUrl(): string {
    return this._wasmUrl ?? defaultWasmUrl;
  }

  set wasmUrl(value: string) {
    const trimmed = value ? value.trim() : '';
    const next = trimmed.length > 0 ? trimmed : null;
    if (this._wasmUrl !== next) {
      this._wasmUrl = next;
      this.compiledDslCache = null;
      this.resetViewDom();
      void this.scheduleRender();
    }
  }

  getLastDisplayList(): DisplayList | null {
    if (this.view) {
      return this.view.getLastDisplayList();
    }
    if (this.storyboardFrames && this.storyboardFrames.length > 0) {
      return this.storyboardFrames[this.storyboardFrames.length - 1].displayList;
    }
    return null;
  }

  setCamera3DPreview(yawDeg: number, pitchDeg: number, zoom: number): DisplayList | null {
    return this.view?.setCamera3DPreview(yawDeg, pitchDeg, zoom) ?? null;
  }

  setParam(id: string, value: number): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.setParam(id, value);
    if (dl) {
      this.dispatchEvent(
        new CustomEvent<DisplayList>('figra-rendered', {
          detail: dl,
          bubbles: true,
          composed: true,
        }),
      );
    }
    return dl;
  }

  resetViewport(): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.resetViewport();
    if (dl) {
      this.dispatchEvent(
        new CustomEvent<DisplayList>('figra-rendered', {
          detail: dl,
          bubbles: true,
          composed: true,
        }),
      );
    }
    return dl;
  }

  getParamDefs(): ParamDef[] {
    return this.view?.getParamDefs() ?? [];
  }

  getTeachingState(): TeachingState | null {
    return this.view?.getTeachingState() ?? null;
  }

  setStep(step: number | null, autoHighlight = true): DisplayList | null {
    if (!this.view) return null;
    this._step = step;
    const dl = this.view.setStep(step, autoHighlight);
    if (autoHighlight && dl) {
      this._highlight = this.view.getTeachingState()?.highlighted_nodes ?? [];
    }
    return this.emitRenderedAndSync(dl);
  }

  nextStep(): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.nextStep();
    if (dl) {
      const st = this.view.getTeachingState();
      this._step = st?.active_step ?? null;
      this._highlight = st?.highlighted_nodes ?? [];
    }
    return this.emitRenderedAndSync(dl);
  }

  prevStep(): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.prevStep();
    if (dl) {
      const st = this.view.getTeachingState();
      this._step = st?.active_step ?? null;
      this._highlight = st?.highlighted_nodes ?? [];
    }
    return this.emitRenderedAndSync(dl);
  }

  setHighlightedNodes(ids: string[]): DisplayList | null {
    if (!this.view) return null;
    this._highlight = [...ids];
    const dl = this.view.setHighlightedNodes(ids);
    return this.emitRenderedAndSync(dl);
  }

  clearHighlight(): DisplayList | null {
    if (!this.view) return null;
    this._highlight = [];
    const dl = this.view.clearHighlight();
    return this.emitRenderedAndSync(dl);
  }

  setNodeVisible(id: string, visible: boolean): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.setNodeVisible(id, visible);
    return this.emitRenderedAndSync(dl);
  }

  toggleNodeVisible(id: string): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.toggleNodeVisible(id);
    return this.emitRenderedAndSync(dl);
  }

  resetVisibility(): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.resetVisibility();
    return this.emitRenderedAndSync(dl);
  }

  showAllNodes(): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.showAllNodes();
    return this.emitRenderedAndSync(dl);
  }

  private emitRenderedAndSync(dl: DisplayList | null): DisplayList | null {
    if (dl) {
      this.syncStepBar();
      this.dispatchEvent(
        new CustomEvent<DisplayList>('figra-rendered', {
          detail: dl,
          bubbles: true,
          composed: true,
        }),
      );
    }
    return dl;
  }

  openLightbox(): void {
    if (!this.activeRuntime || !this.resolvedScene) return;
    this.activeLightbox?.close();
    const handle = openFigraLightbox({
      runtime: this.activeRuntime,
      scene: this.resolvedScene,
      theme: this.getResolvedTheme(),
      labels: this._labels,
      onClose: () => {
        if (this.activeLightbox === handle) {
          this.activeLightbox = null;
        }
      },
    });
    this.activeLightbox = handle;
  }

  exportSvg(options?: ExportSvgOptions): string | null {
    if (this.storyboardFrames && this.storyboardFrames.length > 0) {
      return storyboardFramesToSvg(this.storyboardFrames, {
        ...options,
        wasm: options?.wasm ?? this.activeRuntime?.wasm,
        labels: options?.labels ?? this._labels,
        background: options?.background ?? !this._transparent,
        columns: this.storyboardColumns ?? this._columns ?? undefined,
      });
    }
    return this.view ? this.view.exportSvg(options) : null;
  }

  exportPng(options?: ExportPngOptions): Promise<Blob | null> {
    return this.view ? this.view.exportPng(options) : Promise.resolve(null);
  }

  downloadSvg(filename = 'figra-diagram.svg', options?: ExportSvgOptions): void {
    const svg = this.exportSvg(options);
    if (svg) {
      triggerSvgDownload(svg, filename);
    }
  }

  async downloadPng(filename = 'figra-diagram.png', options?: ExportPngOptions): Promise<void> {
    const blob = await this.exportPng(options);
    if (blob) {
      triggerBlobDownload(blob, filename);
    }
  }

  connectedCallback(): void {
    this.style.display = 'inline-block';
    this.style.maxWidth = '100%';
    if (!this.interactionListenerAttached && typeof this.addEventListener === 'function') {
      this.interactionListenerAttached = true;
      this.addEventListener('figra-interaction', (ev) => {
        const detail = (ev as CustomEvent<FigraInteractionDetail>).detail;
        if (!detail) return;
        if (detail.type === 'step') {
          this._step = detail.step;
          this._highlight = this.view?.getTeachingState()?.highlighted_nodes ?? [];
          this.syncStepBar();
        } else if (detail.type === 'highlight') {
          this._highlight = [...detail.nodeIds];
          this.syncStepBar();
        } else if (detail.type === 'visibility') {
          this.syncStepBar();
        }
      });
    }
    this.syncThemeObserver();
    this.syncResizeObserver();
    void this.scheduleRender();
  }

  disconnectedCallback(): void {
    this.renderSeq += 1;
    if (this.resizeRaf !== 0) {
      window.cancelAnimationFrame(this.resizeRaf);
      this.resizeRaf = 0;
    }
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    this.stopThemeObserver?.();
    this.stopThemeObserver = null;
    this.stopFontListener?.();
    this.stopFontListener = null;
    this.activeLightbox?.close();
    this.activeLightbox = null;
    this.resetViewDom();
  }

  attributeChangedCallback(name: string, _oldVal: string | null, newVal: string | null): void {
    switch (name) {
      case 'theme':
        this.theme = newVal === 'dark' ? 'dark' : newVal === 'auto' ? 'auto' : 'light';
        break;
      case 'width': {
        const parsed = newVal ? Number(newVal) : NaN;
        this.width = Number.isFinite(parsed) && parsed > 0 ? parsed : null;
        break;
      }
      case 'height': {
        const parsed = newVal ? Number(newVal) : NaN;
        this.height = Number.isFinite(parsed) && parsed > 0 ? parsed : null;
        break;
      }
      case 'wasm-url':
        this.wasmUrl = newVal ?? '';
        break;
      case 'scene':
        this.scene = newVal;
        break;
      case 'dsl':
        this.dsl = newVal;
        break;
      case 'interactive':
        this.interactive = newVal !== null && newVal !== 'false';
        break;
      case 'label-draggable':
        this.labelDraggable = newVal !== null && newVal !== 'false';
        break;
      case 'pan-zoom-enabled':
        this.panZoomEnabled = newVal === null || newVal !== 'false';
        break;
      case 'responsive':
        this.responsive = newVal === null || newVal !== 'false';
        break;
      case 'lightbox':
        this.lightbox = newVal !== null && newVal !== 'false';
        break;
      case 'scroll-guard':
        this.scrollGuard = newVal !== null && newVal !== 'false';
        break;
      case 'transparent':
        this.transparent = newVal !== null && newVal !== 'false';
        break;
      case 'labels':
        this.labels = normalizeLabelVisibility(newVal);
        break;
      case 'step':
        this.step = parseStepAttr(newVal);
        break;
      case 'highlight':
        this.highlight = parseHighlightAttr(newVal);
        break;
      case 'step-controls':
        this.stepControls = parseStepControlsAttr(newVal);
        break;
      case 'click-highlight':
        this.clickHighlight = newVal !== null && newVal !== 'false';
        break;
      case 'layout':
        this.layout = parseLayoutAttr(newVal);
        break;
      case 'columns':
        this.columns = parseColumnsAttr(newVal);
        break;
    }
  }

  private resetViewDom(): void {
    this.expandBtn?.remove();
    this.expandBtn = null;
    this.stepBar?.remove();
    this.stepBar = null;
    this.stepBarRefs = null;
    this.storyboardFrames = null;
    this.storyboardColumns = null;
    this.view?.dispose();
    this.view = null;
    this.viewRuntime = null;
    this.viewScene = null;
    this.innerHTML = '';
  }

  private getResolvedTheme(): ThemeMode {
    if (this._theme === 'auto') {
      return resolveHostTheme(this);
    }
    return this._theme;
  }

  private syncThemeObserver(): void {
    this.stopThemeObserver?.();
    this.stopThemeObserver = null;
      if (this._theme === 'auto' && this.isConnected) {
      this.stopThemeObserver = observeHostTheme(this, (resolved) => {
        if (this._layout === 'storyboard' && this.storyboardFrames) {
          void this.scheduleRender();
          return;
        }
        if (!this.view) return;
        const dl = this.view.setTheme(resolved);
        if (dl) {
          this.syncStepBar();
          this.dispatchEvent(
            new CustomEvent<DisplayList>('figra-rendered', {
              detail: dl,
              bubbles: true,
              composed: true,
            }),
          );
        }
      });
    }
  }

  private syncResizeObserver(): void {
    this.resizeObserver?.disconnect();
    this.resizeObserver = null;
    if (
      !this.isConnected ||
      !this._responsive ||
      this._width !== null ||
      typeof ResizeObserver === 'undefined'
    ) {
      return;
    }
    const target = this.parentElement ?? this;
    const measureInitial = target.getBoundingClientRect().width;
    if (Number.isFinite(measureInitial) && measureInitial >= 180) {
      this.containerMeasuredWidth = Math.floor(measureInitial);
    }
    this.resizeObserver = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      const w = Math.floor(entry.contentRect.width);
      if (!Number.isFinite(w) || w < 180) return;
      if (
        this.containerMeasuredWidth !== null &&
        Math.abs(w - this.containerMeasuredWidth) < 2
      ) {
        return;
      }
      this.containerMeasuredWidth = w;
      if (this.resizeRaf !== 0) {
        window.cancelAnimationFrame(this.resizeRaf);
      }
      this.resizeRaf = window.requestAnimationFrame(() => {
        this.resizeRaf = 0;
        if (!this.view || !this.resolvedScene) {
          void this.scheduleRender();
          return;
        }
        const effectiveW = this.computeEffectiveWidth(this.resolvedScene);
        const dl = this.view.setSize(effectiveW, this._height);
        if (dl) {
          this.dispatchEvent(
            new CustomEvent<DisplayList>('figra-rendered', {
              detail: dl,
              bubbles: true,
              composed: true,
            }),
          );
        }
      });
    });
    this.resizeObserver.observe(target);
  }

  private computeEffectiveWidth(scene: SceneJson): number | null {
    if (this._width !== null) return this._width;
    if (!this._responsive || this.containerMeasuredWidth === null) return null;
    const baseW = scene.viewport?.width ?? this.containerMeasuredWidth;
    if (this.containerMeasuredWidth < baseW) {
      return Math.max(180, this.containerMeasuredWidth);
    }
    return null;
  }

  private syncLightboxButton(): void {
    const viewRoot = this.querySelector('.figra-view');
    if (!viewRoot) {
      this.expandBtn?.remove();
      this.expandBtn = null;
      return;
    }
    if (!this._lightbox) {
      this.expandBtn?.remove();
      this.expandBtn = null;
      return;
    }
    if (!this.expandBtn) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'figra-expand-btn';
      btn.setAttribute('aria-label', 'Expand diagram');
      btn.title = 'Expand interactive diagram';
      btn.textContent = '⤢';
      btn.addEventListener('click', (ev) => {
        ev.stopPropagation();
        this.openLightbox();
      });
      this.expandBtn = btn;
    }
    if (this.expandBtn.parentElement !== viewRoot) {
      viewRoot.appendChild(this.expandBtn);
    }
  }

  private syncStepBar(): void {
    const state = this.view?.getTeachingState() ?? null;
    const shouldShow =
      Boolean(state) &&
      (this._stepControls === true || (this._stepControls === 'auto' && (state?.max_step ?? 0) > 0));
    if (!shouldShow || !state) {
      this.stepBar?.remove();
      this.stepBar = null;
      this.stepBarRefs = null;
      return;
    }
    if (!this.stepBar || !this.stepBarRefs) {
      const bar = document.createElement('div');
      bar.className = 'figra-step-bar';

      const prevBtn = document.createElement('button');
      prevBtn.type = 'button';
      prevBtn.className = 'figra-step-btn';
      prevBtn.dataset.figraStep = 'prev';
      prevBtn.textContent = '‹';
      prevBtn.title = 'Previous step';
      prevBtn.addEventListener('click', () => {
        const dl = this.prevStep();
        if (dl) {
          this.dispatchEvent(
            new CustomEvent<FigraInteractionDetail>('figra-interaction', {
              bubbles: true,
              composed: true,
              detail: {
                type: 'step',
                step: this._step,
                committed: true,
                dl,
              },
            }),
          );
        }
      });

      const caption = document.createElement('span');
      caption.className = 'figra-step-caption';
      caption.dataset.figraStep = 'caption';

      const nextBtn = document.createElement('button');
      nextBtn.type = 'button';
      nextBtn.className = 'figra-step-btn';
      nextBtn.dataset.figraStep = 'next';
      nextBtn.textContent = '›';
      nextBtn.title = 'Next step';
      nextBtn.addEventListener('click', () => {
        const dl = this.nextStep();
        if (dl) {
          this.dispatchEvent(
            new CustomEvent<FigraInteractionDetail>('figra-interaction', {
              bubbles: true,
              composed: true,
              detail: {
                type: 'step',
                step: this._step,
                committed: true,
                dl,
              },
            }),
          );
        }
      });

      const allBtn = document.createElement('button');
      allBtn.type = 'button';
      allBtn.className = 'figra-step-btn';
      allBtn.dataset.figraStep = 'all';
      allBtn.textContent = 'All';
      allBtn.addEventListener('click', () => {
        const dl = this.setStep(null, true);
        if (dl) {
          this.dispatchEvent(
            new CustomEvent<FigraInteractionDetail>('figra-interaction', {
              bubbles: true,
              composed: true,
              detail: {
                type: 'step',
                step: null,
                committed: true,
                dl,
              },
            }),
          );
        }
      });

      bar.append(prevBtn, caption, nextBtn, allBtn);
      this.stepBar = bar;
      this.stepBarRefs = { prevBtn, caption, nextBtn, allBtn };
    }

    const { prevBtn, caption, nextBtn, allBtn } = this.stepBarRefs;
    const activeEl = typeof document !== 'undefined' ? document.activeElement : null;
    this.stepBar.dataset.figraTheme = this.getResolvedTheme();

    const prevDisabled = state.max_step === 0 || state.active_step === 0;
    const nextDisabled = state.max_step === 0 || state.active_step === state.max_step;

    if (activeEl === prevBtn && prevDisabled) {
      (!nextDisabled ? nextBtn : allBtn).focus({ preventScroll: true });
    } else if (activeEl === nextBtn && nextDisabled) {
      (!prevDisabled ? prevBtn : allBtn).focus({ preventScroll: true });
    }

    prevBtn.disabled = prevDisabled;
    nextBtn.disabled = nextDisabled;
    allBtn.classList.toggle('active', state.active_step === null || state.active_step === undefined);

    if (state.max_step === 0) {
      caption.textContent = '0 steps';
    } else if (state.active_step === null || state.active_step === undefined) {
      caption.textContent = `All (${state.max_step} steps)`;
    } else {
      const info = state.steps.find((s) => s.step === state.active_step);
      const titleSuffix = info?.title ? ` · ${info.title}` : '';
      caption.textContent = `Step ${state.active_step} / ${state.max_step}${titleSuffix}`;
    }

    if (this.stepBar.parentElement !== this) {
      this.appendChild(this.stepBar);
    }
  }

  private syncInitialTeachingStateFromView(): void {
    const state = this.view?.getTeachingState() ?? null;
    if (!state) {
      this._step = null;
      this._highlight = [];
      return;
    }
    this._step = state.active_step ?? null;
    this._highlight = [...state.highlighted_nodes];
  }

  private async scheduleRender(): Promise<void> {
    if (!this._scene && this._dsl === null) {
      this.renderSeq += 1;
      this.resolvedScene = null;
      this.resetViewDom();
      return;
    }
    if (!this.isConnected) {
      return;
    }
    const seq = ++this.renderSeq;
    const explicitWasmUrl = this._wasmUrl;
    const targetDsl = this._dsl;
    const targetScene = this._scene;

    try {
      const runtime = explicitWasmUrl
        ? await getSharedFigraRuntime(explicitWasmUrl)
        : await getSharedFigraRuntime();
      if (!this.isConnected || seq !== this.renderSeq) {
        return;
      }
      this.activeRuntime = runtime;

      if (!this.stopFontListener) {
        this.stopFontListener = runtime.measurer.onFontsReady(() => {
          if (!this.isConnected) return;
          if (this.view && this.resolvedScene) {
            const dl = this.view.refreshMetrics();
            if (dl) {
              this.dispatchEvent(
                new CustomEvent<DisplayList>('figra-rendered', {
                  detail: dl,
                  bubbles: true,
                  composed: true,
                }),
              );
              return;
            }
          }
          if (this.resolvedScene) {
            void this.scheduleRender();
          }
        });
      }

      let scene: SceneJson | null = targetScene;
      if (!scene && targetDsl !== null) {
        const pluginRevision = getFigraPluginRevision();
        if (
          this.compiledDslCache &&
          this.compiledDslCache.runtime === runtime &&
          this.compiledDslCache.dsl === targetDsl &&
          this.compiledDslCache.pluginRevision === pluginRevision
        ) {
          scene = this.compiledDslCache.scene;
        } else {
          scene = runtime.wasm.compileDsl(targetDsl);
          this.compiledDslCache = { runtime, dsl: targetDsl, pluginRevision, scene };
        }
      }
      if (!scene) {
        return;
      }
      this.resolvedScene = scene;

      const resolvedTheme = this.getResolvedTheme();
      const effectiveWidth = this.computeEffectiveWidth(scene);

      if (this._layout === 'storyboard') {
        const sbDl = this.renderStoryboardGrid(runtime, scene, resolvedTheme);
        if (sbDl) {
          this.viewScene = scene;
          this.dispatchEvent(
            new CustomEvent<DisplayList>('figra-rendered', {
              detail: sbDl,
              bubbles: true,
              composed: true,
            }),
          );
          return;
        }
      }

      this.storyboardFrames = null;
      this.storyboardColumns = null;
      let dl: DisplayList;
      if (!this.view || this.viewRuntime !== runtime) {
        this.resetViewDom();
        this.view = new FigraView(this, {
          wasm: runtime.wasm,
          measurer: runtime.measurer,
          theme: resolvedTheme,
          width: effectiveWidth ?? undefined,
          height: this._height ?? undefined,
          interactive: this._interactive,
          labelDraggable: this._labelDraggable,
          panZoomEnabled: this._panZoomEnabled,
          scrollGuard: this._scrollGuard,
          transparent: this._transparent,
          labels: this._labels,
          clickHighlight: this._clickHighlight,
        });
        this.viewRuntime = runtime;
        this.view.setSelectedNode(this._selectedNode);
        dl = this.view.setScene(scene, {
          initialStep: this._step,
          initialHighlight: this._highlight,
        });
        this.syncInitialTeachingStateFromView();
      } else {
        this.view.setInteractive(this._interactive);
        this.view.setLabelDraggable(this._labelDraggable);
        this.view.setPanZoomEnabled(this._panZoomEnabled);
        this.view.setScrollGuard(this._scrollGuard);
        this.view.setTransparent(this._transparent);
        this.view.setLabels(this._labels);
        this.view.setClickHighlight(this._clickHighlight);
        this.view.setSelectedNode(this._selectedNode);
        const sceneChanged = this.viewScene !== scene;
        if (sceneChanged) {
          dl = this.view.setScene(scene, {
            theme: resolvedTheme,
            width: effectiveWidth,
            height: this._height,
            initialStep: this._step,
            initialHighlight: this._highlight,
          });
          this.syncInitialTeachingStateFromView();
        } else {
          const dlTheme = this.view.setTheme(resolvedTheme);
          const dlSize = this.view.setSize(effectiveWidth, this._height);
          dl = dlSize ?? dlTheme ?? this.view.redraw();
        }
      }
      this.viewScene = scene;
      this.syncLightboxButton();
      this.syncStepBar();

      this.dispatchEvent(
        new CustomEvent<DisplayList>('figra-rendered', {
          detail: dl,
          bubbles: true,
          composed: true,
        }),
      );
    } catch (err) {
      if (seq === this.renderSeq) {
        this.emitError(err);
      }
    }
  }

  private renderStoryboardGrid(
    runtime: FigraRuntime,
    scene: SceneJson,
    resolvedTheme: ThemeMode,
  ): DisplayList | null {
    ensureFigraBaseStyles();
    const baseW = Math.max(180, scene.viewport?.width ?? 560);
    const baseH = Math.max(120, scene.viewport?.height ?? 360);
    const aspect = baseH / baseW;

    const { session, labels } = runtime.wasm.createSession(scene, {
      theme: resolvedTheme,
    });
    try {
      if (!session.hasTeachingSupport()) {
        return null;
      }
      const initialState = session.getTeachingState();
      if (initialState.max_step <= 0) {
        return null;
      }

      let cols = resolveStoryboardColumns(initialState.max_step, this._columns);
      const gapPx = 14;
      const minCellW = 160;
      const availW =
        this._width ??
        (this._responsive !== false && this.containerMeasuredWidth !== null
          ? this.containerMeasuredWidth
          : cols === 1
            ? baseW
            : Math.min(cols * 380, 1080));
      while (cols > 1 && Math.floor((availW - gapPx * (cols - 1)) / cols) < minCellW) {
        cols -= 1;
      }
      const cellW = Math.max(140, Math.floor((availW - gapPx * (cols - 1)) / cols));
      const cellH =
        this._height !== null
          ? this._height
          : Math.max(120, Math.round(cellW * aspect));

      const vp = {
        ...scene.viewport,
        width: cellW,
        height: cellH,
      };
      const updatedLabels = session.setViewport(vp);
      const seenReqKeys = new Set<string>();
      const uniqueReqs = [];
      for (const req of [...labels, ...updatedLabels]) {
        const key = `${req.latex}\u0000${Math.round(req.font_size * 4)}`;
        if (!seenReqKeys.has(key)) {
          seenReqKeys.add(key);
          uniqueReqs.push(req);
        }
      }
      for (let i = 0; i < uniqueReqs.length; i += 512) {
        session.setMetrics(runtime.measurer.measureAll(uniqueReqs.slice(i, i + 512)));
      }

      this.resetViewDom();
      const grid = document.createElement('div');
      grid.className = 'figra-storyboard';
      grid.dataset.figraTheme = resolvedTheme;
      grid.dataset.figraTransparent = this._transparent ? 'true' : 'false';
      grid.style.setProperty('--figra-sb-bg', resolveColor('canvas_bg', resolvedTheme));
      grid.style.setProperty('--figra-sb-border', resolveColor('grid', resolvedTheme));
      grid.style.setProperty('--figra-sb-text', resolveColor('label_text', resolvedTheme));
      grid.style.setProperty('--figra-sb-badge-bg', resolveColor('primary_curve', resolvedTheme));
      grid.style.setProperty('--figra-sb-badge-fg', resolveColor('point_stroke', resolvedTheme));
      grid.style.gridTemplateColumns = `repeat(${cols}, minmax(0, ${cellW}px))`;

      const frames: StoryboardFrameInput[] = [];
      const dpr = Math.max(window.devicePixelRatio || 1, 1);

      for (let stepNum = 1; stepNum <= initialState.max_step; stepNum += 1) {
        session.setActiveStep(stepNum, true);
        const dl = session.render();
        const stepInfo = initialState.steps.find((s) => s.step === stepNum);
        const title = stepInfo?.title ?? null;
        frames.push({ step: stepNum, title, displayList: dl });

        const panel = document.createElement('div');
        panel.className = 'figra-storyboard-panel';

        const header = document.createElement('div');
        header.className = 'figra-storyboard-header';
        const badge = document.createElement('span');
        badge.className = 'figra-storyboard-badge';
        badge.textContent = String(stepNum);
        const titleEl = document.createElement('span');
        titleEl.className = 'figra-storyboard-title';
        renderMathText(titleEl, title && title.trim() ? title : `Step ${stepNum}`);
        header.append(badge, titleEl);

        const stage = document.createElement('div');
        stage.className = 'figra-storyboard-stage figra-view';
        stage.dataset.figraTheme = resolvedTheme;
        stage.dataset.figraTransparent = this._transparent ? 'true' : 'false';
        stage.style.width = `${dl.width}px`;
        stage.style.height = `${dl.height}px`;

        const canvas = document.createElement('canvas');
        canvas.style.display = 'block';
        canvas.width = Math.round(dl.width * dpr);
        canvas.height = Math.round(dl.height * dpr);
        canvas.style.width = `${dl.width}px`;
        canvas.style.height = `${dl.height}px`;
        const ctx = canvas.getContext('2d');
        if (ctx) {
          ctx.save();
          ctx.scale(dpr, dpr);
          if (this._transparent) {
            ctx.clearRect(0, 0, dl.width, dl.height);
          } else {
            ctx.fillStyle = resolveColor(dl.background, dl.theme);
            ctx.fillRect(0, 0, dl.width, dl.height);
          }
          paintDisplayListGeometry(ctx, dl, {
            transparent: this._transparent,
            labels: this._labels,
          });
          ctx.restore();
        }

        const overlay = document.createElement('div');
        overlay.className = 'figra-labels';
        for (const item of dl.items) {
          if (item.kind !== 'math_label') continue;
          if (this._labels === 'none' || (this._labels === 'axes' && item.source !== null)) {
            continue;
          }
          const lbl = document.createElement('div');
          lbl.className = 'figra-label';
          lbl.style.transform = `translate3d(${item.box_rect.x}px, ${item.box_rect.y}px, 0)`;
          lbl.style.fontSize = `${item.font_size}px`;
          lbl.style.color = resolveColor(item.color, dl.theme);
          lbl.style.opacity = String(item.opacity ?? 1);
          lbl.dataset.latex = item.latex;
          lbl.innerHTML = katex.renderToString(item.latex, {
            throwOnError: false,
            displayMode: false,
            output: 'html',
          });
          overlay.appendChild(lbl);
        }

        stage.append(canvas, overlay);
        panel.append(header, stage);
        grid.appendChild(panel);
      }

      this.storyboardFrames = frames;
      this.storyboardColumns = cols;
      this.appendChild(grid);
      return frames[frames.length - 1]?.displayList ?? null;
    } finally {
      session.dispose();
    }
  }

  private emitError(err: unknown): void {
    const error = err instanceof Error ? err : new Error(String(err));
    this.dispatchEvent(
      new CustomEvent<Error>('figra-error', {
        detail: error,
        bubbles: true,
        composed: true,
      }),
    );
  }
}

export function registerFigraElement(tagName = 'figra-diagram'): typeof FigraDiagramElement {
  if (typeof customElements !== 'undefined' && !customElements.get(tagName)) {
    customElements.define(tagName, FigraDiagramElement);
  }
  return FigraDiagramElement;
}
