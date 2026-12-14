import katex from 'katex';
import { paintDisplayListGeometry } from './canvas-renderer.js';
import { resolveColor } from './palette.js';
import type {
  DashPattern,
  DisplayItem,
  DisplayList,
  ExportPngOptions,
  ExportStoryboardSvgOptions,
  ExportSvgOptions,
  FillPattern,
  LabelVisibility,
  PathCommand,
  StoryboardFrameInput,
} from './types.js';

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

function commandsToSvgPath(commands: PathCommand[]): string {
  const parts: string[] = [];
  for (const cmd of commands) {
    switch (cmd.op) {
      case 'move_to':
        parts.push(`M ${fmtNum(cmd.x)} ${fmtNum(cmd.y)}`);
        break;
      case 'line_to':
        parts.push(`L ${fmtNum(cmd.x)} ${fmtNum(cmd.y)}`);
        break;
      case 'quad_to':
        parts.push(`Q ${fmtNum(cmd.cx)} ${fmtNum(cmd.cy)} ${fmtNum(cmd.x)} ${fmtNum(cmd.y)}`);
        break;
      case 'cubic_to':
        parts.push(
          `C ${fmtNum(cmd.c1x)} ${fmtNum(cmd.c1y)} ${fmtNum(cmd.c2x)} ${fmtNum(cmd.c2y)} ${fmtNum(cmd.x)} ${fmtNum(cmd.y)}`,
        );
        break;
      case 'close':
        parts.push('Z');
        break;
    }
  }
  return parts.join(' ');
}

function dashArrayAttr(dash: DashPattern): string {
  if (dash === 'solid') return '';
  if (dash === 'dashed') return ' stroke-dasharray="6 4"';
  if (dash === 'dotted') return ' stroke-dasharray="2 3.5"';
  if (typeof dash === 'object' && 'custom' in dash && dash.custom.length > 0) {
    return ` stroke-dasharray="${dash.custom.map(fmtNum).join(' ')}"`;
  }
  return '';
}

function latexToReadableUnicode(latex: string): string {
  let s = latex.trim();
  s = s.replace(/\\frac\s*\{([^{}]+)\}\s*\{([^{}]+)\}/g, '($1)/($2)');
  s = s.replace(/\\sqrt\s*\{([^{}]+)\}/g, '√($1)');
  s = s.replace(/\\vec\s*\{([^{}]+)\}/g, '$1⃗');
  const replacements: [RegExp, string][] = [
    [/\\alpha/g, 'α'],
    [/\\beta/g, 'β'],
    [/\\gamma/g, 'γ'],
    [/\\delta/g, 'δ'],
    [/\\epsilon|\\varepsilon/g, 'ε'],
    [/\\theta|\\vartheta/g, 'θ'],
    [/\\lambda/g, 'λ'],
    [/\\mu/g, 'μ'],
    [/\\pi/g, 'π'],
    [/\\sigma/g, 'σ'],
    [/\\varphi|\\phi/g, 'φ'],
    [/\\omega/g, 'ω'],
    [/\\Delta/g, 'Δ'],
    [/\\Gamma/g, 'Γ'],
    [/\\Omega/g, 'Ω'],
    [/\\infty/g, '∞'],
    [/\\le/g, '≤'],
    [/\\ge/g, '≥'],
    [/\\neq/g, '≠'],
    [/\\approx/g, '≈'],
    [/\\times/g, '×'],
    [/\\cdot/g, '·'],
    [/\\pm/g, '±'],
    [/\\to|\\rightarrow/g, '→'],
    [/\\circ/g, '°'],
    [/\\sin/g, 'sin'],
    [/\\cos/g, 'cos'],
    [/\\tan/g, 'tan'],
    [/\\arcsin/g, 'arcsin'],
    [/\\arccos/g, 'arccos'],
    [/\\arctan/g, 'arctan'],
    [/\\ln/g, 'ln'],
    [/\\log/g, 'log'],
    [/\\exp/g, 'exp'],
    [/\\mathrm\s*\{([^{}]*)\}/g, '$1'],
    [/\\text\s*\{([^{}]*)\}/g, '$1'],
    [/\\left|\\right/g, ''],
  ];
  for (const [re, rep] of replacements) {
    s = s.replace(re, rep);
  }
  s = s.replace(/\\([a-zA-Z]+)/g, '$1').replace(/[{}]/g, '');
  return s.replace(/\s+/g, ' ').trim();
}

function buildPatternDef(
  id: string,
  pattern: Exclude<FillPattern, 'solid'>,
  color: string,
  opacity: number,
): string {
  if ('dots' in pattern) {
    const sp = Math.max(pattern.dots.spacing_px, 2);
    const r = Math.max(pattern.dots.radius_px, 0.5);
    const c = fmtNum(sp / 2);
    return (
      `<pattern id="${id}" width="${fmtNum(sp)}" height="${fmtNum(sp)}" patternUnits="userSpaceOnUse">` +
      `<circle cx="${c}" cy="${c}" r="${fmtNum(r)}" fill="${escapeXml(color)}" fill-opacity="${fmtNum(opacity)}" />` +
      `</pattern>`
    );
  }

  const spec = 'hatch' in pattern ? pattern.hatch : pattern.crosshatch;
  const sp = Math.max(spec.spacing_px, 2);
  const sw = Math.max(spec.stroke_width, 0.5);
  const half = fmtNum(sp / 2);
  const angle = -spec.angle_deg;
  const cross =
    'crosshatch' in pattern
      ? `<line x1="${half}" y1="0" x2="${half}" y2="${fmtNum(sp)}" stroke="${escapeXml(color)}" stroke-width="${fmtNum(sw)}" stroke-opacity="${fmtNum(opacity)}" />`
      : '';
  return (
    `<pattern id="${id}" width="${fmtNum(sp)}" height="${fmtNum(sp)}" patternUnits="userSpaceOnUse" patternTransform="rotate(${fmtNum(angle)})">` +
    `<line x1="0" y1="${half}" x2="${fmtNum(sp)}" y2="${half}" stroke="${escapeXml(color)}" stroke-width="${fmtNum(sw)}" stroke-opacity="${fmtNum(opacity)}" />` +
    cross +
    `</pattern>`
  );
}

function renderSvgLabel(
  item: Extract<DisplayItem, { kind: 'math_label' }>,
  dl: DisplayList,
  labelMode: 'foreignObject' | 'text',
  hasBackground: boolean,
): string {
  const color = resolveColor(item.color, dl.theme);
  const bg = resolveColor(dl.background, dl.theme);
  const haloOpacity = hasBackground ? '0.9' : '0.78';
  const labelOpacity = item.opacity ?? 1;
  const hasOpacity = Math.abs(labelOpacity - 1) > 1e-6;
  if (labelMode === 'text') {
    const txt = latexToReadableUnicode(item.latex);
    const opAttr = hasOpacity ? ` opacity="${fmtNum(labelOpacity)}"` : '';
    return (
      `<text x="${fmtNum(item.box_rect.x)}" y="${fmtNum(item.baseline_y)}" ` +
      `fill="${escapeXml(color)}" paint-order="stroke fill" stroke="${escapeXml(bg)}" ` +
      `stroke-width="3.2" stroke-linejoin="round" stroke-opacity="${haloOpacity}" ` +
      `font-size="${fmtNum(item.font_size)}" ` +
      `font-family="KaTeX_Main, 'Times New Roman', Georgia, serif"${opAttr} data-latex="${escapeXml(item.latex)}">${escapeXml(txt)}</text>`
    );
  }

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
  const haloShadow = `0 0 3px ${escBg}, 0 0 3px ${escBg}, 1px 0 1px ${escBg}, -1px 0 1px ${escBg}, 0 1px 1px ${escBg}, 0 -1px 1px ${escBg}`;
  const opCss = hasOpacity ? `opacity:${fmtNum(labelOpacity)};` : '';
  return (
    `<foreignObject x="${fmtNum(item.box_rect.x - 2)}" y="${fmtNum(item.box_rect.y - 2)}" ` +
    `width="${fmtNum(w)}" height="${fmtNum(h)}">` +
    `<div xmlns="http://www.w3.org/1999/xhtml" style="display:inline-block;padding:2px;color:${escapeXml(color)};text-shadow:${haloShadow};font-size:${fmtNum(item.font_size)}px;line-height:1;white-space:nowrap;${opCss}font-family:KaTeX_Main,Times New Roman,serif;">` +
    mathHtml +
    `</div></foreignObject>`
  );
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

function displayListToSvgParts(
  dl: DisplayList,
  options: ExportSvgOptions | undefined,
  idPrefix: string,
): { defs: string[]; body: string[] } {
  const labelMode = options?.labelMode ?? 'foreignObject';
  const labels = options?.labels ?? 'all';
  const hasBackground = options?.background ?? true;
  const defs: string[] = [];
  const clipId = `${idPrefix}-plot-clip`;
  if (dl.plot_clip_rect) {
    const r = dl.plot_clip_rect;
    defs.push(
      `<clipPath id="${clipId}"><rect x="${fmtNum(r.x)}" y="${fmtNum(r.y)}" width="${fmtNum(r.width)}" height="${fmtNum(r.height)}" /></clipPath>`,
    );
  }

  const patternIds = new Map<string, string>();
  let patSeq = 0;
  let holeSeq = 0;

  const body: string[] = [];
  if (hasBackground) {
    const bg = resolveColor(dl.background, dl.theme);
    body.push(
      `<rect x="0" y="0" width="${fmtNum(dl.width)}" height="${fmtNum(dl.height)}" fill="${escapeXml(bg)}" />`,
    );
  }

  for (const item of dl.items) {
    const clipAttr =
      (item.kind === 'path' || item.kind === 'fill') && item.clipped && dl.plot_clip_rect
        ? ` clip-path="url(#${clipId})"`
        : '';

    switch (item.kind) {
      case 'fill': {
        const d = commandsToSvgPath(item.commands);
        if (!d) break;
        const fillColor = resolveColor(item.fill.color, dl.theme);
        const pat = item.fill.pattern;
        if (!pat || pat === 'solid') {
          body.push(
            `<path d="${d}" fill="${escapeXml(fillColor)}" fill-opacity="${fmtNum(item.fill.opacity)}" fill-rule="evenodd"${clipAttr} />`,
          );
        } else {
          if ((item.fill.background_opacity ?? 0) > 0) {
            body.push(
              `<path d="${d}" fill="${escapeXml(fillColor)}" fill-opacity="${fmtNum(item.fill.background_opacity!)}" fill-rule="evenodd"${clipAttr} />`,
            );
          }
          const key = `${fillColor}|${fmtNum(item.fill.opacity)}|${JSON.stringify(pat)}`;
          let patId = patternIds.get(key);
          if (!patId) {
            patSeq += 1;
            patId = `${idPrefix}-pat-${patSeq}`;
            patternIds.set(key, patId);
            defs.push(buildPatternDef(patId, pat, fillColor, item.fill.opacity));
          }
          body.push(`<path d="${d}" fill="url(#${patId})" fill-rule="evenodd"${clipAttr} />`);
        }
        break;
      }
      case 'path': {
        if (item.label_bound && !shouldRenderLabel(item.source, labels)) break;
        const d = commandsToSvgPath(item.commands);
        if (!d) break;
        const color = resolveColor(item.stroke.color, dl.theme);
        body.push(
          `<path d="${d}" fill="none" stroke="${escapeXml(color)}" stroke-width="${fmtNum(item.stroke.width)}" stroke-opacity="${fmtNum(item.stroke.opacity)}" stroke-linecap="round" stroke-linejoin="round"${dashArrayAttr(item.stroke.dash)}${clipAttr} />`,
        );
        break;
      }
      case 'point_marker': {
        if (item.shape === 'none') break;
        const isHollowRing =
          item.shape === 'hollow' || item.shape === 'circle_cross' || item.shape === 'circle_dot';
        if (isHollowRing && !hasBackground && body.length > 0) {
          holeSeq += 1;
          const maskId = `${idPrefix}-hole-${holeSeq}`;
          defs.push(
            `<mask id="${maskId}" maskUnits="userSpaceOnUse" x="0" y="0" width="${fmtNum(dl.width)}" height="${fmtNum(dl.height)}">` +
              `<rect x="0" y="0" width="${fmtNum(dl.width)}" height="${fmtNum(dl.height)}" fill="white" />` +
              `<circle cx="${fmtNum(item.center.x)}" cy="${fmtNum(item.center.y)}" r="${fmtNum(item.radius_px)}" fill="black" />` +
              `</mask>`,
          );
          const prior = body.join('');
          body.length = 0;
          body.push(`<g mask="url(#${maskId})">${prior}</g>`);
        }
        const symColor = resolveColor(item.stroke ? item.stroke.color : item.fill, dl.theme);
        const bgFill = hasBackground ? resolveColor(dl.background, dl.theme) : 'none';
        const markerOpacity = item.opacity ?? 1;
        const hasOp = Math.abs(markerOpacity - 1) > 1e-6;
        const fillOpAttr = hasOp ? ` fill-opacity="${fmtNum(markerOpacity)}"` : '';
        const strokeOpAttr = hasOp ? ` stroke-opacity="${fmtNum(markerOpacity)}"` : '';
        let strokeAttr = '';
        if (item.stroke) {
          const sColor = resolveColor(item.stroke.color, dl.theme);
          const effOp = Math.max(0, Math.min(1, item.stroke.opacity * markerOpacity));
          strokeAttr = ` stroke="${escapeXml(sColor)}" stroke-width="${fmtNum(item.stroke.width)}" stroke-opacity="${fmtNum(effOp)}"`;
        } else if (isHollowRing) {
          strokeAttr = ` stroke="${escapeXml(resolveColor(item.fill, dl.theme))}" stroke-width="1.8"${strokeOpAttr}`;
        }
        const cx = item.center.x;
        const cy = item.center.y;
        const r = item.radius_px;
        if (item.shape === 'solid') {
          body.push(
            `<circle cx="${fmtNum(cx)}" cy="${fmtNum(cy)}" r="${fmtNum(r)}" fill="${escapeXml(resolveColor(item.fill, dl.theme))}"${fillOpAttr}${strokeAttr} />`,
          );
        } else if (item.shape === 'hollow') {
          body.push(
            `<circle cx="${fmtNum(cx)}" cy="${fmtNum(cy)}" r="${fmtNum(r)}" fill="${escapeXml(bgFill)}"${strokeAttr} />`,
          );
        } else if (item.shape === 'square') {
          const half = r * 0.88;
          body.push(
            `<rect x="${fmtNum(cx - half)}" y="${fmtNum(cy - half)}" width="${fmtNum(half * 2)}" height="${fmtNum(half * 2)}" fill="${escapeXml(resolveColor(item.fill, dl.theme))}"${fillOpAttr}${strokeAttr} />`,
          );
        } else if (item.shape === 'cross') {
          const d = r * 0.85;
          const sw = Math.max(1.6, Math.min(2.6, r * 0.42));
          body.push(
            `<path d="M ${fmtNum(cx - d)} ${fmtNum(cy - d)} L ${fmtNum(cx + d)} ${fmtNum(cy + d)} M ${fmtNum(cx - d)} ${fmtNum(cy + d)} L ${fmtNum(cx + d)} ${fmtNum(cy - d)}" fill="none" stroke="${escapeXml(symColor)}" stroke-width="${fmtNum(sw)}" stroke-linecap="round"${strokeOpAttr} />`,
          );
        } else if (item.shape === 'plus') {
          const sw = Math.max(1.6, Math.min(2.6, r * 0.42));
          body.push(
            `<path d="M ${fmtNum(cx - r)} ${fmtNum(cy)} L ${fmtNum(cx + r)} ${fmtNum(cy)} M ${fmtNum(cx)} ${fmtNum(cy - r)} L ${fmtNum(cx)} ${fmtNum(cy + r)}" fill="none" stroke="${escapeXml(symColor)}" stroke-width="${fmtNum(sw)}" stroke-linecap="round"${strokeOpAttr} />`,
          );
        } else if (item.shape === 'circle_cross') {
          const d = r * 0.68;
          body.push(
            `<circle cx="${fmtNum(cx)}" cy="${fmtNum(cy)}" r="${fmtNum(r)}" fill="${escapeXml(bgFill)}" stroke="${escapeXml(symColor)}" stroke-width="1.6"${strokeOpAttr} />` +
              `<path d="M ${fmtNum(cx - d)} ${fmtNum(cy - d)} L ${fmtNum(cx + d)} ${fmtNum(cy + d)} M ${fmtNum(cx - d)} ${fmtNum(cy + d)} L ${fmtNum(cx + d)} ${fmtNum(cy - d)}" fill="none" stroke="${escapeXml(symColor)}" stroke-width="1.5" stroke-linecap="round"${strokeOpAttr} />`,
          );
        } else if (item.shape === 'circle_dot') {
          const innerR = Math.max(1.4, r * 0.34);
          body.push(
            `<circle cx="${fmtNum(cx)}" cy="${fmtNum(cy)}" r="${fmtNum(r)}" fill="${escapeXml(bgFill)}" stroke="${escapeXml(symColor)}" stroke-width="1.6"${strokeOpAttr} />` +
              `<circle cx="${fmtNum(cx)}" cy="${fmtNum(cy)}" r="${fmtNum(innerR)}" fill="${escapeXml(symColor)}"${fillOpAttr} />`,
          );
        }
        break;
      }
      case 'arrow_head': {
        if (item.label_bound && !shouldRenderLabel(item.source, labels)) break;
        const [ux, uy] = item.dir;
        const px = -uy;
        const py = ux;
        const len = item.size_px * 1.15;
        const halfW = item.size_px * 0.42;
        const bx = item.tip.x - ux * len;
        const by = item.tip.y - uy * len;
        const nx = item.tip.x - ux * (len * 0.76);
        const ny = item.tip.y - uy * (len * 0.76);
        const pts = [
          `${fmtNum(item.tip.x)},${fmtNum(item.tip.y)}`,
          `${fmtNum(bx + px * halfW)},${fmtNum(by + py * halfW)}`,
          `${fmtNum(nx)},${fmtNum(ny)}`,
          `${fmtNum(bx - px * halfW)},${fmtNum(by - py * halfW)}`,
        ].join(' ');
        const op = item.opacity ?? 1;
        const opAttr = Math.abs(op - 1) > 1e-6 ? ` fill-opacity="${fmtNum(op)}"` : '';
        body.push(
          `<polygon points="${pts}" fill="${escapeXml(resolveColor(item.color, dl.theme))}"${opAttr} />`,
        );
        break;
      }
      case 'math_label': {
        if (shouldRenderLabel(item.source, labels)) {
          body.push(renderSvgLabel(item, dl, labelMode, hasBackground));
        }
        break;
      }
    }
  }

  return { defs, body };
}

export function displayListToSvg(dl: DisplayList, options?: ExportSvgOptions): string {
  const { defs, body } = displayListToSvgParts(dl, options, 'figra');
  const titleEl = options?.title ? `<title>${escapeXml(options.title)}</title>` : '';
  const defsBlock = defs.length > 0 ? `<defs>${defs.join('')}</defs>` : '';
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="${fmtNum(dl.width)}" height="${fmtNum(dl.height)}" ` +
    `viewBox="0 0 ${fmtNum(dl.width)} ${fmtNum(dl.height)}">` +
    titleEl +
    defsBlock +
    body.join('') +
    `</svg>`
  );
}

export function storyboardFramesToSvg(
  frames: StoryboardFrameInput[],
  options?: ExportStoryboardSvgOptions,
): string {
  if (frames.length === 0) {
    const titleEl = options?.title ? `<title>${escapeXml(options.title)}</title>` : '';
    return `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="120" viewBox="0 0 320 120">${titleEl}</svg>`;
  }

  const cols = resolveStoryboardColumns(frames.length, options?.columns);
  const rows = Math.ceil(frames.length / cols);
  const gap = Math.max(0, options?.gapPx ?? 16);
  const pad = Math.max(0, options?.outerPaddingPx ?? 16);
  const radius = Math.max(0, options?.panelRadiusPx ?? 8);
  const showStepBadges = options?.showStepBadges ?? true;
  const hasHeader = showStepBadges || frames.some((f) => Boolean(f.title));
  const headerH = hasHeader ? Math.max(24, options?.headerHeightPx ?? 34) : 0;
  const hasBackground = options?.background ?? true;

  let cellW = 0;
  let cellH = 0;
  for (const frame of frames) {
    cellW = Math.max(cellW, Math.max(1, frame.displayList.width));
    cellH = Math.max(cellH, Math.max(1, frame.displayList.height));
  }

  const panelH = headerH + cellH;
  const totalW = pad * 2 + cols * cellW + Math.max(0, cols - 1) * gap;
  const totalH = pad * 2 + rows * panelH + Math.max(0, rows - 1) * gap;

  const theme = frames[0].displayList.theme;
  const canvasBg = escapeXml(resolveColor('canvas_bg', theme));
  const gridCol = escapeXml(resolveColor('grid', theme));
  const badgeBg = escapeXml(resolveColor('primary_curve', theme));
  const badgeFg = escapeXml(resolveColor('point_stroke', theme));
  const labelCol = escapeXml(resolveColor('label_text', theme));

  const defs: string[] = [];
  const body: string[] = [];
  if (hasBackground) {
    body.push(
      `<rect x="0" y="0" width="${fmtNum(totalW)}" height="${fmtNum(totalH)}" fill="${canvasBg}" />`,
    );
  }

  for (let idx = 0; idx < frames.length; idx += 1) {
    const frame = frames[idx];
    const col = idx % cols;
    const row = Math.floor(idx / cols);
    const px = pad + col * (cellW + gap);
    const py = pad + row * (panelH + gap);

    const panelClipId = `figra-sb-panel-${idx}`;
    defs.push(
      `<clipPath id="${panelClipId}"><rect x="${fmtNum(px)}" y="${fmtNum(py)}" width="${fmtNum(cellW)}" height="${fmtNum(panelH)}" rx="${fmtNum(radius)}" ry="${fmtNum(radius)}" /></clipPath>`,
    );
    body.push(`<g clip-path="url(#${panelClipId})">`);
    if (hasBackground) {
      body.push(
        `<rect x="${fmtNum(px)}" y="${fmtNum(py)}" width="${fmtNum(cellW)}" height="${fmtNum(panelH)}" fill="${canvasBg}" />`,
      );
    }

    if (headerH > 0) {
      const hdrClipId = `figra-sb-hdr-${idx}`;
      const hdrPad = 10;
      defs.push(
        `<clipPath id="${hdrClipId}"><rect x="${fmtNum(px + hdrPad)}" y="${fmtNum(py)}" width="${fmtNum(Math.max(0, cellW - hdrPad * 2))}" height="${fmtNum(headerH)}" /></clipPath>`,
      );
      body.push(`<g clip-path="url(#${hdrClipId})">`);
      let textX = px + hdrPad;
      if (showStepBadges) {
        const badgeW = frame.step >= 10 ? 26 : 22;
        const badgeH = 20;
        const bx = px + hdrPad;
        const by = py + 0.5 * (headerH - badgeH);
        body.push(
          `<rect x="${fmtNum(bx)}" y="${fmtNum(by)}" width="${fmtNum(badgeW)}" height="${fmtNum(badgeH)}" rx="6" fill="${badgeBg}" />`,
        );
        body.push(
          `<text x="${fmtNum(bx + 0.5 * badgeW)}" y="${fmtNum(py + 0.5 * headerH)}" fill="${badgeFg}" font-size="12" font-weight="600" font-family="system-ui, -apple-system, sans-serif" text-anchor="middle" dominant-baseline="central">${frame.step}</text>`,
        );
        textX = bx + badgeW + 8;
      }
      const caption = frame.title && frame.title.trim() ? frame.title : `Step ${frame.step}`;
      const labelMode = options?.labelMode ?? 'foreignObject';
      const captionText =
        labelMode === 'text' ? latexToReadableUnicode(caption) : caption;
      body.push(
        `<text x="${fmtNum(textX)}" y="${fmtNum(py + 0.5 * headerH)}" fill="${labelCol}" font-size="13" font-weight="500" font-family="KaTeX_Main, 'Times New Roman', Georgia, serif" dominant-baseline="central">${escapeXml(captionText)}</text>`,
      );
      body.push('</g>');
      body.push(
        `<line x1="${fmtNum(px)}" y1="${fmtNum(py + headerH)}" x2="${fmtNum(px + cellW)}" y2="${fmtNum(py + headerH)}" stroke="${gridCol}" stroke-width="1" />`,
      );
    }

    const fw = Math.max(1, frame.displayList.width);
    const fh = Math.max(1, frame.displayList.height);
    const fx = px + 0.5 * (cellW - fw);
    const fy = py + headerH + 0.5 * (cellH - fh);
    const { defs: fDefs, body: fBody } = displayListToSvgParts(
      frame.displayList,
      options,
      `figra-sb-s${frame.step}-${idx}`,
    );
    const fDefsBlock = fDefs.length > 0 ? `<defs>${fDefs.join('')}</defs>` : '';
    body.push(
      `<svg x="${fmtNum(fx)}" y="${fmtNum(fy)}" width="${fmtNum(fw)}" height="${fmtNum(fh)}" viewBox="0 0 ${fmtNum(fw)} ${fmtNum(fh)}">${fDefsBlock}${fBody.join('')}</svg></g>`,
    );
    body.push(
      `<rect x="${fmtNum(px)}" y="${fmtNum(py)}" width="${fmtNum(cellW)}" height="${fmtNum(panelH)}" rx="${fmtNum(radius)}" ry="${fmtNum(radius)}" fill="none" stroke="${gridCol}" stroke-width="1" />`,
    );
  }

  const titleEl = options?.title ? `<title>${escapeXml(options.title)}</title>` : '';
  const defsBlock = defs.length > 0 ? `<defs>${defs.join('')}</defs>` : '';
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="${fmtNum(totalW)}" height="${fmtNum(totalH)}" ` +
    `viewBox="0 0 ${fmtNum(totalW)} ${fmtNum(totalH)}">` +
    titleEl +
    defsBlock +
    body.join('') +
    `</svg>`
  );
}

function drawFallbackCanvasLabels(
  ctx: CanvasRenderingContext2D,
  dl: DisplayList,
  labels: LabelVisibility = 'all',
): void {
  const bg = resolveColor(dl.background, dl.theme);
  for (const item of dl.items) {
    if (item.kind !== 'math_label' || !shouldRenderLabel(item.source, labels)) continue;
    const text = latexToReadableUnicode(item.latex);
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
    .map((it) => renderSvgLabel(it, dl, 'foreignObject', hasBackground))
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
      drawFallbackCanvasLabels(ctx, dl, labels);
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
    drawFallbackCanvasLabels(fctx, dl, labels);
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
