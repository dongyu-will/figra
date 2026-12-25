import 'katex/dist/katex.min.css';
import './demo.css';

import {
  getSharedFigraRuntime,
  registerFigraElement,
  renderMathText,
  type FigraDiagramElement,
  type SceneJson,
  type ThemeMode,
} from 'figra';
import { renderDslStudio, type DslStudioHandle } from './dsl-studio';
import {
  buildGalleryDataset,
  extractParams,
  type GalleryGroupKey,
} from './gallery-data';
import {
  detectInitialLocale,
  getMessages,
  MOON_ICON_SVG,
  resolveText,
  saveLocale,
  SUN_ICON_SVG,
  type Locale,
} from './i18n';
import { decodePlaygroundHash } from './share';

type TopTab = 'gallery' | 'dsl';

const THEME_STORAGE_KEY = 'figra.playground.theme';

function readStoredTheme(): 'light' | 'dark' | null {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    return saved === 'light' || saved === 'dark' ? saved : null;
  } catch {
    return null;
  }
}

function writeStoredTheme(theme: 'light' | 'dark' | null): void {
  try {
    if (theme === null) {
      window.localStorage.removeItem(THEME_STORAGE_KEY);
    } else {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    }
  } catch {
  }
}

function getSystemTheme(): 'light' | 'dark' {
  return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function syncDocumentTheme(theme: ThemeMode, hasOverride: boolean): void {
  document.documentElement.classList.toggle('dark', theme === 'dark');
  document.body.classList.toggle('dark', theme === 'dark');
  const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (meta) {
    meta.content = hasOverride ? (theme === 'dark' ? 'dark' : 'light') : 'light dark';
  }
}

async function bootstrap(): Promise<void> {
  registerFigraElement('figra-diagram');

  const statusEl = document.getElementById('status-banner')!;
  const galleryEl = document.getElementById('gallery')!;
  const taglineEl = document.getElementById('brand-tagline');
  const docsLink = document.getElementById('docs-link');
  const langBtn = document.getElementById('lang-toggle') as HTMLButtonElement;
  const themeBtn = document.getElementById('theme-toggle') as HTMLButtonElement;
  const widthGroup = document.getElementById('width-controls')!;
  const tabGroup = document.getElementById('tab-controls')!;

  const shared = decodePlaygroundHash(window.location.hash);
  const queryTab = new URLSearchParams(window.location.search).get('tab');

  let currentTab: TopTab = shared
    ? 'dsl'
    : queryTab === 'gallery' || queryTab === 'dsl'
      ? queryTab
      : 'dsl';
  let currentGroup: GalleryGroupKey = 'stemShowcase8';

  const storedTheme = readStoredTheme();
  const explicitSharedTheme = shared?.theme === 'light' || shared?.theme === 'dark' ? shared.theme : null;
  let hasSharedThemeLock = Boolean(explicitSharedTheme);
  let hasThemeOverride = Boolean(explicitSharedTheme ?? storedTheme);
  let currentTheme: ThemeMode = explicitSharedTheme ?? storedTheme ?? getSystemTheme();
  let currentLocale: Locale = detectInitialLocale();
  let currentWidth: number | null = null;
  let activeElements: FigraDiagramElement[] = [];
  let activeDslStudio: DslStudioHandle | null = null;

  saveLocale(currentLocale);
  syncDocumentTheme(currentTheme, hasThemeOverride);

  const syncHeaderChrome = (): void => {
    const msg = getMessages(currentLocale);
    document.title = msg.docTitle;
    if (taglineEl) taglineEl.textContent = msg.tagline;
    if (docsLink) docsLink.textContent = msg.docsLink;

    tabGroup.setAttribute('aria-label', msg.tabAria);
    widthGroup.setAttribute('aria-label', msg.widthAria);
    const dslTabBtn = tabGroup.querySelector('button[data-tab="dsl"]');
    const galleryTabBtn = tabGroup.querySelector('button[data-tab="gallery"]');
    if (dslTabBtn) dslTabBtn.textContent = msg.tabPlayground;
    if (galleryTabBtn) galleryTabBtn.textContent = msg.tabGallery;
    const autoWidthBtn = widthGroup.querySelector('button[data-width="auto"]');
    if (autoWidthBtn) autoWidthBtn.textContent = msg.widthAuto;

    langBtn.textContent = msg.langToggleLabel;
    langBtn.setAttribute('aria-label', msg.langToggleAria);
    langBtn.title = msg.langToggleAria;

    themeBtn.innerHTML = currentTheme === 'dark' ? SUN_ICON_SVG : MOON_ICON_SVG;
    const themeLabel = currentTheme === 'dark' ? msg.themeToLight : msg.themeToDark;
    themeBtn.setAttribute('aria-label', themeLabel);
    themeBtn.title = themeLabel;
  };
  syncHeaderChrome();

  const syncTabButtons = (): void => {
    tabGroup.querySelectorAll('button[data-tab]').forEach((b) => {
      const active = b.getAttribute('data-tab') === currentTab;
      b.classList.toggle('active', active);
      b.setAttribute('aria-pressed', String(active));
    });
  };
  syncTabButtons();

  const applyTheme = (nextTheme: ThemeMode, override: boolean): void => {
    currentTheme = nextTheme;
    hasThemeOverride = override;
    syncDocumentTheme(currentTheme, hasThemeOverride);
    syncHeaderChrome();
    for (const el of activeElements) {
      el.theme = currentTheme;
    }
    activeDslStudio?.setTheme(currentTheme);
  };

  let runtime: Awaited<ReturnType<typeof getSharedFigraRuntime>>;
  try {
    runtime = await getSharedFigraRuntime();
    statusEl.hidden = true;
    statusEl.textContent = '';
  } catch (err) {
    const msg = getMessages(currentLocale);
    statusEl.hidden = false;
    statusEl.classList.add('error');
    statusEl.textContent = msg.initFailed(err instanceof Error ? err.message : String(err));
    console.error(err);
    return;
  }

  const dataset = buildGalleryDataset(runtime);
  let selectedPresetId = shared?.presetId ?? dataset.presets[0]?.id ?? '';
  let currentDslSource = shared?.dsl ?? dataset.presets[0]?.source ?? '';

  function buildInteractiveBar(
    diagramEl: FigraDiagramElement,
    scene: SceneJson,
    defaultHint: string,
  ): HTMLDivElement {
    const bar = document.createElement('div');
    bar.className = 'interactive-bar';

    const params = extractParams(scene);
    if (params.length > 0) {
      const sliderList = document.createElement('div');
      sliderList.className = 'slider-list';
      let sliderRaf = 0;
      const pendingParams = new Map<string, number>();
      const flushPendingParams = (): void => {
        sliderRaf = 0;
        if (!diagramEl.isConnected || pendingParams.size === 0) {
          pendingParams.clear();
          return;
        }
        const entries = Array.from(pendingParams.entries());
        pendingParams.clear();
        for (const [id, value] of entries) {
          diagramEl.setParam(id, value);
        }
      };
      for (const p of params) {
        const item = document.createElement('div');
        item.className = 'slider-item';
        const lbl = document.createElement('label');
        lbl.textContent = p.id;
        const input = document.createElement('input');
        input.type = 'range';
        input.min = String(p.min ?? -5);
        input.max = String(p.max ?? 5);
        input.step = String(p.step ?? 0.05);
        input.value = String(p.value);
        input.dataset.paramId = p.id;
        const valSpan = document.createElement('span');
        valSpan.className = 'slider-val';
        valSpan.textContent = p.value.toFixed(2);
        input.addEventListener('input', () => {
          const v = Number(input.value);
          valSpan.textContent = v.toFixed(2);
          pendingParams.set(p.id, v);
          if (sliderRaf === 0) {
            sliderRaf = window.requestAnimationFrame(flushPendingParams);
          }
        });
        item.append(lbl, input, valSpan);
        sliderList.appendChild(item);
      }
      bar.appendChild(sliderList);
    } else {
      const hint = document.createElement('span');
      hint.className = 'hint-text';
      hint.textContent = defaultHint;
      bar.appendChild(hint);
    }

    const resetBtn = document.createElement('button');
    resetBtn.type = 'button';
    resetBtn.className = 'card-btn';
    resetBtn.textContent = getMessages(currentLocale).reset;
    resetBtn.addEventListener('click', () => {
      diagramEl.resetViewport();
    });
    bar.appendChild(resetBtn);
    return bar;
  }

  function renderGallery(): void {
    const msg = getMessages(currentLocale);
    activeDslStudio = null;
    if (currentTab === 'dsl') {
      activeElements = [];
      activeDslStudio = renderDslStudio({
        galleryEl,
        statusEl,
        runtime,
        presets: dataset.presets,
        selectedPresetId,
        currentDslSource,
        theme: currentTheme,
        locale: currentLocale,
        width: currentWidth,
        activeElements,
        buildInteractiveBar,
        onStateChange: (presetId, dslSource) => {
          selectedPresetId = presetId;
          currentDslSource = dslSource;
        },
      });
      return;
    }

    galleryEl.innerHTML = '';
    galleryEl.className = '';
    activeElements = [];

    const toolbar = document.createElement('div');
    toolbar.className = 'gallery-toolbar';
    const groupBar = document.createElement('div');
    groupBar.className = 'btn-group gallery-tabs-scroll scroller';
    groupBar.setAttribute('aria-label', msg.galleryGroupAria);

    (Object.keys(msg.groups) as GalleryGroupKey[]).forEach((key) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.dataset.group = key;
      btn.textContent = msg.groups[key];
      const active = key === currentGroup;
      if (active) btn.classList.add('active');
      btn.setAttribute('aria-pressed', String(active));
      btn.addEventListener('click', () => {
        if (currentGroup === key) return;
        currentGroup = key;
        renderGallery();
      });
      groupBar.appendChild(btn);
    });
    toolbar.appendChild(groupBar);
    galleryEl.appendChild(toolbar);

    const activeGroupBtn = groupBar.querySelector<HTMLButtonElement>('button.active');
    activeGroupBtn?.scrollIntoView({ block: 'nearest', inline: 'nearest' });

    const gridEl = document.createElement('div');
    gridEl.className = 'gallery';
    galleryEl.appendChild(gridEl);

    const list = dataset.getGroup(currentGroup);
    const cardsFrag = document.createDocumentFragment();

    for (const fig of list) {
      const card = document.createElement('article');
      card.className = 'card';
      card.dataset.figureId = fig.id;

      const header = document.createElement('div');
      header.className = 'card-header';

      const titleWrap = document.createElement('div');
      const titleRow = document.createElement('div');
      titleRow.className = 'card-title-row';

      const h2 = document.createElement('h2');
      h2.className = 'card-title';
      h2.textContent = resolveText(fig.title, currentLocale);
      titleRow.appendChild(h2);

      if (fig.qualityStatus) {
        const qPill = document.createElement('span');
        qPill.className = `quality-pill ${fig.qualityStatus}`;
        qPill.textContent = msg.qualityStatus[fig.qualityStatus];
        titleRow.appendChild(qPill);
      }

      titleWrap.appendChild(titleRow);
      if (fig.subtitle) {
        const sub = document.createElement('p');
        sub.className = 'card-sub';
        sub.textContent = resolveText(fig.subtitle, currentLocale);
        titleWrap.appendChild(sub);
      }

      const cardActions = document.createElement('div');
      cardActions.className = 'dsl-actions';

      if (fig.dsl) {
        const openPlaygroundBtn = document.createElement('button');
        openPlaygroundBtn.type = 'button';
        openPlaygroundBtn.className = 'card-btn';
        openPlaygroundBtn.textContent = msg.edit;
        openPlaygroundBtn.addEventListener('click', () => {
          selectedPresetId = fig.id;
          currentDslSource = fig.dsl!;
          currentTab = 'dsl';
          syncTabButtons();
          renderGallery();
        });
        cardActions.appendChild(openPlaygroundBtn);
      }

      const editBtn = document.createElement('button');
      editBtn.type = 'button';
      editBtn.className = 'card-btn';
      editBtn.textContent = fig.dsl ? 'DSL' : 'JSON';
      cardActions.appendChild(editBtn);

      header.append(titleWrap, cardActions);
      card.appendChild(header);

      if (fig.stem) {
        const stemEl = document.createElement('div');
        stemEl.className = 'question-stem';
        renderMathText(stemEl, resolveText(fig.stem, currentLocale));
        card.appendChild(stemEl);
      }

      const stage = document.createElement('div');
      stage.className = 'stage';

      const diagramEl = document.createElement('figra-diagram') as FigraDiagramElement;
      diagramEl.theme = currentTheme;
      diagramEl.width = currentWidth;
      diagramEl.interactive = Boolean(fig.interactive);
      diagramEl.lightbox = true;
      diagramEl.scene = fig.scene;

      let pendingScene: SceneJson = fig.scene;
      let renderedBarScene: SceneJson | null = null;
      let barSlot: HTMLDivElement | null = null;
      const defaultHint = fig.scene.camera3d ? msg.hint3d : msg.hint2d;

      if (fig.interactive) {
        barSlot = document.createElement('div');
        barSlot.appendChild(buildInteractiveBar(diagramEl, fig.scene, defaultHint));
        renderedBarScene = fig.scene;
        card.appendChild(barSlot);
      }

      const editorWrap = document.createElement('div');
      editorWrap.className = 'editor-wrap';
      const textarea = document.createElement('textarea');
      textarea.className = 'json-editor';
      textarea.value = fig.dsl ?? JSON.stringify(fig.scene, null, 2);
      const errEl = document.createElement('div');
      errEl.className = 'editor-err';
      editorWrap.append(textarea, errEl);

      diagramEl.addEventListener('figra-rendered', () => {
        errEl.textContent = '';
        if (barSlot && pendingScene !== renderedBarScene) {
          barSlot.innerHTML = '';
          const hint = pendingScene.camera3d ? msg.hint3d : msg.hint2d;
          barSlot.appendChild(buildInteractiveBar(diagramEl, pendingScene, hint));
          renderedBarScene = pendingScene;
        }
      });

      diagramEl.addEventListener('figra-error', (ev) => {
        const detail = (ev as CustomEvent<Error>).detail;
        errEl.textContent = detail.message;
      });

      stage.appendChild(diagramEl);
      activeElements.push(diagramEl);

      editBtn.addEventListener('click', () => {
        editorWrap.classList.toggle('open');
      });

      let timer: number | undefined;
      textarea.addEventListener('input', () => {
        window.clearTimeout(timer);
        timer = window.setTimeout(() => {
          try {
            const parsed = fig.dsl
              ? runtime.wasm.compileDsl(textarea.value)
              : (JSON.parse(textarea.value) as SceneJson);
            pendingScene = parsed;
            diagramEl.scene = parsed;
            errEl.textContent = '';
          } catch (err) {
            errEl.textContent = err instanceof Error ? err.message : String(err);
          }
        }, 120);
      });

      card.append(stage, editorWrap);
      cardsFrag.appendChild(card);
    }
    gridEl.appendChild(cardsFrag);
  }

  tabGroup.addEventListener('click', (ev) => {
    const btn = (ev.target as HTMLElement).closest('button[data-tab]');
    if (!btn) return;
    const nextTab = btn.getAttribute('data-tab') as TopTab;
    if (nextTab === currentTab) return;
    currentTab = nextTab;
    syncTabButtons();
    renderGallery();
  });

  langBtn.addEventListener('click', () => {
    currentLocale = currentLocale === 'zh' ? 'en' : 'zh';
    saveLocale(currentLocale);
    syncHeaderChrome();
    renderGallery();
  });

  themeBtn.addEventListener('click', () => {
    hasSharedThemeLock = false;
    const targetTheme: 'light' | 'dark' = currentTheme === 'light' ? 'dark' : 'light';
    const systemTheme = getSystemTheme();
    if (targetTheme === systemTheme) {
      writeStoredTheme(null);
      applyTheme(targetTheme, false);
    } else {
      writeStoredTheme(targetTheme);
      applyTheme(targetTheme, true);
    }
  });

  const mediaQuery = window.matchMedia?.('(prefers-color-scheme: dark)');
  mediaQuery?.addEventListener('change', (ev) => {
    if (hasSharedThemeLock || readStoredTheme() !== null) return;
    applyTheme(ev.matches ? 'dark' : 'light', false);
  });

  window.addEventListener('storage', (ev) => {
    if (hasSharedThemeLock || ev.key !== THEME_STORAGE_KEY) return;
    const updated = ev.newValue === 'light' || ev.newValue === 'dark' ? ev.newValue : null;
    applyTheme(updated ?? getSystemTheme(), updated !== null);
  });

  widthGroup.addEventListener('click', (ev) => {
    const btn = (ev.target as HTMLElement).closest('button[data-width]');
    if (!btn) return;
    widthGroup.querySelectorAll('button').forEach((b) => {
      const active = b === btn;
      b.classList.toggle('active', active);
      b.setAttribute('aria-pressed', String(active));
    });
    const raw = btn.getAttribute('data-width');
    currentWidth = raw && raw !== 'auto' ? Number(raw) : null;
    for (const el of activeElements) {
      el.width = currentWidth;
    }
  });

  renderGallery();
}

void bootstrap();
