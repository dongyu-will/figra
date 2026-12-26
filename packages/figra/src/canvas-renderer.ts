import { resolveColor } from './palette.js';
import type {
  DashPattern,
  DisplayItem,
  DisplayList,
  LabelVisibility,
  PathCommand,
  ThemeMode,
} from './types.js';

export interface PaintGeometryOptions {
  transparent?: boolean;
  labels?: LabelVisibility;
  interactive?: boolean;
  interactiveNodeIds?: ReadonlySet<string>;
  hoveredNodeId?: string | null;
}

type MathLabelItem = Extract<DisplayItem, { kind: 'math_label' }>;

export function shouldRenderLabel(
  source: string | null,
  labels: LabelVisibility = 'all',
): boolean {
  if (labels === 'none') return false;
  if (labels === 'axes') return source === null;
  return true;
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

export function applyDisplayListHalo(
  element: HTMLElement,
  dl: Pick<DisplayList, 'background' | 'theme'>,
): void {
  const bgRgb = parseHexRgbTuple(resolveColor(dl.background, dl.theme));
  if (bgRgb) {
    element.style.setProperty('--figra-halo-rgb', bgRgb);
  } else {
    element.style.removeProperty('--figra-halo-rgb');
  }
}

export function paintDisplayListCanvas(
  canvas: HTMLCanvasElement,
  dl: DisplayList,
  options: PaintGeometryOptions & { dpr?: number } = {},
): void {
  const dpr = Math.max(
    options.dpr ?? (typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1),
    1,
  );
  const w = dl.width;
  const h = dl.height;
  const targetPxW = Math.round(w * dpr);
  const targetPxH = Math.round(h * dpr);
  if (canvas.width !== targetPxW || canvas.height !== targetPxH) {
    canvas.width = targetPxW;
    canvas.height = targetPxH;
  }
  canvas.style.width = `${w}px`;
  canvas.style.height = `${h}px`;

  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  ctx.save();
  ctx.scale(dpr, dpr);
  if (options.transparent) {
    ctx.clearRect(0, 0, w, h);
  } else {
    ctx.fillStyle = resolveColor(dl.background, dl.theme);
    ctx.fillRect(0, 0, w, h);
  }

  paintDisplayListGeometry(ctx, dl, options);
  ctx.restore();
}

export function createMathLabelElement(item: MathLabelItem, html: string): HTMLDivElement {
  const el = document.createElement('div');
  el.className = 'figra-label';
  el.style.position = 'absolute';
  el.style.left = '0px';
  el.style.top = '0px';
  el.style.willChange = 'transform';
  el.style.fontSize = `${item.font_size}px`;
  el.style.lineHeight = '1';
  el.style.whiteSpace = 'nowrap';
  el.dataset.latex = item.latex;
  el.innerHTML = html;
  return el;
}

export function styleMathLabelElement(
  el: HTMLDivElement,
  item: MathLabelItem,
  theme: ThemeMode,
): void {
  const nextTransform = `translate3d(${item.box_rect.x}px, ${item.box_rect.y}px, 0)`;
  if (el.style.transform !== nextTransform) {
    el.style.transform = nextTransform;
  }
  const nextColor = resolveColor(item.color, theme);
  if (el.style.color !== nextColor) {
    el.style.color = nextColor;
  }
  const nextOpacity = String(item.opacity ?? 1);
  if (el.style.opacity !== nextOpacity) {
    el.style.opacity = nextOpacity;
  }
}

export function paintDisplayListGeometry(
  ctx: CanvasRenderingContext2D,
  dl: DisplayList,
  options: PaintGeometryOptions = {},
): void {
  const labels = options.labels ?? 'all';
  for (const item of dl.items) {
    if (item.kind === 'math_label') continue;
    if (
      (item.kind === 'path' || item.kind === 'arrow_head') &&
      item.label_bound &&
      !shouldRenderLabel(item.source, labels)
    ) {
      continue;
    }
    paintCanvasItem(ctx, item, dl, options);
  }
}

function paintCanvasItem(
  ctx: CanvasRenderingContext2D,
  item: Exclude<DisplayItem, { kind: 'math_label' }>,
  dl: DisplayList,
  options: PaintGeometryOptions,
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
            const x0 = Math.floor(bbox.minX / sp) * sp - sp * 0.5;
            const y0 = Math.floor(bbox.minY / sp) * sp - sp * 0.5;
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
            ctx.lineWidth = Math.max(spec.stroke_width, 0.5);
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
              const tStart = Math.floor(tMin / spacing) * spacing - spacing * 0.5;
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
        Boolean(options.interactive) &&
        item.source !== null &&
        Boolean(options.interactiveNodeIds?.has(item.source));
      const isHovered = isInteractive && item.source === options.hoveredNodeId;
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
      const markerOpacity = item.opacity ?? 1;
      const r = item.radius_px;
      const cx = item.center.x;
      const cy = item.center.y;
      const symColor = resolveColor(item.stroke ? item.stroke.color : item.fill, dl.theme);
      const fillHollowBg = () => {
        if (options.transparent) {
          ctx.save();
          ctx.globalAlpha = 1;
          ctx.globalCompositeOperation = 'destination-out';
          ctx.fill();
          ctx.restore();
        } else {
          ctx.globalAlpha = 1;
          ctx.fillStyle = resolveColor(dl.background, dl.theme);
          ctx.fill();
        }
      };
      const strokeOutline = () => {
        if (item.stroke) {
          ctx.globalAlpha = item.stroke.opacity * markerOpacity;
          ctx.strokeStyle = resolveColor(item.stroke.color, dl.theme);
          ctx.lineWidth = item.stroke.width;
          ctx.stroke();
          ctx.globalAlpha = 1;
        } else if (item.shape === 'hollow') {
          ctx.globalAlpha = markerOpacity;
          ctx.strokeStyle = resolveColor(item.fill, dl.theme);
          ctx.lineWidth = 1.8;
          ctx.stroke();
          ctx.globalAlpha = 1;
        }
      };

      if (item.shape === 'solid') {
        ctx.beginPath();
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
        ctx.globalAlpha = markerOpacity;
        ctx.fillStyle = resolveColor(item.fill, dl.theme);
        ctx.fill();
        ctx.globalAlpha = 1;
        strokeOutline();
      } else if (item.shape === 'hollow') {
        ctx.beginPath();
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
        fillHollowBg();
        strokeOutline();
      } else if (item.shape === 'square') {
        const half = r * 0.88;
        ctx.beginPath();
        ctx.rect(cx - half, cy - half, half * 2, half * 2);
        ctx.globalAlpha = markerOpacity;
        ctx.fillStyle = resolveColor(item.fill, dl.theme);
        ctx.fill();
        ctx.globalAlpha = 1;
        strokeOutline();
      } else if (item.shape === 'cross') {
        const d = r * 0.85;
        ctx.beginPath();
        ctx.moveTo(cx - d, cy - d);
        ctx.lineTo(cx + d, cy + d);
        ctx.moveTo(cx - d, cy + d);
        ctx.lineTo(cx + d, cy - d);
        ctx.globalAlpha = markerOpacity;
        ctx.strokeStyle = symColor;
        ctx.lineWidth = Math.max(1.6, Math.min(2.6, r * 0.42));
        ctx.lineCap = 'round';
        ctx.stroke();
        ctx.globalAlpha = 1;
        ctx.lineCap = 'butt';
      } else if (item.shape === 'plus') {
        ctx.beginPath();
        ctx.moveTo(cx - r, cy);
        ctx.lineTo(cx + r, cy);
        ctx.moveTo(cx, cy - r);
        ctx.lineTo(cx, cy + r);
        ctx.globalAlpha = markerOpacity;
        ctx.strokeStyle = symColor;
        ctx.lineWidth = Math.max(1.6, Math.min(2.6, r * 0.42));
        ctx.lineCap = 'round';
        ctx.stroke();
        ctx.globalAlpha = 1;
        ctx.lineCap = 'butt';
      } else if (item.shape === 'circle_cross') {
        ctx.beginPath();
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
        fillHollowBg();
        ctx.globalAlpha = markerOpacity;
        ctx.strokeStyle = symColor;
        ctx.lineWidth = 1.6;
        ctx.stroke();
        const d = r * 0.68;
        ctx.beginPath();
        ctx.moveTo(cx - d, cy - d);
        ctx.lineTo(cx + d, cy + d);
        ctx.moveTo(cx - d, cy + d);
        ctx.lineTo(cx + d, cy - d);
        ctx.lineWidth = 1.5;
        ctx.lineCap = 'round';
        ctx.stroke();
        ctx.globalAlpha = 1;
        ctx.lineCap = 'butt';
      } else if (item.shape === 'circle_dot') {
        ctx.beginPath();
        ctx.arc(cx, cy, r, 0, Math.PI * 2);
        fillHollowBg();
        ctx.globalAlpha = markerOpacity;
        ctx.strokeStyle = symColor;
        ctx.lineWidth = 1.6;
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(cx, cy, Math.max(1.4, r * 0.34), 0, Math.PI * 2);
        ctx.fillStyle = symColor;
        ctx.fill();
        ctx.globalAlpha = 1;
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
