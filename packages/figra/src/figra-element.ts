import { triggerBlobDownload, triggerSvgDownload } from './export.js';
import { FigraView } from './figra-view.js';
import { KatexMeasurer } from './katex-measurer.js';
import { openFigraLightbox, type FigraLightboxHandle } from './lightbox.js';
import { observeHostTheme, resolveHostTheme } from './theme.js';
import type {
  DisplayList,
  ExportPngOptions,
  ExportSvgOptions,
  LabelVisibility,
  ParamDef,
  SceneJson,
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
    ];
  }

  private view: FigraView | null = null;
  private viewRuntime: FigraRuntime | null = null;
  private viewScene: SceneJson | null = null;
  private activeRuntime: FigraRuntime | null = null;
  private resolvedScene: SceneJson | null = null;
  private compiledDslCache: { runtime: FigraRuntime; dsl: string; scene: SceneJson } | null = null;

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

  private renderSeq = 0;
  private containerMeasuredWidth: number | null = null;
  private resizeObserver: ResizeObserver | null = null;
  private resizeRaf = 0;
  private stopThemeObserver: (() => void) | null = null;
  private stopFontListener: (() => void) | null = null;
  private expandBtn: HTMLButtonElement | null = null;
  private activeLightbox: FigraLightboxHandle | null = null;

  get scene(): SceneJson | null {
    return this._scene;
  }

  set scene(value: SceneJson | string | null) {
    if (typeof value === 'string') {
      try {
        this._scene = JSON.parse(value) as SceneJson;
      } catch (err) {
        this.emitError(err);
        return;
      }
    } else {
      this._scene = value;
    }
    if (this._scene !== null) {
      this._dsl = null;
    }
    void this.scheduleRender();
  }

  get dsl(): string | null {
    return this._dsl;
  }

  set dsl(value: string | null) {
    const next = value === null ? null : String(value);
    if (this._dsl === next && this._scene === null) return;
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
      this.view?.setTransparent(next);
    }
  }

  get labels(): LabelVisibility {
    return this._labels;
  }

  set labels(value: LabelVisibility) {
    const next = normalizeLabelVisibility(value);
    if (this._labels !== next) {
      this._labels = next;
      this.view?.setLabels(next);
    }
  }

  get selectedNode(): string | null {
    return this._selectedNode;
  }

  set selectedNode(nodeId: string | null) {
    this._selectedNode = nodeId;
    this.view?.setSelectedNode(nodeId);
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
    return this.view?.getLastDisplayList() ?? null;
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
    }
  }

  private resetViewDom(): void {
    this.expandBtn?.remove();
    this.expandBtn = null;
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
        if (!this.view) return;
        const dl = this.view.setTheme(resolved);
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
        if (
          this.compiledDslCache &&
          this.compiledDslCache.runtime === runtime &&
          this.compiledDslCache.dsl === targetDsl
        ) {
          scene = this.compiledDslCache.scene;
        } else {
          scene = runtime.wasm.compileDsl(targetDsl);
          this.compiledDslCache = { runtime, dsl: targetDsl, scene };
        }
      }
      if (!scene) {
        return;
      }
      this.resolvedScene = scene;

      const resolvedTheme = this.getResolvedTheme();
      const effectiveWidth = this.computeEffectiveWidth(scene);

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
        });
        this.viewRuntime = runtime;
        this.view.setSelectedNode(this._selectedNode);
        dl = this.view.setScene(scene);
      } else {
        this.view.setInteractive(this._interactive);
        this.view.setLabelDraggable(this._labelDraggable);
        this.view.setPanZoomEnabled(this._panZoomEnabled);
        this.view.setScrollGuard(this._scrollGuard);
        this.view.setTransparent(this._transparent);
        this.view.setLabels(this._labels);
        this.view.setSelectedNode(this._selectedNode);
        const sceneChanged = this.viewScene !== scene;
        if (sceneChanged) {
          dl = this.view.setScene(scene, {
            theme: resolvedTheme,
            width: effectiveWidth,
            height: this._height,
          });
        } else {
          const dlTheme = this.view.setTheme(resolvedTheme);
          const dlSize = this.view.setSize(effectiveWidth, this._height);
          dl = dlSize ?? dlTheme ?? this.view.redraw();
        }
      }
      this.viewScene = scene;
      this.syncLightboxButton();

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
