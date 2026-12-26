import { configureFigraRuntime, registerFigraElement, type FigraDiagramElement } from './figra-element.js';
import { ensureFigraBaseStyles } from './styles.js';
import type { DiagramLayout, LabelVisibility, ThemePreference } from './types.js';

export interface FigraMarkdownOptions {
  theme?: ThemePreference;
  labels?: LabelVisibility;
  responsive?: boolean;
  lightbox?: boolean;
  scrollGuard?: boolean;
  transparent?: boolean;
  interactive?: boolean;
  layout?: DiagramLayout;
  columns?: number;
  step?: number;
  wasmUrl?: string;
  className?: string;
  streaming?: boolean;
  streamingPlaceholderHtml?: string;
}

export interface FigraMarkdownPluginOptions extends FigraMarkdownOptions {
  isStreaming?: () => boolean;
}

export interface RemarkFigraOptions extends FigraMarkdownOptions {
  mode?: 'html' | 'hast';
}

export interface HydrateFigraOptions {
  wasmUrl?: string;
  theme?: ThemePreference;
  onErrorMode?: 'silent' | 'code-fallback';
}

export interface StreamingFenceState {
  isUnclosed: boolean;
  openFenceIndex: number;
  partialDsl: string;
}

interface MarkdownItToken {
  info?: string;
  content: string;
  markup?: string;
  map?: [number, number] | null;
  meta?: Record<string, unknown>;
}

interface MarkdownItCoreState {
  src: string;
  tokens: (MarkdownItToken & { type?: string })[];
}

export interface MarkdownItLike {
  renderer: {
    rules: {
      fence?: (
        tokens: MarkdownItToken[],
        idx: number,
        options: unknown,
        env: unknown,
        self: unknown,
      ) => string;
    };
  };
  core?: {
    ruler?: {
      push: (name: string, rule: (state: MarkdownItCoreState) => void) => void;
    };
  };
}

interface MdastNode {
  type: string;
  lang?: string | null;
  value?: string;
  children?: MdastNode[];
  data?: Record<string, unknown>;
  [key: string]: unknown;
}

const DEFAULT_STREAMING_HTML =
  '<div class="figra-streaming-placeholder" role="status" aria-live="polite">Generating math diagram…</div>';

export function escapeHtmlAttr(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/\r\n/g, '&#10;')
    .replace(/[\r\n]/g, '&#10;');
}

export function detectStreamingFigraFence(markdown: string): StreamingFenceState {
  const lines = markdown.split(/\r?\n/);
  let openChar = '';
  let openLen = 0;
  let openLang = '';
  let openIdx = -1;
  let bodyLines: string[] = [];

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    if (!openChar) {
      const m = line.match(/^ {0,3}(`{3,}|~{3,})(.*)$/);
      if (m) {
        const fence = m[1];
        const info = m[2];
        if (fence[0] === '`' && info.includes('`')) {
          continue;
        }
        openChar = fence[0];
        openLen = fence.length;
        openLang = info.trim().split(/\s+/)[0]?.toLowerCase() ?? '';
        openIdx = i;
        bodyLines = [];
      }
    } else {
      const closeMatch = line.match(/^ {0,3}(`{3,}|~{3,})\s*$/);
      if (closeMatch && closeMatch[1][0] === openChar && closeMatch[1].length >= openLen) {
        openChar = '';
        openLen = 0;
        openLang = '';
        openIdx = -1;
        bodyLines = [];
      } else {
        bodyLines.push(line);
      }
    }
  }

  if (openChar && openLang === 'figra') {
    return {
      isUnclosed: true,
      openFenceIndex: openIdx,
      partialDsl: bodyLines.join('\n'),
    };
  }
  return {
    isUnclosed: false,
    openFenceIndex: -1,
    partialDsl: '',
  };
}

export function parseFigraFenceMeta(info: string): {
  lang: string;
  layout?: DiagramLayout;
  columns?: number;
  step?: number;
} {
  const tokens = info.trim().split(/\s+/).filter(Boolean);
  const lang = tokens[0]?.toLowerCase() ?? '';
  let layout: DiagramLayout | undefined;
  let columns: number | undefined;
  let step: number | undefined;

  for (let i = 1; i < tokens.length; i += 1) {
    const tok = tokens[i].toLowerCase();
    if (tok === 'storyboard') {
      layout = 'storyboard';
    } else if (tok.startsWith('cols=') || tok.startsWith('columns=')) {
      const val = Number.parseInt(tok.split('=', 2)[1] ?? '', 10);
      if (Number.isFinite(val) && val >= 1 && val <= 6) {
        columns = val;
      }
    } else if (tok.startsWith('step=')) {
      const val = Number.parseInt(tok.slice(5), 10);
      if (Number.isFinite(val) && val >= 0) {
        step = val;
      }
    }
  }
  return { lang, layout, columns, step };
}

interface NormalizedDiagramAttrs {
  className?: string;
  theme: ThemePreference;
  responsive: boolean;
  lightbox: boolean;
  scrollGuard: boolean;
  transparent: boolean;
  labels?: Exclude<LabelVisibility, 'all'>;
  interactive: boolean;
  layout?: 'storyboard';
  columns?: string;
  step?: string;
  wasmUrl?: string;
  dsl: string;
}

function normalizeDiagramAttrs(dsl: string, options?: FigraMarkdownOptions): NormalizedDiagramAttrs {
  const rawClassName = options?.className ?? 'figra-md-block';
  const className = rawClassName || undefined;
  const theme = options?.theme ?? 'auto';
  const responsive = options?.responsive ?? true;
  const lightbox = options?.lightbox ?? true;
  const scrollGuard = options?.scrollGuard ?? true;
  const transparent = Boolean(options?.transparent);
  const labels = options?.labels && options.labels !== 'all' ? options.labels : undefined;
  const interactive = options?.interactive ?? false;
  const layout = options?.layout === 'storyboard' ? 'storyboard' : undefined;
  const columns =
    typeof options?.columns === 'number' && Number.isFinite(options.columns) && options.columns >= 1
      ? String(Math.min(6, Math.trunc(options.columns)))
      : undefined;
  const step =
    typeof options?.step === 'number' && Number.isFinite(options.step) && options.step >= 0
      ? String(Math.trunc(options.step))
      : undefined;
  const wasmUrl = options?.wasmUrl || undefined;

  return {
    className,
    theme,
    responsive,
    lightbox,
    scrollGuard,
    transparent,
    labels,
    interactive,
    layout,
    columns,
    step,
    wasmUrl,
    dsl,
  };
}

export function renderFigraBlockHtml(dsl: string, options?: FigraMarkdownOptions): string {
  if (options?.streaming) {
    return options.streamingPlaceholderHtml ?? DEFAULT_STREAMING_HTML;
  }

  const normalized = normalizeDiagramAttrs(dsl, options);

  const attrs: string[] = [];
  if (normalized.className) attrs.push(`class="${escapeHtmlAttr(normalized.className)}"`);
  attrs.push(`theme="${escapeHtmlAttr(normalized.theme)}"`);
  if (!normalized.responsive) attrs.push('responsive="false"');
  if (normalized.lightbox) attrs.push('lightbox');
  if (normalized.scrollGuard) attrs.push('scroll-guard');
  if (normalized.transparent) attrs.push('transparent');
  if (normalized.labels) attrs.push(`labels="${escapeHtmlAttr(normalized.labels)}"`);
  if (normalized.interactive) attrs.push('interactive');
  if (normalized.layout) attrs.push(`layout="${normalized.layout}"`);
  if (normalized.columns) attrs.push(`columns="${normalized.columns}"`);
  if (normalized.step) attrs.push(`step="${normalized.step}"`);
  if (normalized.wasmUrl) attrs.push(`wasm-url="${escapeHtmlAttr(normalized.wasmUrl)}"`);
  attrs.push(`dsl="${escapeHtmlAttr(normalized.dsl)}"`);

  return `<figra-diagram ${attrs.join(' ')}></figra-diagram>`;
}

export function markdownItFigra(md: MarkdownItLike, options?: FigraMarkdownPluginOptions): void {
  if (md.core?.ruler?.push) {
    md.core.ruler.push('figra_streaming_fence', (state) => {
      if (!options?.isStreaming?.()) return;
      const srcLines = state.src.split(/\r?\n/);
      for (let i = state.tokens.length - 1; i >= 0; i -= 1) {
        const tok = state.tokens[i];
        const lang = (tok.info ?? '').trim().split(/\s+/)[0]?.toLowerCase();
        if (tok.type === 'fence' && lang === 'figra') {
          let isUnclosed = false;
          if (Array.isArray(tok.map) && tok.map.length === 2) {
            const [startLine, endLine] = tok.map;
            const lastLine = srcLines[endLine - 1] ?? '';
            const strippedLast = lastLine.replace(/^(?: {0,3}>\s?)+/, '').trim();
            const markupChar = tok.markup?.[0] ?? '`';
            const markupLen = tok.markup?.length ?? 3;
            const closingRe = new RegExp(
              `^${markupChar === '`' ? '`' : '~'}{${markupLen},}$`,
            );
            isUnclosed = endLine <= startLine + 1 || !closingRe.test(strippedLast);
          } else {
            const strippedSrc = srcLines
              .map((l) => l.replace(/^(?: {0,3}>\s?)+/, ''))
              .join('\n');
            isUnclosed = detectStreamingFigraFence(strippedSrc).isUnclosed;
          }
          if (isUnclosed) {
            tok.meta = { ...(tok.meta ?? {}), figraStreamingUnclosed: true };
          }
          break;
        }
      }
    });
  }

  const prevFence = md.renderer.rules.fence;
  md.renderer.rules.fence = (tokens, idx, mdOpts, env, self) => {
    const token = tokens[idx];
    const meta = parseFigraFenceMeta(token.info ?? '');
    if (meta.lang === 'figra') {
      const streamingUnclosed =
        Boolean(options?.isStreaming?.()) && Boolean(token.meta?.figraStreamingUnclosed);
      return renderFigraBlockHtml(token.content, {
        ...options,
        layout: meta.layout ?? options?.layout,
        columns: meta.columns ?? options?.columns,
        step: meta.step ?? options?.step,
        streaming: streamingUnclosed,
      });
    }
    if (prevFence) {
      return prevFence(tokens, idx, mdOpts, env, self);
    }
    return `<pre><code>${escapeHtmlAttr(token.content)}</code></pre>`;
  };
}

export function remarkFigra(options?: RemarkFigraOptions): (tree: MdastNode) => void {
  const mode = options?.mode ?? 'html';

  const visit = (node: MdastNode): void => {
    const rawInfo = [
      typeof node.lang === 'string' ? node.lang : '',
      typeof node.meta === 'string' ? node.meta : '',
    ]
      .filter(Boolean)
      .join(' ');
    const fenceMeta = parseFigraFenceMeta(rawInfo);
    if (node.type === 'code' && fenceMeta.lang === 'figra') {
      const dsl = typeof node.value === 'string' ? node.value : '';
      const effectiveLayout = fenceMeta.layout ?? options?.layout;
      const effectiveColumns = fenceMeta.columns ?? options?.columns;
      const effectiveStep = fenceMeta.step ?? options?.step;
      if (mode === 'hast') {
        const normalized = normalizeDiagramAttrs(dsl, {
          ...options,
          layout: effectiveLayout,
          columns: effectiveColumns,
          step: effectiveStep,
        });
        const hProperties: Record<string, unknown> = {
          theme: normalized.theme,
          dsl: normalized.dsl,
        };
        if (normalized.className) hProperties.className = [normalized.className];
        if (!normalized.responsive) hProperties.responsive = 'false';
        if (normalized.lightbox) hProperties.lightbox = '';
        if (normalized.scrollGuard) hProperties['scroll-guard'] = '';
        if (normalized.transparent) hProperties.transparent = '';
        if (normalized.labels) hProperties.labels = normalized.labels;
        if (normalized.interactive) hProperties.interactive = '';
        if (normalized.layout) hProperties.layout = normalized.layout;
        if (normalized.columns) hProperties.columns = normalized.columns;
        if (normalized.step) hProperties.step = normalized.step;
        if (normalized.wasmUrl) hProperties['wasm-url'] = normalized.wasmUrl;
        delete node.lang;
        delete node.meta;
        delete node.value;
        node.type = 'figraDiagram';
        node.children = [];
        node.data = {
          ...(node.data ?? {}),
          hName: 'figra-diagram',
          hProperties,
          hChildren: [],
        };
      } else {
        const html = renderFigraBlockHtml(dsl, {
          ...options,
          layout: effectiveLayout,
          columns: effectiveColumns,
          step: effectiveStep,
        });
        delete node.lang;
        delete node.meta;
        node.type = 'html';
        node.value = html;
      }
      return;
    }

    if (Array.isArray(node.children)) {
      for (const child of node.children) {
        visit(child);
      }
    }
  };

  return (tree: MdastNode) => {
    visit(tree);
  };
}

export function hydrateFigraMarkdown(
  root: ParentNode,
  options?: HydrateFigraOptions,
): () => void {
  if (typeof document === 'undefined') {
    return () => {};
  }
  ensureFigraBaseStyles();
  if (options?.wasmUrl) {
    configureFigraRuntime({ wasmUrl: options.wasmUrl });
  }
  registerFigraElement();

  const onErrorMode = options?.onErrorMode ?? 'code-fallback';
  const elements = Array.from(root.querySelectorAll('figra-diagram')) as FigraDiagramElement[];
  const teardowns: (() => void)[] = [];

  for (const el of elements) {
    if (options?.wasmUrl && !el.hasAttribute('wasm-url')) {
      el.wasmUrl = options.wasmUrl;
    }
    if (options?.theme && !el.hasAttribute('theme')) {
      el.theme = options.theme;
    }
    const handler = (ev: Event): void => {
      if (onErrorMode === 'silent') return;
      const err = (ev as CustomEvent<Error>).detail;
      const rawDsl = el.dsl ?? el.getAttribute('dsl') ?? '';
      if (!el.parentNode) return;
      const pre = document.createElement('pre');
      pre.className = 'figra-inline-error';
      pre.textContent = rawDsl
        ? `${rawDsl}\n\n/* Figra error: ${err?.message ?? 'render failed'} */`
        : `Figra error: ${err?.message ?? 'render failed'}`;
      el.replaceWith(pre);
    };
    el.addEventListener('figra-error', handler);
    teardowns.push(() => el.removeEventListener('figra-error', handler));
  }

  return () => {
    for (const fn of teardowns) fn();
  };
}
