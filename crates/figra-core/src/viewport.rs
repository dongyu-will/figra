use figra_scene::{AxesConfig, AxisScale, ScreenPoint, ScreenRect, Viewport, WorldPoint};

#[inline]
pub fn map_axis(v: f64, scale: AxisScale) -> f64 {
    match scale {
        AxisScale::Linear => v,
        AxisScale::Log10 => {
            if v.is_finite() && v > 0.0 {
                v.log10()
            } else {
                f64::NAN
            }
        }
    }
}

#[inline]
pub fn unmap_axis(u: f64, scale: AxisScale) -> f64 {
    match scale {
        AxisScale::Linear => u,
        AxisScale::Log10 => 10_f64.powf(u),
    }
}

/// Bidirectional transform between world mathematical coordinates (+y up, linear or log10)
/// and screen pixel coordinates (+y down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportTransform {
    pub canvas_width: f64,
    pub canvas_height: f64,
    pub plot_rect: ScreenRect,
    pub x_scale: AxisScale,
    pub y_scale: AxisScale,
    pub world_x_range: [f64; 2],
    pub world_y_range: [f64; 2],
    pub mapped_x_range: [f64; 2],
    pub mapped_y_range: [f64; 2],
    pub scale_x: f64,
    pub scale_y: f64,
}

impl ViewportTransform {
    pub fn from_viewport(vp: &Viewport) -> Self {
        Self::from_viewport_with_axes(vp, None)
    }

    pub fn from_viewport_with_axes(vp: &Viewport, axes: Option<&AxesConfig>) -> Self {
        let plot_x = vp.padding.left;
        let plot_y = vp.padding.top;
        let plot_w = (vp.width - vp.padding.left - vp.padding.right).max(16.0);
        let plot_h = (vp.height - vp.padding.top - vp.padding.bottom).max(16.0);
        let x_scale = axes.map(|a| a.x_scale).unwrap_or(AxisScale::Linear);
        let y_scale = axes.map(|a| a.y_scale).unwrap_or(AxisScale::Linear);

        let raw_mx0 = map_axis(vp.x_range[0], x_scale);
        let raw_mx1 = map_axis(vp.x_range[1], x_scale);
        let [mx0, mx1] = if raw_mx0.is_finite() && raw_mx1.is_finite() && raw_mx0 < raw_mx1 {
            [raw_mx0, raw_mx1]
        } else if x_scale == AxisScale::Log10 {
            [-1.0, 2.0]
        } else {
            [-4.0, 4.0]
        };

        let raw_my0 = map_axis(vp.y_range[0], y_scale);
        let raw_my1 = map_axis(vp.y_range[1], y_scale);
        let [my0, my1] = if raw_my0.is_finite() && raw_my1.is_finite() && raw_my0 < raw_my1 {
            [raw_my0, raw_my1]
        } else if y_scale == AxisScale::Log10 {
            [-1.0, 2.0]
        } else {
            [-4.0, 4.0]
        };

        let raw_du = (mx1 - mx0).max(1e-9);
        let raw_dv = (my1 - my0).max(1e-9);

        let (mapped_x_range, mapped_y_range, scale_x, scale_y) =
            if vp.aspect_lock && x_scale == y_scale {
                let sx = plot_w / raw_du;
                let sy = plot_h / raw_dv;
                let s = sx.min(sy);
                let target_du = plot_w / s;
                let target_dv = plot_h / s;
                let cu = 0.5 * (mx0 + mx1);
                let cv = 0.5 * (my0 + my1);
                (
                    [cu - 0.5 * target_du, cu + 0.5 * target_du],
                    [cv - 0.5 * target_dv, cv + 0.5 * target_dv],
                    s,
                    s,
                )
            } else {
                ([mx0, mx1], [my0, my1], plot_w / raw_du, plot_h / raw_dv)
            };

        let world_x_range = [
            unmap_axis(mapped_x_range[0], x_scale),
            unmap_axis(mapped_x_range[1], x_scale),
        ];
        let world_y_range = [
            unmap_axis(mapped_y_range[0], y_scale),
            unmap_axis(mapped_y_range[1], y_scale),
        ];

        Self {
            canvas_width: vp.width,
            canvas_height: vp.height,
            plot_rect: ScreenRect::new(plot_x, plot_y, plot_w, plot_h),
            x_scale,
            y_scale,
            world_x_range,
            world_y_range,
            mapped_x_range,
            mapped_y_range,
            scale_x,
            scale_y,
        }
    }

    pub fn world_to_screen(&self, p: WorldPoint) -> ScreenPoint {
        let u = map_axis(p.x, self.x_scale);
        let v = map_axis(p.y, self.y_scale);
        let sx = self.plot_rect.x + (u - self.mapped_x_range[0]) * self.scale_x;
        let sy = self.plot_rect.bottom() - (v - self.mapped_y_range[0]) * self.scale_y;
        ScreenPoint::new(sx, sy)
    }

    pub fn screen_to_world(&self, p: ScreenPoint) -> WorldPoint {
        let u = self.mapped_x_range[0] + (p.x - self.plot_rect.x) / self.scale_x;
        let v = self.mapped_y_range[0] + (self.plot_rect.bottom() - p.y) / self.scale_y;
        WorldPoint::new(unmap_axis(u, self.x_scale), unmap_axis(v, self.y_scale))
    }
}
