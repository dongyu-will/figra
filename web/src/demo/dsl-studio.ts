import type { FigraDiagramElement, FigraRuntime } from '../sdk/figra-element';
import type { SceneJson, ThemeMode } from '../sdk/types';
import type { DslPreset } from './gallery-data';

export function renderDslStudio(options: {
  galleryEl: HTMLElement;
  statusEl: HTMLElement;
  runtime: FigraRuntime;
  presets: DslPreset[];
  selectedPresetId: string;
  currentDslSource: string;
  theme: ThemeMode;
  width: number | null;
  activeElements: FigraDiagramElement[];
  buildInteractiveBar: (
    diagramEl: FigraDiagramElement,
    scene: SceneJson,
    defaultHint: string,
  ) => HTMLDivElement;
  onStateChange: (presetId: string, dslSource: string) => void;
}): void {
  const { galleryEl, statusEl, runtime, presets, activeElements, buildInteractiveBar } = options;
  let selectedPresetId = options.selectedPresetId;
  let currentDslSource = options.currentDslSource;

  galleryEl.innerHTML = '';
  galleryEl.className = 'dsl-studio-wrap';

  const studio = document.createElement('section');
  studio.className = 'dsl-studio';

  const leftPane = document.createElement('div');
  leftPane.className = 'dsl-pane';

  const toolbar = document.createElement('div');
  toolbar.className = 'dsl-toolbar';

  const presetSelect = document.createElement('select');
  presetSelect.className = 'dsl-select';
  presetSelect.setAttribute('aria-label', 'DSL 模板选择');
  for (const preset of presets) {
    const opt = document.createElement('option');
    opt.value = preset.id;
    opt.textContent = preset.name;
    if (preset.id === selectedPresetId) opt.selected = true;
    presetSelect.appendChild(opt);
  }

  const actions = document.createElement('div');
  actions.className = 'dsl-actions';
  const copyDslBtn = document.createElement('button');
  copyDslBtn.type = 'button';
  copyDslBtn.className = 'card-btn';
  copyDslBtn.textContent = '复制 DSL';

  const copyJsonBtn = document.createElement('button');
  copyJsonBtn.type = 'button';
  copyJsonBtn.className = 'card-btn';
  copyJsonBtn.textContent = '复制 JSON';

  const toggleJsonBtn = document.createElement('button');
  toggleJsonBtn.type = 'button';
  toggleJsonBtn.className = 'card-btn';
  toggleJsonBtn.textContent = '查看编译 JSON';

  const exportSvgBtn = document.createElement('button');
  exportSvgBtn.type = 'button';
  exportSvgBtn.className = 'card-btn';
  exportSvgBtn.textContent = '导出 SVG';

  const exportPngBtn = document.createElement('button');
  exportPngBtn.type = 'button';
  exportPngBtn.className = 'card-btn';
  exportPngBtn.textContent = '导出 PNG';

  actions.append(copyDslBtn, copyJsonBtn, toggleJsonBtn, exportSvgBtn, exportPngBtn);
  toolbar.append(presetSelect, actions);

  const presetDesc = document.createElement('p');
  presetDesc.className = 'card-sub';
  const activePreset = presets.find((p) => p.id === selectedPresetId) ?? presets[0];
  presetDesc.textContent = activePreset?.description ?? '';

  const dslInput = document.createElement('textarea');
  dslInput.className = 'dsl-editor';
  dslInput.spellcheck = false;
  dslInput.value = currentDslSource;

  const diagEl = document.createElement('div');
  diagEl.className = 'dsl-diag';

  const jsonDrawer = document.createElement('pre');
  jsonDrawer.className = 'dsl-json-drawer';

  leftPane.append(toolbar, presetDesc, dslInput, diagEl, jsonDrawer);

  const rightPane = document.createElement('div');
  rightPane.className = 'dsl-preview-pane';

  const stage = document.createElement('div');
  stage.className = 'stage';

  const diagramEl = document.createElement('figra-diagram') as FigraDiagramElement;
  diagramEl.theme = options.theme;
  diagramEl.width = options.width;
  diagramEl.interactive = true;
  diagramEl.lightbox = true;
  stage.appendChild(diagramEl);
  activeElements.push(diagramEl);

  const barSlot = document.createElement('div');
  rightPane.append(stage, barSlot);

  let lastCompiledJson = '';

  const compileAndRender = (source: string): void => {
    try {
      const compiledScene = runtime.wasm.compileDsl(source);
      lastCompiledJson = JSON.stringify(compiledScene, null, 2);
      jsonDrawer.textContent = lastCompiledJson;
      diagEl.classList.remove('error');
      diagEl.textContent = `编译通过 · ${compiledScene.nodes.length} 个图元节点`;

      diagramEl.scene = compiledScene;
      barSlot.innerHTML = '';
      const hint = compiledScene.camera3d
        ? '3D 视角：拖拽旋转 · 滚轮缩放 · 双击复位'
        : '拖拽红点 / 拖空白平移 · 滚轮缩放 · 双击复位';
      barSlot.appendChild(buildInteractiveBar(diagramEl, compiledScene, hint));

      statusEl.classList.remove('error');
      statusEl.textContent = 'DSL 创作工坊：修改左侧 DSL 文本实时编译渲染。';
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      diagEl.classList.add('error');
      diagEl.textContent = msg;
    }
  };

  diagramEl.addEventListener('figra-error', (ev) => {
    const detail = (ev as CustomEvent<Error>).detail;
    diagEl.classList.add('error');
    diagEl.textContent = detail.message;
  });

  presetSelect.addEventListener('change', () => {
    const next = presets.find((p) => p.id === presetSelect.value);
    if (!next) return;
    selectedPresetId = next.id;
    currentDslSource = next.source;
    options.onStateChange(selectedPresetId, currentDslSource);
    dslInput.value = next.source;
    presetDesc.textContent = next.description;
    compileAndRender(next.source);
  });

  let dslTimer: number | undefined;
  dslInput.addEventListener('input', () => {
    currentDslSource = dslInput.value;
    options.onStateChange(selectedPresetId, currentDslSource);
    window.clearTimeout(dslTimer);
    dslTimer = window.setTimeout(() => {
      compileAndRender(dslInput.value);
    }, 100);
  });

  copyDslBtn.addEventListener('click', () => {
    void navigator.clipboard?.writeText(dslInput.value);
    copyDslBtn.textContent = '已复制 DSL';
    window.setTimeout(() => {
      copyDslBtn.textContent = '复制 DSL';
    }, 1200);
  });

  copyJsonBtn.addEventListener('click', () => {
    if (!lastCompiledJson) return;
    void navigator.clipboard?.writeText(lastCompiledJson);
    copyJsonBtn.textContent = '已复制 JSON';
    window.setTimeout(() => {
      copyJsonBtn.textContent = '复制 JSON';
    }, 1200);
  });

  toggleJsonBtn.addEventListener('click', () => {
    jsonDrawer.classList.toggle('open');
    toggleJsonBtn.textContent = jsonDrawer.classList.contains('open')
      ? '收起编译 JSON'
      : '查看编译 JSON';
  });

  exportSvgBtn.addEventListener('click', () => {
    diagramEl.downloadSvg(`${selectedPresetId || 'figra-diagram'}.svg`);
  });

  exportPngBtn.addEventListener('click', () => {
    void diagramEl.downloadPng(`${selectedPresetId || 'figra-diagram'}.png`);
  });

  studio.append(leftPane, rightPane);
  galleryEl.appendChild(studio);
  compileAndRender(currentDslSource);
}
