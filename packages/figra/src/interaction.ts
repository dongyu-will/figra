import type { DisplayList, ScreenRect, WorldPoint } from './types.js';

function getPlotRect(dl: Pick<DisplayList, 'width' | 'height' | 'plot_clip_rect'>): ScreenRect {
  return dl.plot_clip_rect ?? { x: 0, y: 0, width: dl.width, height: dl.height };
}

export function screenToWorld(sx: number, sy: number, dl: DisplayList): WorldPoint {
  const pr = getPlotRect(dl);
  const [wx0, wx1] = dl.world_x_range;
  const [wy0, wy1] = dl.world_y_range;
  const x = wx0 + ((sx - pr.x) / Math.max(pr.width, 1)) * (wx1 - wx0);
  const y = wy0 + ((pr.y + pr.height - sy) / Math.max(pr.height, 1)) * (wy1 - wy0);
  return { x, y };
}
