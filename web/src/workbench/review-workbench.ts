import type { FigraDiagramElement, FigraRuntime } from '../sdk/figra-element';
import { renderMathText } from '../sdk/math-text';
import type {
  AuditDslResult,
  FigraInteractionDetail,
  QualityStatus,
  ThemeMode,
} from '../sdk/types';
import { createAiConfigModal, isAiConfigured, QUICK_AI_TAGS } from './ai-modal';
import { loadAiRepairConfig, requestAiRepair, type AiRepairConfig } from './ai-repair';
import {
  buildAiRepairPrompt,
  formatDslNum,
  inspectDslNodes,
  parseReviewJsonl,
  patchDslCamera,
  patchDslLabelPos,
  patchDslRange,
  serializeReviewJsonl,
  type ReviewRecord,
  type ReviewStatus,
} from './dsl-writeback';
import { renderElementDock as renderElementDockPane } from './element-dock';
import {
  hashDatasetText,
  loadPersistedMap,
  loadSavedCustomDatasets,
  saveCustomDatasets,
  savePersistedMap,
  storageKey,
  triggerDownload,
  type ReviewDatasetInput,
  type ReviewFilter,
} from './storage';
import { renderViewDock as renderViewDockPane } from './view-dock';

export interface ReviewWorkbenchOptions {
  container: HTMLElement;
  statusEl: HTMLElement;
  runtime: FigraRuntime;
  datasets: ReviewDatasetInput[];
  theme: ThemeMode;
  width: number | null;
}

export interface ReviewWorkbenchHandle {
  setTheme(theme: ThemeMode): void;
  setWidth(width: number | null): void;
  dispose(): void;
}

const STATUS_LABELS: Record<ReviewStatus, string> = {
  pending: '待审',
  approved: '已通过',
  regenerate: '重生成',
  skipped: '已跳过',
};

function effectiveQualityStatus(audit: AuditDslResult | undefined): QualityStatus | 'compile_error' {
  if (!audit) return 'compile_error';
  if (!audit.compile.ok || !audit.compile.scene || audit.runtime_error) return 'compile_error';
  return audit.quality?.status ?? 'pass';
}

function qualityBadgeText(status: QualityStatus | 'compile_error'): string {
  if (status === 'compile_error') return 'ERR';
  return status.toUpperCase();
}

export function mountReviewWorkbench(options: ReviewWorkbenchOptions): ReviewWorkbenchHandle {
  const { container, statusEl, runtime } = options;
  let currentTheme = options.theme;
  let currentWidth = options.width;

  const builtinDatasetKeys = new Set(options.datasets.map((d) => d.key));
  const datasets: ReviewDatasetInput[] = [...options.datasets];
  for (const savedDs of loadSavedCustomDatasets()) {
    if (!builtinDatasetKeys.has(savedDs.key) && !datasets.some((d) => d.key === savedDs.key)) {
      datasets.push(savedDs);
    }
  }
  let activeDatasetKey = datasets[0]?.key ?? 'calculus26';
  let records: ReviewRecord[] = [];
  const auditCache = new Map<string, AuditDslResult>();
  const undoStacks = new Map<string, string[]>();
  let activeFilter: ReviewFilter = 'all';
  let activeId: string | null = null;
  let selectedNodeId: string | null = null;
  let isSourceOpen = false;
  let panZoom2dUnlocked = false;
  let aiConfig: AiRepairConfig = loadAiRepairConfig();
  const selectedAiTags = new Set<string>();
  let aiCandidateDsl: string | null = null;
  let aiCandidateMeta: { datasetKey: string; recordId: string; baseDsl: string; seq: number } | null =
    null;
  let mutationSeq = 0;
  let disposed = false;

  let dslEditTimer: number | undefined;
  let writebackTimer: number | undefined;
  let pendingDslEditCommit: (() => void) | null = null;
  let pendingWritebackCommit: (() => void) | null = null;
  let lastWritebackText = '点击右侧元素按钮即可微调；标注可直接点选或拖拽微移';

  container.innerHTML = '';
  container.className = 'review-workbench';

  // --- Top bar ---
  const topbar = document.createElement('div');
  topbar.className = 'review-topbar';

  const topLeft = document.createElement('div');
  topLeft.className = 'review-topbar-row';

  const datasetSelect = document.createElement('select');
  datasetSelect.className = 'dsl-select review-dataset-select';
  datasetSelect.setAttribute('aria-label', '审阅数据集');

  const rebuildDatasetOptions = (): void => {
    datasetSelect.innerHTML = '';
    for (const ds of datasets) {
      const opt = document.createElement('option');
      opt.value = ds.key;
      opt.textContent = ds.label;
      if (ds.key === activeDatasetKey) opt.selected = true;
      datasetSelect.appendChild(opt);
    }
  };
  rebuildDatasetOptions();

  const filterBar = document.createElement('div');
  filterBar.className = 'btn-group review-filter-group';
  const FILTER_DEFS: Array<{ key: ReviewFilter; label: string }> = [
    { key: 'all', label: '全部' },
    { key: 'issues', label: '告警/失败' },
    { key: 'pending', label: '待审' },
    { key: 'approved', label: '已通过' },
    { key: 'regenerate', label: '重生成' },
    { key: 'skipped', label: '已跳过' },
  ];
  const filterButtons = new Map<ReviewFilter, HTMLButtonElement>();
  for (const def of FILTER_DEFS) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.dataset.filter = def.key;
    if (def.key === activeFilter) btn.classList.add('active');
    filterButtons.set(def.key, btn);
    filterBar.appendChild(btn);
  }

  topLeft.append(datasetSelect, filterBar);

  const topRight = document.createElement('div');
  topRight.className = 'review-topbar-row';

  const progressSummaryEl = document.createElement('span');
  progressSummaryEl.className = 'review-progress-text';

  const fileInput = document.createElement('input');
  fileInput.type = 'file';
  fileInput.accept = '.jsonl,.ndjson,.txt,application/json';
  fileInput.style.display = 'none';

  const importBtn = document.createElement('button');
  importBtn.type = 'button';
  importBtn.className = 'card-btn';
  importBtn.textContent = '导入 JSONL';

  const exportAllBtn = document.createElement('button');
  exportAllBtn.type = 'button';
  exportAllBtn.className = 'card-btn';
  exportAllBtn.textContent = '导出全部 JSONL';

  const exportRegenBtn = document.createElement('button');
  exportRegenBtn.type = 'button';
  exportRegenBtn.className = 'card-btn';
  exportRegenBtn.textContent = '仅导出重生成';

  const aiConfigBtn = document.createElement('button');
  aiConfigBtn.type = 'button';
  aiConfigBtn.className = 'card-btn review-ai-cfg-btn';
  const aiStatusDot = document.createElement('span');
  aiStatusDot.className = 'review-ai-dot';
  const aiCfgText = document.createElement('span');
  aiCfgText.textContent = 'AI 接口设置';
  aiConfigBtn.append(aiStatusDot, aiCfgText);

  const clearBtn = document.createElement('button');
  clearBtn.type = 'button';
  clearBtn.className = 'card-btn';
  clearBtn.textContent = '清空记录';

  topRight.append(
    progressSummaryEl,
    fileInput,
    importBtn,
    exportAllBtn,
    exportRegenBtn,
    aiConfigBtn,
    clearBtn,
  );
  topbar.append(topLeft, topRight);

  // --- Spacious 2-Column Split Grid (Queue + Workspace) ---
  const grid = document.createElement('div');
  grid.className = 'review-grid-v2';

  // Column 1: Queue
  const queuePane = document.createElement('aside');
  queuePane.className = 'review-pane review-queue-pane';
  const queueHeader = document.createElement('div');
  queueHeader.className = 'review-pane-title';
  const queueListEl = document.createElement('div');
  queueListEl.className = 'review-queue';
  queuePane.append(queueHeader, queueListEl);

  // Column 2: Workspace
  const workspacePane = document.createElement('section');
  workspacePane.className = 'review-workspace';

  const headerCard = document.createElement('div');
  headerCard.className = 'review-pane review-header-card';

  const metaHeader = document.createElement('div');
  metaHeader.className = 'review-meta-header';

  const stemBox = document.createElement('div');
  stemBox.className = 'question-stem review-stem-box';

  const solutionBox = document.createElement('div');
  solutionBox.className = 'question-stem review-solution-box';

  const qualityBox = document.createElement('div');
  qualityBox.className = 'review-quality-box';

  headerCard.append(metaHeader, stemBox, solutionBox, qualityBox);

  const visualSplit = document.createElement('div');
  visualSplit.className = 'review-visual-split';

  const canvasCol = document.createElement('div');
  canvasCol.className = 'review-pane review-canvas-col';

  const stage = document.createElement('div');
  stage.className = 'stage review-stage';

  const diagramEl = document.createElement('figra-diagram') as FigraDiagramElement;
  diagramEl.theme = currentTheme;
  diagramEl.width = currentWidth;
  diagramEl.interactive = true;
  diagramEl.labelDraggable = true;
  diagramEl.panZoomEnabled = panZoom2dUnlocked;
  stage.appendChild(diagramEl);

  const writebackBar = document.createElement('div');
  writebackBar.className = 'review-writeback-bar';
  writebackBar.textContent = lastWritebackText;

  const aiCompareBox = document.createElement('div');
  aiCompareBox.className = 'review-ai-compare';
  const aiCompareHead = document.createElement('div');
  aiCompareHead.className = 'review-ai-compare-head';
  const aiCompareTitle = document.createElement('strong');
  aiCompareTitle.textContent = 'AI 修复候选效果对比';
  const aiCompareQuality = document.createElement('span');
  aiCompareQuality.className = 'quality-pill pass';
  const aiCompareBtns = document.createElement('div');
  aiCompareBtns.className = 'dsl-actions';
  const aiAcceptBtn = document.createElement('button');
  aiAcceptBtn.type = 'button';
  aiAcceptBtn.className = 'review-action-btn approve';
  aiAcceptBtn.textContent = '采纳修复';
  const aiDiscardBtn = document.createElement('button');
  aiDiscardBtn.type = 'button';
  aiDiscardBtn.className = 'card-btn';
  aiDiscardBtn.textContent = '放弃';
  aiCompareBtns.append(aiAcceptBtn, aiDiscardBtn);
  aiCompareHead.append(aiCompareTitle, aiCompareQuality, aiCompareBtns);

  const aiCompareStage = document.createElement('div');
  aiCompareStage.className = 'stage review-ai-compare-stage';
  const aiCandidateDiagram = document.createElement('figra-diagram') as FigraDiagramElement;
  aiCandidateDiagram.theme = currentTheme;
  aiCandidateDiagram.width = 420;
  aiCompareStage.appendChild(aiCandidateDiagram);

  const aiCompareErr = document.createElement('div');
  aiCompareErr.className = 'editor-err';

  aiCompareBox.append(aiCompareHead, aiCompareStage, aiCompareErr);
  canvasCol.append(stage, writebackBar, aiCompareBox);

  // Right: Visual Tweak Dock (3 Cards)
  const dockCol = document.createElement('div');
  dockCol.className = 'review-dock';

  const viewCard = document.createElement('div');
  viewCard.className = 'review-dock-card';
  const viewCardTitle = document.createElement('div');
  viewCardTitle.className = 'review-dock-title';
  viewCardTitle.textContent = '视野 / 视角调节';
  const viewCardBody = document.createElement('div');
  viewCardBody.className = 'review-dock-body';
  viewCard.append(viewCardTitle, viewCardBody);

  const elemCard = document.createElement('div');
  elemCard.className = 'review-dock-card';
  const elemCardTitle = document.createElement('div');
  elemCardTitle.className = 'review-dock-title';
  elemCardTitle.textContent = '点选元素微调';
  const nodeChipList = document.createElement('div');
  nodeChipList.className = 'review-chip-list';
  const elemControlsEl = document.createElement('div');
  elemControlsEl.className = 'review-elem-controls';
  elemCard.append(elemCardTitle, nodeChipList, elemControlsEl);

  const aiCard = document.createElement('div');
  aiCard.className = 'review-dock-card';
  const aiCardTitle = document.createElement('div');
  aiCardTitle.className = 'review-dock-title';
  aiCardTitle.textContent = '一句话 AI 返修';

  const aiTagRow = document.createElement('div');
  aiTagRow.className = 'review-tag-row';
  const aiTagButtons = new Map<string, HTMLButtonElement>();
  for (const tag of QUICK_AI_TAGS) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'review-tag-btn';
    btn.textContent = tag;
    btn.addEventListener('click', () => {
      if (selectedAiTags.has(tag)) {
        selectedAiTags.delete(tag);
      } else {
        selectedAiTags.add(tag);
      }
      btn.classList.toggle('active', selectedAiTags.has(tag));
    });
    aiTagButtons.set(tag, btn);
    aiTagRow.appendChild(btn);
  }

  const aiInstructionInput = document.createElement('textarea');
  aiInstructionInput.className = 'review-ai-input';
  aiInstructionInput.rows = 2;
  aiInstructionInput.placeholder = '一句话告诉 AI 怎么改，例如：把 D 往左挪一点，去掉多余虚线...';

  const aiBtnRow = document.createElement('div');
  aiBtnRow.className = 'review-ai-btn-row';
  const aiRepairRunBtn = document.createElement('button');
  aiRepairRunBtn.type = 'button';
  aiRepairRunBtn.className = 'review-action-btn ai-primary';
  aiRepairRunBtn.textContent = 'AI 一键返修';

  const aiCopyPromptBtn = document.createElement('button');
  aiCopyPromptBtn.type = 'button';
  aiCopyPromptBtn.className = 'card-btn';
  aiCopyPromptBtn.textContent = '复制返修 Prompt';

  const aiMarkRegenBtn = document.createElement('button');
  aiMarkRegenBtn.type = 'button';
  aiMarkRegenBtn.className = 'card-btn';
  aiMarkRegenBtn.textContent = '带意见标重生成';

  aiBtnRow.append(aiRepairRunBtn, aiCopyPromptBtn, aiMarkRegenBtn);
  aiCard.append(aiCardTitle, aiTagRow, aiInstructionInput, aiBtnRow);

  dockCol.append(viewCard, elemCard, aiCard);
  visualSplit.append(canvasCol, dockCol);

  // Bottom Decision & Source Bar
  const decisionCard = document.createElement('div');
  decisionCard.className = 'review-pane review-decision-card';

  const utilRow = document.createElement('div');
  utilRow.className = 'review-util-row';
  const noteInput = document.createElement('input');
  noteInput.type = 'text';
  noteInput.className = 'review-note-input';
  noteInput.placeholder = '审阅备注（如：标注遮挡、视角偏陡，导出 JSONL 时自动保留）...';
  utilRow.appendChild(noteInput);

  const actionBar = document.createElement('div');
  actionBar.className = 'review-actions';

  const approveBtn = document.createElement('button');
  approveBtn.type = 'button';
  approveBtn.className = 'review-action-btn approve';
  approveBtn.textContent = '通过 (A)';

  const regenBtn = document.createElement('button');
  regenBtn.type = 'button';
  regenBtn.className = 'review-action-btn regenerate';
  regenBtn.textContent = '标为重生成 (R)';

  const skipBtn = document.createElement('button');
  skipBtn.type = 'button';
  skipBtn.className = 'review-action-btn skipped';
  skipBtn.textContent = '跳过 (S)';

  const undoBtn = document.createElement('button');
  undoBtn.type = 'button';
  undoBtn.className = 'card-btn';
  undoBtn.textContent = '撤销 (Z)';

  const resetDslBtn = document.createElement('button');
  resetDslBtn.type = 'button';
  resetDslBtn.className = 'card-btn';
  resetDslBtn.textContent = '恢复初版';

  const navGroup = document.createElement('div');
  navGroup.className = 'review-nav-btns';
  const prevBtn = document.createElement('button');
  prevBtn.type = 'button';
  prevBtn.className = 'card-btn';
  prevBtn.textContent = '上一题 (K)';
  const nextBtn = document.createElement('button');
  nextBtn.type = 'button';
  nextBtn.className = 'card-btn';
  nextBtn.textContent = '下一题 (J)';
  const toggleSourceBtn = document.createElement('button');
  toggleSourceBtn.type = 'button';
  toggleSourceBtn.className = 'card-btn review-source-toggle';
  toggleSourceBtn.textContent = '</> 查看/编辑 DSL 源码';
  navGroup.append(prevBtn, nextBtn, toggleSourceBtn);

  actionBar.append(approveBtn, regenBtn, skipBtn, undoBtn, resetDslBtn, navGroup);

  const sourceDrawer = document.createElement('div');
  sourceDrawer.className = 'review-source-drawer';

  const sourceDrawerHead = document.createElement('div');
  sourceDrawerHead.className = 'review-editor-toolbar';
  const sourceDrawerLabel = document.createElement('span');
  sourceDrawerLabel.className = 'review-section-label';
  sourceDrawerLabel.textContent = '高级：Figra DSL 源码实时编辑';
  const copyDslBtn = document.createElement('button');
  copyDslBtn.type = 'button';
  copyDslBtn.className = 'card-btn';
  copyDslBtn.textContent = '复制当前 DSL';
  sourceDrawerHead.append(sourceDrawerLabel, copyDslBtn);

  const dslTextarea = document.createElement('textarea');
  dslTextarea.className = 'dsl-editor review-dsl-editor';
  dslTextarea.spellcheck = false;

  const diagBox = document.createElement('div');
  diagBox.className = 'dsl-diag review-diag-box';

  sourceDrawer.append(sourceDrawerHead, dslTextarea, diagBox);
  decisionCard.append(utilRow, actionBar, sourceDrawer);

  workspacePane.append(headerCard, visualSplit, decisionCard);
  grid.append(queuePane, workspacePane);

  // --- Modal 1: Import JSONL ---
  const modalBackdrop = document.createElement('div');
  modalBackdrop.className = 'review-modal-backdrop';
  const modal = document.createElement('div');
  modal.className = 'review-modal';

  const modalHeader = document.createElement('div');
  modalHeader.className = 'review-modal-header';
  const modalTitle = document.createElement('h3');
  modalTitle.textContent = '导入 JSONL 批量审阅数据集';
  const modalCloseBtn = document.createElement('button');
  modalCloseBtn.type = 'button';
  modalCloseBtn.className = 'card-btn';
  modalCloseBtn.textContent = '关闭';
  modalHeader.append(modalTitle, modalCloseBtn);

  const modalHint = document.createElement('p');
  modalHint.className = 'card-sub';
  modalHint.textContent = '支持原始题库 JSONL 或 `figra-cli eval` 导出结果（每行需包含 `dsl` 字段）。';

  const modalFileBtn = document.createElement('button');
  modalFileBtn.type = 'button';
  modalFileBtn.className = 'card-btn';
  modalFileBtn.textContent = '从本地选择 .jsonl 文件';

  const modalNameInput = document.createElement('input');
  modalNameInput.type = 'text';
  modalNameInput.className = 'review-note-input';
  modalNameInput.placeholder = '数据集名称（可选，如：batch_100）';

  const modalTextarea = document.createElement('textarea');
  modalTextarea.className = 'dsl-editor review-modal-textarea';
  modalTextarea.placeholder =
    '{"id":"q1","source":"Calculus","subject":"Parabola","dsl":"size 540 360\\nrange auto\\nf(x) = x^2 on -2..2"}';

  const modalErr = document.createElement('div');
  modalErr.className = 'editor-err';

  const modalFooter = document.createElement('div');
  modalFooter.className = 'review-modal-footer';
  const modalConfirmBtn = document.createElement('button');
  modalConfirmBtn.type = 'button';
  modalConfirmBtn.className = 'review-action-btn approve';
  modalConfirmBtn.textContent = '加载到审阅台';
  modalFooter.append(modalFileBtn, modalConfirmBtn);

  modal.append(modalHeader, modalHint, modalNameInput, modalTextarea, modalErr, modalFooter);
  modalBackdrop.appendChild(modal);

  const setWritebackMessage = (msg: string): void => {
    lastWritebackText = msg;
    writebackBar.textContent = lastWritebackText;
  };

  function syncAiDot(): void {
    const ok = isAiConfigured(aiConfig);
    aiStatusDot.classList.toggle('configured', ok);
    aiConfigBtn.title = ok
      ? `已配置 ${aiConfig.model}`
      : '未配置 API Key（可使用 Prompt 复制/离线重生成）';
  }

  const aiModal = createAiConfigModal({
    getConfig: () => aiConfig,
    setConfig: (cfg) => {
      aiConfig = cfg;
    },
    onSyncDot: syncAiDot,
    onStatusMessage: setWritebackMessage,
  });

  container.append(topbar, grid, modalBackdrop, aiModal.backdrop);
  syncAiDot();

  function savePersistedState(): void {
    savePersistedMap(activeDatasetKey, records);
  }

  function getRecord(id: string | null): ReviewRecord | undefined {
    if (!id) return undefined;
    return records.find((r) => r.id === id);
  }

  function matchesFilter(r: ReviewRecord, filter: ReviewFilter): boolean {
    if (filter === 'all') return true;
    if (filter === 'issues') {
      const q = effectiveQualityStatus(auditCache.get(r.id));
      return q === 'warn' || q === 'fail' || q === 'compile_error';
    }
    return r.review_status === filter;
  }

  function getFilteredRecords(): ReviewRecord[] {
    return records.filter((r) => matchesFilter(r, activeFilter));
  }

  function pushUndo(id: string, prevDsl: string): void {
    const stack = undoStacks.get(id) ?? [];
    if (stack[stack.length - 1] !== prevDsl) {
      stack.push(prevDsl);
      if (stack.length > 50) stack.shift();
      undoStacks.set(id, stack);
    }
  }

  function auditRecord(rec: ReviewRecord): AuditDslResult {
    const res = runtime.wasm.auditDsl(rec.dsl);
    auditCache.set(rec.id, res);
    return res;
  }

  function flushPendingEdits(): void {
    window.clearTimeout(dslEditTimer);
    window.clearTimeout(writebackTimer);
    if (pendingDslEditCommit) {
      const fn = pendingDslEditCommit;
      pendingDslEditCommit = null;
      fn();
    }
    if (pendingWritebackCommit) {
      const fn = pendingWritebackCommit;
      pendingWritebackCommit = null;
      fn();
    }
  }

  function clearAiCandidate(): void {
    aiCandidateDsl = null;
    aiCandidateMeta = null;
    aiCompareBox.classList.remove('open');
    aiCompareErr.textContent = '';
    aiCandidateDiagram.scene = null;
  }

  function showAiCandidate(
    candidateDsl: string,
    meta: { datasetKey: string; recordId: string; baseDsl: string; seq: number },
  ): void {
    aiCandidateDsl = candidateDsl;
    aiCandidateMeta = meta;
    const res = runtime.wasm.auditDsl(candidateDsl);
    const qStatus = effectiveQualityStatus(res);
    aiCompareQuality.className = `quality-pill ${qStatus === 'compile_error' ? 'fail' : qStatus}`;
    aiCompareQuality.textContent = qualityBadgeText(qStatus);

    if (res.compile.ok && res.compile.scene && !res.runtime_error) {
      aiCandidateDiagram.theme = currentTheme;
      aiCandidateDiagram.scene = res.compile.scene;
      aiCompareErr.textContent =
        res.quality && res.quality.issues.length > 0
          ? res.quality.issues.map((i) => `[${i.code}] ${i.message}`).join(' · ')
          : '';
    } else {
      aiCandidateDiagram.scene = null;
      aiCompareErr.textContent =
        res.runtime_error ??
        res.compile.errors.map((e) => `L${e.line}: [${e.code}] ${e.message}`).join('\n');
    }
    aiCompareBox.classList.add('open');
  }

  function renderViewDock(rec: ReviewRecord, audit: AuditDslResult): void {
    renderViewDockPane({
      rec,
      audit,
      diagramEl,
      viewCardTitle,
      viewCardBody,
      panZoom2dUnlocked,
      setPanZoom2dUnlocked: (v) => {
        panZoom2dUnlocked = v;
      },
      getLatestAudit: (id) => auditCache.get(id),
      onStatusMessage: setWritebackMessage,
      applyDslMutation,
    });
  }

  function renderElementDock(rec: ReviewRecord): void {
    renderElementDockPane({
      rec,
      runtime,
      diagramEl,
      nodeChipList,
      elemControlsEl,
      getSelectedNodeId: () => selectedNodeId,
      setSelectedNodeId: (id) => {
        selectedNodeId = id;
      },
      getCachedAudit: (id) => auditCache.get(id),
      onStatusMessage: setWritebackMessage,
      applyDslMutation,
    });
  }

  function renderInspectorAndQuality(rec: ReviewRecord, audit: AuditDslResult): void {
    const qStatus = effectiveQualityStatus(audit);
    metaHeader.innerHTML = '';
    const titleEl = document.createElement('strong');
    titleEl.textContent = rec.subject ? rec.subject : rec.id;
    metaHeader.appendChild(titleEl);

    const idPill = document.createElement('span');
    idPill.className = 'source-pill';
    idPill.textContent = rec.source ? `${rec.source} · ${rec.id}` : rec.id;
    metaHeader.appendChild(idPill);

    const qPill = document.createElement('span');
    qPill.className = `quality-pill ${qStatus === 'compile_error' ? 'fail' : qStatus}`;
    qPill.textContent = qualityBadgeText(qStatus);
    metaHeader.appendChild(qPill);

    const revPill = document.createElement('span');
    revPill.className = `review-decision-pill ${rec.review_status}`;
    revPill.textContent = STATUS_LABELS[rec.review_status];
    metaHeader.appendChild(revPill);

    if (rec.dsl !== rec.originalDsl) {
      const editedPill = document.createElement('span');
      editedPill.className = 'review-edited-pill';
      editedPill.textContent = '已微调';
      metaHeader.appendChild(editedPill);
    }

    if (rec.stem) {
      stemBox.style.display = 'block';
      renderMathText(stemBox, `题干：${rec.stem}`);
    } else {
      stemBox.style.display = 'none';
      stemBox.innerHTML = '';
    }

    if (rec.solution) {
      solutionBox.style.display = 'block';
      renderMathText(solutionBox, `解析：${rec.solution}`);
    } else {
      solutionBox.style.display = 'none';
      solutionBox.innerHTML = '';
    }

    qualityBox.innerHTML = '';
    const qHead = document.createElement('div');
    qHead.className = 'review-quality-head';
    const qTitle = document.createElement('span');
    qTitle.className = 'review-section-label';
    qTitle.textContent =
      audit.quality && audit.quality.issues.length === 0 && audit.compile.ok
        ? '质检 PASS · 无遮挡/无裁切/无空图元'
        : '出图质检报告 (QualityReport)';
    if (audit.quality && audit.quality.issues.length === 0 && audit.compile.ok) {
      qTitle.classList.add('review-quality-ok');
    }
    qHead.appendChild(qTitle);

    if (audit.quality) {
      const m = audit.quality.metrics;
      const metricsSpan = document.createElement('span');
      metricsSpan.className = 'review-metrics-text';
      metricsSpan.textContent = `图元 ${m.rendered_item_count} · 标注 ${m.label_count} · 重叠 ${m.label_overlap_pairs} · 裁切 ${m.label_clipped_count}`;
      qHead.appendChild(metricsSpan);
    }
    qualityBox.appendChild(qHead);

    if (audit.quality && audit.quality.issues.length > 0) {
      const ul = document.createElement('ul');
      ul.className = 'review-issue-list';
      for (const issue of audit.quality.issues) {
        const li = document.createElement('li');
        li.className = `review-issue ${issue.severity}`;
        li.textContent = `[${issue.code}] ${issue.message}${issue.suggestion ? `（建议：${issue.suggestion}）` : ''}`;
        ul.appendChild(li);
      }
      qualityBox.appendChild(ul);
    }

    if (!audit.compile.ok) {
      diagBox.classList.add('error');
      diagBox.textContent = audit.compile.errors
        .map((e) => {
          const sugg = e.suggestions?.length ? ` · 候选: ${e.suggestions.join(', ')}` : '';
          const hint = e.hint ? ` · 提示: ${e.hint}` : '';
          return `L${e.line}:${e.column} [${e.code}] ${e.message}${hint}${sugg}`;
        })
        .join('\n');
    } else if (audit.runtime_error) {
      diagBox.classList.add('error');
      diagBox.textContent = `运行时错误：${audit.runtime_error}`;
    } else {
      diagBox.classList.remove('error');
      const warnCount = audit.compile.warnings.length;
      const warnText = warnCount > 0 ? ` · ${warnCount} 条编译告警` : '';
      diagBox.textContent = `编译通过 · ${audit.compile.scene?.nodes.length ?? 0} 个图元节点${warnText}`;
    }

    const stack = undoStacks.get(rec.id);
    undoBtn.disabled = !stack || stack.length === 0;
    resetDslBtn.disabled = rec.dsl === rec.originalDsl;
  }

  function renderHeaderAndQueue(): void {
    const counts = {
      all: records.length,
      issues: 0,
      pending: 0,
      approved: 0,
      regenerate: 0,
      skipped: 0,
    };
    for (const r of records) {
      const q = effectiveQualityStatus(auditCache.get(r.id));
      if (q === 'warn' || q === 'fail' || q === 'compile_error') counts.issues += 1;
      counts[r.review_status] += 1;
    }

    for (const def of FILTER_DEFS) {
      const btn = filterButtons.get(def.key);
      if (!btn) continue;
      btn.textContent = `${def.label} (${counts[def.key]})`;
      btn.classList.toggle('active', def.key === activeFilter);
    }

    progressSummaryEl.textContent = `通过 ${counts.approved} · 重生成 ${counts.regenerate} · 跳过 ${counts.skipped} · 待审 ${counts.pending}`;

    const filtered = getFilteredRecords();
    queueHeader.textContent = `待审阅队列 (${filtered.length} / ${records.length})`;
    queueListEl.innerHTML = '';

    if (filtered.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'review-queue-empty';
      empty.textContent = '当前筛选条件下没有题目。';
      queueListEl.appendChild(empty);
      return;
    }

    filtered.forEach((rec, idx) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'review-queue-item';
      btn.dataset.recordId = rec.id;
      if (rec.id === activeId) btn.classList.add('active');

      const topRow = document.createElement('div');
      topRow.className = 'review-queue-top';
      const idSpan = document.createElement('span');
      idSpan.className = 'review-queue-id';
      idSpan.textContent = `${idx + 1}. ${rec.id}`;

      const badges = document.createElement('span');
      badges.className = 'review-queue-badges';
      if (rec.dsl !== rec.originalDsl) {
        const dot = document.createElement('span');
        dot.className = 'review-edited-dot';
        dot.title = '已微调';
        badges.appendChild(dot);
      }
      const qStatus = effectiveQualityStatus(auditCache.get(rec.id));
      const qBadge = document.createElement('span');
      qBadge.className = `quality-pill ${qStatus === 'compile_error' ? 'fail' : qStatus}`;
      qBadge.textContent = qualityBadgeText(qStatus);
      const rBadge = document.createElement('span');
      rBadge.className = `review-decision-pill ${rec.review_status}`;
      rBadge.textContent = STATUS_LABELS[rec.review_status];
      badges.append(qBadge, rBadge);
      topRow.append(idSpan, badges);

      const subRow = document.createElement('div');
      subRow.className = 'review-queue-sub';
      subRow.textContent = [rec.source, rec.subject].filter(Boolean).join(' · ') || '未分类题目';

      btn.append(topRow, subRow);
      btn.addEventListener('click', () => {
        selectRecord(rec.id, rec.id !== activeId);
      });
      queueListEl.appendChild(btn);
    });
  }

  function updateButtonStates(rec: ReviewRecord | undefined): void {
    approveBtn.classList.toggle('active', rec?.review_status === 'approved');
    regenBtn.classList.toggle('active', rec?.review_status === 'regenerate');
    skipBtn.classList.toggle('active', rec?.review_status === 'skipped');
    const filtered = getFilteredRecords();
    const idx = rec ? filtered.findIndex((r) => r.id === rec.id) : -1;
    prevBtn.disabled = filtered.length <= 1 || idx <= 0;
    nextBtn.disabled = filtered.length <= 1 || idx === -1 || idx >= filtered.length - 1;
  }

  function selectRecord(id: string | null, resetScene = true): void {
    flushPendingEdits();
    const switching = activeId !== id;
    activeId = id;
    if (switching) {
      selectedNodeId = null;
      selectedAiTags.clear();
      for (const btn of aiTagButtons.values()) btn.classList.remove('active');
      aiInstructionInput.value = '';
      clearAiCandidate();
    }

    const rec = getRecord(id);
    renderHeaderAndQueue();
    updateButtonStates(rec);

    if (!rec) {
      metaHeader.innerHTML = '<strong>未选择题目</strong>';
      stemBox.style.display = 'none';
      solutionBox.style.display = 'none';
      qualityBox.innerHTML = '';
      viewCardBody.innerHTML = '';
      nodeChipList.innerHTML = '';
      elemControlsEl.innerHTML = '';
      dslTextarea.value = '';
      noteInput.value = '';
      diagBox.textContent = '';
      diagramEl.scene = null;
      return;
    }

    const audit = auditCache.get(rec.id) ?? auditRecord(rec);
    if (dslTextarea.value !== rec.dsl) {
      dslTextarea.value = rec.dsl;
    }
    if (noteInput.value !== rec.review_note) {
      noteInput.value = rec.review_note;
    }

    if (resetScene) {
      diagramEl.panZoomEnabled = panZoom2dUnlocked;
      diagramEl.scene = audit.compile.ok && audit.compile.scene ? audit.compile.scene : null;
    }

    renderInspectorAndQuality(rec, audit);
    renderViewDock(rec, audit);
    renderElementDock(rec);

    const activeRow = queueListEl.querySelector<HTMLElement>('.review-queue-item.active');
    activeRow?.scrollIntoView({ block: 'nearest' });

    statusEl.classList.remove('error');
    statusEl.textContent = `M3 批处理审阅台：当前 [${rec.id}] — 零代码点选微调 + 一句话 AI 返修（快捷键 A 通过 / R 重生成 / S 跳过 / J K 切题 / Z 撤销）。`;
  }

  function loadDataset(datasetKey: string): void {
    const ds = datasets.find((d) => d.key === datasetKey);
    if (!ds) return;
    flushPendingEdits();
    activeDatasetKey = ds.key;
    mutationSeq += 1;
    clearAiCandidate();
    auditCache.clear();
    undoStacks.clear();

    const parsed = parseReviewJsonl(ds.rawJsonl);
    const persisted = loadPersistedMap(ds.key);
    for (const r of parsed) {
      const saved = persisted[r.id];
      if (saved) {
        r.dsl = saved.dsl;
        r.review_status = saved.review_status;
        r.review_note = saved.review_note;
      }
      auditRecord(r);
    }
    records = parsed;

    const filtered = getFilteredRecords();
    const firstPending = filtered.find((r) => r.review_status === 'pending') ?? filtered[0] ?? null;
    activeId = null;
    selectRecord(firstPending ? firstPending.id : null, true);
  }

  function applyDecision(status: ReviewStatus, advance = true): void {
    flushPendingEdits();
    const rec = getRecord(activeId);
    if (!rec) return;
    const filteredBefore = getFilteredRecords();
    const currentIdx = filteredBefore.findIndex((r) => r.id === rec.id);

    rec.review_status = status;
    savePersistedState();

    const filteredAfter = getFilteredRecords();
    if (advance && filteredAfter.length > 0) {
      const stillIndex = filteredAfter.findIndex((r) => r.id === rec.id);
      if (stillIndex >= 0) {
        const nextRec = filteredAfter[stillIndex + 1] ?? filteredAfter[stillIndex];
        selectRecord(nextRec.id, nextRec.id !== rec.id);
        return;
      }
      const nextRec =
        filteredBefore[currentIdx + 1] ??
        filteredAfter[Math.min(currentIdx, filteredAfter.length - 1)];
      if (nextRec && filteredAfter.some((r) => r.id === nextRec.id)) {
        selectRecord(nextRec.id, true);
        return;
      }
      selectRecord(filteredAfter[0].id, true);
      return;
    }

    renderHeaderAndQueue();
    const audit = auditCache.get(rec.id) ?? auditRecord(rec);
    renderInspectorAndQuality(rec, audit);
    updateButtonStates(rec);
  }

  function stepRecord(delta: number): void {
    flushPendingEdits();
    const filtered = getFilteredRecords();
    if (filtered.length === 0) return;
    const idx = activeId ? filtered.findIndex((r) => r.id === activeId) : -1;
    const nextIdx = idx === -1 ? 0 : Math.max(0, Math.min(filtered.length - 1, idx + delta));
    const target = filtered[nextIdx];
    if (target && target.id !== activeId) {
      selectRecord(target.id, true);
    }
  }

  function applyDslMutation(
    rec: ReviewRecord,
    nextDsl: string,
    opts: { updateScene: boolean; writebackMessage?: string; pushUndoEntry?: boolean },
  ): void {
    mutationSeq += 1;
    clearAiCandidate();
    if (opts.pushUndoEntry !== false && nextDsl !== rec.dsl) {
      pushUndo(rec.id, rec.dsl);
    }
    rec.dsl = nextDsl;
    if (dslTextarea.value !== nextDsl) {
      dslTextarea.value = nextDsl;
    }
    const audit = auditRecord(rec);
    savePersistedState();

    if (opts.updateScene && audit.compile.ok && audit.compile.scene) {
      diagramEl.scene = audit.compile.scene;
    }
    if (opts.writebackMessage) {
      setWritebackMessage(opts.writebackMessage);
    }

    renderHeaderAndQueue();
    renderInspectorAndQuality(rec, audit);
    renderViewDock(rec, audit);
    renderElementDock(rec);
    updateButtonStates(rec);
  }

  function undoCurrent(): void {
    const rec = getRecord(activeId);
    if (!rec) return;
    const stack = undoStacks.get(rec.id);
    if (!stack || stack.length === 0) return;
    const prev = stack.pop()!;
    applyDslMutation(rec, prev, {
      updateScene: true,
      pushUndoEntry: false,
      writebackMessage: `已撤销上一步微调（${rec.id}）`,
    });
  }

  // --- Event Listeners ---
  datasetSelect.addEventListener('change', () => {
    loadDataset(datasetSelect.value);
  });

  for (const def of FILTER_DEFS) {
    const btn = filterButtons.get(def.key)!;
    btn.addEventListener('click', () => {
      if (activeFilter === def.key) return;
      activeFilter = def.key;
      const filtered = getFilteredRecords();
      if (activeId && filtered.some((r) => r.id === activeId)) {
        renderHeaderAndQueue();
        updateButtonStates(getRecord(activeId));
      } else {
        selectRecord(filtered[0]?.id ?? null, true);
      }
    });
  }

  dslTextarea.addEventListener('input', () => {
    const targetDataset = activeDatasetKey;
    const targetId = activeId;
    if (!targetId) return;
    const nextVal = dslTextarea.value;
    window.clearTimeout(dslEditTimer);
    const commit = (): void => {
      if (disposed || activeDatasetKey !== targetDataset || activeId !== targetId) return;
      const rec = getRecord(targetId);
      if (!rec || nextVal === rec.dsl) return;
      applyDslMutation(rec, nextVal, { updateScene: true });
    };
    pendingDslEditCommit = commit;
    dslEditTimer = window.setTimeout(() => {
      pendingDslEditCommit = null;
      commit();
    }, 100);
  });

  noteInput.addEventListener('input', () => {
    const rec = getRecord(activeId);
    if (!rec) return;
    rec.review_note = noteInput.value;
    savePersistedState();
  });

  undoBtn.addEventListener('click', undoCurrent);

  resetDslBtn.addEventListener('click', () => {
    const rec = getRecord(activeId);
    if (!rec || rec.dsl === rec.originalDsl) return;
    clearAiCandidate();
    applyDslMutation(rec, rec.originalDsl, {
      updateScene: true,
      writebackMessage: `已恢复初始 DSL（${rec.id}）`,
    });
  });

  toggleSourceBtn.addEventListener('click', () => {
    isSourceOpen = !isSourceOpen;
    sourceDrawer.classList.toggle('open', isSourceOpen);
    toggleSourceBtn.classList.toggle('active', isSourceOpen);
    toggleSourceBtn.textContent = isSourceOpen ? '</> 收起 DSL 源码' : '</> 查看/编辑 DSL 源码';
  });

  copyDslBtn.addEventListener('click', () => {
    const rec = getRecord(activeId);
    if (!rec) return;
    void navigator.clipboard?.writeText(rec.dsl).catch(() => {});
    copyDslBtn.textContent = '已复制 DSL';
    window.setTimeout(() => {
      if (!disposed) copyDslBtn.textContent = '复制当前 DSL';
    }, 1200);
  });

  approveBtn.addEventListener('click', () => applyDecision('approved', true));
  regenBtn.addEventListener('click', () => applyDecision('regenerate', true));
  skipBtn.addEventListener('click', () => applyDecision('skipped', true));
  prevBtn.addEventListener('click', () => stepRecord(-1));
  nextBtn.addEventListener('click', () => stepRecord(1));

  // AI Repair Actions
  const buildCurrentPrompt = (rec: ReviewRecord) => {
    const audit = auditCache.get(rec.id);
    return buildAiRepairPrompt({
      dsl: rec.dsl,
      tags: Array.from(selectedAiTags),
      instruction: aiInstructionInput.value,
      qualityIssues: audit?.quality?.issues,
      stem: rec.stem,
    });
  };

  aiCopyPromptBtn.addEventListener('click', () => {
    flushPendingEdits();
    const rec = getRecord(activeId);
    if (!rec) return;
    const prompt = buildCurrentPrompt(rec);
    void navigator.clipboard?.writeText(prompt.fullText).catch(() => {});
    setWritebackMessage(`已复制 ${rec.id} 的完整 AI 返修 Prompt 到剪贴板`);
  });

  aiMarkRegenBtn.addEventListener('click', () => {
    flushPendingEdits();
    const rec = getRecord(activeId);
    if (!rec) return;
    const tagsText = Array.from(selectedAiTags).join('、');
    const inst = aiInstructionInput.value.trim();
    const combined = [tagsText && `[${tagsText}]`, inst].filter(Boolean).join(' ');
    if (combined) {
      rec.review_note = combined;
      noteInput.value = combined;
    }
    setWritebackMessage(`已记录修改意见并标记 ${rec.id} 为「重生成」`);
    applyDecision('regenerate', true);
  });

  aiConfigBtn.addEventListener('click', aiModal.open);

  aiRepairRunBtn.addEventListener('click', async () => {
    flushPendingEdits();
    const rec = getRecord(activeId);
    if (!rec) return;
    if (!isAiConfigured(aiConfig)) {
      setWritebackMessage('请先配置 AI 接口或 API Key，也可点击「复制返修 Prompt」离线使用');
      aiModal.open();
      return;
    }
    const reqMeta = {
      datasetKey: activeDatasetKey,
      recordId: rec.id,
      baseDsl: rec.dsl,
      seq: mutationSeq,
    };
    const prompt = buildCurrentPrompt(rec);
    aiRepairRunBtn.disabled = true;
    aiRepairRunBtn.textContent = '请求 AI 中...';
    try {
      const candidate = await requestAiRepair(aiConfig, prompt);
      const current = getRecord(reqMeta.recordId);
      if (
        disposed ||
        activeDatasetKey !== reqMeta.datasetKey ||
        activeId !== reqMeta.recordId ||
        mutationSeq !== reqMeta.seq ||
        !current ||
        current.dsl !== reqMeta.baseDsl
      ) {
        return;
      }
      showAiCandidate(candidate, reqMeta);
      setWritebackMessage(`AI 已生成 ${reqMeta.recordId} 修复方案，请对比后点击「采纳修复」或「放弃」`);
    } catch (err) {
      if (disposed) return;
      setWritebackMessage(err instanceof Error ? err.message : String(err));
    } finally {
      if (!disposed) {
        aiRepairRunBtn.disabled = false;
        aiRepairRunBtn.textContent = 'AI 一键返修';
      }
    }
  });

  aiAcceptBtn.addEventListener('click', () => {
    flushPendingEdits();
    const rec = getRecord(activeId);
    if (
      !rec ||
      !aiCandidateDsl ||
      !aiCandidateMeta ||
      aiCandidateMeta.datasetKey !== activeDatasetKey ||
      aiCandidateMeta.recordId !== rec.id ||
      aiCandidateMeta.seq !== mutationSeq ||
      aiCandidateMeta.baseDsl !== rec.dsl
    ) {
      clearAiCandidate();
      return;
    }
    const accepted = aiCandidateDsl;
    clearAiCandidate();
    applyDslMutation(rec, accepted, {
      updateScene: true,
      writebackMessage: `已采纳 AI 修复方案（${rec.id}）`,
    });
  });

  aiDiscardBtn.addEventListener('click', () => {
    clearAiCandidate();
    setWritebackMessage('已放弃 AI 候选修复，保留当前版本');
  });

  // Canvas -> UI / DSL listener
  const onDiagramInteraction = (ev: Event): void => {
    const rec = getRecord(activeId);
    if (!rec) return;
    const targetId = rec.id;
    const detail = (ev as CustomEvent<FigraInteractionDetail>).detail;
    if (!detail) return;

    if (detail.type === 'select') {
      const nodes = inspectDslNodes(rec.dsl);
      if (nodes.some((n) => n.id === detail.nodeId)) {
        selectedNodeId = detail.nodeId;
        diagramEl.selectedNode = detail.nodeId;
        renderElementDock(rec);
        setWritebackMessage(
          `已选中元素 "${detail.nodeId}"，可在右侧修改文字、位置、颜色或线型`,
        );
      }
      return;
    }

    if (detail.type === 'label' && detail.committed) {
      pendingWritebackCommit = null;
      window.clearTimeout(writebackTimer);
      selectedNodeId = detail.nodeId;
      diagramEl.selectedNode = detail.nodeId;
      const patched = patchDslLabelPos(rec.dsl, detail.nodeId, detail.dx_px, detail.dy_px);
      if (!patched.matched) {
        setWritebackMessage(
          `未能定位标注 "${detail.nodeId}"，请在下方微调或点「展开源码」查看`,
        );
        return;
      }
      applyDslMutation(rec, patched.dsl, {
        updateScene: true,
        writebackMessage: `已更新 ${detail.nodeId} 标注位置 (${detail.dx_px}, ${detail.dy_px})`,
      });
      return;
    }

    if (detail.type === 'viewport' && detail.committed) {
      const xr = detail.world_x_range;
      const yr = detail.world_y_range;
      const dsKey = activeDatasetKey;
      window.clearTimeout(writebackTimer);
      const commit = (): void => {
        if (disposed || activeDatasetKey !== dsKey || activeId !== targetId) return;
        const current = getRecord(targetId);
        if (!current) return;
        const nextDsl = patchDslRange(current.dsl, xr, yr);
        applyDslMutation(current, nextDsl, {
          updateScene: false,
          writebackMessage: `已更新 2D 视野 x=${formatDslNum(xr[0], 2)}..${formatDslNum(xr[1], 2)}`,
        });
      };
      pendingWritebackCommit = commit;
      writebackTimer = window.setTimeout(() => {
        pendingWritebackCommit = null;
        commit();
      }, 180);
      return;
    }

    if (detail.type === 'camera3d' && detail.committed) {
      const cam = {
        yaw_deg: detail.yaw_deg,
        pitch_deg: detail.pitch_deg,
        zoom: detail.zoom,
        target: detail.target,
      };
      const dsKey = activeDatasetKey;
      window.clearTimeout(writebackTimer);
      const commit = (): void => {
        if (disposed || activeDatasetKey !== dsKey || activeId !== targetId) return;
        const current = getRecord(targetId);
        if (!current) return;
        const nextDsl = patchDslCamera(current.dsl, cam);
        applyDslMutation(current, nextDsl, {
          updateScene: false,
          writebackMessage: `已更新 3D 视角 yaw=${formatDslNum(cam.yaw_deg, 1)}° pitch=${formatDslNum(cam.pitch_deg, 1)}°`,
        });
      };
      pendingWritebackCommit = commit;
      writebackTimer = window.setTimeout(() => {
        pendingWritebackCommit = null;
        commit();
      }, 180);
    }
  };
  diagramEl.addEventListener('figra-interaction', onDiagramInteraction);

  // Import / Export / Clear
  const closeModal = (): void => {
    modalBackdrop.classList.remove('open');
    modalErr.textContent = '';
  };

  importBtn.addEventListener('click', () => {
    modalErr.textContent = '';
    modalBackdrop.classList.add('open');
  });

  modalCloseBtn.addEventListener('click', closeModal);
  modalBackdrop.addEventListener('click', (e) => {
    if (e.target === modalBackdrop) closeModal();
  });

  modalFileBtn.addEventListener('click', () => {
    fileInput.click();
  });

  const importRawJsonl = (rawText: string, labelName?: string): void => {
    const parsed = parseReviewJsonl(rawText);
    if (parsed.length === 0) {
      throw new Error('未解析到包含有效 `dsl` 字段的记录');
    }
    const normalized = rawText.trim();
    const key = `custom_${hashDatasetText(normalized)}`;
    const cleanName = labelName?.trim() || `导入数据集 (${parsed.length} 题)`;
    const existing = datasets.find((d) => d.key === key);
    if (existing) {
      if (labelName?.trim()) existing.label = cleanName;
      existing.rawJsonl = normalized;
    } else {
      datasets.push({ key, label: cleanName, rawJsonl: normalized });
    }
    saveCustomDatasets(datasets, builtinDatasetKeys);
    rebuildDatasetOptions();
    datasetSelect.value = key;
    loadDataset(key);
    closeModal();
  };

  fileInput.addEventListener('change', async () => {
    const file = fileInput.files?.[0];
    if (!file) return;
    try {
      const raw = await file.text();
      importRawJsonl(raw, file.name);
    } catch (err) {
      modalErr.textContent = err instanceof Error ? err.message : String(err);
      modalBackdrop.classList.add('open');
    } finally {
      fileInput.value = '';
    }
  });

  modalConfirmBtn.addEventListener('click', () => {
    try {
      importRawJsonl(modalTextarea.value, modalNameInput.value);
      modalTextarea.value = '';
      modalNameInput.value = '';
    } catch (err) {
      modalErr.textContent = err instanceof Error ? err.message : String(err);
    }
  });

  const qualityMapForExport = (): Map<string, QualityStatus | 'compile_error'> => {
    const map = new Map<string, QualityStatus | 'compile_error'>();
    for (const r of records) {
      map.set(r.id, effectiveQualityStatus(auditCache.get(r.id)));
    }
    return map;
  };

  exportAllBtn.addEventListener('click', () => {
    flushPendingEdits();
    const content = serializeReviewJsonl(records, { qualityById: qualityMapForExport() });
    triggerDownload(`${activeDatasetKey}.reviewed.jsonl`, content);
    setWritebackMessage(`已导出全部 ${records.length} 条记录到 ${activeDatasetKey}.reviewed.jsonl`);
  });

  exportRegenBtn.addEventListener('click', () => {
    flushPendingEdits();
    const content = serializeReviewJsonl(records, {
      qualityById: qualityMapForExport(),
      onlyStatus: 'regenerate',
    });
    const regenCount = records.filter((r) => r.review_status === 'regenerate').length;
    if (regenCount === 0) {
      setWritebackMessage('当前没有标记为「重生成」的题目');
      return;
    }
    triggerDownload(`${activeDatasetKey}.regenerate.jsonl`, content);
    setWritebackMessage(`已导出 ${regenCount} 条「重生成」记录到 ${activeDatasetKey}.regenerate.jsonl`);
  });

  clearBtn.addEventListener('click', () => {
    pendingDslEditCommit = null;
    pendingWritebackCommit = null;
    window.clearTimeout(dslEditTimer);
    window.clearTimeout(writebackTimer);
    try {
      window.localStorage.removeItem(storageKey(activeDatasetKey));
    } catch {
      // ignore
    }
    setWritebackMessage('已清空当前数据集的本地审阅缓存与微调状态');
    loadDataset(activeDatasetKey);
  });

  const onKeyDown = (e: KeyboardEvent): void => {
    if (disposed || modalBackdrop.classList.contains('open') || aiModal.isOpen()) {
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const target = e.target as HTMLElement | null;
    if (
      target &&
      (target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.tagName === 'SELECT' ||
        target.isContentEditable)
    ) {
      return;
    }

    const k = e.key.toLowerCase();
    if (k === 'a') {
      e.preventDefault();
      applyDecision('approved', true);
    } else if (k === 'r') {
      e.preventDefault();
      applyDecision('regenerate', true);
    } else if (k === 's') {
      e.preventDefault();
      applyDecision('skipped', true);
    } else if (k === 'j' || e.key === 'ArrowDown') {
      e.preventDefault();
      stepRecord(1);
    } else if (k === 'k' || e.key === 'ArrowUp') {
      e.preventDefault();
      stepRecord(-1);
    } else if (k === 'z') {
      e.preventDefault();
      undoCurrent();
    }
  };
  window.addEventListener('keydown', onKeyDown);

  loadDataset(activeDatasetKey);

  return {
    setTheme(theme: ThemeMode): void {
      currentTheme = theme;
      diagramEl.theme = theme;
      aiCandidateDiagram.theme = theme;
    },
    setWidth(width: number | null): void {
      currentWidth = width;
      diagramEl.width = width;
    },
    dispose(): void {
      flushPendingEdits();
      disposed = true;
      window.removeEventListener('keydown', onKeyDown);
      diagramEl.removeEventListener('figra-interaction', onDiagramInteraction);
      container.innerHTML = '';
    },
  };
}
