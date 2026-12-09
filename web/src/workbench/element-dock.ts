import type { FigraDiagramElement, FigraRuntime } from '../sdk/figra-element';
import type { AuditDslResult } from '../sdk/types';
import {
  inspectDslNodes,
  patchDslLabelPos,
  patchDslNodeAttr,
  removeDslNode,
  type DslNodeInfo,
  type ReviewRecord,
} from './dsl-writeback';

const COLOR_SWATCHES: Array<{ role: string; label: string; hex: string }> = [
  { role: 'primary_curve', label: '主蓝', hex: '#2563eb' },
  { role: 'secondary_curve', label: '橙黄', hex: '#d97706' },
  { role: 'tertiary_curve', label: '翠绿', hex: '#059669' },
  { role: 'accent', label: '重点红', hex: '#dc2626' },
  { role: 'auxiliary', label: '辅助灰', hex: '#64748b' },
  { role: 'shaded_fill', label: '浅蓝域', hex: '#60a5fa' },
];

const DASH_OPTIONS: Array<{ value: string; label: string }> = [
  { value: 'solid', label: '实线' },
  { value: 'dashed', label: '虚线' },
  { value: 'dotted', label: '点线' },
];

const FILL_COLOR_KINDS = new Set([
  'area',
  'polar_area',
  'inequality',
  'slice',
  'polar_slice',
]);

const LINE_DASH_KINDS = new Set([
  'curve',
  'line',
  'segment',
  'vector',
  'polar',
  'param_curve',
  'implicit',
  'piecewise',
  'tangent',
  'asymptote',
  'curve3d',
  'segment3d',
  'vector3d',
]);

function resolveCurrentLabelOffsetPx(
  diagramEl: FigraDiagramElement,
  cachedAudit: AuditDslResult | undefined,
  node: DslNodeInfo,
): [number, number] {
  if (node.pos) {
    const m = node.pos.match(/^fixed\(\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)\s*\)$/);
    if (m) {
      return [Math.round(Number(m[1])), Math.round(Number(m[2]))];
    }
  }
  const dl = diagramEl.getLastDisplayList() ?? cachedAudit?.display_list;
  if (dl) {
    const lblItem = dl.items.find((it) => it.kind === 'math_label' && it.source === node.id);
    if (lblItem && lblItem.kind === 'math_label') {
      const cx = lblItem.box_rect.x + lblItem.box_rect.width / 2;
      const cy = lblItem.box_rect.y + lblItem.box_rect.height / 2;
      return [Math.round(cx - lblItem.anchor.x), Math.round(cy - lblItem.anchor.y)];
    }
  }
  return [0, -14];
}

export interface RenderElementDockContext {
  rec: ReviewRecord;
  runtime: FigraRuntime;
  diagramEl: FigraDiagramElement;
  nodeChipList: HTMLElement;
  elemControlsEl: HTMLElement;
  getSelectedNodeId: () => string | null;
  setSelectedNodeId: (id: string | null) => void;
  getCachedAudit: (id: string) => AuditDslResult | undefined;
  onStatusMessage: (msg: string) => void;
  applyDslMutation: (
    rec: ReviewRecord,
    nextDsl: string,
    opts: { updateScene: boolean; writebackMessage?: string },
  ) => void;
}

export function renderElementDock(ctx: RenderElementDockContext): void {
  const { rec, runtime, diagramEl, nodeChipList, elemControlsEl } = ctx;
  const nodes = inspectDslNodes(rec.dsl);
  let selectedNodeId = ctx.getSelectedNodeId();
  if (selectedNodeId && !nodes.some((n) => n.id === selectedNodeId)) {
    selectedNodeId = nodes[0]?.id ?? null;
  } else if (!selectedNodeId && nodes.length > 0) {
    selectedNodeId = nodes[0].id;
  }
  ctx.setSelectedNodeId(selectedNodeId);
  diagramEl.selectedNode = selectedNodeId;

  nodeChipList.innerHTML = '';
  elemControlsEl.innerHTML = '';

  if (nodes.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'review-sub-label';
    empty.textContent = '当前场景没有可微调元素。';
    elemControlsEl.appendChild(empty);
    return;
  }

  for (const node of nodes) {
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.className = 'review-node-chip';
    chip.dataset.nodeId = node.id;
    if (node.id === selectedNodeId) chip.classList.add('active');
    chip.textContent = node.label ? `${node.id} · ${node.label}` : `${node.id} (${node.kind})`;
    chip.addEventListener('click', () => {
      ctx.setSelectedNodeId(node.id);
      diagramEl.selectedNode = node.id;
      renderElementDock(ctx);
    });
    nodeChipList.appendChild(chip);
  }

  const activeNode = nodes.find((n) => n.id === selectedNodeId);
  if (!activeNode) return;

  // 1. Label text row
  const lblSection = document.createElement('div');
  lblSection.className = 'review-ctrl-group';
  const lblRowLabel = document.createElement('span');
  lblRowLabel.className = 'review-sub-label';
  lblRowLabel.textContent = '标注文字（支持 LaTeX）';
  const lblInputRow = document.createElement('div');
  lblInputRow.className = 'review-inline-input-row';
  const lblInput = document.createElement('input');
  lblInput.type = 'text';
  lblInput.className = 'review-note-input review-node-label-input';
  lblInput.placeholder = '输入标注文字，如 y=\\sin x';
  lblInput.value = activeNode.label ?? '';

  const applyLabelBtn = document.createElement('button');
  applyLabelBtn.type = 'button';
  applyLabelBtn.className = 'card-btn';
  applyLabelBtn.textContent = '应用';
  const submitLabelText = (): void => {
    const val = lblInput.value.trim();
    const res = patchDslNodeAttr(rec.dsl, activeNode.id, 'label', val || null);
    if (res.matched && res.dsl !== rec.dsl) {
      ctx.applyDslMutation(rec, res.dsl, {
        updateScene: true,
        writebackMessage: val
          ? `已更新 ${activeNode.id} 标注文字为 "${val}"`
          : `已移除 ${activeNode.id} 标注`,
      });
    }
  };
  applyLabelBtn.addEventListener('click', submitLabelText);
  lblInput.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      submitLabelText();
    }
  });

  const clearLblBtn = document.createElement('button');
  clearLblBtn.type = 'button';
  clearLblBtn.className = 'card-btn';
  clearLblBtn.textContent = '去标注';
  clearLblBtn.disabled = !activeNode.label && !activeNode.isStandaloneLabel;
  clearLblBtn.addEventListener('click', () => {
    const res = patchDslNodeAttr(rec.dsl, activeNode.id, 'label', null);
    if (res.matched) {
      ctx.applyDslMutation(rec, res.dsl, {
        updateScene: true,
        writebackMessage: `已清除 ${activeNode.id} 标注`,
      });
    }
  });

  lblInputRow.append(lblInput, applyLabelBtn, clearLblBtn);
  lblSection.append(lblRowLabel, lblInputRow);
  elemControlsEl.appendChild(lblSection);

  // 2. Label position 8-dir pad + pixel nudge
  if (activeNode.isStandaloneLabel || Boolean(activeNode.label)) {
    const posSection = document.createElement('div');
    posSection.className = 'review-ctrl-group';
    const posLabel = document.createElement('span');
    posLabel.className = 'review-sub-label';
    posLabel.textContent = '标注位置（8 向快捷 + 像素微移）';

    const posLayout = document.createElement('div');
    posLayout.className = 'review-pos-layout';

    const pad = document.createElement('div');
    pad.className = 'review-dir-pad';
    const DIRS: Array<{ key: string; label: string }> = [
      { key: 'nw', label: '↖' },
      { key: 'n', label: '↑' },
      { key: 'ne', label: '↗' },
      { key: 'w', label: '←' },
      { key: 'auto', label: '自动' },
      { key: 'e', label: '→' },
      { key: 'sw', label: '↙' },
      { key: 's', label: '↓' },
      { key: 'se', label: '↘' },
    ];
    for (const d of DIRS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'review-dir-btn';
      btn.dataset.pos = d.key;
      btn.textContent = d.label;
      btn.title = d.key === 'auto' ? '恢复自动避让' : `pos=${d.key}`;
      const isCurrentAuto = d.key === 'auto' && !activeNode.pos;
      const isCurrentDir = activeNode.pos === d.key;
      if (isCurrentAuto || isCurrentDir) btn.classList.add('active');
      btn.addEventListener('click', () => {
        const val = d.key === 'auto' ? null : d.key;
        const res = patchDslNodeAttr(rec.dsl, activeNode.id, 'pos', val);
        if (res.matched) {
          ctx.applyDslMutation(rec, res.dsl, {
            updateScene: true,
            writebackMessage:
              d.key === 'auto'
                ? `已恢复 ${activeNode.id} 标注自动避让`
                : `已将 ${activeNode.id} 标注移至 ${d.key}`,
          });
        }
      });
      pad.appendChild(btn);
    }

    const nudgeCol = document.createElement('div');
    nudgeCol.className = 'review-nudge-col';
    const nudgeTitle = document.createElement('span');
    nudgeTitle.className = 'review-sub-label';
    nudgeTitle.textContent = '微移 ±8px';
    const nudgeBtns = document.createElement('div');
    nudgeBtns.className = 'review-nudge-row';

    const makeNudge = (
      text: string,
      stepDx: number,
      stepDy: number,
      dirAttr: string,
    ): HTMLButtonElement => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'card-btn review-nudge-btn';
      btn.dataset.nudge = dirAttr;
      btn.textContent = text;
      btn.addEventListener('click', () => {
        const [curX, curY] = resolveCurrentLabelOffsetPx(
          diagramEl,
          ctx.getCachedAudit(rec.id),
          activeNode,
        );
        const nextX = curX + stepDx;
        const nextY = curY + stepDy;
        const res = patchDslLabelPos(rec.dsl, activeNode.id, nextX, nextY);
        if (res.matched) {
          ctx.applyDslMutation(rec, res.dsl, {
            updateScene: true,
            writebackMessage: `已微调 ${activeNode.id} 标注偏移 pos=fixed(${nextX}, ${nextY})`,
          });
        }
      });
      return btn;
    };

    nudgeBtns.append(
      makeNudge('←', -8, 0, 'left'),
      makeNudge('↑', 0, -8, 'up'),
      makeNudge('↓', 0, 8, 'down'),
      makeNudge('→', 8, 0, 'right'),
    );
    nudgeCol.append(nudgeTitle, nudgeBtns);
    posLayout.append(pad, nudgeCol);
    posSection.append(posLabel, posLayout);
    elemControlsEl.appendChild(posSection);
  }

  // 3. Color swatches
  const colorKey = FILL_COLOR_KINDS.has(activeNode.kind) ? 'fill' : 'color';
  const currentColor = colorKey === 'fill' ? activeNode.fill : activeNode.color;
  const colorSection = document.createElement('div');
  colorSection.className = 'review-ctrl-group';
  const colorLabel = document.createElement('span');
  colorLabel.className = 'review-sub-label';
  colorLabel.textContent = '配色方案';
  const swatchRow = document.createElement('div');
  swatchRow.className = 'review-swatch-row';

  for (const sw of COLOR_SWATCHES) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'review-swatch-btn';
    btn.dataset.colorRole = sw.role;
    btn.title = `${sw.label} (${sw.role})`;
    if (currentColor === sw.role) btn.classList.add('active');
    const dot = document.createElement('span');
    dot.className = 'review-swatch-dot';
    dot.style.background = sw.hex;
    const txt = document.createElement('span');
    txt.textContent = sw.label;
    btn.append(dot, txt);
    btn.addEventListener('click', () => {
      const res = patchDslNodeAttr(rec.dsl, activeNode.id, colorKey, sw.role);
      if (res.matched) {
        ctx.applyDslMutation(rec, res.dsl, {
          updateScene: true,
          writebackMessage: `已将 ${activeNode.id} 配色设为 ${sw.label} (${sw.role})`,
        });
      }
    });
    swatchRow.appendChild(btn);
  }
  colorSection.append(colorLabel, swatchRow);
  elemControlsEl.appendChild(colorSection);

  // 4. Dash options + Delete row
  const bottomRow = document.createElement('div');
  bottomRow.className = 'review-elem-bottom-row';

  if (LINE_DASH_KINDS.has(activeNode.kind)) {
    const dashGroup = document.createElement('div');
    dashGroup.className = 'btn-group review-dash-group';
    for (const opt of DASH_OPTIONS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.dataset.dash = opt.value;
      btn.textContent = opt.label;
      const active = (activeNode.dash ?? 'solid') === opt.value;
      if (active) btn.classList.add('active');
      btn.addEventListener('click', () => {
        const val = opt.value === 'solid' ? null : opt.value;
        const res = patchDslNodeAttr(rec.dsl, activeNode.id, 'dash', val);
        if (res.matched) {
          ctx.applyDslMutation(rec, res.dsl, {
            updateScene: true,
            writebackMessage: `已将 ${activeNode.id} 线型设为${opt.label}`,
          });
        }
      });
      dashGroup.appendChild(btn);
    }
    bottomRow.appendChild(dashGroup);
  }

  const deleteBtn = document.createElement('button');
  deleteBtn.type = 'button';
  deleteBtn.className = 'card-btn review-delete-node-btn';
  deleteBtn.textContent = `删除 ${activeNode.id}`;
  deleteBtn.addEventListener('click', () => {
    const res = removeDslNode(rec.dsl, activeNode.id);
    if (!res.matched) return;
    const testAudit = runtime.wasm.auditDsl(res.dsl);
    if (!testAudit.compile.ok || testAudit.runtime_error) {
      ctx.onStatusMessage(
        `无法直接删除 "${activeNode.id}"：场景中存在依赖它的其他元素`,
      );
      return;
    }
    ctx.setSelectedNodeId(null);
    ctx.applyDslMutation(rec, res.dsl, {
      updateScene: true,
      writebackMessage: `已删除元素 ${activeNode.id}`,
    });
  });
  bottomRow.appendChild(deleteBtn);
  elemControlsEl.appendChild(bottomRow);
}
