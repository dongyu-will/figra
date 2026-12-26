import katex from 'katex';
import { ensureFigraBaseStyles } from './styles.js';
import type { LabelRequest, MeasuredLabelInput } from './types.js';

const METRIC_UPLOAD_BATCH_SIZE = 512;

function quantizeSize(fontSize: number): number {
  return Math.round(fontSize * 10);
}

export function makeLabelMetricKey(latex: string, fontSize: number): string {
  return `${latex}\u0000${quantizeSize(fontSize)}`;
}

export function uploadLabelMetrics(
  session: { setMetrics(metrics: MeasuredLabelInput[]): void },
  measurer: Pick<KatexMeasurer, 'measureAll'>,
  requests: readonly LabelRequest[],
  options?: { sentKeys?: Set<string>; maxSentKeys?: number },
): void {
  if (requests.length === 0) return;
  const sentKeys = options?.sentKeys ?? new Set<string>();
  const maxSentKeys = options?.maxSentKeys;
  const missing: LabelRequest[] = [];
  for (const req of requests) {
    const key = makeLabelMetricKey(req.latex, req.font_size);
    if (sentKeys.has(key)) {
      continue;
    }
    if (maxSentKeys !== undefined && maxSentKeys > 0 && sentKeys.size >= maxSentKeys) {
      const oldest = sentKeys.values().next().value;
      if (oldest !== undefined) {
        sentKeys.delete(oldest);
      }
    }
    sentKeys.add(key);
    missing.push(req);
  }
  for (let i = 0; i < missing.length; i += METRIC_UPLOAD_BATCH_SIZE) {
    session.setMetrics(measurer.measureAll(missing.slice(i, i + METRIC_UPLOAD_BATCH_SIZE)));
  }
}

export interface KatexMeasurerOptions {
  maxCacheEntries?: number;
}

const DEFAULT_MAX_CACHE_ENTRIES = 2048;

export class KatexMeasurer {
  private readonly cache = new Map<string, MeasuredLabelInput>();
  private readonly htmlCache = new Map<string, string>();
  private readonly maxCacheEntries: number;
  private readonly fontListeners = new Set<() => void>();
  private host: HTMLDivElement | null = null;
  private fontsLoaded = true;
  private measuredBeforeFontsReady = false;
  private disposed = false;

  constructor(options?: KatexMeasurerOptions) {
    const cap = options?.maxCacheEntries ?? DEFAULT_MAX_CACHE_ENTRIES;
    this.maxCacheEntries = Number.isFinite(cap) && cap > 0 ? Math.floor(cap) : DEFAULT_MAX_CACHE_ENTRIES;
    if (typeof document !== 'undefined' && document.fonts) {
      this.fontsLoaded = document.fonts.status === 'loaded';
      if (!this.fontsLoaded && document.fonts.ready) {
        void document.fonts.ready.then(() => {
          if (this.disposed) return;
          this.fontsLoaded = true;
          if (this.measuredBeforeFontsReady) {
            this.cache.clear();
            this.measuredBeforeFontsReady = false;
            for (const listener of this.fontListeners) {
              listener();
            }
          }
        });
      }
    }
  }

  get fontsReady(): boolean {
    return this.fontsLoaded;
  }

  onFontsReady(listener: () => void): () => void {
    this.fontListeners.add(listener);
    return () => {
      this.fontListeners.delete(listener);
    };
  }

  private ensureHost(): HTMLDivElement {
    if (typeof document === 'undefined') {
      throw new Error('KatexMeasurer requires a browser DOM environment');
    }
    ensureFigraBaseStyles();
    if (!this.host) {
      const host = document.createElement('div');
      host.style.position = 'fixed';
      host.style.left = '-99999px';
      host.style.top = '-99999px';
      host.style.visibility = 'hidden';
      host.style.pointerEvents = 'none';
      host.style.whiteSpace = 'nowrap';
      host.style.margin = '0';
      host.style.padding = '0';
      host.style.contain = 'layout style';
      document.body.appendChild(host);
      this.host = host;
    }
    return this.host;
  }

  private getLru<V>(map: Map<string, V>, key: string): V | undefined {
    const hit = map.get(key);
    if (hit !== undefined) {
      map.delete(key);
      map.set(key, hit);
    }
    return hit;
  }

  private setLru<V>(map: Map<string, V>, key: string, value: V): void {
    if (map.has(key)) {
      map.delete(key);
    } else if (map.size >= this.maxCacheEntries) {
      const oldest = map.keys().next().value;
      if (oldest !== undefined) {
        map.delete(oldest);
      }
    }
    map.set(key, value);
  }

  renderHtml(latex: string): string {
    const hit = this.getLru(this.htmlCache, latex);
    if (hit !== undefined) {
      return hit;
    }
    const html = katex.renderToString(latex, {
      throwOnError: false,
      displayMode: false,
      output: 'html',
    });
    this.setLru(this.htmlCache, latex, html);
    return html;
  }

  measureAll(requests: LabelRequest[]): MeasuredLabelInput[] {
    if (requests.length === 0) {
      return [];
    }

    const keys = new Array<string>(requests.length);
    const results = new Array<MeasuredLabelInput>(requests.length);
    const missIndexByKey = new Map<string, number>();
    const misses: {
      key: string;
      req: LabelRequest;
      mathNode: HTMLSpanElement;
      baselineProbe: HTMLSpanElement;
    }[] = [];

    for (let i = 0; i < requests.length; i += 1) {
      const req = requests[i];
      const key = makeLabelMetricKey(req.latex, req.font_size);
      keys[i] = key;
      const hit = this.getLru(this.cache, key);
      if (hit) {
        results[i] = hit;
        continue;
      }
      if (!missIndexByKey.has(key)) {
        missIndexByKey.set(key, misses.length);
        misses.push({
          key,
          req,
          mathNode: null as unknown as HTMLSpanElement,
          baselineProbe: null as unknown as HTMLSpanElement,
        });
      }
    }

    if (misses.length === 0) {
      return results;
    }

    if (!this.fontsLoaded) {
      this.measuredBeforeFontsReady = true;
    }

    const host = this.ensureHost();
    const fragment = document.createDocumentFragment();

    // Write phase: build all uncached wrappers in one detached fragment before any layout read.
    for (let i = 0; i < misses.length; i += 1) {
      const entry = misses[i];
      const wrapper = document.createElement('span');
      wrapper.className = 'figra-label';
      wrapper.style.position = 'static';
      wrapper.style.display = 'inline-block';
      wrapper.style.fontSize = `${entry.req.font_size}px`;
      wrapper.style.lineHeight = '1';

      const baselineProbe = document.createElement('span');
      baselineProbe.style.display = 'inline-block';
      baselineProbe.style.width = '0px';
      baselineProbe.style.height = '0px';
      baselineProbe.style.verticalAlign = 'baseline';

      const mathNode = document.createElement('span');
      mathNode.style.display = 'inline-block';
      mathNode.innerHTML = this.renderHtml(entry.req.latex);

      wrapper.appendChild(baselineProbe);
      wrapper.appendChild(mathNode);
      fragment.appendChild(wrapper);
      entry.baselineProbe = baselineProbe;
      entry.mathNode = mathNode;
    }

    host.innerHTML = '';
    host.appendChild(fragment);

    // Read phase: read all bounding rects contiguously in one layout pass.
    const measuredByKey = new Map<string, MeasuredLabelInput>();
    for (let i = 0; i < misses.length; i += 1) {
      const entry = misses[i];
      const mathRect = entry.mathNode.getBoundingClientRect();
      const baseRect = entry.baselineProbe.getBoundingClientRect();

      const width = Math.max(4, Math.ceil(mathRect.width + 2));
      const rawAscent = baseRect.top - mathRect.top;
      const rawDescent = mathRect.bottom - baseRect.top;

      const ascent =
        Number.isFinite(rawAscent) && rawAscent > 2 ? rawAscent : entry.req.font_size * 0.85;
      const descent =
        Number.isFinite(rawDescent) && rawDescent > 1 ? rawDescent : entry.req.font_size * 0.28;

      const measured: MeasuredLabelInput = {
        latex: entry.req.latex,
        font_size: entry.req.font_size,
        width,
        ascent,
        descent,
      };
      measuredByKey.set(entry.key, measured);
      this.setLru(this.cache, entry.key, measured);
    }

    host.innerHTML = '';

    for (let i = 0; i < requests.length; i += 1) {
      if (!results[i]) {
        results[i] = measuredByKey.get(keys[i])!;
      }
    }
    return results;
  }

  measure(latex: string, fontSize: number): MeasuredLabelInput {
    const key = makeLabelMetricKey(latex, fontSize);
    const hit = this.getLru(this.cache, key);
    if (hit) {
      return hit;
    }
    return this.measureAll([{ latex, font_size: fontSize }])[0];
  }

  dispose(): void {
    this.disposed = true;
    this.fontListeners.clear();
    this.host?.remove();
    this.host = null;
  }
}
