use figra_scene::{ScreenPoint, ScreenRect, Viewport, WorldPoint};

/// Bidirectional affine transform between world mathematical coordinates (+y up)
/// and screen pixel coordinates (+y down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportTransform {
    pub canvas_width: f64,
    pub canvas_height: f64,
    pub plot_rect: ScreenRect,
    pub world_x_range: [f64; 2],
    pub world_y_range: [f64; 2],
    pub scale_x: f64,
    pub scale_y: f64,
}

impl ViewportTransform {
    pub fn from_viewport(vp: &Viewport) -> Self {
        let plot_x = vp.padding.left;
        let plot_y = vp.padding.top;
        let plot_w = (vp.width - vp.padding.left - vp.padding.right).max(16.0);
        let plot_h = (vp.height - vp.padding.top - vp.padding.bottom).max(16.0);

        let raw_dx = (vp.x_range[1] - vp.x_range[0]).max(1e-9);
        let raw_dy = (vp.y_range[1] - vp.y_range[0]).max(1e-9);

        let (world_x_range, world_y_range, scale_x, scale_y) = if vp.aspect_lock {
            let sx = plot_w / raw_dx;
            let sy = plot_h / raw_dy;
            let s = sx.min(sy);
            let target_dx = plot_w / s;
            let target_dy = plot_h / s;
            let cx = 0.5 * (vp.x_range[0] + vp.x_range[1]);
            let cy = 0.5 * (vp.y_range[0] + vp.y_range[1]);
            (
                [cx - 0.5 * target_dx, cx + 0.5 * target_dx],
                [cy - 0.5 * target_dy, cy + 0.5 * target_dy],
                s,
                s,
            )
        } else {
            (vp.x_range, vp.y_range, plot_w / raw_dx, plot_h / raw_dy)
        };

        Self {
            canvas_width: vp.width,
            canvas_height: vp.height,
            plot_rect: ScreenRect::new(plot_x, plot_y, plot_w, plot_h),
            world_x_range,
            world_y_range,
            scale_x,
            scale_y,
        }
    }

    pub fn world_to_screen(&self, p: WorldPoint) -> ScreenPoint {
        let sx = self.plot_rect.x + (p.x - self.world_x_range[0]) * self.scale_x;
        let sy = self.plot_rect.bottom() - (p.y - self.world_y_range[0]) * self.scale_y;
        ScreenPoint::new(sx, sy)
    }

    pub fn screen_to_world(&self, p: ScreenPoint) -> WorldPoint {
        let wx = self.world_x_range[0] + (p.x - self.plot_rect.x) / self.scale_x;
        let wy = self.world_y_range[0] + (self.plot_rect.bottom() - p.y) / self.scale_y;
        WorldPoint::new(wx, wy)
    }
}
