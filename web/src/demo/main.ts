import 'katex/dist/katex.min.css';
import '../workbench/workbench.css';
import './demo.css';

import {
  getSharedFigraRuntime,
  registerFigraElement,
  renderMathText,
  type FigraDiagramElement,
} from '../index';
import type { SceneJson, ThemeMode } from '../sdk/types';
import { mountReviewWorkbench, type ReviewWorkbenchHandle } from '../workbench';
import { renderDslStudio, type DslStudioHandle } from './dsl-studio';
import {
  buildGalleryDataset,
  calculus26Raw,
  extractParams,
  GALLERY_GROUP_LABELS,
  mathSuite16Raw,
  type GalleryGroupKey,
} from './gallery-data';
import { decodePlaygroundHash } from './share';

type TopTab = 'gallery' | 'review' | 'dsl';

async function bootstrap(): Promise<void> {
  registerFigraElement('figra-diagram');

  const statusEl = document.getElementById('status-banner')!;
  const galleryEl = document.getElementById('gallery')!;
  const themeBtn = document.getElementById('theme-toggle') as HTMLButtonElement;
  const widthGroup = document.getElementById('width-controls')!;
  const tabGroup = document.getElementById('tab-controls')!;

  const shared = decodePlaygroundHash(window.location.hash);
  const queryTab = new URLSearchParams(window.location.search).get('tab');

  let currentTab: TopTab = shared
    ? 'dsl'
    : queryTab === 'gallery' || queryTab === 'review' || queryTab === 'dsl'
      ? queryTab
      : 'dsl';
  let currentGroup: GalleryGroupKey = 'calculus26';
  let currentTheme: ThemeMode = shared?.theme ?? 'light';
  let currentWidth: number | null = null;
  let activeElements: FigraDiagramElement[] = [];
  let activeWorkbench: ReviewWorkbenchHandle | null = null;
  let activeDslStudio: DslStudioHandle | null = null;

  if (currentTheme === 'dark') {
    document.body.classList.add('dark');
    themeBtn.textContent = '切换浅色主题';
  }

  const syncTabButtons = (): void => {
    tabGroup.querySelectorAll('button[data-tab]').forEach((b) => {
      b.classList.toggle('active', b.getAttribute('data-tab') === currentTab);
    });
  };
  syncTabButtons();

  let runtime: Awaited<ReturnType<typeof getSharedFigraRuntime>>;
  try {
    runtime = await getSharedFigraRuntime('/figra_wasm.wasm');
  } catch (err) {
    statusEl.classList.add('error');
    statusEl.textContent = `初始化失败：${err instanceof Error ? err.message : String(err)}`;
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
          diagramEl.setParam(p.id, v);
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
    resetBtn.textContent = '复位视图';
    resetBtn.addEventListener('click', () => {
      diagramEl.resetViewport();
    });
    bar.appendChild(resetBtn);
    return bar;
  }

  function renderGallery(): void {
    activeWorkbench?.dispose();
    activeWorkbench = null;
    activeDslStudio = null;
    if (currentTab === 'review') {
      activeElements = [];
      activeWorkbench = mountReviewWorkbench({
        container: galleryEl,
        statusEl,
        runtime,
        datasets: [
          {
            key: 'calculus26',
            label: '微积分基准压测（26 题）',
            rawJsonl: calculus26Raw,
          },
          {
            key: 'mathSuite16',
            label: '通用数学全套（16 题）',
            rawJsonl: mathSuite16Raw,
          },
        ],
        theme: currentTheme,
        width: currentWidth,
      });
      return;
    }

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
    groupBar.className = 'btn-group';
    groupBar.setAttribute('aria-label', '基准分组切换');

    (Object.keys(GALLERY_GROUP_LABELS) as GalleryGroupKey[]).forEach((key) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.dataset.group = key;
      btn.textContent = GALLERY_GROUP_LABELS[key];
      if (key === currentGroup) btn.classList.add('active');
      btn.addEventListener('click', () => {
        if (currentGroup === key) return;
        currentGroup = key;
        renderGallery();
      });
      groupBar.appendChild(btn);
    });
    toolbar.appendChild(groupBar);
    galleryEl.appendChild(toolbar);

    const gridEl = document.createElement('div');
    gridEl.className = 'gallery';
    galleryEl.appendChild(gridEl);

    const list = dataset[currentGroup];
    let renderedCount = 0;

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
      h2.textContent = fig.title;
      titleRow.appendChild(h2);

      if (fig.source) {
        const pill = document.createElement('span');
        pill.className = 'source-pill';
        pill.textContent = fig.source;
        titleRow.appendChild(pill);
      }

      if (fig.qualityStatus) {
        const qPill = document.createElement('span');
        qPill.className = `quality-pill ${fig.qualityStatus}`;
        qPill.textContent = fig.qualityStatus.toUpperCase();
        titleRow.appendChild(qPill);
      }

      const sub = document.createElement('p');
      sub.className = 'card-sub';
      sub.textContent = fig.subtitle;
      titleWrap.append(titleRow, sub);

      const cardActions = document.createElement('div');
      cardActions.className = 'dsl-actions';

      if (fig.dsl) {
        const openPlaygroundBtn = document.createElement('button');
        openPlaygroundBtn.type = 'button';
        openPlaygroundBtn.className = 'card-btn';
        openPlaygroundBtn.textContent = '在 Playground 打开';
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
        renderMathText(stemEl, fig.stem);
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
      const defaultHint = fig.scene.camera3d
        ? '3D 视角：拖拽旋转 · 滚轮缩放 · 双击复位'
        : '拖拽红点 · 拖空白平移 · 滚轮缩放 · 双击复位';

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
          const hint = pendingScene.camera3d
            ? '3D 视角：拖拽旋转 · 滚轮缩放 · 双击复位'
            : '拖拽红点 · 拖空白平移 · 滚轮缩放 · 双击复位';
          barSlot.appendChild(buildInteractiveBar(diagramEl, pendingScene, hint));
          renderedBarScene = pendingScene;
        }
        renderedCount += 1;
        if (renderedCount >= list.length) {
          statusEl.classList.remove('error');
          statusEl.textContent = `已就绪：${GALLERY_GROUP_LABELS[currentGroup]}（共 ${list.length} 张已通过 <figra-diagram> 实时渲染）。`;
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
      gridEl.appendChild(card);
    }
  }

  tabGroup.addEventListener('click', (ev) => {
    const btn = (ev.target as HTMLElement).closest('button[data-tab]');
    if (!btn) return;
    const nextTab = btn.getAttribute('data-tab') as TopTab;
    if (nextTab === currentTab) return;
    currentTab = nextTab;
    tabGroup.querySelectorAll('button').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    renderGallery();
  });

  themeBtn.addEventListener('click', () => {
    currentTheme = currentTheme === 'light' ? 'dark' : 'light';
    document.body.classList.toggle('dark', currentTheme === 'dark');
    themeBtn.textContent = currentTheme === 'dark' ? '切换浅色主题' : '切换深色主题';
    for (const el of activeElements) {
      el.theme = currentTheme;
    }
    activeWorkbench?.setTheme(currentTheme);
    activeDslStudio?.setTheme(currentTheme);
  });

  widthGroup.addEventListener('click', (ev) => {
    const btn = (ev.target as HTMLElement).closest('button[data-width]');
    if (!btn) return;
    widthGroup.querySelectorAll('button').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    const raw = btn.getAttribute('data-width');
    currentWidth = raw && raw !== 'auto' ? Number(raw) : null;
    for (const el of activeElements) {
      el.width = currentWidth;
    }
    activeWorkbench?.setWidth(currentWidth);
  });

  renderGallery();
}

void bootstrap();
