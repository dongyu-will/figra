import { triggerBlobDownload, triggerSvgDownload } from './export.js';
import type { FigraRuntime } from './figra-element.js';
import { FigraView } from './figra-view.js';
import { ensureFigraBaseStyles } from './styles.js';
import type { LabelVisibility, SceneJson, ThemeMode } from './types.js';

export interface OpenFigraLightboxOptions {
  runtime: FigraRuntime;
  scene: SceneJson;
  theme: ThemeMode;
  labels?: LabelVisibility;
  title?: string;
  onClose?: () => void;
}

export interface FigraLightboxHandle {
  close: () => void;
}

let lightboxSeq = 0;

export function openFigraLightbox(options: OpenFigraLightboxOptions): FigraLightboxHandle {
  if (typeof document === 'undefined' || typeof window === 'undefined') {
    return { close: () => {} };
  }

  ensureFigraBaseStyles();
  lightboxSeq += 1;
  const titleId = `figra-lightbox-title-${lightboxSeq}`;

  const dialog = document.createElement('dialog');
  dialog.className = 'figra-lightbox';
  dialog.setAttribute('closedby', 'any');
  dialog.setAttribute('aria-labelledby', titleId);
  dialog.dataset.figraTheme = options.theme;

  const header = document.createElement('div');
  header.className = 'figra-lightbox-header';

  const heading = document.createElement('h1');
  heading.id = titleId;
  heading.className = 'figra-lightbox-title';
  heading.textContent = options.title ?? 'Interactive Diagram';

  const controls = document.createElement('div');
  controls.className = 'figra-lightbox-controls';

  const resetBtn = document.createElement('button');
  resetBtn.type = 'button';
  resetBtn.className = 'figra-lightbox-btn';
  resetBtn.textContent = 'Reset';

  const svgBtn = document.createElement('button');
  svgBtn.type = 'button';
  svgBtn.className = 'figra-lightbox-btn';
  svgBtn.textContent = 'SVG';

  const pngBtn = document.createElement('button');
  pngBtn.type = 'button';
  pngBtn.className = 'figra-lightbox-btn';
  pngBtn.textContent = 'PNG';

  const LABEL_MODES: readonly LabelVisibility[] = ['all', 'axes', 'none'];
  const LABEL_TITLES: Record<LabelVisibility, string> = {
    all: 'Labels: All',
    axes: 'Labels: Axes',
    none: 'Labels: Off',
  };
  let activeLabels: LabelVisibility = options.labels ?? 'all';
  const labelsBtn = document.createElement('button');
  labelsBtn.type = 'button';
  labelsBtn.className = 'figra-lightbox-btn';
  labelsBtn.textContent = LABEL_TITLES[activeLabels];

  const closeBtn = document.createElement('button');
  closeBtn.type = 'button';
  closeBtn.className = 'figra-lightbox-btn figra-lightbox-close';
  closeBtn.setAttribute('aria-label', 'Close');
  closeBtn.autofocus = true;
  closeBtn.textContent = '×';

  controls.append(labelsBtn, resetBtn, svgBtn, pngBtn, closeBtn);
  header.append(heading, controls);

  const stage = document.createElement('div');
  stage.className = 'figra-lightbox-stage';

  const baseVp = options.scene.viewport;
  const ratio = baseVp.width > 0 ? baseVp.height / baseVp.width : 0.66;
  const maxW = Math.max(320, Math.min(Math.floor(window.innerWidth * 0.84), 920));
  const maxH = Math.max(240, Math.floor(window.innerHeight * 0.68));
  let targetW = maxW;
  let targetH = Math.round(targetW * ratio);
  if (targetH > maxH) {
    targetH = maxH;
    targetW = Math.round(targetH / Math.max(ratio, 0.2));
  }

  const view = new FigraView(stage, {
    wasm: options.runtime.wasm,
    measurer: options.runtime.measurer,
    theme: options.theme,
    labels: activeLabels,
    width: targetW,
    height: targetH,
    interactive: true,
    panZoomEnabled: true,
    scrollGuard: false,
  });
  view.setScene(options.scene);

  labelsBtn.addEventListener('click', () => {
    const idx = LABEL_MODES.indexOf(activeLabels);
    activeLabels = LABEL_MODES[(idx + 1) % LABEL_MODES.length];
    labelsBtn.textContent = LABEL_TITLES[activeLabels];
    view.setLabels(activeLabels);
  });

  const sliders = document.createElement('div');
  sliders.className = 'figra-lightbox-sliders';
  const paramDefs = view.getParamDefs();
  let sliderRaf = 0;
  const pendingParams = new Map<string, number>();
  const flushPendingParams = (): void => {
    sliderRaf = 0;
    if (pendingParams.size === 0) return;
    const entries = Array.from(pendingParams.entries());
    pendingParams.clear();
    for (const [id, value] of entries) {
      view.setParam(id, value);
    }
  };
  if (paramDefs.length > 0) {
    for (const p of paramDefs) {
      const item = document.createElement('label');
      item.className = 'figra-lightbox-slider';
      const name = document.createElement('span');
      name.textContent = p.id;
      const input = document.createElement('input');
      input.type = 'range';
      input.min = String(p.min ?? -5);
      input.max = String(p.max ?? 5);
      input.step = String(p.step ?? 0.05);
      input.value = String(p.value);
      const val = document.createElement('span');
      val.className = 'figra-lightbox-slider-val';
      val.textContent = p.value.toFixed(2);
      input.addEventListener('input', () => {
        const next = Number(input.value);
        val.textContent = next.toFixed(2);
        pendingParams.set(p.id, next);
        if (sliderRaf === 0) {
          sliderRaf = window.requestAnimationFrame(flushPendingParams);
        }
      });
      item.append(name, input, val);
      sliders.appendChild(item);
    }
  }

  dialog.append(header, stage);
  if (paramDefs.length > 0) {
    dialog.appendChild(sliders);
  }
  document.body.appendChild(dialog);

  resetBtn.addEventListener('click', () => {
    view.resetViewport();
  });
  svgBtn.addEventListener('click', () => {
    triggerSvgDownload(view.exportSvg(), 'figra-diagram.svg');
  });
  pngBtn.addEventListener('click', () => {
    void view.exportPng().then((blob) => {
      triggerBlobDownload(blob, 'figra-diagram.png');
    });
  });
  closeBtn.addEventListener('click', () => {
    dialog.close();
  });

  if (typeof HTMLDialogElement !== 'undefined' && !('closedBy' in HTMLDialogElement.prototype)) {
    const isOutside = (ev: PointerEvent): boolean => {
      const r = dialog.getBoundingClientRect();
      return (
        ev.clientX < r.left ||
        ev.clientX > r.right ||
        ev.clientY < r.top ||
        ev.clientY > r.bottom
      );
    };
    let pressedOutside = false;
    dialog.addEventListener('pointerdown', (ev) => {
      pressedOutside = isOutside(ev);
    });
    dialog.addEventListener('pointerup', (ev) => {
      if (pressedOutside && isOutside(ev)) {
        dialog.close();
      }
      pressedOutside = false;
    });
  }

  let cleaned = false;
  const cleanup = (): void => {
    if (cleaned) return;
    cleaned = true;
    if (sliderRaf !== 0) {
      window.cancelAnimationFrame(sliderRaf);
      sliderRaf = 0;
    }
    pendingParams.clear();
    view.dispose();
    dialog.remove();
    options.onClose?.();
  };

  dialog.addEventListener('close', cleanup, { once: true });

  if (typeof dialog.showModal === 'function') {
    dialog.showModal();
  } else {
    dialog.setAttribute('open', '');
  }

  return {
    close: () => {
      if (dialog.open) {
        dialog.close();
      } else {
        cleanup();
      }
    },
  };
}
