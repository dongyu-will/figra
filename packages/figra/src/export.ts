import katex from 'katex';
import { paintDisplayListGeometry } from './canvas-renderer.js';
import { resolveColor } from './palette.js';
import type {
  DisplayItem,
  DisplayList,
  ExportPngOptions,
  ExportStoryboardSvgOptions,
  ExportSvgOptions,
  LabelVisibility,
  StoryboardFrameInput,
} from './types.js';
import { type FigraWasm, getLoadedFigraWasm } from './wasm.js';

function shouldRenderLabel(
  source: string | null,
  labels: LabelVisibility = 'all',
): boolean {
  if (labels === 'none') return false;
  if (labels === 'axes') return source === null;
  return true;
}

function escapeXml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function fmtNum(n: number): string {
  if (!Number.isFinite(n)) return '0';
  const rounded = Math.round(n * 1000) / 1000;
  return Object.is(rounded, -0) ? '0' : String(rounded);
}

function renderForeignObjectLabel(
  item: Extract<DisplayItem, { kind: 'math_label' }>,
  dl: DisplayList,
  hasBackground: boolean,
): string {
  const color = resolveColor(item.color, dl.theme);
  const bg = resolveColor(dl.background, dl.theme);
  const labelOpacity = item.opacity ?? 1;
  const hasOpacity = Math.abs(labelOpacity - 1) > 1e-6;
  const padX = 6;
  const padY = 6;
  const w = Math.max(16, Math.ceil(item.box_rect.width + padX * 2));
  const h = Math.max(16, Math.ceil(item.box_rect.height + padY * 2));
  const mathHtml = katex.renderToString(item.latex, {
    throwOnError: false,
    displayMode: false,
    output: 'mathml',
  });
  const escBg = escapeXml(bg);
  const haloShadow = hasBackground
    ? `0 0 3px ${escBg}, 0 0 3px ${escBg}, 1px 0 1px ${escBg}, -1px 0 1px ${escBg}, 0 1px 1px ${escBg}, 0 -1px 1px ${escBg}`
    : `0 0 2.5px ${escBg}, 0 0 2.5px ${escBg}`;
  const opCss = hasOpacity ? `opacity:${fmtNum(labelOpacity)};` : '';
  return (
    `<foreignObject x="${fmtNum(item.box_rect.x - 2)}" y="${fmtNum(item.box_rect.y - 2)}" ` +
    `width="${fmtNum(w)}" height="${fmtNum(h)}">` +
    `<div xmlns="http://www.w3.org/1999/xhtml" style="display:inline-block;padding:2px;color:${escapeXml(color)};text-shadow:${haloShadow};font-size:${fmtNum(item.font_size)}px;line-height:1;white-space:nowrap;${opCss}font-family:KaTeX_Main,Times New Roman,serif;">` +
    mathHtml +
    `</div></foreignObject>`
  );
}

function buildForeignObjectLabelOverrides(
  dl: DisplayList,
  labels: LabelVisibility,
  hasBackground: boolean,
): Record<number, string> | undefined {
  const overrides: Record<number, string> = {};
  let count = 0;
  for (let idx = 0; idx < dl.items.length; idx += 1) {
    const item = dl.items[idx];
    if (item.kind === 'math_label' && shouldRenderLabel(item.source, labels)) {
      overrides[idx] = renderForeignObjectLabel(item, dl, hasBackground);
      count += 1;
    }
  }
  return count > 0 ? overrides : undefined;
}

function requireSvgWasm(explicit?: FigraWasm): FigraWasm {
  const wasm = explicit ?? getLoadedFigraWasm();
  if (!wasm) {
    throw new Error(
      'Figra WASM runtime is not loaded yet; call `await FigraWasm.load()` before exporting SVG',
    );
  }
  return wasm;
}

export function resolveStoryboardColumns(frameCount: number, explicit?: number | null): number {
  if (frameCount <= 0) return 1;
  if (typeof explicit === 'number' && Number.isFinite(explicit) && explicit >= 1) {
    return Math.min(Math.max(1, Math.trunc(explicit)), 6, frameCount);
  }
  if (frameCount === 1) return 1;
  if (frameCount === 2) return 2;
  if (frameCount === 3) return 3;
  if (frameCount === 4) return 2;
  return 3;
}

export function displayListToSvg(dl: DisplayList, options?: ExportSvgOptions): string {
  const labelMode = options?.labelMode ?? 'foreignObject';
  const labels = options?.labels ?? 'all';
  const hasBackground = options?.background ?? true;
  const labelOverrides =
    labelMode === 'foreignObject'
      ? buildForeignObjectLabelOverrides(dl, labels, hasBackground)
      : undefined;

  const session = options?.session;
  if (
    session &&
    typeof session.supportsDirectSvgExport === 'function' &&
    session.supportsDirectSvgExport() &&
    (!options?.wasm ||
      (typeof session._belongsTo === 'function' && session._belongsTo(options.wasm)))
  ) {
    return session.exportSvg({
      title: options?.title,
      background: hasBackground,
      labels,
      raw_latex: false,
      id_prefix: 'figra',
      label_overrides: labelOverrides,
    });
  }

  const wasm = requireSvgWasm(options?.wasm);
  return wasm.renderDisplayListSvg({
    display_list: dl,
    title: options?.title,
    background: hasBackground,
    labels,
    raw_latex: false,
    id_prefix: 'figra',
    label_overrides: labelOverrides,
  });
}

export function storyboardFramesToSvg(
  frames: StoryboardFrameInput[],
  options?: ExportStoryboardSvgOptions,
): string {
  if (frames.length === 0) {
    const title = options?.title ? `<title>${escapeXml(options.title)}</title>` : '';
    return `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="120" viewBox="0 0 320 120">${title}</svg>`;
  }

  const sessionWasm = frames.find(
    (frame) => frame.session && typeof frame.session._getWasm === 'function',
  )?.session?._getWasm();
  const wasm = requireSvgWasm(options?.wasm ?? sessionWasm);
  const labelMode = options?.labelMode ?? 'foreignObject';
  const labels = options?.labels ?? 'all';
  const hasBackground = options?.background ?? true;
  const columns = resolveStoryboardColumns(frames.length, options?.columns);

  return wasm.renderStoryboardSvg({
    frames: frames.map((frame) => ({
      step: frame.step,
      title: frame.title,
      display_list: frame.displayList,
      session: frame.session,
      label_overrides:
        labelMode === 'foreignObject'
          ? buildForeignObjectLabelOverrides(frame.displayList, labels, hasBackground)
          : undefined,
    })),
    columns,
    gap_px: options?.gapPx,
    outer_padding_px: options?.outerPaddingPx,
    header_height_px: options?.headerHeightPx,
    panel_radius_px: options?.panelRadiusPx,
    show_step_badges: options?.showStepBadges ?? true,
    title: options?.title,
    background: hasBackground,
    labels,
    raw_latex: labelMode === 'foreignObject',
    id_prefix: 'figra-sb',
  });
}

function drawFallbackCanvasLabels(
  ctx: CanvasRenderingContext2D,
  dl: DisplayList,
  labels: LabelVisibility = 'all',
  explicitWasm?: FigraWasm,
): void {
  const wasm = explicitWasm ?? getLoadedFigraWasm();
  const bg = resolveColor(dl.background, dl.theme);
  for (const item of dl.items) {
    if (item.kind !== 'math_label' || !shouldRenderLabel(item.source, labels)) continue;
    const text = wasm ? wasm.latexToUnicode(item.latex) : item.latex;
    ctx.save();
    ctx.globalAlpha = item.opacity ?? 1;
    ctx.font = `${item.font_size}px "Times New Roman", serif`;
    ctx.textBaseline = 'alphabetic';
    ctx.strokeStyle = bg;
    ctx.lineWidth = 3.2;
    ctx.lineJoin = 'round';
    ctx.strokeText(text, item.box_rect.x, item.baseline_y);
    ctx.fillStyle = resolveColor(item.color, dl.theme);
    ctx.fillText(text, item.box_rect.x, item.baseline_y);
    ctx.restore();
  }
}

function buildLabelsOnlySvg(
  dl: DisplayList,
  labels: LabelVisibility = 'all',
  hasBackground = true,
): string {
  const rendered = dl.items
    .filter(
      (it): it is Extract<DisplayItem, { kind: 'math_label' }> =>
        it.kind === 'math_label' && shouldRenderLabel(it.source, labels),
    )
    .map((it) => renderForeignObjectLabel(it, dl, hasBackground))
    .join('');
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="${fmtNum(dl.width)}" height="${fmtNum(dl.height)}" ` +
    `viewBox="0 0 ${fmtNum(dl.width)} ${fmtNum(dl.height)}">${rendered}</svg>`
  );
}

async function loadSvgDataImage(svg: string): Promise<HTMLImageElement> {
  const dataUrl = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  const img = new Image();
  img.src = dataUrl;
  if (typeof img.decode === 'function') {
    await img.decode();
    return img;
  }
  await new Promise<void>((resolve, reject) => {
    img.onload = () => resolve();
    img.onerror = () => reject(new Error('Failed to decode label SVG'));
  });
  return img;
}

const MAX_PNG_SCALE = 4;
const MAX_PNG_EDGE_PX = 8192;
const MAX_PNG_PIXELS = 67_108_864;

export async function exportViewToPngBlob(
  _canvas: HTMLCanvasElement,
  dl: DisplayList,
  options?: ExportPngOptions,
): Promise<Blob> {
  if (!Number.isFinite(dl.width) || !Number.isFinite(dl.height) || dl.width <= 0 || dl.height <= 0) {
    throw new Error('DisplayList dimensions must be positive and finite for PNG export');
  }
  const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
  const requestedScale = options?.scale ?? Math.max(dpr, 2);
  let scale = Math.min(
    Math.max(Number.isFinite(requestedScale) ? requestedScale : 2, 1),
    MAX_PNG_SCALE,
  );
  scale = Math.min(scale, MAX_PNG_EDGE_PX / dl.width, MAX_PNG_EDGE_PX / dl.height);
  scale = Math.min(scale, Math.sqrt(MAX_PNG_PIXELS / (dl.width * dl.height)));
  if (!Number.isFinite(scale) || scale <= 0) {
    throw new Error('DisplayList dimensions exceed maximum PNG export budget');
  }
  const labels = options?.labels ?? 'all';
  const hasBackground = options?.background ?? true;

  const paintBase = (targetCtx: CanvasRenderingContext2D): void => {
    if (hasBackground) {
      targetCtx.fillStyle = resolveColor(dl.background, dl.theme);
      targetCtx.fillRect(0, 0, dl.width, dl.height);
    }
    paintDisplayListGeometry(targetCtx, dl, {
      transparent: !hasBackground,
      labels,
    });
  };

  const out = document.createElement('canvas');
  out.width = Math.min(MAX_PNG_EDGE_PX, Math.max(1, Math.round(dl.width * scale)));
  out.height = Math.min(MAX_PNG_EDGE_PX, Math.max(1, Math.round(dl.height * scale)));
  const ctx = out.getContext('2d');
  if (!ctx) {
    throw new Error('Failed to acquire 2D canvas context for PNG export');
  }

  ctx.save();
  ctx.scale(scale, scale);
  paintBase(ctx);

  const hasLabels = dl.items.some(
    (it) => it.kind === 'math_label' && shouldRenderLabel(it.source, labels),
  );
  if (hasLabels) {
    try {
      const labelImg = await loadSvgDataImage(buildLabelsOnlySvg(dl, labels, hasBackground));
      ctx.drawImage(labelImg, 0, 0, dl.width, dl.height);
    } catch {
      drawFallbackCanvasLabels(ctx, dl, labels, options?.wasm);
    }
  }
  ctx.restore();

  const exportBlob = (target: HTMLCanvasElement): Promise<Blob> =>
    new Promise((resolve, reject) => {
      target.toBlob((blob) => {
        if (blob) resolve(blob);
        else reject(new Error('Failed to encode PNG blob'));
      }, 'image/png');
    });

  try {
    return await exportBlob(out);
  } catch {
    // Re-render onto a fresh canvas with pure fillText labels if SVG foreignObject tainted canvas
    const fallback = document.createElement('canvas');
    fallback.width = out.width;
    fallback.height = out.height;
    const fctx = fallback.getContext('2d');
    if (!fctx) {
      throw new Error('Failed to acquire 2D canvas context for PNG fallback');
    }
    fctx.scale(scale, scale);
    paintBase(fctx);
    drawFallbackCanvasLabels(fctx, dl, labels, options?.wasm);
    return exportBlob(fallback);
  }
}

export function triggerBlobDownload(blob: Blob, filename: string): void {
  if (typeof document === 'undefined' || typeof URL === 'undefined') return;
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function triggerSvgDownload(svg: string, filename: string): void {
  if (typeof Blob === 'undefined') return;
  const blob = new Blob([svg], { type: 'image/svg+xml;charset=utf-8' });
  triggerBlobDownload(blob, filename);
}
