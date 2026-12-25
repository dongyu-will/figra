use crate::label::LabelRequest;
use crate::viewport::ViewportTransform;
use figra_expr::{CompiledExpr, ExprError};
use figra_scene::{
    AxesMode, AxisScale, ExprOrNum, NodeId, NodeKind, Scene, SceneError, SceneNode, TickSpec,
    Viewport,
};
use std::collections::{HashMap, HashSet, VecDeque};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("scene validation failed: {0}")]
    Scene(#[from] SceneError),
    #[error("expression error in node `{node}`: {source}")]
    Expr {
        node: String,
        #[source]
        source: ExprError,
    },
    #[error("expression error: {0}")]
    RawExpr(#[from] ExprError),
    #[error("cyclic dependency involving node `{0}`")]
    CyclicDependency(String),
    #[error("evaluation error in node `{node}`: {reason}")]
    Eval { node: String, reason: String },
    #[error("resource limit exceeded: {0}")]
    ResourceLimitExceeded(String),
}

#[derive(Debug, Clone)]
pub struct CompiledScene {
    pub scene: Scene,
    pub nodes_by_id: HashMap<NodeId, SceneNode>,
    pub topo_order: Vec<NodeId>,
    pub dependents: HashMap<NodeId, Vec<NodeId>>,
    pub expr_cache: HashMap<String, CompiledExpr>,
    pub param_ids: HashSet<NodeId>,
}

impl CompiledScene {
    pub fn compile(scene: Scene) -> Result<Self, CoreError> {
        Self::compile_or_return(scene).map_err(|boxed| boxed.1)
    }

    pub fn compile_or_return(scene: Scene) -> Result<Self, Box<(Scene, CoreError)>> {
        if let Err(err) = scene.validate() {
            return Err(Box::new((scene, CoreError::Scene(err))));
        }

        let mut nodes_by_id = HashMap::with_capacity(scene.nodes.len());
        let mut param_ids = HashSet::new();
        for node in &scene.nodes {
            if matches!(node.kind, NodeKind::Param { .. }) {
                param_ids.insert(node.id.clone());
            }
            nodes_by_id.insert(node.id.clone(), node.clone());
        }

        let mut expr_cache = HashMap::new();
        if let Err(err) = compile_all_scene_exprs(&scene, &mut expr_cache) {
            return Err(Box::new((scene, err)));
        }

        // Build DAG: edge `dep -> node` means `node` depends on `dep`.
        let mut indegree: HashMap<NodeId, usize> = HashMap::with_capacity(scene.nodes.len());
        let mut dependents: HashMap<NodeId, Vec<NodeId>> =
            HashMap::with_capacity(scene.nodes.len());
        for node in &scene.nodes {
            indegree.insert(node.id.clone(), 0);
            dependents.insert(node.id.clone(), Vec::new());
        }

        for node in &scene.nodes {
            let mut deps: HashSet<NodeId> =
                node.explicit_node_refs().into_iter().cloned().collect();
            collect_implicit_param_deps(node, &expr_cache, &param_ids, &mut deps);
            deps.remove(&node.id);

            for dep in deps {
                if let Some(list) = dependents.get_mut(&dep) {
                    list.push(node.id.clone());
                }
                if let Some(deg) = indegree.get_mut(&node.id) {
                    *deg += 1;
                }
            }
        }

        // Kahn's topological sort preserving original declaration order when ready.
        let mut queue = VecDeque::new();
        for node in &scene.nodes {
            if indegree.get(&node.id).copied().unwrap_or(0) == 0 {
                queue.push_back(node.id.clone());
            }
        }

        let mut topo_order = Vec::with_capacity(scene.nodes.len());
        while let Some(id) = queue.pop_front() {
            topo_order.push(id.clone());
            if let Some(children) = dependents.get(&id) {
                for child in children {
                    let deg = indegree.get_mut(child).unwrap();
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(child.clone());
                    }
                }
            }
        }

        if topo_order.len() != scene.nodes.len() {
            let stuck = scene
                .nodes
                .iter()
                .find(|n| indegree.get(&n.id).copied().unwrap_or(0) > 0)
                .map(|n| n.id.0.clone())
                .unwrap_or_else(|| "unknown".to_owned());
            return Err(Box::new((scene, CoreError::CyclicDependency(stuck))));
        }

        Ok(Self {
            scene,
            nodes_by_id,
            topo_order,
            dependents,
            expr_cache,
            param_ids,
        })
    }

    pub fn extract_labels(
        &self,
        viewport_override: Option<&Viewport>,
    ) -> Result<Vec<LabelRequest>, CoreError> {
        let vp = viewport_override.unwrap_or(&self.scene.viewport);
        let tf = ViewportTransform::from_viewport_with_axes(vp, self.scene.axes.as_ref());
        let mut requests = Vec::new();
        let mut seen = HashSet::new();

        let mut push_req = |latex: &str, font_size: f64| {
            let key = (latex.to_owned(), (font_size * 10.0).round() as u32);
            if seen.insert(key) {
                requests.push(LabelRequest {
                    latex: latex.to_owned(),
                    font_size,
                });
            }
        };

        if let Some(axes) = &self.scene.axes {
            let fs = axes.font_size;
            if let Some(xl) = &axes.x_label {
                push_req(xl, fs + 1.0);
            }
            if axes.mode != AxesMode::NumberLine
                && let Some(yl) = &axes.y_label
            {
                push_req(yl, fs + 1.0);
            }
            if let Some(ol) = &axes.origin_label {
                push_req(ol, fs);
            }
            let skip_x_zero = axes.origin_label.is_some()
                || (tf.world_x_range[0]..=tf.world_x_range[1]).contains(&0.0);
            let skip_y_zero = axes.origin_label.is_some()
                || (tf.world_y_range[0]..=tf.world_y_range[1]).contains(&0.0);
            for tick in resolve_tick_labels_scaled(
                &axes.x_ticks,
                axes.x_scale,
                tf.world_x_range,
                tf.plot_rect.width,
                skip_x_zero,
            ) {
                push_req(&tick, (fs - 1.5).max(9.0));
            }
            if axes.mode != AxesMode::NumberLine {
                for tick in resolve_tick_labels_scaled(
                    &axes.y_ticks,
                    axes.y_scale,
                    tf.world_y_range,
                    tf.plot_rect.height,
                    skip_y_zero,
                ) {
                    push_req(&tick, (fs - 1.5).max(9.0));
                }
            }
        }

        if let Some(cam) = &self.scene.camera3d
            && cam.show_axes
        {
            for ax in ["x", "y", "z"] {
                push_req(ax, 13.0);
            }
            push_req("O", 12.5);
        }

        for node in &self.scene.nodes {
            if let Some(lbl) = &node.label {
                push_req(&lbl.latex, lbl.font_size.unwrap_or(14.0));
            }
            if let NodeKind::Label {
                latex, font_size, ..
            } = &node.kind
            {
                push_req(latex, font_size.unwrap_or(14.0));
            }
        }

        Ok(requests)
    }
}

pub fn resolve_tick_labels(
    spec: &TickSpec,
    range: [f64; 2],
    px_span: f64,
    skip_zero_if_origin: bool,
) -> Vec<String> {
    resolve_tick_labels_scaled(spec, AxisScale::Linear, range, px_span, skip_zero_if_origin)
}

pub fn resolve_tick_labels_scaled(
    spec: &TickSpec,
    scale: AxisScale,
    range: [f64; 2],
    px_span: f64,
    skip_zero_if_origin: bool,
) -> Vec<String> {
    if scale == AxisScale::Log10 && matches!(spec, TickSpec::Auto) {
        return generate_log10_major_ticks(range, px_span)
            .into_iter()
            .map(|(_, lbl)| lbl)
            .collect();
    }
    match spec {
        TickSpec::None => Vec::new(),
        TickSpec::Explicit(marks) => marks
            .iter()
            .filter_map(|m| {
                m.label.clone().or_else(|| match &m.value {
                    ExprOrNum::Num(v) => Some(format_clean_number(*v)),
                    ExprOrNum::Expr(s) => Some(s.clone()),
                })
            })
            .collect(),
        TickSpec::Pi => {
            let step = compute_nice_pi_step(range, px_span);
            generate_step_ticks(range, step, skip_zero_if_origin)
                .into_iter()
                .map(format_pi_multiple)
                .collect()
        }
        TickSpec::Step(step) => {
            let fmt = if is_pi_multiple_step(*step) {
                format_pi_multiple
            } else {
                format_clean_number
            };
            generate_step_ticks(range, *step, skip_zero_if_origin)
                .into_iter()
                .map(fmt)
                .collect()
        }
        TickSpec::Auto => {
            let step = compute_nice_step(range, px_span);
            generate_step_ticks(range, step, skip_zero_if_origin)
                .into_iter()
                .map(format_clean_number)
                .collect()
        }
    }
}

pub(crate) fn generate_log10_major_ticks(range: [f64; 2], px_span: f64) -> Vec<(f64, String)> {
    if range[0] <= 0.0 || range[1] <= range[0] || !range[0].is_finite() || !range[1].is_finite() {
        return Vec::new();
    }
    let k_min = (range[0].log10() - 1e-9).ceil() as i32;
    let k_max = (range[1].log10() + 1e-9).floor() as i32;
    if k_max < k_min {
        return Vec::new();
    }
    let count = (k_max - k_min + 1).max(1) as f64;
    let max_ticks = (px_span / 46.0).clamp(3.0, 12.0);
    let stride = (count / max_ticks).ceil().max(1.0) as i32;
    let mut out = Vec::new();
    let mut k = k_min;
    while k <= k_max {
        let val = 10_f64.powi(k);
        if val.is_finite() {
            let lbl = match k {
                0 => "1".to_owned(),
                1 => "10".to_owned(),
                _ => format!("10^{{{k}}}"),
            };
            out.push((val, lbl));
        }
        k += stride;
    }
    out
}

pub(crate) fn generate_log10_minor_grid(range: [f64; 2]) -> Vec<f64> {
    if range[0] <= 0.0 || range[1] <= range[0] || !range[0].is_finite() || !range[1].is_finite() {
        return Vec::new();
    }
    let k_min = range[0].log10().floor() as i32;
    let k_max = range[1].log10().ceil() as i32;
    if k_max - k_min > 8 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for k in k_min..=k_max {
        let base = 10_f64.powi(k);
        for m in 2..=9 {
            let v = m as f64 * base;
            if v > range[0] * (1.0 + 1e-9) && v < range[1] * (1.0 - 1e-9) {
                out.push(v);
            }
        }
    }
    out
}

pub fn compute_nice_pi_step(range: [f64; 2], px_span: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let span = (range[1] - range[0]).abs().max(1e-9);
    let target_ticks = (px_span / 74.0).clamp(3.0, 9.0);
    let candidates = [
        pi / 24.0,
        pi / 12.0,
        pi / 6.0,
        pi / 4.0,
        pi / 3.0,
        pi / 2.0,
        pi,
        2.0 * pi,
        4.0 * pi,
        8.0 * pi,
    ];
    for &step in &candidates {
        if span / step <= target_ticks {
            return step;
        }
    }
    let mut step = 16.0 * pi;
    while span / step > target_ticks && step.is_finite() {
        step *= 2.0;
    }
    step
}

pub fn is_pi_multiple_step(step: f64) -> bool {
    if !step.is_finite() || step <= 0.0 {
        return false;
    }
    let ratio = step / std::f64::consts::PI;
    for q in [1_u32, 2, 3, 4, 6, 8, 12, 24] {
        let p = (ratio * q as f64).round();
        if (1.0..=24.0).contains(&p) && (ratio - p / q as f64).abs() < 1e-5 {
            return true;
        }
    }
    false
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

pub fn format_pi_multiple(v: f64) -> String {
    if v.abs() < 1e-9 {
        return "0".to_owned();
    }
    let step_24 = std::f64::consts::PI / 24.0;
    let steps = (v / step_24).round() as i64;
    if (v - steps as f64 * step_24).abs() > 1e-4 {
        return format_clean_number(v);
    }
    let neg = steps < 0;
    let abs_t = steps.unsigned_abs();
    let g = gcd_u64(abs_t, 24);
    let num = abs_t / g;
    let den = 24 / g;
    let sign = if neg { "-" } else { "" };
    if den == 1 {
        if num == 1 {
            format!("{sign}\\pi")
        } else {
            format!("{sign}{num}\\pi")
        }
    } else if num == 1 {
        format!("{sign}\\frac{{\\pi}}{{{den}}}")
    } else {
        format!("{sign}\\frac{{{num}\\pi}}{{{den}}}")
    }
}

pub fn compute_nice_step(range: [f64; 2], px_span: f64) -> f64 {
    let span = (range[1] - range[0]).abs().max(1e-9);
    let target_ticks = (px_span / 68.0).clamp(3.0, 10.0);
    let raw = span / target_ticks;
    let mag = 10.0_f64.powf(raw.log10().floor());
    let norm = raw / mag;
    let nice = if norm < 1.5 {
        1.0
    } else if norm < 3.5 {
        2.0
    } else if norm < 7.5 {
        5.0
    } else {
        10.0
    };
    nice * mag
}

pub fn generate_step_ticks(range: [f64; 2], step: f64, skip_zero: bool) -> Vec<f64> {
    if !step.is_finite() || step <= 0.0 {
        return Vec::new();
    }
    let span = (range[1] - range[0]).abs();
    let mut effective_step = step;
    if span / effective_step > 64.0 {
        let factor = (span / (effective_step * 64.0)).ceil();
        let exp = factor.log10().floor();
        let base = 10.0_f64.powf(exp);
        let norm = factor / base;
        let mult = if norm <= 1.0 {
            1.0
        } else if norm <= 2.0 {
            2.0
        } else if norm <= 5.0 {
            5.0
        } else {
            10.0
        };
        effective_step *= mult * base;
    }
    let start_k = (range[0] / effective_step).ceil() as i64;
    let end_k = (range[1] / effective_step).floor() as i64;
    let mut vals = Vec::new();
    for k in start_k..=end_k {
        let v = k as f64 * effective_step;
        if skip_zero && v.abs() < effective_step * 1e-6 {
            continue;
        }
        // Leave slight margin near range edges for axis arrows/labels
        if v > range[0] + effective_step * 0.05 && v < range[1] - effective_step * 0.05 {
            vals.push(if v.abs() < 1e-12 { 0.0 } else { v });
        }
    }
    vals
}

pub fn format_clean_number(v: f64) -> String {
    if v.abs() < 1e-10 {
        return "0".to_owned();
    }
    let rounded = (v * 1e6).round() / 1e6;
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}", rounded.round() as i64)
    } else {
        let s = format!("{:.4}", rounded);
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn compile_expr_cached(
    node_id: &str,
    src: &str,
    cache: &mut HashMap<String, CompiledExpr>,
) -> Result<(), CoreError> {
    if !cache.contains_key(src) {
        let compiled = CompiledExpr::parse(src).map_err(|source| CoreError::Expr {
            node: node_id.to_owned(),
            source,
        })?;
        cache.insert(src.to_owned(), compiled);
    }
    Ok(())
}

fn compile_all_scene_exprs(
    scene: &Scene,
    cache: &mut HashMap<String, CompiledExpr>,
) -> Result<(), CoreError> {
    scene.visit_axes_exprs(&mut |s| compile_expr_cached("__axes__", s, cache))?;
    for node in &scene.nodes {
        let id = node.id.as_str();
        node.visit_exprs(&mut |s| compile_expr_cached(id, s, cache))?;
    }
    Ok(())
}

fn check_src_param(
    src: &str,
    expr_cache: &HashMap<String, CompiledExpr>,
    param_ids: &HashSet<NodeId>,
    out: &mut HashSet<NodeId>,
) {
    if let Some(compiled) = expr_cache.get(src) {
        for var in compiled.variables() {
            let candidate = NodeId(var);
            if param_ids.contains(&candidate) {
                out.insert(candidate);
            }
        }
    }
}

fn collect_implicit_param_deps(
    node: &SceneNode,
    expr_cache: &HashMap<String, CompiledExpr>,
    param_ids: &HashSet<NodeId>,
    out: &mut HashSet<NodeId>,
) {
    node.for_each_expr(|src| check_src_param(src, expr_cache, param_ids, out));
}
