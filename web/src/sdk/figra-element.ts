import { FigraView } from './figra-view';
import { KatexMeasurer } from './katex-measurer';
import type { DisplayList, ParamDef, SceneJson, ThemeMode } from './types';
import { FigraWasm } from './wasm';

export interface FigraRuntime {
  wasm: FigraWasm;
  measurer: KatexMeasurer;
}

const runtimeCache = new Map<string, Promise<FigraRuntime>>();
let sharedMeasurer: KatexMeasurer | null = null;

export function getSharedFigraRuntime(wasmUrl = '/figra_wasm.wasm'): Promise<FigraRuntime> {
  let pending = runtimeCache.get(wasmUrl);
  if (!pending) {
    pending = FigraWasm.load(wasmUrl).then((wasm) => {
      if (!sharedMeasurer) {
        sharedMeasurer = new KatexMeasurer();
      }
      return { wasm, measurer: sharedMeasurer };
    });
    runtimeCache.set(wasmUrl, pending);
  }
  return pending;
}

export class FigraDiagramElement extends HTMLElement {
  static get observedAttributes(): string[] {
    return [
      'theme',
      'width',
      'height',
      'wasm-url',
      'scene',
      'interactive',
      'label-draggable',
      'pan-zoom-enabled',
    ];
  }

  private view: FigraView | null = null;
  private viewWasmUrl: string | null = null;
  private viewScene: SceneJson | null = null;
  private _scene: SceneJson | null = null;
  private _theme: ThemeMode = 'light';
  private _width: number | null = null;
  private _height: number | null = null;
  private _wasmUrl = '/figra_wasm.wasm';
  private _interactive = false;
  private _labelDraggable = false;
  private _panZoomEnabled = true;
  private _selectedNode: string | null = null;
  private renderSeq = 0;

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
    void this.scheduleRender();
  }

  get theme(): ThemeMode {
    return this._theme;
  }

  set theme(value: ThemeMode) {
    const normalized: ThemeMode = value === 'dark' ? 'dark' : 'light';
    if (this._theme !== normalized) {
      this._theme = normalized;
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
      if (this.view) {
        this.view.setInteractive(next);
      }
    }
  }

  get labelDraggable(): boolean {
    return this._labelDraggable;
  }

  set labelDraggable(value: boolean) {
    const next = Boolean(value);
    if (this._labelDraggable !== next) {
      this._labelDraggable = next;
      if (this.view) {
        this.view.setLabelDraggable(next);
      }
    }
  }

  get panZoomEnabled(): boolean {
    return this._panZoomEnabled;
  }

  set panZoomEnabled(value: boolean) {
    const next = Boolean(value);
    if (this._panZoomEnabled !== next) {
      this._panZoomEnabled = next;
      if (this.view) {
        this.view.setPanZoomEnabled(next);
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

  getLastDisplayList(): DisplayList | null {
    return this.view?.getLastDisplayList() ?? null;
  }

  setCamera3DPreview(yawDeg: number, pitchDeg: number, zoom: number): DisplayList | null {
    return this.view?.setCamera3DPreview(yawDeg, pitchDeg, zoom) ?? null;
  }

  get wasmUrl(): string {
    return this._wasmUrl;
  }

  set wasmUrl(value: string) {
    const next = value || '/figra_wasm.wasm';
    if (this._wasmUrl !== next) {
      this._wasmUrl = next;
      this.view?.dispose();
      this.view = null;
      this.viewWasmUrl = null;
      this.viewScene = null;
      this.innerHTML = '';
      void this.scheduleRender();
    }
  }

  setParam(id: string, value: number): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.setParam(id, value);
    if (dl) {
      this.dispatchEvent(new CustomEvent<DisplayList>('figra-rendered', { detail: dl }));
    }
    return dl;
  }

  resetViewport(): DisplayList | null {
    if (!this.view) return null;
    const dl = this.view.resetViewport();
    if (dl) {
      this.dispatchEvent(new CustomEvent<DisplayList>('figra-rendered', { detail: dl }));
    }
    return dl;
  }

  getParamDefs(): ParamDef[] {
    return this.view?.getParamDefs() ?? [];
  }

  connectedCallback(): void {
    this.style.display = 'inline-block';
    void this.scheduleRender();
  }

  disconnectedCallback(): void {
    this.renderSeq += 1;
    this.view?.dispose();
    this.view = null;
    this.viewWasmUrl = null;
    this.viewScene = null;
    this.innerHTML = '';
  }

  attributeChangedCallback(name: string, _oldVal: string | null, newVal: string | null): void {
    switch (name) {
      case 'theme':
        this.theme = newVal === 'dark' ? 'dark' : 'light';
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
        this.wasmUrl = newVal ?? '/figra_wasm.wasm';
        break;
      case 'scene':
        this.scene = newVal;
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
    }
  }

  private async scheduleRender(): Promise<void> {
    if (!this._scene) {
      this.renderSeq += 1;
      this.view?.dispose();
      this.view = null;
      this.viewWasmUrl = null;
      this.viewScene = null;
      this.innerHTML = '';
      return;
    }
    if (!this.isConnected) {
      return;
    }
    const seq = ++this.renderSeq;
    const wasmUrl = this._wasmUrl;
    try {
      const runtime = await getSharedFigraRuntime(wasmUrl);
      if (!this.isConnected || seq !== this.renderSeq || !this._scene) {
        return;
      }
      let dl: DisplayList;
      if (!this.view || this.viewWasmUrl !== wasmUrl) {
        this.view?.dispose();
        this.innerHTML = '';
        this.view = new FigraView(this, {
          wasm: runtime.wasm,
          measurer: runtime.measurer,
          theme: this._theme,
          width: this._width ?? undefined,
          height: this._height ?? undefined,
          interactive: this._interactive,
          labelDraggable: this._labelDraggable,
          panZoomEnabled: this._panZoomEnabled,
        });
        this.viewWasmUrl = wasmUrl;
        this.view.setSelectedNode(this._selectedNode);
        dl = this.view.setScene(this._scene);
      } else {
        this.view.setInteractive(this._interactive);
        this.view.setLabelDraggable(this._labelDraggable);
        this.view.setPanZoomEnabled(this._panZoomEnabled);
        this.view.setSelectedNode(this._selectedNode);
        const sceneChanged = this.viewScene !== this._scene;
        this.viewScene = this._scene;
        if (sceneChanged) {
          this.view.setTheme(this._theme);
          this.view.setSize(this._width, this._height);
          dl = this.view.setScene(this._scene);
        } else {
          const dlTheme = this.view.setTheme(this._theme);
          const dlSize = this.view.setSize(this._width, this._height);
          dl = dlSize ?? dlTheme ?? this.view.redraw();
        }
      }
      this.viewScene = this._scene;

      this.dispatchEvent(new CustomEvent<DisplayList>('figra-rendered', { detail: dl }));
    } catch (err) {
      if (seq === this.renderSeq) {
        this.emitError(err);
      }
    }
  }

  private emitError(err: unknown): void {
    const error = err instanceof Error ? err : new Error(String(err));
    this.dispatchEvent(new CustomEvent<Error>('figra-error', { detail: error }));
  }
}

export function registerFigraElement(tagName = 'figra-diagram'): typeof FigraDiagramElement {
  if (!customElements.get(tagName)) {
    customElements.define(tagName, FigraDiagramElement);
  }
  return FigraDiagramElement;
}
