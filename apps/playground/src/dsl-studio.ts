import type {
  AuditDslResult,
  FigraDiagramElement,
  FigraRuntime,
  SceneJson,
  ThemeMode,
} from 'figra';
import type { DslPreset } from './gallery-data';
import { getMessages, resolveText, type Locale } from './i18n';
import { encodePlaygroundHash } from './share';

export interface DslStudioHandle {
  setTheme: (theme: ThemeMode) => void;
}

export function renderDslStudio(options: {
  galleryEl: HTMLElement;
  statusEl: HTMLElement;
  runtime: FigraRuntime;
  presets: DslPreset[];
  selectedPresetId: string;
  currentDslSource: string;
  theme: ThemeMode;
  locale: Locale;
  width: number | null;
  activeElements: FigraDiagramElement[];
  buildInteractiveBar: (
    diagramEl: FigraDiagramElement,
    scene: SceneJson,
    defaultHint: string,
  ) => HTMLDivElement;
  onStateChange: (presetId: string, dslSource: string) => void;
}): DslStudioHandle {
  const { galleryEl, statusEl, runtime, presets, activeElements, buildInteractiveBar } = options;
  const msg = getMessages(options.locale);
  let selectedPresetId = options.selectedPresetId;
  let currentDslSource = options.currentDslSource;
  let activeTheme: ThemeMode = options.theme;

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
  presetSelect.setAttribute('aria-label', msg.presetAria);
  const hasMatchingPreset = presets.some((p) => p.id === selectedPresetId);
  if (!hasMatchingPreset && selectedPresetId) {
    const customOpt = document.createElement('option');
    customOpt.value = '__custom__';
    customOpt.textContent = msg.galleryImport(selectedPresetId);
    customOpt.selected = true;
    presetSelect.appendChild(customOpt);
  }
  for (const preset of presets) {
    const opt = document.createElement('option');
    opt.value = preset.id;
    opt.textContent = resolveText(preset.name, options.locale);
    if (hasMatchingPreset && preset.id === selectedPresetId) opt.selected = true;
    presetSelect.appendChild(opt);
  }

  const actions = document.createElement('div');
  actions.className = 'dsl-actions';

  const shareBtn = document.createElement('button');
  shareBtn.type = 'button';
  shareBtn.className = 'card-btn';
  shareBtn.textContent = msg.share;

  const copyMdBtn = document.createElement('button');
  copyMdBtn.type = 'button';
  copyMdBtn.className = 'card-btn';
  copyMdBtn.textContent = msg.copyMd;

  const copySvgBtn = document.createElement('button');
  copySvgBtn.type = 'button';
  copySvgBtn.className = 'card-btn';
  copySvgBtn.textContent = msg.copySvg;

  const copyDslBtn = document.createElement('button');
  copyDslBtn.type = 'button';
  copyDslBtn.className = 'card-btn';
  copyDslBtn.textContent = msg.copyDsl;

  const toggleJsonBtn = document.createElement('button');
  toggleJsonBtn.type = 'button';
  toggleJsonBtn.className = 'card-btn';
  toggleJsonBtn.textContent = msg.json;

  const exportSvgBtn = document.createElement('button');
  exportSvgBtn.type = 'button';
  exportSvgBtn.className = 'card-btn';
  exportSvgBtn.textContent = msg.saveSvg;

  const exportPngBtn = document.createElement('button');
  exportPngBtn.type = 'button';
  exportPngBtn.className = 'card-btn';
  exportPngBtn.textContent = msg.savePng;

  actions.append(
    shareBtn,
    copyMdBtn,
    copySvgBtn,
    copyDslBtn,
    toggleJsonBtn,
    exportSvgBtn,
    exportPngBtn,
  );
  toolbar.append(presetSelect, actions);

  const dslInput = document.createElement('textarea');
  dslInput.className = 'dsl-editor';
  dslInput.spellcheck = false;
  dslInput.value = currentDslSource;

  const auditBar = document.createElement('div');
  auditBar.className = 'dsl-audit-bar';
  const auditPill = document.createElement('span');
  auditPill.className = 'quality-pill pass';
  auditPill.textContent = msg.qualityStatus.pass;
  const auditSummary = document.createElement('span');
  auditSummary.className = 'dsl-audit-summary';
  auditBar.append(auditPill, auditSummary);

  const auditList = document.createElement('div');
  auditList.className = 'dsl-audit-list';

  const jsonDrawer = document.createElement('pre');
  jsonDrawer.className = 'dsl-json-drawer';

  leftPane.append(toolbar, dslInput, auditBar, auditList, jsonDrawer);

  const rightPane = document.createElement('div');
  rightPane.className = 'dsl-preview-pane';

  const stage = document.createElement('div');
  stage.className = 'stage';

  const diagramEl = document.createElement('figra-diagram') as FigraDiagramElement;
  diagramEl.theme = activeTheme;
  diagramEl.width = options.width;
  diagramEl.interactive = true;
  diagramEl.lightbox = true;
  stage.appendChild(diagramEl);
  activeElements.push(diagramEl);

  const barSlot = document.createElement('div');
  rightPane.append(stage, barSlot);

  let lastCompiledJson = '';
  let isPreviewSynced = false;

  const setExportControlsEnabled = (enabled: boolean): void => {
    isPreviewSynced = enabled;
    copySvgBtn.disabled = !enabled;
    exportSvgBtn.disabled = !enabled;
    exportPngBtn.disabled = !enabled;
  };
  setExportControlsEnabled(false);

  const flashButtonLabel = (btn: HTMLButtonElement, tempLabel: string, origLabel: string): void => {
    btn.textContent = tempLabel;
    window.setTimeout(() => {
      btn.textContent = origLabel;
    }, 1200);
  };

  const copyWithFeedback = async (
    text: string,
    btn: HTMLButtonElement,
    okLabel: string,
    origLabel: string,
  ): Promise<void> => {
    if (!navigator.clipboard?.writeText) {
      flashButtonLabel(btn, msg.copyManual, origLabel);
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      flashButtonLabel(btn, okLabel, origLabel);
    } catch {
      flashButtonLabel(btn, msg.copyFailed, origLabel);
    }
  };

  const renderAuditFeedback = (audited: AuditDslResult): void => {
    auditList.innerHTML = '';

    if (!audited.compile.ok) {
      auditPill.className = 'quality-pill fail';
      auditPill.textContent = msg.statusCompileErr;
      auditSummary.textContent = msg.compileErrors(audited.compile.errors.length);
      for (const err of audited.compile.errors) {
        const item = document.createElement('div');
        item.className = 'dsl-audit-item error';
        const sug = err.suggestions?.length ? msg.suggestionInline(err.suggestions) : '';
        const hint = err.hint ? msg.hintInline(err.hint) : '';
        item.textContent = `L${err.line}:${err.column} [${err.code}] ${err.message}${hint}${sug}`;
        auditList.appendChild(item);
      }
      return;
    }

    if (audited.runtime_error) {
      auditPill.className = 'quality-pill fail';
      auditPill.textContent = msg.statusRuntimeErr;
      auditSummary.textContent = audited.runtime_error;
      return;
    }

    const quality = audited.quality;
    if (quality) {
      auditPill.className = `quality-pill ${quality.status}`;
      auditPill.textContent = msg.qualityStatus[quality.status];
      auditSummary.textContent = msg.auditSummary(
        quality.metrics.visible_node_count,
        quality.metrics.label_count,
        quality.metrics.label_overlap_pairs,
      );
      for (const issue of quality.issues) {
        const item = document.createElement('div');
        item.className = `dsl-audit-item ${issue.severity === 'error' ? 'error' : 'warn'}`;
        const sug = issue.suggestion ? msg.issueSuggestion(issue.suggestion) : '';
        item.textContent = `[${issue.code}] ${issue.message}${sug}`;
        auditList.appendChild(item);
      }
    } else {
      auditPill.className = 'quality-pill pass';
      auditPill.textContent = msg.statusOk;
      auditSummary.textContent = msg.nodeCount(audited.compile.scene?.nodes.length ?? 0);
    }
  };

  const runAuditOnly = (source: string): AuditDslResult | null => {
    try {
      const audited = runtime.wasm.auditDsl(source, { theme: activeTheme });
      renderAuditFeedback(audited);
      return audited;
    } catch (err) {
      const msgText = err instanceof Error ? err.message : String(err);
      auditPill.className = 'quality-pill fail';
      auditPill.textContent = msg.statusError;
      auditSummary.textContent = msgText;
      return null;
    }
  };

  const compileAndRender = (source: string): void => {
    const audited = runAuditOnly(source);
    if (!audited || !audited.compile.ok || !audited.compile.scene) {
      setExportControlsEnabled(false);
      return;
    }
    const compiledScene = audited.compile.scene;
    lastCompiledJson = JSON.stringify(compiledScene, null, 2);
    jsonDrawer.textContent = lastCompiledJson;

    diagramEl.scene = compiledScene;
    setExportControlsEnabled(true);
    barSlot.innerHTML = '';
    const hint = compiledScene.camera3d ? msg.hint3d : msg.hint2d;
    barSlot.appendChild(buildInteractiveBar(diagramEl, compiledScene, hint));

    statusEl.classList.remove('error');
    statusEl.hidden = true;
    statusEl.textContent = '';
  };

  diagramEl.addEventListener('figra-error', (ev) => {
    setExportControlsEnabled(false);
    const detail = (ev as CustomEvent<Error>).detail;
    auditPill.className = 'quality-pill fail';
    auditPill.textContent = msg.statusError;
    auditSummary.textContent = detail.message;
  });

  presetSelect.addEventListener('change', () => {
    const next = presets.find((p) => p.id === presetSelect.value);
    if (!next) return;
    selectedPresetId = next.id;
    currentDslSource = next.source;
    options.onStateChange(selectedPresetId, currentDslSource);
    dslInput.value = next.source;
    compileAndRender(next.source);
  });

  let dslTimer: number | undefined;
  dslInput.addEventListener('input', () => {
    setExportControlsEnabled(false);
    currentDslSource = dslInput.value;
    options.onStateChange(selectedPresetId, currentDslSource);
    window.clearTimeout(dslTimer);
    dslTimer = window.setTimeout(() => {
      compileAndRender(dslInput.value);
    }, 100);
  });

  shareBtn.addEventListener('click', () => {
    const hash = encodePlaygroundHash({
      dsl: dslInput.value,
      theme: activeTheme,
      presetId: selectedPresetId,
    });
    window.history.replaceState(null, '', hash);
    void copyWithFeedback(window.location.href, shareBtn, msg.copied, msg.share);
  });

  copyMdBtn.addEventListener('click', () => {
    const mdFence = `\`\`\`figra\n${dslInput.value.trim()}\n\`\`\``;
    void copyWithFeedback(mdFence, copyMdBtn, msg.copied, msg.copyMd);
  });

  copySvgBtn.addEventListener('click', () => {
    if (!isPreviewSynced) return;
    const svg = diagramEl.exportSvg();
    if (!svg) return;
    void copyWithFeedback(svg, copySvgBtn, msg.copied, msg.copySvg);
  });

  copyDslBtn.addEventListener('click', () => {
    void copyWithFeedback(dslInput.value, copyDslBtn, msg.copied, msg.copyDsl);
  });

  toggleJsonBtn.addEventListener('click', () => {
    jsonDrawer.classList.toggle('open');
    toggleJsonBtn.textContent = jsonDrawer.classList.contains('open') ? msg.hideJson : msg.json;
  });

  exportSvgBtn.addEventListener('click', () => {
    if (!isPreviewSynced) return;
    diagramEl.downloadSvg(`${selectedPresetId || 'figra-diagram'}.svg`);
  });

  exportPngBtn.addEventListener('click', () => {
    if (!isPreviewSynced) return;
    void diagramEl.downloadPng(`${selectedPresetId || 'figra-diagram'}.png`);
  });

  studio.append(leftPane, rightPane);
  galleryEl.appendChild(studio);
  compileAndRender(currentDslSource);

  return {
    setTheme(nextTheme: ThemeMode) {
      activeTheme = nextTheme;
      diagramEl.theme = nextTheme;
      runAuditOnly(dslInput.value);
    },
  };
}
