import type { QualityIssue, QualityStatus } from '../sdk/types';

export type ReviewStatus = 'pending' | 'approved' | 'regenerate' | 'skipped';

export interface DslNodeInfo {
  id: string;
  kind: string;
  lineIndex: number;
  label?: string;
  color?: string;
  fill?: string;
  dash?: string;
  pos?: string;
  isStandaloneLabel: boolean;
}

export interface ReviewRecord {
  id: string;
  source?: string;
  subject?: string;
  stem?: string;
  solution?: string;
  dsl: string;
  originalDsl: string;
  review_status: ReviewStatus;
  review_note: string;
  extra: Record<string, unknown>;
}

export function formatDslNum(value: number, maxDecimals = 2): string {
  if (!Number.isFinite(value)) return '0';
  const factor = 10 ** maxDecimals;
  let rounded = Math.round(value * factor) / factor;
  if (Object.is(rounded, -0) || Math.abs(rounded) < 0.5 / factor) {
    rounded = 0;
  }
  const fixed = rounded.toFixed(maxDecimals);
  return fixed.includes('.') ? fixed.replace(/\.?0+$/, '') : fixed;
}

function splitUnquotedComment(line: string): { body: string; comment: string } {
  let inQuotes = false;
  let escaped = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (escaped) {
      escaped = false;
      continue;
    }
    if (ch === '\\') {
      escaped = true;
      continue;
    }
    if (ch === '"') {
      inQuotes = !inQuotes;
      continue;
    }
    if (ch === '#' && !inQuotes && (i === 0 || /\s/.test(line[i - 1]))) {
      const before = line.slice(0, i);
      const wsMatch = before.match(/\s+$/);
      const body = wsMatch ? before.slice(0, before.length - wsMatch[0].length) : before;
      const gap = wsMatch ? wsMatch[0] : ' ';
      return { body, comment: `${gap}${line.slice(i)}` };
    }
  }
  return { body: line.replace(/\s+$/, ''), comment: '' };
}

function splitTopLevelSpaceTokens(text: string): string[] {
  const out: string[] = [];
  let inQuotes = false;
  let escaped = false;
  let parenDepth = 0;
  let start = -1;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (escaped) {
      if (start === -1) start = i;
      escaped = false;
      continue;
    }
    if (ch === '\\' && inQuotes) {
      if (start === -1) start = i;
      escaped = true;
      continue;
    }
    if (ch === '"') {
      if (start === -1) start = i;
      inQuotes = !inQuotes;
      continue;
    }
    if (!inQuotes) {
      if (ch === '(' || ch === '[') {
        parenDepth += 1;
      } else if ((ch === ')' || ch === ']') && parenDepth > 0) {
        parenDepth -= 1;
      } else if (parenDepth === 0 && /\s/.test(ch)) {
        if (start !== -1) {
          out.push(text.slice(start, i));
          start = -1;
        }
        continue;
      }
    }
    if (start === -1) start = i;
  }
  if (start !== -1) {
    out.push(text.slice(start));
  }
  return out;
}

function decimalsForRange(lo: number, hi: number): number {
  const span = Math.abs(hi - lo);
  if (!Number.isFinite(span) || span <= 0) return 2;
  let dec = span >= 0.5 ? 2 : Math.min(8, Math.max(3, Math.ceil(-Math.log10(span)) + 2));
  while (dec < 10 && lo < hi && formatDslNum(lo, dec) === formatDslNum(hi, dec)) {
    dec += 1;
  }
  return dec;
}

export function patchDslRange(
  dsl: string,
  xRange: [number, number],
  yRange: [number, number],
): string {
  const lines = dsl.split('\n');
  const xDec = decimalsForRange(xRange[0], xRange[1]);
  const yDec = decimalsForRange(yRange[0], yRange[1]);
  const xLo = formatDslNum(xRange[0], xDec);
  const xHi = formatDslNum(xRange[1], xDec);
  const yLo = formatDslNum(yRange[0], yDec);
  const yHi = formatDslNum(yRange[1], yDec);

  let sizeIdx = -1;
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    if (/^size\b/.test(trimmed) && sizeIdx === -1) {
      sizeIdx = i;
    }
    const m = lines[i].match(/^(\s*)range(?:\s+(.*))?$/);
    if (m) {
      const indent = m[1] ?? '';
      const { body, comment } = splitUnquotedComment(m[2] ?? '');
      const aspectTok = splitTopLevelSpaceTokens(body).find(
        (tok) => tok === 'aspect=lock' || tok === 'lock' || tok === 'aspect=free',
      );
      const nextLine = `${indent}range x ${xLo}..${xHi} y ${yLo}..${yHi}${aspectTok ? ` ${aspectTok}` : ''}${comment}`;
      lines[i] = nextLine;
      return lines.join('\n');
    }
  }

  const inserted = `range x ${xLo}..${xHi} y ${yLo}..${yHi}`;
  lines.splice(sizeIdx >= 0 ? sizeIdx + 1 : 0, 0, inserted);
  return lines.join('\n');
}

export function patchDslCamera(
  dsl: string,
  cam: { yaw_deg: number; pitch_deg: number; zoom: number; target?: [number, number, number] },
): string {
  const lines = dsl.split('\n');
  const yaw = formatDslNum(cam.yaw_deg, 1);
  const pitch = formatDslNum(cam.pitch_deg, 1);
  const zoom = formatDslNum(cam.zoom, 2);

  let headerIdx = -1;
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    if (/^(?:size|range|axes)\b/.test(trimmed)) {
      headerIdx = i;
    }
    const m = lines[i].match(/^(\s*)camera(?:\s+(.*))?$/);
    if (m) {
      const indent = m[1] ?? '';
      const { body, comment } = splitUnquotedComment(m[2] ?? '');
      const tokens = splitTopLevelSpaceTokens(body);
      const hadTarget = tokens.some((t) => t.startsWith('target='));
      const preserved = tokens.filter(
        (t) =>
          t !== 'auto' &&
          !t.startsWith('auto=') &&
          !t.startsWith('yaw=') &&
          !t.startsWith('pitch=') &&
          !t.startsWith('zoom=') &&
          !t.startsWith('target='),
      );
      let targetTok = '';
      if (cam.target) {
        const [tx, ty, tz] = cam.target;
        if (hadTarget || Math.hypot(tx, ty, tz) > 1e-3) {
          targetTok = ` target=(${formatDslNum(tx, 2)},${formatDslNum(ty, 2)},${formatDslNum(tz, 2)})`;
        }
      }
      const suffix = preserved.length > 0 ? ` ${preserved.join(' ')}` : '';
      lines[i] = `${indent}camera yaw=${yaw} pitch=${pitch} zoom=${zoom}${targetTok}${suffix}${comment}`;
      return lines.join('\n');
    }
  }

  let targetTok = '';
  if (cam.target) {
    const [tx, ty, tz] = cam.target;
    if (Math.hypot(tx, ty, tz) > 1e-3) {
      targetTok = ` target=(${formatDslNum(tx, 2)},${formatDslNum(ty, 2)},${formatDslNum(tz, 2)})`;
    }
  }
  const inserted = `camera yaw=${yaw} pitch=${pitch} zoom=${zoom}${targetTok}`;
  lines.splice(headerIdx >= 0 ? headerIdx + 1 : 0, 0, inserted);
  return lines.join('\n');
}

const NODE_KEYWORDS =
  '(?:param|point|point3d|segment|segment3d|line|circle|polygon|polygon3d|solid|solid3d|area|polar_area|label|vector|vector3d|brace|angle|right_angle|slope_field|inequality|projection3d|scan_arrow|slice|polar_slice|pmf|cdf|tangent|asymptote|integral|curve|polar|param_curve|implicit|piecewise|surface3d|revolve3d|curve3d)';

export function unescapeDslString(raw: string): string {
  let out = '';
  for (let i = 0; i < raw.length; i += 1) {
    const ch = raw[i];
    if (ch === '\\' && i + 1 < raw.length) {
      const next = raw[i + 1];
      if (next === '"' || next === '\\') {
        out += next;
        i += 1;
        continue;
      }
    }
    out += ch;
  }
  return out;
}

export function escapeDslString(text: string): string {
  return text.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
}

function findNodeLineIndex(lines: string[], nodeId: string): number {
  if (!nodeId) return -1;
  const esc = nodeId.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const fnRe = new RegExp(`^\\s*${esc}\\s*\\([^)]*\\)\\s*=`);
  const kwRe = new RegExp(
    `^\\s*${NODE_KEYWORDS}\\s+${esc}(?:\\s*(?:=|\\(|between\\b|at\\b|from\\b|on\\b|of\\b|,|$))`,
  );
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    if (fnRe.test(lines[i]) || kwRe.test(lines[i])) {
      return i;
    }
  }
  return -1;
}

function findTopLevelAttrSpan(
  body: string,
  key: string,
): { start: number; end: number; valueRaw: string } | null {
  let inQuotes = false;
  let escaped = false;
  let parenDepth = 0;

  for (let i = 0; i < body.length; i += 1) {
    const ch = body[i];
    if (escaped) {
      escaped = false;
      continue;
    }
    if (ch === '\\' && inQuotes) {
      escaped = true;
      continue;
    }
    if (ch === '"') {
      inQuotes = !inQuotes;
      continue;
    }
    if (inQuotes) continue;
    if (ch === '(' || ch === '[') {
      parenDepth += 1;
      continue;
    }
    if ((ch === ')' || ch === ']') && parenDepth > 0) {
      parenDepth -= 1;
      continue;
    }
    if (parenDepth !== 0) continue;

    if (
      body.startsWith(key, i) &&
      (i === 0 || !/[a-zA-Z0-9_]/.test(body[i - 1]))
    ) {
      let j = i + key.length;
      while (j < body.length && /\s/.test(body[j])) j += 1;
      if (body[j] !== '=') continue;
      j += 1;
      while (j < body.length && /\s/.test(body[j])) j += 1;
      const valStart = j;
      if (valStart >= body.length) return null;

      if (body[valStart] === '"') {
        let k = valStart + 1;
        let esc = false;
        while (k < body.length) {
          if (esc) {
            esc = false;
          } else if (body[k] === '\\') {
            esc = true;
          } else if (body[k] === '"') {
            k += 1;
            break;
          }
          k += 1;
        }
        return { start: i, end: k, valueRaw: body.slice(valStart, k) };
      }

      let k = valStart;
      let innerParen = 0;
      while (k < body.length) {
        const c = body[k];
        if (c === '(' || c === '[') {
          innerParen += 1;
        } else if ((c === ')' || c === ']') && innerParen > 0) {
          innerParen -= 1;
          k += 1;
          if (innerParen === 0) break;
          continue;
        } else if (innerParen === 0 && (c === ',' || /\s/.test(c))) {
          break;
        }
        k += 1;
      }
      return { start: i, end: k, valueRaw: body.slice(valStart, k) };
    }
  }
  return null;
}

function extractInlineAttr(body: string, key: string): string | undefined {
  const span = findTopLevelAttrSpan(body, key);
  if (!span) return undefined;
  const raw = span.valueRaw.trim();
  if (raw.startsWith('"') && raw.endsWith('"') && raw.length >= 2) {
    return unescapeDslString(raw.slice(1, -1));
  }
  return raw;
}

function removeTopLevelAttr(body: string, span: { start: number; end: number }): string {
  const left = body.slice(0, span.start);
  const right = body.slice(span.end);
  const leftTrimmed = left.replace(/\s+$/, '');
  const rightTrimmed = right.replace(/^\s+/, '');
  if (leftTrimmed.endsWith(',')) {
    const beforeComma = leftTrimmed.slice(0, -1).replace(/\s+$/, '');
    if (!rightTrimmed) return beforeComma;
    return rightTrimmed.startsWith(',')
      ? `${beforeComma}${rightTrimmed}`
      : `${beforeComma} ${rightTrimmed}`;
  }
  if (rightTrimmed.startsWith(',')) {
    const afterComma = rightTrimmed.slice(1).replace(/^\s+/, '');
    return leftTrimmed && afterComma
      ? `${leftTrimmed} ${afterComma}`
      : leftTrimmed || afterComma;
  }
  return leftTrimmed && rightTrimmed
    ? `${leftTrimmed} ${rightTrimmed}`
    : leftTrimmed || rightTrimmed;
}

export function inspectDslNodes(dsl: string): DslNodeInfo[] {
  const out: DslNodeInfo[] = [];
  const lines = dsl.split('\n');
  const fnMatchRe = /^\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\([^)]*\)\s*=/;
  const kwMatchRe = new RegExp(
    `^\\s*(${NODE_KEYWORDS})\\s+([a-zA-Z_][a-zA-Z0-9_]*)(?:\\s*(?:=|\\(|between\\b|at\\b|from\\b|on\\b|of\\b|,|$))`,
  );

  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('#')) continue;

    let id = '';
    let kind = '';
    const km = trimmed.match(kwMatchRe);
    if (km) {
      kind = km[1];
      id = km[2];
    } else {
      const fm = trimmed.match(fnMatchRe);
      if (fm) {
        kind = 'curve';
        id = fm[1];
      }
    }
    if (!id || kind === 'param') continue;

    const { body } = splitUnquotedComment(lines[i]);
    const isStandaloneLabel = kind === 'label';
    let label = extractInlineAttr(body, 'label');
    if (isStandaloneLabel && label === undefined) {
      const idxAt = body.indexOf(' at ');
      if (idxAt >= 0) {
        const afterAt = body.slice(idxAt + 4).trim();
        const strMatch = afterAt.match(/^\S+\s+"((?:\\.|[^"\\])*)"/);
        if (strMatch) {
          label = unescapeDslString(strMatch[1]);
        }
      }
    }

    const color = extractInlineAttr(body, 'color');
    const fill = extractInlineAttr(body, 'fill');
    const dash = extractInlineAttr(body, 'dash');
    const pos = extractInlineAttr(body, 'pos');

    // Filter unstyled helper function bindings (e.g. `upper(x) = 1` consumed by `area`)
    if (kind === 'curve' && fnMatchRe.test(trimmed)) {
      const hasDomainOrStyle =
        /\bon\b/.test(body) || Boolean(label || color || fill || dash);
      if (!hasDomainOrStyle) continue;
    }

    out.push({
      id,
      kind,
      lineIndex: i,
      label,
      color,
      fill,
      dash,
      pos,
      isStandaloneLabel,
    });
  }
  return out;
}

export function patchDslRangeAuto(dsl: string): string {
  const lines = dsl.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const m = lines[i].match(/^(\s*)range(?:\s+(.*))?$/);
    if (m) {
      const indent = m[1] ?? '';
      const { body, comment } = splitUnquotedComment(m[2] ?? '');
      const aspectTok = body
        .split(/\s+/)
        .find((tok) => tok === 'aspect=lock' || tok === 'lock' || tok === 'aspect=free');
      lines[i] = `${indent}range auto${aspectTok ? ` ${aspectTok}` : ''}${comment}`;
      return lines.join('\n');
    }
  }
  lines.unshift('range auto');
  return lines.join('\n');
}

export function patchDslCameraAuto(dsl: string): string {
  const lines = dsl.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const m = lines[i].match(/^(\s*)camera(?:\s+(.*))?$/);
    if (m) {
      const indent = m[1] ?? '';
      const { body, comment } = splitUnquotedComment(m[2] ?? '');
      const tokens = splitTopLevelSpaceTokens(body);
      const preserved = tokens.filter(
        (t) =>
          t !== 'auto' &&
          !t.startsWith('auto=') &&
          !t.startsWith('yaw=') &&
          !t.startsWith('pitch=') &&
          !t.startsWith('zoom=') &&
          !t.startsWith('target='),
      );
      const suffix = preserved.length > 0 ? ` ${preserved.join(' ')}` : '';
      lines[i] = `${indent}camera auto${suffix}${comment}`;
      return lines.join('\n');
    }
  }
  lines.unshift('camera auto');
  return lines.join('\n');
}

export function patchDslNodeAttr(
  dsl: string,
  nodeId: string,
  key: 'pos' | 'color' | 'fill' | 'dash' | 'label',
  value: string | null,
): { dsl: string; matched: boolean } {
  const lines = dsl.split('\n');
  const idx = findNodeLineIndex(lines, nodeId);
  if (idx === -1) return { dsl, matched: false };

  const trimmed = lines[idx].trim();
  const isStandaloneLabel = /^\s*label\s+/.test(trimmed);

  if (isStandaloneLabel && key === 'label') {
    if (value === null || !value.trim()) {
      lines.splice(idx, 1);
      return { dsl: lines.join('\n'), matched: true };
    }
    const { body, comment } = splitUnquotedComment(lines[idx]);
    const replaced = body.replace(
      /(\bat\s+\S+\s+)"(?:\\.|[^"\\])*"/,
      `$1"${escapeDslString(value.trim())}"`,
    );
    lines[idx] = `${replaced}${comment}`;
    return { dsl: lines.join('\n'), matched: true };
  }

  const { body, comment } = splitUnquotedComment(lines[idx]);
  const span = findTopLevelAttrSpan(body, key);
  const cleanVal = value === null ? null : value.trim();
  if (cleanVal === null || cleanVal === '') {
    lines[idx] = span ? `${removeTopLevelAttr(body, span)}${comment}` : `${body}${comment}`;
    return { dsl: lines.join('\n'), matched: true };
  }

  const formatted =
    key === 'label' ? `label="${escapeDslString(cleanVal)}"` : `${key}=${cleanVal}`;
  const nextBody = span
    ? `${body.slice(0, span.start)}${formatted}${body.slice(span.end)}`
    : `${body.trimEnd()}, ${formatted}`;
  lines[idx] = `${nextBody}${comment}`;
  return { dsl: lines.join('\n'), matched: true };
}

export function removeDslNode(
  dsl: string,
  nodeId: string,
): { dsl: string; matched: boolean } {
  const lines = dsl.split('\n');
  const idx = findNodeLineIndex(lines, nodeId);
  if (idx === -1) return { dsl, matched: false };
  lines.splice(idx, 1);
  return { dsl: lines.join('\n'), matched: true };
}

export function patchDslLabelPos(
  dsl: string,
  nodeId: string,
  dxPx: number,
  dyPx: number,
): { dsl: string; matched: boolean } {
  return patchDslNodeAttr(
    dsl,
    nodeId,
    'pos',
    `fixed(${Math.round(dxPx)}, ${Math.round(dyPx)})`,
  );
}

export function extractDslFromAiResponse(rawText: string): string {
  const trimmed = rawText.trim();
  const figraFence = trimmed.match(/```(?:figra|dsl)\s*\r?\n([\s\S]*?)```/i);
  if (figraFence) return figraFence[1].trim();
  const genericFence = trimmed.match(/```(?:\w+)?\s*\r?\n([\s\S]*?)```/);
  if (genericFence) return genericFence[1].trim();
  return trimmed;
}

export function buildAiRepairPrompt(input: {
  dsl: string;
  tags: string[];
  instruction: string;
  qualityIssues?: QualityIssue[];
  stem?: string;
}): { system: string; user: string; fullText: string } {
  const system = [
    '你是数学教材配图 Figra DSL 专家，请根据审图反馈修改给定的 Figra DSL。',
    '核心规范：',
    '1. 默认使用 `range auto`（2D）或 `camera auto`（3D），仅在需要明确视野或视角时使用 `range x lo..hi y lo..hi` / `camera yaw=.. pitch=.. zoom=..`。',
    '2. 合法颜色角色：`primary_curve`、`secondary_curve`、`tertiary_curve`、`accent`、`auxiliary`、`shaded_fill`、`axis`、`label_text`。',
    '3. 二重积分 / 面积图保持教材简洁风格，除非用户明确要求，不要添加 `scan_arrow` 或 `slice`。',
    '4. 仅输出修复后的完整 DSL，放在单个 ```figra ... ``` 代码块中，不要输出解释文字。',
  ].join('\n');

  const parts: string[] = [];
  if (input.stem) {
    parts.push(`【题目】\n${input.stem}`);
  }
  parts.push(`【当前 DSL】\n\`\`\`figra\n${input.dsl.trim()}\n\`\`\``);
  if (input.qualityIssues && input.qualityIssues.length > 0) {
    parts.push(
      `【自动质检问题】\n${input.qualityIssues
        .map((q) => `- [${q.code}] ${q.message}${q.suggestion ? `（${q.suggestion}）` : ''}`)
        .join('\n')}`,
    );
  }
  const tagLine = input.tags.length > 0 ? `问题标签：${input.tags.join('、')}\n` : '';
  const instLine = input.instruction.trim()
    ? `修改要求：${input.instruction.trim()}`
    : '修改要求：请按上述问题标签和质检告警优化图形排版、标注位置与可读性。';
  parts.push(`【审图反馈】\n${tagLine}${instLine}`);

  const user = parts.join('\n\n');
  return {
    system,
    user,
    fullText: `${system}\n\n---\n\n${user}`,
  };
}

function normalizeReviewStatus(raw: unknown): ReviewStatus {
  if (raw === 'approved' || raw === 'regenerate' || raw === 'skipped' || raw === 'pending') {
    return raw;
  }
  return 'pending';
}

export function parseReviewJsonl(raw: string): ReviewRecord[] {
  const parsedObjs: Array<Record<string, unknown>> = [];
  const explicitIds = new Set<string>();
  const lines = raw.split('\n');
  for (let idx = 0; idx < lines.length; idx += 1) {
    const trimmed = lines[idx].trim();
    if (!trimmed) continue;
    let obj: Record<string, unknown>;
    try {
      const parsed = JSON.parse(trimmed);
      if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
        continue;
      }
      obj = parsed as Record<string, unknown>;
    } catch (err) {
      throw new Error(
        `第 ${idx + 1} 行 JSON 解析失败：${err instanceof Error ? err.message : String(err)}`,
      );
    }

    if (typeof obj.dsl !== 'string' || !obj.dsl.trim()) {
      continue;
    }
    parsedObjs.push(obj);
    if (typeof obj.id === 'string' && obj.id.trim()) {
      explicitIds.add(obj.id.trim());
    }
  }

  const usedIds = new Set<string>();
  let nextAutoIdx = 1;
  const out: ReviewRecord[] = [];
  for (const obj of parsedObjs) {
    const {
      id,
      source,
      subject,
      stem,
      solution,
      dsl,
      original_dsl,
      review_status,
      review_note,
      ...rest
    } = obj as Record<string, unknown> & { dsl: string };

    let recordId: string;
    if (typeof id === 'string' && id.trim()) {
      const base = id.trim();
      if (!usedIds.has(base)) {
        recordId = base;
      } else {
        let suffix = 2;
        while (usedIds.has(`${base}#${suffix}`)) suffix += 1;
        recordId = `${base}#${suffix}`;
      }
    } else {
      while (usedIds.has(`item-${nextAutoIdx}`) || explicitIds.has(`item-${nextAutoIdx}`)) {
        nextAutoIdx += 1;
      }
      recordId = `item-${nextAutoIdx}`;
      nextAutoIdx += 1;
    }
    usedIds.add(recordId);

    out.push({
      id: recordId,
      source: typeof source === 'string' ? source : undefined,
      subject: typeof subject === 'string' ? subject : undefined,
      stem: typeof stem === 'string' ? stem : undefined,
      solution: typeof solution === 'string' ? solution : undefined,
      dsl,
      originalDsl: typeof original_dsl === 'string' ? original_dsl : dsl,
      review_status: normalizeReviewStatus(review_status),
      review_note: typeof review_note === 'string' ? review_note : '',
      extra: rest,
    });
  }
  return out;
}

export function serializeReviewJsonl(
  items: ReviewRecord[],
  opts?: {
    qualityById?: Map<string, QualityStatus | 'compile_error'>;
    onlyStatus?: ReviewStatus;
  },
): string {
  const lines: string[] = [];
  for (const item of items) {
    if (opts?.onlyStatus && item.review_status !== opts.onlyStatus) continue;
    const qualityStatus = opts?.qualityById?.get(item.id);
    const row: Record<string, unknown> = {
      ...item.extra,
      id: item.id,
      ...(item.source !== undefined ? { source: item.source } : {}),
      ...(item.subject !== undefined ? { subject: item.subject } : {}),
      ...(item.stem !== undefined ? { stem: item.stem } : {}),
      ...(item.solution !== undefined ? { solution: item.solution } : {}),
      dsl: item.dsl,
      edited: item.dsl !== item.originalDsl,
      ...(qualityStatus !== undefined ? { quality_status: qualityStatus } : {}),
      review_status: item.review_status,
      ...(item.review_note.trim() ? { review_note: item.review_note.trim() } : {}),
    };
    lines.push(JSON.stringify(row));
  }
  return lines.join('\n') + (lines.length > 0 ? '\n' : '');
}
