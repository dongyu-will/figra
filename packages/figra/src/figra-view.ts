import katex from 'katex';
import { displayListToSvg, exportViewToPngBlob } from './export.js';
import { screenToWorld } from './interaction.js';
import type { KatexMeasurer } from './katex-measurer.js';
import { resolveColor } from './palette.js';
import { ensureFigraBaseStyles } from './styles.js';
import type {
  DashPattern,
  DisplayItem,
  DisplayList,
  ExportPngOptions,
  ExportSvgOptions,
  HitResult,
  LabelRequest,
  LabelVisibility,
  ParamDef,
  PathCommand,
  SceneJson,
  ThemeMode,
  ViewportConfig,
} from './types.js';
import type { FigraSession, FigraWasm } from './wasm.js';

export interface FigraViewOptions {
  wasm: FigraWasm;
  measurer: KatexMeasurer;
  theme?: ThemeMode;
  width?: number;
  height?: number;
  interactive?: boolean;
  labelDraggable?: boolean;
  panZoomEnabled?: boolean;
  scrollGuard?: boolean;
  transparent?: boolean;
  labels?: LabelVisibility;
}

function labelKey(latex: string, fontSize: number): string {
  return `${latex}\u0000${Math.round(fontSize * 10)}`;
}

function parseHexRgbTuple(color: string): string | null {
  const hex = color.trim();
  if (!hex.startsWith('#')) return null;
  const raw = hex.slice(1);
  if (raw.length === 3 || raw.length === 4) {
    const r = Number.parseInt(raw[0] + raw[0], 16);
    const g = Number.parseInt(raw[1] + raw[1], 16);
    const b = Number.parseInt(raw[2] + raw[2], 16);
    return Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b) ? null : `${r}, ${g}, ${b}`;
  }
  if (raw.length === 6 || raw.length === 8) {
    const r = Number.parseInt(raw.slice(0, 2), 16);
    const g = Number.parseInt(raw.slice(2, 4), 16);
    const b = Number.parseInt(raw.slice(4, 6), 16);
    return Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b) ? null : `${r}, ${g}, ${b}`;
  }
  return null;
}

export class FigraView {
  private readonly root: HTMLDivElement;
  private readonly canvas: HTMLCanvasElement;
  private readonly overlay: HTMLDivElement;
  private readonly hud: HTMLDivElement;
  private readonly wasm: FigraWasm;
  private readonly measurer: KatexMeasurer;
  private scene: SceneJson | null = null;
  private session: FigraSession | null = null;
  private sentMetricKeys = new Set<string>();
  private labelPool = new Map<string, HTMLDivElement[]>();
  private interactiveNodeIds = new Set<string>();
  private theme: ThemeMode;
  private targetWidth: number | null;
  private targetHeight: number | null;
  private _interactive: boolean;
  private _labelDraggable: boolean;
  private _panZoomEnabled: boolean;
  private _scrollGuard: boolean;
  private _transparent: boolean;
  private _labels: LabelVisibility;
  private hudTimer = 0;
  private selectedNodeId: string | null = null;
  private labelMeta = new WeakMap<
    HTMLDivElement,
    {
      nodeId: string;
      anchorX: number;
      anchorY: number;
      boxX: number;
      boxY: number;
      boxW: number;
      boxH: number;
    }
  >();

  private lastDisplayList: DisplayList | null = null;
  private panZoomRanges: { x_range: [number, number]; y_range: [number, number] } | null = null;
  private camera3dInitial: {
    yaw_deg: number;
    pitch_deg: number;
    zoom: number;
    target?: [number, number, number];
  } | null = null;
  private camera3dState: {
    yaw_deg: number;
    pitch_deg: number;
    zoom: number;
    target?: [number, number, number];
  } | null = null;
  private hoveredNodeId: string | null = null;
  private dragMoved = false;
  private dragState:
    | { mode: 'point'; nodeId: string }
    | {
        mode: 'orbit';
        startSx: number;
        startSy: number;
        startYaw: number;
        startPitch: number;
      }
    | {
        mode: 'pan';
        startSx: number;
        startSy: number;
        startXRange: [number, number];
        startYRange: [number, number];
      }
    | null = null;
  private rafPending = 0;
  private queuedMove: { sx: number; sy: number } | null = null;

  constructor(container: HTMLElement, options: FigraViewOptions) {
    ensureFigraBaseStyles();
    this.wasm = options.wasm;
    this.measurer = options.measurer;
    this.theme = options.theme ?? 'light';
    this.targetWidth = options.width ?? null;
    this.targetHeight = options.height ?? null;
    this._interactive = options.interactive ?? false;
    this._labelDraggable = options.labelDraggable ?? false;
    this._panZoomEnabled = options.panZoomEnabled ?? true;
    this._scrollGuard = options.scrollGuard ?? false;
    this._transparent = options.transparent ?? false;
    this._labels = options.labels ?? 'all';

    this.root = document.createElement('div');
    this.root.className = 'figra-view';
    this.root.dataset.figraTheme = this.theme;
    this.root.dataset.figraTransparent = this._transparent ? 'true' : 'false';
    this.root.style.position = 'relative';
    this.root.style.display = 'inline-block';
    this.root.style.overflow = 'hidden';
    this.root.style.userSelect = 'none';
    if (this._interactive) {
      this.root.tabIndex = 0;
    }

    this.canvas = document.createElement('canvas');
    this.canvas.style.display = 'block';
    this.syncTouchAction();

    this.overlay = document.createElement('div');
    this.overlay.className = 'figra-labels';
    this.overlay.style.position = 'absolute';
    this.overlay.style.inset = '0';
    this.overlay.style.pointerEvents = 'none';
    this.overlay.style.overflow = 'hidden';

    this.hud = document.createElement('div');
    this.hud.className = 'figra-hud';

    this.root.appendChild(this.canvas);
    this.root.appendChild(this.overlay);
    this.root.appendChild(this.hud);
    container.appendChild(this.root);

    this.root.addEventListener('focus', () => this.syncTouchAction());
    this.root.addEventListener('blur', () => this.syncTouchAction());

    this.bindPointerEvents();
  }

  private isViewFocused(): boolean {
    return (
      typeof document !== 'undefined' &&
      (document.activeElement === this.root || this.root.contains(document.activeElement))
    );
  }

  private syncTouchAction(): void {
    if (!this._interactive) {
      this.canvas.style.touchAction = 'auto';
    } else if (this._scrollGuard && !this.isViewFocused()) {
      this.canvas.style.touchAction = 'pan-y';
    } else {
      this.canvas.style.touchAction = 'none';
    }
  }

  setInteractive(interactive: boolean): void {
    if (this._interactive === interactive) return;
    this._interactive = interactive;
    if (interactive) {
      this.root.tabIndex = 0;
    } else {
      this.root.removeAttribute('tabindex');
      this.hoveredNodeId = null;
      this.dragState = null;
      this.canvas.style.cursor = 'default';
    }
    this.syncTouchAction();
    if (this.lastDisplayList) {
      this.paintDisplayList(this.lastDisplayList);
    }
  }

  setLabelDraggable(enabled: boolean): void {
    if (this._labelDraggable === enabled) return;
    this._labelDraggable = enabled;
    if (this.lastDisplayList) {
      this.paintDisplayList(this.lastDisplayList);
    }
  }

  setPanZoomEnabled(enabled: boolean): void {
    this._panZoomEnabled = enabled;
  }

  setScrollGuard(enabled: boolean): void {
    if (this._scrollGuard === enabled) return;
    this._scrollGuard = enabled;
    this.syncTouchAction();
  }

  setTransparent(enabled: boolean): void {
    if (this._transparent === enabled) return;
    this._transparent = enabled;
    this.root.dataset.figraTransparent = enabled ? 'true' : 'false';
    if (this.lastDisplayList) {
      this.paintDisplayList(this.lastDisplayList);
    }
  }

  setLabels(labels: LabelVisibility): void {
    if (this._labels === labels) return;
    this._labels = labels;
    if (this.lastDisplayList) {
      this.paintDisplayList(this.lastDisplayList);
    }
  }

  private showHud(message: string, durationMs = 1400): void {
    this.hud.textContent = message;
    this.hud.dataset.visible = 'true';
    if (this.hudTimer !== 0) {
      window.clearTimeout(this.hudTimer);
    }
    this.hudTimer = window.setTimeout(() => {
      this.hudTimer = 0;
      delete this.hud.dataset.visible;
    }, durationMs);
  }

  setSelectedNode(nodeId: string | null): void {
    if (this.selectedNodeId === nodeId) return;
    this.selectedNodeId = nodeId;
    for (const el of this.overlay.querySelectorAll<HTMLDivElement>('.figra-label')) {
      const src = el.dataset.source;
      el.classList.toggle('figra-label-selected', Boolean(src && src === nodeId));
    }
  }

  getLastDisplayList(): DisplayList | null {
    return this.lastDisplayList;
  }

  setCamera3DPreview(yawDeg: number, pitchDeg: number, zoom: number): DisplayList | null {
    if (!this.session || !this.camera3dState) return null;
    this.camera3dState.yaw_deg = yawDeg;
    this.camera3dState.pitch_deg = Math.max(-89, Math.min(89, pitchDeg));
    this.camera3dState.zoom = Math.max(0.25, Math.min(5.0, zoom));
    this.session.setCamera3D(
      this.camera3dState.yaw_deg,
      this.camera3dState.pitch_deg,
      this.camera3dState.zoom,
    );
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  getParamDefs(): ParamDef[] {
    if (!this.scene) return [];
    const params: ParamDef[] = [];
    for (const raw of this.scene.nodes) {
      if (typeof raw === 'object' && raw !== null && (raw as { kind?: string }).kind === 'param') {
        const node = raw as {
          id: string;
          value: number;
          min?: number;
          max?: number;
          step?: number;
        };
        params.push({
          id: node.id,
          value: node.value,
          min: node.min,
          max: node.max,
          step: node.step,
        });
      }
    }
    return params;
  }

  private bindPointerEvents(): void {
    const localCoords = (e: { clientX: number; clientY: number }): { sx: number; sy: number } => {
      const rect = this.canvas.getBoundingClientRect();
      return { sx: e.clientX - rect.left, sy: e.clientY - rect.top };
    };

    this.canvas.addEventListener('pointerdown', (e) => {
      if (!this._interactive || !this.session || !this.lastDisplayList) return;
      if (e.button !== 0) return;
      this.root.focus({ preventScroll: true });
      this.dragMoved = false;
      const { sx, sy } = localCoords(e);
      const hit = this.session.hitTest(sx, sy, 14, this._labels === 'all');
      if (hit?.interactive && hit.kind === 'point') {
        this.dragState = { mode: 'point', nodeId: hit.node_id };
        this.hoveredNodeId = hit.node_id;
        this.canvas.style.cursor = 'grabbing';
      } else if (this.camera3dState) {
        this.dragState = {
          mode: 'orbit',
          startSx: sx,
          startSy: sy,
          startYaw: this.camera3dState.yaw_deg,
          startPitch: this.camera3dState.pitch_deg,
        };
        this.canvas.style.cursor = 'grabbing';
      } else if (this._panZoomEnabled) {
        this.dragState = {
          mode: 'pan',
          startSx: sx,
          startSy: sy,
          startXRange: [...this.lastDisplayList.world_x_range] as [number, number],
          startYRange: [...this.lastDisplayList.world_y_range] as [number, number],
        };
        this.canvas.style.cursor = 'grabbing';
      }
      if (this.dragState) {
        this.canvas.setPointerCapture(e.pointerId);
      }
    });

    this.canvas.addEventListener('pointermove', (e) => {
      if (!this._interactive || !this.session) return;
      const { sx, sy } = localCoords(e);
      if (this.dragState) {
        this.queuedMove = { sx, sy };
        if (this.rafPending === 0) {
          this.rafPending = window.requestAnimationFrame(() => {
            this.rafPending = 0;
            if (this.queuedMove) {
              const mv = this.queuedMove;
              this.queuedMove = null;
              this.applyDragMove(mv.sx, mv.sy);
            }
          });
        }
        return;
      }

      const hit = this.session.hitTest(sx, sy, 14, this._labels === 'all');
      const nextHover = hit?.interactive ? hit.node_id : null;
      this.canvas.style.cursor = nextHover ? 'grab' : 'default';
      if (nextHover !== this.hoveredNodeId) {
        this.hoveredNodeId = nextHover;
        if (this.lastDisplayList) {
          this.paintDisplayList(this.lastDisplayList);
        }
      }
    });

    const endDrag = (e: PointerEvent, isCancel: boolean): void => {
      if (!this.dragState) return;
      const queued = this.queuedMove;
      this.queuedMove = null;
      if (this.rafPending !== 0) {
        window.cancelAnimationFrame(this.rafPending);
        this.rafPending = 0;
      }
      if (!isCancel && queued) {
        this.applyDragMove(queued.sx, queued.sy);
      }
      const committedMode = !isCancel && this.dragMoved ? this.dragState.mode : null;
      this.dragState = null;
      this.dragMoved = false;
      try {
        this.canvas.releasePointerCapture(e.pointerId);
      } catch {
        // ignore if capture already released
      }
      if (committedMode === 'orbit' && this.camera3dState && this.lastDisplayList) {
        this.root.dispatchEvent(
          new CustomEvent('figra-interaction', {
            bubbles: true,
            detail: {
              type: 'camera3d',
              yaw_deg: this.camera3dState.yaw_deg,
              pitch_deg: this.camera3dState.pitch_deg,
              zoom: this.camera3dState.zoom,
              target: this.camera3dState.target,
              committed: true,
              dl: this.lastDisplayList,
            },
          }),
        );
      } else if (committedMode === 'pan' && this.lastDisplayList) {
        this.root.dispatchEvent(
          new CustomEvent('figra-interaction', {
            bubbles: true,
            detail: {
              type: 'viewport',
              world_x_range: this.lastDisplayList.world_x_range,
              world_y_range: this.lastDisplayList.world_y_range,
              committed: true,
              dl: this.lastDisplayList,
            },
          }),
        );
      }
      if (this._interactive && this.session) {
        const { sx, sy } = localCoords(e);
        const hit = this.session.hitTest(sx, sy, 14, this._labels === 'all');
        this.hoveredNodeId = hit?.interactive ? hit.node_id : null;
        this.canvas.style.cursor = this.hoveredNodeId ? 'grab' : 'default';
      } else {
        this.canvas.style.cursor = 'default';
      }
    };

    this.canvas.addEventListener('pointerup', (e) => {
      const moved = this.dragMoved;
      if (this.dragState) {
        endDrag(e, false);
      }
      if (!moved && this._interactive && this.session && this.lastDisplayList && e.button === 0) {
        const { sx, sy } = localCoords(e);
        const hit = this.session.hitTest(sx, sy, 14, this._labels === 'all');
        if (hit?.node_id) {
          this.root.dispatchEvent(
            new CustomEvent('figra-interaction', {
              bubbles: true,
              detail: {
                type: 'select',
                nodeId: hit.node_id,
                committed: true,
                dl: this.lastDisplayList,
              },
            }),
          );
        }
      }
    });
    this.canvas.addEventListener('pointercancel', (e) => endDrag(e, true));

    this.canvas.addEventListener(
      'wheel',
      (e) => {
        if (!this._interactive || !this.session || !this.lastDisplayList || !this.scene) return;
        if (!this.camera3dState && !this._panZoomEnabled) return;
        if (this._scrollGuard) {
          const focused =
            typeof document !== 'undefined' &&
            (document.activeElement === this.root || this.root.contains(document.activeElement));
          if (!e.ctrlKey && !e.metaKey && !focused) {
            this.showHud('Ctrl/⌘ + 滚轮缩放，或点击画布后缩放');
            return;
          }
        }
        e.preventDefault();
        if (this.camera3dState) {
          const factor = e.deltaY > 0 ? 1 / 1.08 : 1.08;
          const nextZoom = Math.max(0.25, Math.min(5.0, this.camera3dState.zoom * factor));
          this.camera3dState.zoom = nextZoom;
          this.session.setCamera3D(
            this.camera3dState.yaw_deg,
            this.camera3dState.pitch_deg,
            nextZoom,
          );
          const dl = this.session.render();
          this.paintDisplayList(dl);
          this.root.dispatchEvent(
            new CustomEvent('figra-interaction', {
              bubbles: true,
              detail: {
                type: 'camera3d',
                yaw_deg: this.camera3dState.yaw_deg,
                pitch_deg: this.camera3dState.pitch_deg,
                zoom: nextZoom,
                target: this.camera3dState.target,
                committed: true,
                dl,
              },
            }),
          );
          return;
        }
        const { sx, sy } = localCoords(e);
        const dl = this.lastDisplayList;
        const focus = screenToWorld(sx, sy, dl);
        const factor = e.deltaY > 0 ? 1.12 : 1 / 1.12;
        const [x0, x1] = dl.world_x_range;
        const [y0, y1] = dl.world_y_range;
        const nextX: [number, number] = [
          focus.x + (x0 - focus.x) * factor,
          focus.x + (x1 - focus.x) * factor,
        ];
        const nextY: [number, number] = [
          focus.y + (y0 - focus.y) * factor,
          focus.y + (y1 - focus.y) * factor,
        ];
        if (nextX[1] - nextX[0] < 1e-4 || nextX[1] - nextX[0] > 1e5) return;
        if (nextY[1] - nextY[0] < 1e-4 || nextY[1] - nextY[0] > 1e5) return;
        this.applyViewportRanges(nextX, nextY, true);
      },
      { passive: false },
    );

    this.canvas.addEventListener('dblclick', () => {
      if (!this._interactive) return;
      this.resetViewport();
    });

    this.overlay.addEventListener('pointerdown', (e) => {
      if (!this._labelDraggable || e.button !== 0 || !this.lastDisplayList) return;
      const el = (e.target as HTMLElement | null)?.closest(
        '.figra-label-draggable',
      ) as HTMLDivElement | null;
      if (!el) return;
      const meta = this.labelMeta.get(el);
      if (!meta) return;
      e.stopPropagation();
      e.preventDefault();
      el.style.cursor = 'grabbing';
      const startClientX = e.clientX;
      const startClientY = e.clientY;
      let dx = 0;
      let dy = 0;
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
      }
      const cleanup = (): void => {
        el.removeEventListener('pointermove', onMove);
        el.removeEventListener('pointerup', onUp);
        el.removeEventListener('pointercancel', onCancel);
        el.style.cursor = 'grab';
      };
      const onMove = (mv: PointerEvent): void => {
        dx = mv.clientX - startClientX;
        dy = mv.clientY - startClientY;
        el.style.transform = `translate3d(${meta.boxX + dx}px, ${meta.boxY + dy}px, 0)`;
      };
      const onUp = (up: PointerEvent): void => {
        cleanup();
        try {
          el.releasePointerCapture(up.pointerId);
        } catch {
        }
        dx = up.clientX - startClientX;
        dy = up.clientY - startClientY;
        if (Math.hypot(dx, dy) >= 2 && this.lastDisplayList) {
          const newCx = meta.boxX + dx + meta.boxW / 2;
          const newCy = meta.boxY + dy + meta.boxH / 2;
          const dx_px = Math.round(newCx - meta.anchorX);
          const dy_px = Math.round(newCy - meta.anchorY);
          this.root.dispatchEvent(
            new CustomEvent('figra-interaction', {
              bubbles: true,
              detail: {
                type: 'label',
                nodeId: meta.nodeId,
                dx_px,
                dy_px,
                committed: true,
                dl: this.lastDisplayList,
              },
            }),
          );
        } else {
          el.style.transform = `translate3d(${meta.boxX}px, ${meta.boxY}px, 0)`;
          if (this.lastDisplayList) {
            this.root.dispatchEvent(
              new CustomEvent('figra-interaction', {
                bubbles: true,
                detail: {
                  type: 'select',
                  nodeId: meta.nodeId,
                  committed: true,
                  dl: this.lastDisplayList,
                },
              }),
            );
          }
        }
      };
      const onCancel = (): void => {
        cleanup();
        el.style.transform = `translate3d(${meta.boxX}px, ${meta.boxY}px, 0)`;
      };
      el.addEventListener('pointermove', onMove);
      el.addEventListener('pointerup', onUp);
      el.addEventListener('pointercancel', onCancel);
    });
  }

  private applyDragMove(sx: number, sy: number): void {
    if (!this.dragState || !this.session || !this.lastDisplayList) return;
    if (this.dragState.mode === 'point') {
      this.dragMoved = true;
      const wp = screenToWorld(sx, sy, this.lastDisplayList);
      this.session.setFreePoint(this.dragState.nodeId, wp.x, wp.y);
      const dl = this.session.render();
      this.paintDisplayList(dl);
      this.root.dispatchEvent(
        new CustomEvent('figra-interaction', {
          bubbles: true,
          detail: { type: 'point', id: this.dragState.nodeId, dl },
        }),
      );
      return;
    }

    if (this.dragState.mode === 'orbit') {
      if (!this.camera3dState) return;
      const dxPx = sx - this.dragState.startSx;
      const dyPx = sy - this.dragState.startSy;
      if (Math.hypot(dxPx, dyPx) >= 1) {
        this.dragMoved = true;
      }
      const nextYaw = this.dragState.startYaw - dxPx * 0.5;
      const nextPitch = Math.max(-89, Math.min(89, this.dragState.startPitch + dyPx * 0.45));
      this.camera3dState.yaw_deg = nextYaw;
      this.camera3dState.pitch_deg = nextPitch;
      this.session.setCamera3D(nextYaw, nextPitch, this.camera3dState.zoom);
      const dl = this.session.render();
      this.paintDisplayList(dl);
      this.root.dispatchEvent(
        new CustomEvent('figra-interaction', {
          bubbles: true,
          detail: {
            type: 'camera3d',
            yaw_deg: nextYaw,
            pitch_deg: nextPitch,
            zoom: this.camera3dState.zoom,
            target: this.camera3dState.target,
            committed: false,
            dl,
          },
        }),
      );
      return;
    }

    const dl = this.lastDisplayList;
    const pr = dl.plot_clip_rect ?? { x: 0, y: 0, width: dl.width, height: dl.height };
    const dxPx = sx - this.dragState.startSx;
    const dyPx = sy - this.dragState.startSy;
    if (Math.hypot(dxPx, dyPx) >= 1) {
      this.dragMoved = true;
    }
    const spanX = this.dragState.startXRange[1] - this.dragState.startXRange[0];
    const spanY = this.dragState.startYRange[1] - this.dragState.startYRange[0];
    const dxWorld = (-dxPx / Math.max(pr.width, 1)) * spanX;
    const dyWorld = (dyPx / Math.max(pr.height, 1)) * spanY;
    this.applyViewportRanges(
      [this.dragState.startXRange[0] + dxWorld, this.dragState.startXRange[1] + dxWorld],
      [this.dragState.startYRange[0] + dyWorld, this.dragState.startYRange[1] + dyWorld],
      false,
    );
  }

  private applyViewportRanges(
    xRange: [number, number],
    yRange: [number, number],
    committed = false,
  ): void {
    if (!this.session || !this.scene) return;
    this.panZoomRanges = { x_range: xRange, y_range: yRange };
    const vp = this.computeEffectiveViewport();
    if (!vp) return;
    const labels = this.session.setViewport(vp);
    this.uploadMissingMetrics(labels);
    const dl = this.session.render();
    this.paintDisplayList(dl);
    this.root.dispatchEvent(
      new CustomEvent('figra-interaction', {
        bubbles: true,
        detail: {
          type: 'viewport',
          world_x_range: dl.world_x_range,
          world_y_range: dl.world_y_range,
          committed,
          dl,
        },
      }),
    );
  }

  resetViewport(): DisplayList | null {
    if (!this.session || !this.scene) return null;
    this.panZoomRanges = null;
    if (this.camera3dInitial) {
      this.camera3dState = { ...this.camera3dInitial };
      this.session.setCamera3D(
        this.camera3dState.yaw_deg,
        this.camera3dState.pitch_deg,
        this.camera3dState.zoom,
      );
    }
    const vp = this.computeEffectiveViewport();
    if (vp) {
      const labels = this.session.setViewport(vp);
      this.uploadMissingMetrics(labels);
    } else {
      const labels = this.session.setViewport(this.scene.viewport);
      this.uploadMissingMetrics(labels);
    }
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  private computeEffectiveViewport(): ViewportConfig | undefined {
    if (!this.scene) return undefined;
    const baseVp = this.scene.viewport;
    const w = this.targetWidth ?? baseVp.width;
    const ratio = baseVp.height / baseVp.width;
    const h = this.targetHeight ?? (this.targetWidth !== null ? Math.round(w * ratio) : baseVp.height);
    const xRange = this.panZoomRanges?.x_range ?? baseVp.x_range;
    const yRange = this.panZoomRanges?.y_range ?? baseVp.y_range;
    if (w === baseVp.width && h === baseVp.height && !this.panZoomRanges) {
      return undefined;
    }
    return {
      ...baseVp,
      width: w,
      height: h,
      x_range: xRange,
      y_range: yRange,
      ...(this.panZoomRanges ? { auto_x: false, auto_y: false } : {}),
    };
  }

  private uploadMissingMetrics(requests: LabelRequest[]): void {
    if (!this.session || requests.length === 0) return;
    const missing: LabelRequest[] = [];
    for (const req of requests) {
      const k = labelKey(req.latex, req.font_size);
      if (!this.sentMetricKeys.has(k)) {
        this.sentMetricKeys.add(k);
        missing.push(req);
      }
    }
    if (missing.length > 0) {
      this.session.setMetrics(this.measurer.measureAll(missing));
    }
  }

  setScene(scene: SceneJson): DisplayList {
    this.session?.dispose();
    this.session = null;
    this.sentMetricKeys.clear();
    this.panZoomRanges = null;
    this.hoveredNodeId = null;
    this.dragState = null;
    this.scene = scene;

    this.interactiveNodeIds.clear();
    let has3d = Boolean(scene.camera3d);
    for (const raw of scene.nodes) {
      if (typeof raw === 'object' && raw !== null) {
        const n = raw as { id?: string; interactive?: boolean; kind?: string };
        if (n.id && n.interactive) {
          this.interactiveNodeIds.add(n.id);
        }
        if (
          n.kind === 'point3d' ||
          n.kind === 'segment3d' ||
          n.kind === 'polygon3d' ||
          n.kind === 'solid3d' ||
          n.kind === 'surface3d' ||
          n.kind === 'revolve3d' ||
          n.kind === 'curve3d' ||
          n.kind === 'projection3d' ||
          n.kind === 'vector3d' ||
          n.kind === 'right_angle3d'
        ) {
          has3d = true;
        }
      }
    }

    if (has3d) {
      this.camera3dInitial = {
        yaw_deg: scene.camera3d?.yaw_deg ?? -55,
        pitch_deg: scene.camera3d?.pitch_deg ?? 24,
        zoom: scene.camera3d?.zoom ?? 1.0,
        target: scene.camera3d?.target,
      };
      this.camera3dState = { ...this.camera3dInitial };
    } else {
      this.camera3dInitial = null;
      this.camera3dState = null;
    }

    const vp = this.computeEffectiveViewport();
    const { session, labels } = this.wasm.createSession(scene, {
      viewport: vp,
      theme: this.theme,
    });
    this.session = session;
    this.uploadMissingMetrics(labels);

    const dl = this.session.render();
    if (dl.resolved_camera3d) {
      this.camera3dInitial = {
        yaw_deg: dl.resolved_camera3d.yaw_deg ?? this.camera3dInitial?.yaw_deg ?? -55,
        pitch_deg: dl.resolved_camera3d.pitch_deg ?? this.camera3dInitial?.pitch_deg ?? 24,
        zoom: dl.resolved_camera3d.zoom ?? this.camera3dInitial?.zoom ?? 1.0,
        target: dl.resolved_camera3d.target ?? this.camera3dInitial?.target,
      };
      this.camera3dState = { ...this.camera3dInitial };
    }
    this.paintDisplayList(dl);
    return dl;
  }

  setTheme(theme: ThemeMode): DisplayList | null {
    this.root.dataset.figraTheme = theme;
    if (this.theme === theme && this.session) {
      return null;
    }
    this.theme = theme;
    if (!this.session) return null;
    this.session.setTheme(theme);
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  setSize(width: number | null, height?: number | null): DisplayList | null {
    const nextWidth = width;
    const nextHeight = height !== undefined ? height : this.targetHeight;
    if (this.targetWidth === nextWidth && this.targetHeight === nextHeight && this.session) {
      return null;
    }
    this.targetWidth = nextWidth;
    this.targetHeight = nextHeight;
    if (!this.session || !this.scene) return null;

    const vp = this.computeEffectiveViewport() ?? this.scene.viewport;
    const labels = this.session.setViewport(vp);
    this.uploadMissingMetrics(labels);
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  setParam(id: string, value: number): DisplayList | null {
    if (!this.session) return null;
    this.session.setParam(id, value);
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  setFreePoint(id: string, x: number, y: number): DisplayList | null {
    if (!this.session) return null;
    this.session.setFreePoint(id, x, y);
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  hitTest(x: number, y: number, radiusPx = 10): HitResult | null {
    if (!this.session) return null;
    return this.session.hitTest(x, y, radiusPx, this._labels === 'all');
  }

  redraw(): DisplayList {
    if (!this.session) {
      throw new Error('FigraView: no scene set');
    }
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  refreshMetrics(): DisplayList | null {
    if (!this.session || !this.scene) return null;
    this.sentMetricKeys.clear();
    const vp = this.computeEffectiveViewport() ?? this.scene.viewport;
    const labels = this.session.setViewport(vp);
    this.uploadMissingMetrics(labels);
    const dl = this.session.render();
    this.paintDisplayList(dl);
    return dl;
  }

  exportSvg(options?: ExportSvgOptions): string {
    if (!this.lastDisplayList) {
      throw new Error('FigraView: no rendered diagram to export');
    }
    return displayListToSvg(this.lastDisplayList, {
      ...options,
      labels: options?.labels ?? this._labels,
    });
  }

  exportPng(options?: ExportPngOptions): Promise<Blob> {
    if (!this.lastDisplayList) {
      throw new Error('FigraView: no rendered diagram to export');
    }
    return exportViewToPngBlob(this.canvas, this.lastDisplayList, {
      ...options,
      labels: options?.labels ?? this._labels,
    });
  }

  dispose(): void {
    if (this.hudTimer !== 0) {
      window.clearTimeout(this.hudTimer);
      this.hudTimer = 0;
    }
    if (this.rafPending !== 0) {
      window.cancelAnimationFrame(this.rafPending);
      this.rafPending = 0;
    }
    this.session?.dispose();
    this.session = null;
    this.lastDisplayList = null;
    this.sentMetricKeys.clear();
    for (const list of this.labelPool.values()) {
      for (const el of list) el.remove();
    }
    this.labelPool.clear();
  }

  private paintDisplayList(dl: DisplayList): void {
    this.lastDisplayList = dl;
    const bgRgb = parseHexRgbTuple(resolveColor(dl.background, dl.theme));
    if (bgRgb) {
      this.root.style.setProperty('--figra-halo-rgb', bgRgb);
    } else {
      this.root.style.removeProperty('--figra-halo-rgb');
    }
    const dpr = Math.max(window.devicePixelRatio || 1, 1);
    const w = dl.width;
    const h = dl.height;

    this.root.style.width = `${w}px`;
    this.root.style.height = `${h}px`;

    const targetPxW = Math.round(w * dpr);
    const targetPxH = Math.round(h * dpr);
    if (this.canvas.width !== targetPxW || this.canvas.height !== targetPxH) {
      this.canvas.width = targetPxW;
      this.canvas.height = targetPxH;
    }
    this.canvas.style.width = `${w}px`;
    this.canvas.style.height = `${h}px`;

    const ctx = this.canvas.getContext('2d');
    if (ctx) {
      ctx.save();
      ctx.scale(dpr, dpr);
      if (this._transparent) {
        ctx.clearRect(0, 0, w, h);
      } else {
        ctx.fillStyle = resolveColor(dl.background, dl.theme);
        ctx.fillRect(0, 0, w, h);
      }

      for (const item of dl.items) {
        if (item.kind === 'math_label') continue;
        if (
          (item.kind === 'path' || item.kind === 'arrow_head') &&
          item.label_bound &&
          (this._labels === 'none' || (this._labels === 'axes' && item.source !== null))
        ) {
          continue;
        }
        this.paintCanvasItem(ctx, item, dl);
      }
      ctx.restore();
    }

    // Reuse existing KaTeX DOM nodes and move via GPU-composited translate3d
    const nextPool = new Map<string, HTMLDivElement[]>();
    const newFragment = document.createDocumentFragment();

    for (const item of dl.items) {
      if (item.kind !== 'math_label') continue;
      if (
        this._labels === 'none' ||
        (this._labels === 'axes' && item.source !== null)
      ) {
        continue;
      }
      const key = labelKey(item.latex, item.font_size);
      const bucket = this.labelPool.get(key);
      let el = bucket?.pop();
      if (!el) {
        el = document.createElement('div');
        el.className = 'figra-label';
        el.style.position = 'absolute';
        el.style.left = '0px';
        el.style.top = '0px';
        el.style.willChange = 'transform';
        el.style.fontSize = `${item.font_size}px`;
        el.style.lineHeight = '1';
        el.style.whiteSpace = 'nowrap';
        el.dataset.latex = item.latex;
        el.innerHTML = katex.renderToString(item.latex, {
          throwOnError: false,
          displayMode: false,
          output: 'html',
        });
        newFragment.appendChild(el);
      }

      const nextTransform = `translate3d(${item.box_rect.x}px, ${item.box_rect.y}px, 0)`;
      if (el.style.transform !== nextTransform) {
        el.style.transform = nextTransform;
      }
      const nextColor = resolveColor(item.color, dl.theme);
      if (el.style.color !== nextColor) {
        el.style.color = nextColor;
      }
      if (item.source) {
        if (el.dataset.source !== item.source) el.dataset.source = item.source;
      } else if ('source' in el.dataset) {
        delete el.dataset.source;
      }
      if (item.source && this._labelDraggable) {
        el.style.pointerEvents = 'auto';
        el.style.cursor = 'grab';
        el.title = '点选编辑 · 拖拽移动';
        el.classList.add('figra-label-draggable');
        this.labelMeta.set(el, {
          nodeId: item.source,
          anchorX: item.anchor.x,
          anchorY: item.anchor.y,
          boxX: item.box_rect.x,
          boxY: item.box_rect.y,
          boxW: item.box_rect.width,
          boxH: item.box_rect.height,
        });
      } else {
        el.style.pointerEvents = 'none';
        el.style.cursor = '';
        el.removeAttribute('title');
        el.classList.remove('figra-label-draggable');
        this.labelMeta.delete(el);
      }
      el.classList.toggle('figra-label-selected', Boolean(item.source && item.source === this.selectedNodeId));

      let dest = nextPool.get(key);
      if (!dest) {
        dest = [];
        nextPool.set(key, dest);
      }
      dest.push(el);
    }

    for (const leftover of this.labelPool.values()) {
      for (const el of leftover) {
        el.remove();
      }
    }
    if (newFragment.childNodes.length > 0) {
      this.overlay.appendChild(newFragment);
    }
    this.labelPool = nextPool;
  }

  private paintCanvasItem(
    ctx: CanvasRenderingContext2D,
    item: Exclude<DisplayItem, { kind: 'math_label' }>,
    dl: DisplayList,
  ): void {
    ctx.save();
    const shouldClip =
      (item.kind === 'path' || item.kind === 'fill') && item.clipped && dl.plot_clip_rect;
    if (shouldClip && dl.plot_clip_rect) {
      const r = dl.plot_clip_rect;
      ctx.beginPath();
      ctx.rect(r.x, r.y, r.width, r.height);
      ctx.clip();
    }

    switch (item.kind) {
      case 'fill': {
        const fillColor = resolveColor(item.fill.color, dl.theme);
        const pat = item.fill.pattern;
        if (!pat || pat === 'solid') {
          traceCommands(ctx, item.commands);
          ctx.globalAlpha = item.fill.opacity;
          ctx.fillStyle = fillColor;
          ctx.fill('evenodd');
        } else {
          if ((item.fill.background_opacity ?? 0) > 0) {
            traceCommands(ctx, item.commands);
            ctx.globalAlpha = item.fill.background_opacity!;
            ctx.fillStyle = fillColor;
            ctx.fill('evenodd');
          }
          traceCommands(ctx, item.commands);
          ctx.clip('evenodd');
          const rawBox = computeCommandsBounds(item.commands);
          const visRect =
            item.clipped && dl.plot_clip_rect
              ? dl.plot_clip_rect
              : { x: 0, y: 0, width: dl.width, height: dl.height };
          const bbox = rawBox ? intersectBounds(rawBox, visRect) : null;
          if (bbox) {
            ctx.globalAlpha = item.fill.opacity;
            if ('dots' in pat) {
              const sp = Math.max(pat.dots.spacing_px, 2);
              const r = Math.max(pat.dots.radius_px, 0.5);
              ctx.fillStyle = fillColor;
              ctx.beginPath();
              const x0 = Math.floor(bbox.minX / sp) * sp;
              const y0 = Math.floor(bbox.minY / sp) * sp;
              for (let x = x0; x <= bbox.maxX + sp; x += sp) {
                for (let y = y0; y <= bbox.maxY + sp; y += sp) {
                  ctx.moveTo(x + r, y);
                  ctx.arc(x, y, r, 0, Math.PI * 2);
                }
              }
              ctx.fill();
            } else {
              const spec = 'hatch' in pat ? pat.hatch : pat.crosshatch;
              const passes = 'crosshatch' in pat ? 2 : 1;
              const spacing = Math.max(spec.spacing_px, 2);
              const baseAngle = (-spec.angle_deg * Math.PI) / 180;
              ctx.strokeStyle = fillColor;
              ctx.lineWidth = spec.stroke_width;
              ctx.lineCap = 'butt';
              ctx.setLineDash([]);
              const corners: [number, number][] = [
                [bbox.minX, bbox.minY],
                [bbox.maxX, bbox.minY],
                [bbox.maxX, bbox.maxY],
                [bbox.minX, bbox.maxY],
              ];
              for (let p = 0; p < passes; p += 1) {
                const ang = baseAngle + p * (Math.PI / 2);
                const ux = Math.cos(ang);
                const uy = Math.sin(ang);
                const nx = -uy;
                const ny = ux;
                let uMin = Infinity;
                let uMax = -Infinity;
                let tMin = Infinity;
                let tMax = -Infinity;
                for (const [cx, cy] of corners) {
                  const u = cx * ux + cy * uy;
                  const t = cx * nx + cy * ny;
                  if (u < uMin) uMin = u;
                  if (u > uMax) uMax = u;
                  if (t < tMin) tMin = t;
                  if (t > tMax) tMax = t;
                }
                const tStart = Math.floor(tMin / spacing) * spacing;
                ctx.beginPath();
                for (let t = tStart; t <= tMax + spacing; t += spacing) {
                  ctx.moveTo(nx * t + ux * uMin, ny * t + uy * uMin);
                  ctx.lineTo(nx * t + ux * uMax, ny * t + uy * uMax);
                }
                ctx.stroke();
              }
            }
          }
        }
        break;
      }
      case 'path': {
        traceCommands(ctx, item.commands);
        ctx.globalAlpha = item.stroke.opacity;
        ctx.strokeStyle = resolveColor(item.stroke.color, dl.theme);
        ctx.lineWidth = item.stroke.width;
        ctx.lineCap = 'round';
        ctx.lineJoin = 'round';
        ctx.setLineDash(resolveDash(item.stroke.dash));
        ctx.stroke();
        break;
      }
      case 'point_marker': {
        if (item.shape === 'none') break;
        const isInteractive =
          this._interactive && item.source !== null && this.interactiveNodeIds.has(item.source);
        const isHovered = isInteractive && item.source === this.hoveredNodeId;
        if (isInteractive) {
          ctx.beginPath();
          ctx.arc(
            item.center.x,
            item.center.y,
            item.radius_px + (isHovered ? 6 : 4),
            0,
            Math.PI * 2,
          );
          ctx.fillStyle = resolveColor('accent', dl.theme);
          ctx.globalAlpha = isHovered ? 0.28 : 0.14;
          ctx.fill();
          ctx.globalAlpha = 1;
        }
        ctx.beginPath();
        ctx.arc(item.center.x, item.center.y, item.radius_px, 0, Math.PI * 2);
        if (item.shape === 'solid') {
          ctx.fillStyle = resolveColor(item.fill, dl.theme);
          ctx.fill();
        } else if (this._transparent) {
          ctx.save();
          ctx.globalCompositeOperation = 'destination-out';
          ctx.fill();
          ctx.restore();
        } else {
          ctx.fillStyle = resolveColor(dl.background, dl.theme);
          ctx.fill();
        }
        if (item.stroke) {
          ctx.globalAlpha = item.stroke.opacity;
          ctx.strokeStyle = resolveColor(item.stroke.color, dl.theme);
          ctx.lineWidth = item.stroke.width;
          ctx.stroke();
        } else if (item.shape === 'hollow') {
          ctx.strokeStyle = resolveColor(item.fill, dl.theme);
          ctx.lineWidth = 1.8;
          ctx.stroke();
        }
        break;
      }
      case 'arrow_head': {
        const [ux, uy] = item.dir;
        const px = -uy;
        const py = ux;
        const len = item.size_px * 1.15;
        const halfW = item.size_px * 0.42;
        const bx = item.tip.x - ux * len;
        const by = item.tip.y - uy * len;
        const nx = item.tip.x - ux * (len * 0.76);
        const ny = item.tip.y - uy * (len * 0.76);
        ctx.beginPath();
        ctx.moveTo(item.tip.x, item.tip.y);
        ctx.lineTo(bx + px * halfW, by + py * halfW);
        ctx.lineTo(nx, ny);
        ctx.lineTo(bx - px * halfW, by - py * halfW);
        ctx.closePath();
        ctx.globalAlpha = item.opacity ?? 1;
        ctx.fillStyle = resolveColor(item.color, dl.theme);
        ctx.fill();
        break;
      }
    }

    ctx.restore();
  }
}

function traceCommands(ctx: CanvasRenderingContext2D, commands: PathCommand[]): void {
  ctx.beginPath();
  for (const cmd of commands) {
    switch (cmd.op) {
      case 'move_to':
        ctx.moveTo(cmd.x, cmd.y);
        break;
      case 'line_to':
        ctx.lineTo(cmd.x, cmd.y);
        break;
      case 'quad_to':
        ctx.quadraticCurveTo(cmd.cx, cmd.cy, cmd.x, cmd.y);
        break;
      case 'cubic_to':
        ctx.bezierCurveTo(cmd.c1x, cmd.c1y, cmd.c2x, cmd.c2y, cmd.x, cmd.y);
        break;
      case 'close':
        ctx.closePath();
        break;
    }
  }
}

function resolveDash(dash: DashPattern): number[] {
  if (dash === 'solid') return [];
  if (dash === 'dashed') return [6, 4];
  if (dash === 'dotted') return [2, 3.5];
  if (typeof dash === 'object' && 'custom' in dash) return dash.custom;
  return [];
}

function computeCommandsBounds(
  commands: PathCommand[],
): { minX: number; maxX: number; minY: number; maxY: number } | null {
  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  let found = false;
  const push = (x: number, y: number): void => {
    found = true;
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  };
  for (const cmd of commands) {
    if (cmd.op === 'move_to' || cmd.op === 'line_to') {
      push(cmd.x, cmd.y);
    } else if (cmd.op === 'quad_to') {
      push(cmd.cx, cmd.cy);
      push(cmd.x, cmd.y);
    } else if (cmd.op === 'cubic_to') {
      push(cmd.c1x, cmd.c1y);
      push(cmd.c2x, cmd.c2y);
      push(cmd.x, cmd.y);
    }
  }
  return found ? { minX, maxX, minY, maxY } : null;
}

function intersectBounds(
  a: { minX: number; maxX: number; minY: number; maxY: number },
  clip: { x: number; y: number; width: number; height: number },
): { minX: number; maxX: number; minY: number; maxY: number } | null {
  const minX = Math.max(a.minX, clip.x);
  const maxX = Math.min(a.maxX, clip.x + clip.width);
  const minY = Math.max(a.minY, clip.y);
  const maxY = Math.min(a.maxY, clip.y + clip.height);
  return minX < maxX && minY < maxY ? { minX, maxX, minY, maxY } : null;
}
