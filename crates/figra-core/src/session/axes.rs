use super::*;

impl SceneSession {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_axes(
        &self,
        axes: &AxesConfig,
        tf: &ViewportTransform,
        params: &HashMap<String, f64>,
        measurer: &dyn LabelMeasurer,
        items: &mut Vec<DisplayItem>,
        obstacles: &mut ObstacleField,
        pending_labels: &mut Vec<PendingLabel>,
    ) -> Result<(), CoreError> {
        let [x_min, x_max] = tf.world_x_range;
        let [y_min, y_max] = tf.world_y_range;
        let is_number_line = axes.mode == AxesMode::NumberLine;
        let skip_x_zero =
            axes.origin_label.is_some() || (!is_number_line && (x_min..=x_max).contains(&0.0));
        let skip_y_zero = axes.origin_label.is_some() || (y_min..=y_max).contains(&0.0);

        let x_ticks = self.resolve_ticks_with_world(
            &axes.x_ticks,
            axes.x_scale,
            [x_min, x_max],
            tf.plot_rect.width,
            skip_x_zero,
            params,
        )?;
        let y_ticks = if is_number_line {
            Vec::new()
        } else {
            self.resolve_ticks_with_world(
                &axes.y_ticks,
                axes.y_scale,
                [y_min, y_max],
                tf.plot_rect.height,
                skip_y_zero,
                params,
            )?
        };

        if axes.grid && axes.mode == AxesMode::Polar {
            let r_max = [
                (x_min, y_min),
                (x_min, y_max),
                (x_max, y_min),
                (x_max, y_max),
            ]
            .into_iter()
            .map(|(x, y)| x.hypot(y))
            .fold(0.0_f64, f64::max);
            let px_r = tf.plot_rect.width.min(tf.plot_rect.height) * 0.52;
            let r_step = compute_nice_step([0.0, r_max.max(1e-6)], px_r);
            let mut circle_cmds = Vec::new();
            let ring_steps = 96usize;
            for k in 1..=32 {
                let r = k as f64 * r_step;
                if r > r_max + 1e-6 {
                    break;
                }
                for i in 0..ring_steps {
                    let ang = (i as f64 / ring_steps as f64) * std::f64::consts::TAU;
                    let p = tf.world_to_screen(WorldPoint::new(r * ang.cos(), r * ang.sin()));
                    if i == 0 {
                        circle_cmds.push(PathCommand::MoveTo { x: p.x, y: p.y });
                    } else {
                        circle_cmds.push(PathCommand::LineTo { x: p.x, y: p.y });
                    }
                }
                circle_cmds.push(PathCommand::Close);
            }
            if !circle_cmds.is_empty() {
                items.push(DisplayItem::Path {
                    source: None,
                    commands: circle_cmds,
                    stroke: StrokePaint {
                        color: ColorSpec::Role(ColorRole::Grid),
                        width: 1.0,
                        dash: DashPattern::Solid,
                        opacity: 0.72,
                    },
                    clipped: true,
                    label_bound: false,
                });
            }

            let origin_s = tf.world_to_screen(WorldPoint::new(0.0, 0.0));
            let mut spoke_cmds = Vec::new();
            for i in 0..12 {
                let ang = i as f64 * (std::f64::consts::PI / 6.0);
                let end_s =
                    tf.world_to_screen(WorldPoint::new(r_max * ang.cos(), r_max * ang.sin()));
                spoke_cmds.push(PathCommand::MoveTo {
                    x: origin_s.x,
                    y: origin_s.y,
                });
                spoke_cmds.push(PathCommand::LineTo {
                    x: end_s.x,
                    y: end_s.y,
                });
            }
            if !spoke_cmds.is_empty() {
                items.push(DisplayItem::Path {
                    source: None,
                    commands: spoke_cmds,
                    stroke: StrokePaint {
                        color: ColorSpec::Role(ColorRole::Grid),
                        width: 0.9,
                        dash: DashPattern::Solid,
                        opacity: 0.52,
                    },
                    clipped: true,
                    label_bound: false,
                });
            }
        } else if axes.grid && !is_number_line {
            let grid_x: Vec<f64> = if axes.x_scale == AxisScale::Log10 {
                if matches!(axes.x_ticks, TickSpec::None) {
                    generate_log10_major_ticks([x_min, x_max], tf.plot_rect.width)
                        .into_iter()
                        .map(|(v, _)| v)
                        .collect()
                } else {
                    x_ticks.iter().map(|(v, _)| *v).collect()
                }
            } else if matches!(axes.x_ticks, TickSpec::None) {
                let step = compute_nice_step([x_min, x_max], tf.plot_rect.width);
                generate_step_ticks([x_min, x_max], step, false)
            } else {
                x_ticks.iter().map(|(v, _)| *v).collect()
            };
            let grid_y: Vec<f64> = if axes.y_scale == AxisScale::Log10 {
                if matches!(axes.y_ticks, TickSpec::None) {
                    generate_log10_major_ticks([y_min, y_max], tf.plot_rect.height)
                        .into_iter()
                        .map(|(v, _)| v)
                        .collect()
                } else {
                    y_ticks.iter().map(|(v, _)| *v).collect()
                }
            } else if matches!(axes.y_ticks, TickSpec::None) {
                let step = compute_nice_step([y_min, y_max], tf.plot_rect.height);
                generate_step_ticks([y_min, y_max], step, false)
            } else {
                y_ticks.iter().map(|(v, _)| *v).collect()
            };
            let mut minor_cmds = Vec::new();
            if axes.x_scale == AxisScale::Log10 {
                for vx in generate_log10_minor_grid([x_min, x_max]) {
                    let p0 = tf.world_to_screen(WorldPoint::new(vx, y_min));
                    let p1 = tf.world_to_screen(WorldPoint::new(vx, y_max));
                    minor_cmds.push(PathCommand::MoveTo { x: p0.x, y: p0.y });
                    minor_cmds.push(PathCommand::LineTo { x: p1.x, y: p1.y });
                }
            }
            if axes.y_scale == AxisScale::Log10 {
                for vy in generate_log10_minor_grid([y_min, y_max]) {
                    let p0 = tf.world_to_screen(WorldPoint::new(x_min, vy));
                    let p1 = tf.world_to_screen(WorldPoint::new(x_max, vy));
                    minor_cmds.push(PathCommand::MoveTo { x: p0.x, y: p0.y });
                    minor_cmds.push(PathCommand::LineTo { x: p1.x, y: p1.y });
                }
            }
            if !minor_cmds.is_empty() {
                items.push(DisplayItem::Path {
                    source: None,
                    commands: minor_cmds,
                    stroke: StrokePaint {
                        color: ColorSpec::Role(ColorRole::Grid),
                        width: 0.75,
                        dash: DashPattern::Solid,
                        opacity: 0.42,
                    },
                    clipped: true,
                    label_bound: false,
                });
            }
            let grid_stroke = StrokePaint {
                color: ColorSpec::Role(ColorRole::Grid),
                width: 1.0,
                dash: DashPattern::Solid,
                opacity: 0.7,
            };
            let mut cmds = Vec::new();
            for vx in grid_x {
                let p0 = tf.world_to_screen(WorldPoint::new(vx, y_min));
                let p1 = tf.world_to_screen(WorldPoint::new(vx, y_max));
                cmds.push(PathCommand::MoveTo { x: p0.x, y: p0.y });
                cmds.push(PathCommand::LineTo { x: p1.x, y: p1.y });
            }
            for vy in grid_y {
                let p0 = tf.world_to_screen(WorldPoint::new(x_min, vy));
                let p1 = tf.world_to_screen(WorldPoint::new(x_max, vy));
                cmds.push(PathCommand::MoveTo { x: p0.x, y: p0.y });
                cmds.push(PathCommand::LineTo { x: p1.x, y: p1.y });
            }
            if !cmds.is_empty() {
                items.push(DisplayItem::Path {
                    source: None,
                    commands: cmds,
                    stroke: grid_stroke,
                    clipped: true,
                    label_bound: false,
                });
            }
        }

        if !axes.show_axes {
            return Ok(());
        }

        let axis_y = if axes.y_scale == AxisScale::Log10 {
            y_min
        } else {
            0.0_f64.clamp(y_min, y_max)
        };
        let axis_x = if axes.x_scale == AxisScale::Log10 {
            x_min
        } else {
            0.0_f64.clamp(x_min, x_max)
        };
        let axis_stroke = StrokePaint {
            color: ColorSpec::Role(ColorRole::Axis),
            width: 1.4,
            dash: DashPattern::Solid,
            opacity: 1.0,
        };

        let x0 = tf.world_to_screen(WorldPoint::new(x_min, axis_y));
        let x1 = tf.world_to_screen(WorldPoint::new(x_max, axis_y));
        let y0 = tf.world_to_screen(WorldPoint::new(axis_x, y_min));
        let y1 = tf.world_to_screen(WorldPoint::new(axis_x, y_max));

        obstacles.add_polyline(&[x0, x1]);
        if !is_number_line {
            obstacles.add_polyline(&[y0, y1]);
        }

        let x1_draw = if axes.arrows && x1.x - x0.x > 12.0 {
            ScreenPoint::new(x1.x - 7.5 * 0.62, x1.y)
        } else {
            x1
        };
        let y1_draw = if axes.arrows && y0.y - y1.y > 12.0 {
            ScreenPoint::new(y1.x, y1.y + 7.5 * 0.62)
        } else {
            y1
        };

        let mut axis_cmds = vec![
            PathCommand::MoveTo { x: x0.x, y: x0.y },
            PathCommand::LineTo {
                x: x1_draw.x,
                y: x1_draw.y,
            },
        ];
        if !is_number_line {
            axis_cmds.push(PathCommand::MoveTo { x: y0.x, y: y0.y });
            axis_cmds.push(PathCommand::LineTo {
                x: y1_draw.x,
                y: y1_draw.y,
            });
        }

        let tick_fs = (axes.font_size - 1.5).max(9.0);
        for (vx, label) in &x_ticks {
            let p = tf.world_to_screen(WorldPoint::new(*vx, axis_y));
            axis_cmds.push(PathCommand::MoveTo {
                x: p.x,
                y: p.y - 3.0,
            });
            axis_cmds.push(PathCommand::LineTo {
                x: p.x,
                y: p.y + 3.0,
            });
            if let Ok(metrics) = measurer.measure(label, tick_fs) {
                pending_labels.push(PendingLabel {
                    source: None,
                    anchor: p,
                    alt_anchors: Vec::new(),
                    latex: label.clone(),
                    font_size: tick_fs,
                    color: ColorSpec::Role(ColorRole::Axis),
                    placement: LabelPlacement::Auto {
                        prefer: Some(Direction8::S),
                        offset_px: 5.0,
                    },
                    centered_preferred: false,
                    priority: LabelPriority::AxisTick,
                    metrics,
                });
            }
        }
        for (vy, label) in &y_ticks {
            let p = tf.world_to_screen(WorldPoint::new(axis_x, *vy));
            axis_cmds.push(PathCommand::MoveTo {
                x: p.x - 3.0,
                y: p.y,
            });
            axis_cmds.push(PathCommand::LineTo {
                x: p.x + 3.0,
                y: p.y,
            });
            if let Ok(metrics) = measurer.measure(label, tick_fs) {
                pending_labels.push(PendingLabel {
                    source: None,
                    anchor: p,
                    alt_anchors: Vec::new(),
                    latex: label.clone(),
                    font_size: tick_fs,
                    color: ColorSpec::Role(ColorRole::Axis),
                    placement: LabelPlacement::Auto {
                        prefer: Some(Direction8::W),
                        offset_px: 5.0,
                    },
                    centered_preferred: false,
                    priority: LabelPriority::AxisTick,
                    metrics,
                });
            }
        }

        items.push(DisplayItem::Path {
            source: None,
            commands: axis_cmds,
            stroke: axis_stroke,
            clipped: false,
            label_bound: false,
        });

        if axes.arrows {
            items.push(DisplayItem::ArrowHead {
                source: None,
                tip: x1,
                dir: [1.0, 0.0],
                size_px: 7.5,
                color: ColorSpec::Role(ColorRole::Axis),
                opacity: 1.0,
                label_bound: false,
            });
            if !is_number_line {
                items.push(DisplayItem::ArrowHead {
                    source: None,
                    tip: y1,
                    dir: [0.0, -1.0],
                    size_px: 7.5,
                    color: ColorSpec::Role(ColorRole::Axis),
                    opacity: 1.0,
                    label_bound: false,
                });
            }
        }

        if let Some(xl) = &axes.x_label
            && let Ok(metrics) = measurer.measure(xl, axes.font_size + 1.0)
        {
            pending_labels.push(PendingLabel {
                source: None,
                anchor: x1,
                alt_anchors: Vec::new(),
                latex: xl.clone(),
                font_size: axes.font_size + 1.0,
                color: ColorSpec::Role(ColorRole::Axis),
                placement: LabelPlacement::Auto {
                    prefer: Some(Direction8::S),
                    offset_px: 6.0,
                },
                centered_preferred: false,
                priority: LabelPriority::AxisTick,
                metrics,
            });
        }

        if !is_number_line
            && let Some(yl) = &axes.y_label
            && let Ok(metrics) = measurer.measure(yl, axes.font_size + 1.0)
        {
            pending_labels.push(PendingLabel {
                source: None,
                anchor: y1,
                alt_anchors: Vec::new(),
                latex: yl.clone(),
                font_size: axes.font_size + 1.0,
                color: ColorSpec::Role(ColorRole::Axis),
                placement: LabelPlacement::Auto {
                    prefer: Some(Direction8::W),
                    offset_px: 6.0,
                },
                centered_preferred: false,
                priority: LabelPriority::AxisTick,
                metrics,
            });
        }

        if let Some(ol) = &axes.origin_label
            && axes.x_scale == AxisScale::Linear
            && axes.y_scale == AxisScale::Linear
            && (x_min..=x_max).contains(&0.0)
            && (y_min..=y_max).contains(&0.0)
            && let Ok(metrics) = measurer.measure(ol, axes.font_size)
        {
            let origin_s = tf.world_to_screen(WorldPoint::new(0.0, 0.0));
            pending_labels.push(PendingLabel {
                source: None,
                anchor: origin_s,
                alt_anchors: Vec::new(),
                latex: ol.clone(),
                font_size: axes.font_size,
                color: ColorSpec::Role(ColorRole::Axis),
                placement: LabelPlacement::Auto {
                    prefer: Some(Direction8::Sw),
                    offset_px: 5.0,
                },
                centered_preferred: false,
                priority: LabelPriority::AxisTick,
                metrics,
            });
        }

        Ok(())
    }

    pub(super) fn resolve_ticks_with_world(
        &self,
        spec: &TickSpec,
        scale: AxisScale,
        range: [f64; 2],
        px_span: f64,
        skip_zero: bool,
        params: &HashMap<String, f64>,
    ) -> Result<Vec<(f64, String)>, CoreError> {
        if scale == AxisScale::Log10 && matches!(spec, TickSpec::Auto) {
            return Ok(generate_log10_major_ticks(range, px_span));
        }
        match spec {
            TickSpec::None => Ok(Vec::new()),
            TickSpec::Explicit(marks) => {
                let mut out = Vec::with_capacity(marks.len());
                for m in marks {
                    let v = self.eval_expr_or_num("__axes__", &m.value, params)?;
                    if v >= range[0] - 1e-9 && v <= range[1] + 1e-9 {
                        let lbl = m.label.clone().unwrap_or_else(|| format_clean_number(v));
                        out.push((v, lbl));
                    }
                }
                Ok(out)
            }
            TickSpec::Pi => {
                let step = compute_nice_pi_step(range, px_span);
                Ok(generate_step_ticks(range, step, skip_zero)
                    .into_iter()
                    .map(|v| (v, format_pi_multiple(v)))
                    .collect())
            }
            TickSpec::Step(step) => {
                let is_pi = is_pi_multiple_step(*step);
                Ok(generate_step_ticks(range, *step, skip_zero)
                    .into_iter()
                    .map(|v| {
                        let lbl = if is_pi {
                            format_pi_multiple(v)
                        } else {
                            format_clean_number(v)
                        };
                        (v, lbl)
                    })
                    .collect())
            }
            TickSpec::Auto => {
                let step = compute_nice_step(range, px_span);
                Ok(generate_step_ticks(range, step, skip_zero)
                    .into_iter()
                    .map(|v| (v, format_clean_number(v)))
                    .collect())
            }
        }
    }
}
