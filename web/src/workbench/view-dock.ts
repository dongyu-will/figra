import type { FigraDiagramElement } from '../sdk/figra-element';
import type { AuditDslResult } from '../sdk/types';
import {
  formatDslNum,
  patchDslCamera,
  patchDslCameraAuto,
  patchDslRange,
  patchDslRangeAuto,
  type ReviewRecord,
} from './dsl-writeback';

const PRESET_3D_VIEWS: Array<{ label: string; yaw: number; pitch: number }> = [
  { label: '经典斜视', yaw: -45, pitch: 25 },
  { label: '左前', yaw: -25, pitch: 22 },
  { label: '右前', yaw: -65, pitch: 22 },
  { label: '俯视', yaw: -45, pitch: 52 },
];

function isScene3d(audit: AuditDslResult, rec: ReviewRecord): boolean {
  if (audit.compile.scene?.camera3d || audit.display_list?.resolved_camera3d) return true;
  return /^\s*(?:camera|surface3d|revolve3d|curve3d|projection3d|solid|polygon3d|point3d|segment3d|vector3d)\b/m.test(
    rec.dsl,
  );
}

function getCurrent2dRanges(
  diagramEl: FigraDiagramElement,
  audit: AuditDslResult,
): {
  x: [number, number];
  y: [number, number];
} {
  const dl = diagramEl.getLastDisplayList() ?? audit.display_list;
  if (dl) {
    return {
      x: [...dl.world_x_range] as [number, number],
      y: [...dl.world_y_range] as [number, number],
    };
  }
  const vp = audit.compile.scene?.viewport;
  if (vp) {
    return {
      x: [...vp.x_range] as [number, number],
      y: [...vp.y_range] as [number, number],
    };
  }
  return { x: [-5, 5], y: [-5, 5] };
}

function getCurrent3dCamera(
  diagramEl: FigraDiagramElement,
  audit: AuditDslResult,
): {
  yaw: number;
  pitch: number;
  zoom: number;
  target?: [number, number, number];
} {
  const dl = diagramEl.getLastDisplayList() ?? audit.display_list;
  const cam = dl?.resolved_camera3d ?? audit.compile.scene?.camera3d;
  return {
    yaw: cam?.yaw_deg ?? -45,
    pitch: cam?.pitch_deg ?? 25,
    zoom: cam?.zoom ?? 1.0,
    target: cam?.target,
  };
}

export interface RenderViewDockContext {
  rec: ReviewRecord;
  audit: AuditDslResult;
  diagramEl: FigraDiagramElement;
  viewCardTitle: HTMLElement;
  viewCardBody: HTMLElement;
  panZoom2dUnlocked: boolean;
  setPanZoom2dUnlocked: (unlocked: boolean) => void;
  getLatestAudit: (id: string) => AuditDslResult | undefined;
  onStatusMessage: (msg: string) => void;
  applyDslMutation: (
    rec: ReviewRecord,
    nextDsl: string,
    opts: { updateScene: boolean; writebackMessage?: string },
  ) => void;
}

export function renderViewDock(ctx: RenderViewDockContext): void {
  const { rec, audit, diagramEl, viewCardTitle, viewCardBody } = ctx;
  viewCardBody.innerHTML = '';
  const is3d = isScene3d(audit, rec);

  if (!is3d) {
    viewCardTitle.textContent = '视野微调（2D）';
    const rowZoom = document.createElement('div');
    rowZoom.className = 'review-btn-grid';

    const zoomInBtn = document.createElement('button');
    zoomInBtn.type = 'button';
    zoomInBtn.className = 'card-btn';
    zoomInBtn.textContent = '放大 +';
    zoomInBtn.addEventListener('click', () => {
      const { x, y } = getCurrent2dRanges(diagramEl, audit);
      const cx = 0.5 * (x[0] + x[1]);
      const cy = 0.5 * (y[0] + y[1]);
      const hx = 0.5 * (x[1] - x[0]) * 0.8;
      const hy = 0.5 * (y[1] - y[0]) * 0.8;
      const nextDsl = patchDslRange(rec.dsl, [cx - hx, cx + hx], [cy - hy, cy + hy]);
      ctx.applyDslMutation(rec, nextDsl, {
        updateScene: true,
        writebackMessage: '已放大画布视野 (80%)',
      });
    });

    const zoomOutBtn = document.createElement('button');
    zoomOutBtn.type = 'button';
    zoomOutBtn.className = 'card-btn';
    zoomOutBtn.textContent = '缩小 -';
    zoomOutBtn.addEventListener('click', () => {
      const { x, y } = getCurrent2dRanges(diagramEl, audit);
      const cx = 0.5 * (x[0] + x[1]);
      const cy = 0.5 * (y[0] + y[1]);
      const hx = 0.5 * (x[1] - x[0]) * 1.25;
      const hy = 0.5 * (y[1] - y[0]) * 1.25;
      const nextDsl = patchDslRange(rec.dsl, [cx - hx, cx + hx], [cy - hy, cy + hy]);
      ctx.applyDslMutation(rec, nextDsl, {
        updateScene: true,
        writebackMessage: '已缩小画布视野 (125%)',
      });
    });

    const autoBtn = document.createElement('button');
    autoBtn.type = 'button';
    autoBtn.className = 'card-btn';
    autoBtn.textContent = '自动取景';
    autoBtn.addEventListener('click', () => {
      const nextDsl = patchDslRangeAuto(rec.dsl);
      ctx.applyDslMutation(rec, nextDsl, {
        updateScene: true,
        writebackMessage: '已恢复自动取景 range auto',
      });
    });

    rowZoom.append(zoomInBtn, zoomOutBtn, autoBtn);

    const rowPan = document.createElement('div');
    rowPan.className = 'review-pan-row';
    const panLabel = document.createElement('span');
    panLabel.className = 'review-sub-label';
    panLabel.textContent = '平移';

    const makePanBtn = (
      text: string,
      dxFactor: number,
      dyFactor: number,
      desc: string,
    ): HTMLButtonElement => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'card-btn review-nudge-btn';
      btn.textContent = text;
      btn.title = desc;
      btn.addEventListener('click', () => {
        const { x, y } = getCurrent2dRanges(diagramEl, audit);
        const dx = (x[1] - x[0]) * dxFactor;
        const dy = (y[1] - y[0]) * dyFactor;
        const nextDsl = patchDslRange(rec.dsl, [x[0] + dx, x[1] + dx], [y[0] + dy, y[1] + dy]);
        ctx.applyDslMutation(rec, nextDsl, {
          updateScene: true,
          writebackMessage: `已${desc}`,
        });
      });
      return btn;
    };

    rowPan.append(
      panLabel,
      makePanBtn('←', -0.1, 0, '左移视野 10%'),
      makePanBtn('↑', 0, 0.1, '上移视野 10%'),
      makePanBtn('↓', 0, -0.1, '下移视野 10%'),
      makePanBtn('→', 0.1, 0, '右移视野 10%'),
    );

    const lockLabel = document.createElement('label');
    lockLabel.className = 'review-checkbox-row';
    const lockCheck = document.createElement('input');
    lockCheck.type = 'checkbox';
    lockCheck.checked = ctx.panZoom2dUnlocked;
    lockCheck.addEventListener('change', () => {
      ctx.setPanZoom2dUnlocked(lockCheck.checked);
      diagramEl.panZoomEnabled = lockCheck.checked;
      ctx.onStatusMessage(
        lockCheck.checked
          ? '已开启 2D 自由拖拽 / 滚轮缩放视野'
          : '已锁定 2D 自由拖拽防误触（可通过按钮微调视野）',
      );
    });
    const lockText = document.createElement('span');
    lockText.textContent = '允许鼠标自由拖拽 / 滚轮缩放 2D 视野';
    lockLabel.append(lockCheck, lockText);

    viewCardBody.append(rowZoom, rowPan, lockLabel);
    return;
  }

  viewCardTitle.textContent = '视角调节（3D · 可直接拖画布旋转）';
  const cam = getCurrent3dCamera(diagramEl, audit);

  const presetWrap = document.createElement('div');
  presetWrap.className = 'review-preset-row';
  for (const p of PRESET_3D_VIEWS) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'card-btn review-preset-btn';
    btn.textContent = p.label;
    btn.addEventListener('click', () => {
      const nextDsl = patchDslCamera(rec.dsl, {
        yaw_deg: p.yaw,
        pitch_deg: p.pitch,
        zoom: cam.zoom,
        target: cam.target,
      });
      ctx.applyDslMutation(rec, nextDsl, {
        updateScene: true,
        writebackMessage: `已切换 3D 视角：${p.label} (yaw=${p.yaw}, pitch=${p.pitch})`,
      });
    });
    presetWrap.appendChild(btn);
  }
  const auto3dBtn = document.createElement('button');
  auto3dBtn.type = 'button';
  auto3dBtn.className = 'card-btn review-preset-btn';
  auto3dBtn.textContent = '自动取景';
  auto3dBtn.addEventListener('click', () => {
    const nextDsl = patchDslCameraAuto(rec.dsl);
    ctx.applyDslMutation(rec, nextDsl, {
      updateScene: true,
      writebackMessage: '已恢复 3D 自动取景 camera auto',
    });
  });
  presetWrap.appendChild(auto3dBtn);

  const slidersWrap = document.createElement('div');
  slidersWrap.className = 'review-3d-sliders';

  let yawVal = cam.yaw;
  let pitchVal = cam.pitch;
  let zoomVal = cam.zoom;

  const make3dSlider = (
    label: string,
    min: number,
    max: number,
    step: number,
    init: number,
    decimals: number,
    onUpdate: (v: number) => void,
  ): HTMLDivElement => {
    const row = document.createElement('div');
    row.className = 'review-slider-row';
    const lbl = document.createElement('span');
    lbl.className = 'review-sub-label';
    lbl.textContent = label;
    const input = document.createElement('input');
    input.type = 'range';
    input.min = String(min);
    input.max = String(max);
    input.step = String(step);
    input.value = String(init);
    const valEl = document.createElement('span');
    valEl.className = 'slider-val';
    valEl.textContent = formatDslNum(init, decimals);

    input.addEventListener('input', () => {
      const v = Number(input.value);
      onUpdate(v);
      valEl.textContent = formatDslNum(v, decimals);
      diagramEl.setCamera3DPreview(yawVal, pitchVal, zoomVal);
    });
    input.addEventListener('change', () => {
      const latestCam = getCurrent3dCamera(diagramEl, ctx.getLatestAudit(rec.id) ?? audit);
      const nextDsl = patchDslCamera(rec.dsl, {
        yaw_deg: yawVal,
        pitch_deg: pitchVal,
        zoom: zoomVal,
        target: latestCam.target,
      });
      ctx.applyDslMutation(rec, nextDsl, {
        updateScene: false,
        writebackMessage: `已调整 3D 视角 yaw=${formatDslNum(yawVal, 1)} pitch=${formatDslNum(pitchVal, 1)} zoom=${formatDslNum(zoomVal, 2)}`,
      });
    });

    row.append(lbl, input, valEl);
    return row;
  };

  slidersWrap.append(
    make3dSlider('偏航', -180, 180, 1, yawVal, 0, (v) => {
      yawVal = v;
    }),
    make3dSlider('俯仰', -10, 85, 1, pitchVal, 0, (v) => {
      pitchVal = v;
    }),
    make3dSlider('缩放', 0.4, 2.5, 0.05, zoomVal, 2, (v) => {
      zoomVal = v;
    }),
  );

  viewCardBody.append(presetWrap, slidersWrap);
}
