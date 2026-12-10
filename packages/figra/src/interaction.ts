import type { AxisScale, DisplayList, ScreenRect, WorldPoint } from './types.js';

function getPlotRect(dl: Pick<DisplayList, 'width' | 'height' | 'plot_clip_rect'>): ScreenRect {
  return dl.plot_clip_rect ?? { x: 0, y: 0, width: dl.width, height: dl.height };
}

export function screenToWorld(
  sx: number,
  sy: number,
  dl: DisplayList,
  axes?: { x_scale?: AxisScale; y_scale?: AxisScale } | null,
): WorldPoint {
  const pr = getPlotRect(dl);
  const [wx0, wx1] = dl.world_x_range;
  const [wy0, wy1] = dl.world_y_range;
  const tx = (sx - pr.x) / Math.max(pr.width, 1);
  const ty = (pr.y + pr.height - sy) / Math.max(pr.height, 1);
  const x =
    axes?.x_scale === 'log10' && wx0 > 0 && wx1 > 0
      ? 10 ** (Math.log10(wx0) + tx * (Math.log10(wx1) - Math.log10(wx0)))
      : wx0 + tx * (wx1 - wx0);
  const y =
    axes?.y_scale === 'log10' && wy0 > 0 && wy1 > 0
      ? 10 ** (Math.log10(wy0) + ty * (Math.log10(wy1) - Math.log10(wy0)))
      : wy0 + ty * (wy1 - wy0);
  return { x, y };
}
