import katex from 'katex';
import { ensureFigraBaseStyles } from './styles.js';
import type { LabelRequest, MeasuredLabelInput } from './types.js';

function quantizeSize(fontSize: number): number {
  return Math.round(fontSize * 10);
}

export class KatexMeasurer {
  private readonly cache = new Map<string, MeasuredLabelInput>();
  private readonly fontListeners = new Set<() => void>();
  private host: HTMLDivElement | null = null;
  private fontsLoaded = true;
  private measuredBeforeFontsReady = false;
  private disposed = false;

  constructor() {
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
      document.body.appendChild(host);
      this.host = host;
    }
    return this.host;
  }

  measureAll(requests: LabelRequest[]): MeasuredLabelInput[] {
    return requests.map((req) => this.measure(req.latex, req.font_size));
  }

  measure(latex: string, fontSize: number): MeasuredLabelInput {
    const key = `${latex}\u0000${quantizeSize(fontSize)}`;
    const hit = this.cache.get(key);
    if (hit) {
      return hit;
    }

    if (!this.fontsLoaded) {
      this.measuredBeforeFontsReady = true;
    }

    const host = this.ensureHost();
    host.innerHTML = '';
    const wrapper = document.createElement('span');
    wrapper.className = 'figra-label';
    wrapper.style.position = 'static';
    wrapper.style.display = 'inline-block';
    wrapper.style.fontSize = `${fontSize}px`;
    wrapper.style.lineHeight = '1';

    const baselineProbe = document.createElement('span');
    baselineProbe.style.display = 'inline-block';
    baselineProbe.style.width = '0px';
    baselineProbe.style.height = '0px';
    baselineProbe.style.verticalAlign = 'baseline';

    const mathNode = document.createElement('span');
    mathNode.style.display = 'inline-block';
    mathNode.innerHTML = katex.renderToString(latex, {
      throwOnError: false,
      displayMode: false,
      output: 'html',
    });

    wrapper.appendChild(baselineProbe);
    wrapper.appendChild(mathNode);
    host.appendChild(wrapper);

    const mathRect = mathNode.getBoundingClientRect();
    const baseRect = baselineProbe.getBoundingClientRect();

    const width = Math.max(4, Math.ceil(mathRect.width + 2));
    const rawAscent = baseRect.top - mathRect.top;
    const rawDescent = mathRect.bottom - baseRect.top;

    const ascent = Number.isFinite(rawAscent) && rawAscent > 2 ? rawAscent : fontSize * 0.85;
    const descent = Number.isFinite(rawDescent) && rawDescent > 1 ? rawDescent : fontSize * 0.28;

    const measured: MeasuredLabelInput = {
      latex,
      font_size: fontSize,
      width,
      ascent,
      descent,
    };
    this.cache.set(key, measured);
    return measured;
  }

  dispose(): void {
    this.disposed = true;
    this.fontListeners.clear();
    this.host?.remove();
    this.host = null;
  }
}
