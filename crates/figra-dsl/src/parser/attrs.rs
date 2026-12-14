use super::COLOR_ROLES;
use super::tokens::{
    find_top_level_str, parse_bool, parse_expr_or_num, parse_f64, split_range_op, split_top_level,
    strip_call, unquote,
};
use crate::error::{DslError, suggest_closest};
use figra_scene::{
    BraceSide, ColorRole, ColorSpec, DashPattern, Direction8, ExprOrNum, FillPattern, FillStyle,
    LabelPlacement, LineSpan, LineSpanKeyword, MAX_STEPS, NodeLabel, Plane3d, PointMarker,
    RiemannMode, ScanDirection, StrokeStyle, is_valid_hex_color,
};

pub(super) const ATTR_KEYS: &[&str] = &[
    "color",
    "width",
    "dash",
    "opacity",
    "fill",
    "fill_opacity",
    "pattern",
    "bg_opacity",
    "label",
    "pos",
    "interactive",
    "marker",
    "hidden_dash",
    "hidden_color",
    "occludes",
    "z",
    "normal",
    "span",
    "grid",
    "normalize",
    "scale",
    "arrow",
    "side",
    "amp",
    "offset",
    "level",
    "res",
    "length",
    "show_endpoints",
    "border",
    "border_width",
    "border_dash",
    "param",
    "font_size",
    "wireframe",
    "caps",
    "dir",
    "at",
    "plane",
    "coord",
    "drops",
    "drop_dash",
    "drop_color",
    "show_jumps",
    "dot_radius",
    "angle",
    "marks",
    "count",
    "radius",
    "size",
    "ticks",
    "parallel",
    "rot",
    "n",
    "mode",
    "from",
    "coils",
    "levels",
    "steps",
    "bw",
    "bar_width",
    "smooth",
    "closed",
    "visible",
    "step",
    "only",
];

const ATTR_KEY_ALIASES: &[&str] = &["c", "f", "op", "fop", "w", "lbl"];

const BARE_ATTR_FLAGS: &[&str] = &[
    "dashed",
    "dotted",
    "hollow",
    "nomarker",
    "cross",
    "plus",
    "square",
    "otimes",
    "odot",
    "hidden",
    "interactive",
    "arrow",
    "caps",
    "nocaps",
    "wireframe",
    "nowireframe",
    "normalize",
    "smooth",
    "closed",
];

fn is_quoted_literal(seg: &str) -> bool {
    let t = seg.trim();
    if t.len() < 2 || !t.starts_with('"') {
        return false;
    }
    let mut escaped = false;
    let mut iter = t[1..].char_indices().peekable();
    while let Some((_, ch)) = iter.next() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return iter.peek().is_none();
        }
    }
    false
}

#[derive(Debug, Clone, Copy)]
pub(super) enum DropsAttr {
    Count(usize),
    Axes { x: bool, y: bool },
}

#[derive(Default)]
pub(super) struct ParsedAttrs {
    pub(super) color: Option<ColorSpec>,
    pub(super) width: Option<f64>,
    pub(super) dash: Option<DashPattern>,
    pub(super) opacity: Option<f64>,
    pub(super) fill_color: Option<ColorSpec>,
    pub(super) fill_opacity: Option<f64>,
    pub(super) fill_pattern: Option<FillPattern>,
    pub(super) bg_opacity: Option<f64>,
    pub(super) label: Option<String>,
    pub(super) label_pos: Option<LabelPlacement>,
    pub(super) label_param: Option<ExprOrNum>,
    pub(super) font_size: Option<f64>,
    pub(super) visible: Option<bool>,
    pub(super) step: Option<u32>,
    pub(super) step_end: Option<u32>,
    pub(super) has_step_attr: bool,
    pub(super) has_only_attr: bool,
    pub(super) interactive: bool,
    pub(super) marker: Option<PointMarker>,
    pub(super) hidden_dash: Option<DashPattern>,
    pub(super) hidden_color: Option<ColorSpec>,
    pub(super) occludes: Option<bool>,
    pub(super) z_index: i32,
    pub(super) normal: bool,
    pub(super) span: Option<LineSpan>,
    pub(super) grid: Option<(usize, usize)>,
    pub(super) normalize: Option<bool>,
    pub(super) scale: Option<f64>,
    pub(super) arrow: Option<f64>,
    pub(super) side: Option<BraceSide>,
    pub(super) amp: Option<f64>,
    pub(super) offset: Option<f64>,
    pub(super) level: Option<f64>,
    pub(super) res: Option<usize>,
    pub(super) length: Option<f64>,
    pub(super) show_endpoints: Option<bool>,
    pub(super) border: Option<ColorSpec>,
    pub(super) border_width: Option<f64>,
    pub(super) border_dash: Option<DashPattern>,
    pub(super) wireframe: Option<bool>,
    pub(super) caps: Option<bool>,
    pub(super) dir: Option<ScanDirection>,
    pub(super) at: Option<ExprOrNum>,
    pub(super) plane: Option<Plane3d>,
    pub(super) coord: Option<ExprOrNum>,
    pub(super) drops: Option<DropsAttr>,
    pub(super) drop_dash: Option<DashPattern>,
    pub(super) drop_color: Option<ColorSpec>,
    pub(super) show_jumps: Option<bool>,
    pub(super) dot_radius: Option<f64>,
    pub(super) angle: Option<[ExprOrNum; 2]>,
    pub(super) marks: Option<u8>,
    pub(super) radius: Option<f64>,
    pub(super) size: Option<f64>,
    pub(super) ticks: Option<u8>,
    pub(super) parallel: Option<u8>,
    pub(super) rot: Option<ExprOrNum>,
    pub(super) n: Option<usize>,
    pub(super) mode_raw: Option<String>,
    pub(super) from: Option<String>,
    pub(super) coils: Option<usize>,
    pub(super) levels: Option<Vec<ExprOrNum>>,
    pub(super) level_range: Option<[f64; 2]>,
    pub(super) steps: Option<usize>,
    pub(super) bar_width: Option<f64>,
    pub(super) smooth: bool,
    pub(super) closed: bool,
}

impl ParsedAttrs {
    pub(super) fn to_stroke(&self, default_color: ColorRole) -> StrokeStyle {
        StrokeStyle {
            color: self.color.clone().unwrap_or(ColorSpec::Role(default_color)),
            width: self.width.unwrap_or(2.0),
            dash: self.dash.clone().unwrap_or(DashPattern::Solid),
            opacity: self.opacity.unwrap_or(1.0),
        }
    }

    pub(super) fn to_fill(&self, default_color: ColorRole, default_opacity: f64) -> FillStyle {
        FillStyle {
            color: self
                .fill_color
                .clone()
                .or_else(|| self.color.clone())
                .unwrap_or(ColorSpec::Role(default_color)),
            opacity: self.fill_opacity.unwrap_or(default_opacity),
            pattern: self.fill_pattern.clone().unwrap_or(FillPattern::Solid),
            background_opacity: self.bg_opacity.unwrap_or(0.0),
        }
    }

    pub(super) fn optional_fill(&self) -> Option<FillStyle> {
        if self.fill_color.is_some() || self.fill_opacity.is_some() || self.fill_pattern.is_some() {
            Some(self.to_fill(ColorRole::ShadedFill, 0.25))
        } else {
            None
        }
    }

    pub(super) fn to_hidden_stroke(&self) -> Option<StrokeStyle> {
        if self.hidden_dash.is_none() && self.hidden_color.is_none() {
            return None;
        }
        Some(StrokeStyle {
            color: self
                .hidden_color
                .clone()
                .unwrap_or(ColorSpec::Role(ColorRole::Auxiliary)),
            width: self.width.map(|w| (w * 0.85).max(1.0)).unwrap_or(1.4),
            dash: self.hidden_dash.clone().unwrap_or(DashPattern::Dashed),
            opacity: 0.65,
        })
    }

    pub(super) fn to_node_label(&self) -> Option<NodeLabel> {
        self.label.as_ref().map(|latex| NodeLabel {
            latex: latex.clone(),
            font_size: self.font_size,
            color: None,
            placement: self.label_pos.clone().unwrap_or_default(),
            param: self.label_param.clone(),
        })
    }

    pub(super) fn riemann_mode(&self, line: usize) -> Result<Option<RiemannMode>, DslError> {
        let Some(raw) = &self.mode_raw else {
            return Ok(None);
        };
        let mode = match raw.as_str() {
            "left" => RiemannMode::Left,
            "right" => RiemannMode::Right,
            "mid" | "midpoint" => RiemannMode::Midpoint,
            "trapezoid" | "trap" => RiemannMode::Trapezoid,
            _ => {
                return Err(DslError::new(
                    line,
                    1,
                    format!(
                        "invalid riemann mode `{raw}` (expected left, right, mid, or trapezoid)"
                    ),
                ));
            }
        };
        Ok(Some(mode))
    }

    pub(super) fn lens_concave(&self, line: usize) -> Result<bool, DslError> {
        let Some(raw) = &self.mode_raw else {
            return Ok(false);
        };
        match raw.as_str() {
            "convex" => Ok(false),
            "concave" => Ok(true),
            _ => Err(DslError::new(
                line,
                1,
                format!("invalid lens mode `{raw}` (expected convex or concave)"),
            )),
        }
    }

    pub(super) fn mag_field_out(&self, line: usize) -> Result<bool, DslError> {
        let Some(raw) = &self.mode_raw else {
            return Ok(false);
        };
        match raw.as_str() {
            "in" | "into" | "cross" => Ok(false),
            "out" | "dot" => Ok(true),
            _ => Err(DslError::new(
                line,
                1,
                format!("invalid mag_field mode `{raw}` (expected in or out)"),
            )),
        }
    }
}

pub(super) fn is_attr_segment(seg: &str) -> bool {
    let t = seg.trim();
    if BARE_ATTR_FLAGS.contains(&t) || is_quoted_literal(t) {
        return true;
    }
    let Some((k, v)) = t.split_once('=') else {
        return false;
    };
    let key = k.trim();
    let val = v.trim();
    if key == "z" {
        return val.parse::<i32>().is_ok();
    }
    if ATTR_KEY_ALIASES.contains(&key) {
        return !val.contains("..");
    }
    ATTR_KEYS.contains(&key)
}

fn is_surface_domain_part(seg: &str) -> bool {
    let t = seg.trim();
    if split_range_op(t).is_some() {
        return true;
    }
    let Some((lhs, rhs)) = t.split_once('=') else {
        return false;
    };
    let var = lhs.trim();
    !var.is_empty()
        && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && split_range_op(rhs.trim()).is_some()
}

fn split_parts_and_attrs(
    parts: &[&str],
    line: usize,
    start_idx: usize,
    allow_mode: bool,
) -> Result<(String, ParsedAttrs), DslError> {
    let split_idx = if parts.len() <= start_idx {
        parts.len()
    } else {
        parts[start_idx..]
            .iter()
            .position(|p| is_attr_segment(p))
            .map(|i| i + start_idx)
            .unwrap_or(parts.len())
    };
    let body = parts[..split_idx].join(", ");
    let attrs = parse_attrs_with_options(&parts[split_idx..], line, allow_mode)?;
    Ok((body, attrs))
}

pub(super) fn split_body_and_attrs(
    s: &str,
    line: usize,
) -> Result<(String, ParsedAttrs), DslError> {
    let parts = split_top_level(s, ',');
    split_parts_and_attrs(&parts, line, 1, false)
}

pub(super) fn split_body_and_attrs_with_mode(
    s: &str,
    line: usize,
) -> Result<(String, ParsedAttrs), DslError> {
    let parts = split_top_level(s, ',');
    split_parts_and_attrs(&parts, line, 1, true)
}

pub(super) fn split_surface3d_body_and_attrs(
    s: &str,
    line: usize,
) -> Result<(String, ParsedAttrs), DslError> {
    let parts = split_top_level(s, ',');
    let start_idx = if parts.len() >= 2
        && find_top_level_str(parts[0], " on ").is_some()
        && is_surface_domain_part(parts[1])
    {
        2
    } else {
        1
    };
    split_parts_and_attrs(&parts, line, start_idx, false)
}

pub(super) fn parse_attrs(segs: &[&str], line: usize) -> Result<ParsedAttrs, DslError> {
    parse_attrs_with_options(segs, line, false)
}

fn parse_attrs_with_options(
    segs: &[&str],
    line: usize,
    allow_mode: bool,
) -> Result<ParsedAttrs, DslError> {
    let mut out = ParsedAttrs::default();
    for seg in segs {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        if is_quoted_literal(seg) {
            out.label = Some(unquote(seg));
            continue;
        }
        match seg {
            "dashed" => {
                out.dash = Some(DashPattern::Dashed);
                continue;
            }
            "dotted" => {
                out.dash = Some(DashPattern::Dotted);
                continue;
            }
            "hollow" => {
                out.marker = Some(PointMarker::Hollow);
                continue;
            }
            "nomarker" => {
                out.marker = Some(PointMarker::None);
                continue;
            }
            "cross" => {
                out.marker = Some(PointMarker::Cross);
                continue;
            }
            "plus" => {
                out.marker = Some(PointMarker::Plus);
                continue;
            }
            "square" => {
                out.marker = Some(PointMarker::Square);
                continue;
            }
            "otimes" => {
                out.marker = Some(PointMarker::CircleCross);
                continue;
            }
            "odot" => {
                out.marker = Some(PointMarker::CircleDot);
                continue;
            }
            "hidden" => {
                out.visible = Some(false);
                continue;
            }
            "interactive" => {
                out.interactive = true;
                continue;
            }
            "arrow" => {
                out.arrow = Some(7.5);
                continue;
            }
            "caps" => {
                out.caps = Some(true);
                continue;
            }
            "nocaps" => {
                out.caps = Some(false);
                continue;
            }
            "wireframe" => {
                out.wireframe = Some(true);
                continue;
            }
            "nowireframe" => {
                out.wireframe = Some(false);
                continue;
            }
            "normalize" => {
                out.normalize = Some(true);
                continue;
            }
            "smooth" => {
                out.smooth = true;
                continue;
            }
            "closed" => {
                out.closed = true;
                continue;
            }
            _ => {}
        }
        let Some((raw_k, raw_v)) = seg.split_once('=') else {
            return Err(DslError::new(
                line,
                1,
                format!(
                    "invalid attribute `{seg}` (expected `key=value`, bare flag, or `\"label\"`)"
                ),
            )
            .with_code("E_UNKNOWN_OPTION")
            .with_suggestions(suggest_closest(seg, BARE_ATTR_FLAGS, 2)));
        };
        let key = raw_k.trim();
        let val = raw_v.trim();
        match key {
            "color" | "c" => out.color = Some(parse_color(val, line)?),
            "width" | "w" => out.width = Some(parse_f64(val, line, "width")?),
            "dash" => out.dash = Some(parse_dash(val, line)?),
            "opacity" | "op" => out.opacity = Some(parse_f64(val, line, "opacity")?),
            "fill" | "f" => out.fill_color = Some(parse_color(val, line)?),
            "fill_opacity" | "fop" => {
                out.fill_opacity = Some(parse_f64(val, line, "fill_opacity")?)
            }
            "pattern" => out.fill_pattern = Some(parse_pattern(val, line)?),
            "bg_opacity" => out.bg_opacity = Some(parse_f64(val, line, "bg_opacity")?),
            "label" | "lbl" => out.label = Some(unquote(val)),
            "pos" => out.label_pos = Some(parse_label_pos(val, line)?),
            "param" => out.label_param = Some(parse_expr_or_num(val)),
            "font_size" => out.font_size = Some(parse_f64(val, line, "font_size")?),
            "interactive" => out.interactive = parse_bool(val, line, "interactive")?,
            "marker" => out.marker = Some(parse_marker(val, line)?),
            "hidden_dash" => out.hidden_dash = Some(parse_dash(val, line)?),
            "hidden_color" => out.hidden_color = Some(parse_color(val, line)?),
            "occludes" => out.occludes = Some(parse_bool(val, line, "occludes")?),
            "z" => {
                out.z_index = val.parse::<i32>().map_err(|_| {
                    DslError::new(line, 1, format!("invalid integer z-index `{val}`"))
                })?;
            }
            "normal" => out.normal = parse_bool(val, line, "normal")?,
            "span" => out.span = Some(parse_line_span(val, line)?),
            "grid" => {
                let (gx, gy) = val.split_once('x').ok_or_else(|| {
                    DslError::new(line, 1, format!("expected `grid=WxH`, got `{val}`"))
                })?;
                let nx = gx
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| DslError::new(line, 1, format!("invalid grid width `{gx}`")))?;
                let ny = gy
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| DslError::new(line, 1, format!("invalid grid height `{gy}`")))?;
                out.grid = Some((nx, ny));
            }
            "normalize" => out.normalize = Some(parse_bool(val, line, "normalize")?),
            "scale" => out.scale = Some(parse_f64(val, line, "scale")?),
            "arrow" => {
                out.arrow = match val.trim() {
                    "true" => Some(7.5),
                    "false" => None,
                    _ => {
                        let v = parse_f64(val, line, "arrow")?;
                        if v <= 0.0 {
                            return Err(DslError::new(line, 1, "arrow size must be > 0"));
                        }
                        Some(v)
                    }
                };
            }
            "side" => {
                out.side = Some(match val {
                    "left" => BraceSide::Left,
                    "right" => BraceSide::Right,
                    _ => {
                        return Err(DslError::new(
                            line,
                            1,
                            format!("invalid brace side `{val}` (expected `left` or `right`)"),
                        ));
                    }
                });
            }
            "amp" => out.amp = Some(parse_f64(val, line, "amp")?),
            "offset" => out.offset = Some(parse_f64(val, line, "offset")?),
            "level" => out.level = Some(parse_f64(val, line, "level")?),
            "res" => {
                out.res = Some(
                    val.parse::<usize>()
                        .map_err(|_| DslError::new(line, 1, format!("invalid res `{val}`")))?,
                );
            }
            "length" => out.length = Some(parse_f64(val, line, "length")?),
            "show_endpoints" => out.show_endpoints = Some(parse_bool(val, line, "show_endpoints")?),
            "border" => out.border = Some(parse_color(val, line)?),
            "border_width" => out.border_width = Some(parse_f64(val, line, "border_width")?),
            "border_dash" => out.border_dash = Some(parse_dash(val, line)?),
            "wireframe" => out.wireframe = Some(parse_bool(val, line, "wireframe")?),
            "caps" => out.caps = Some(parse_bool(val, line, "caps")?),
            "dir" => {
                out.dir = Some(match val.trim() {
                    "vertical" | "y" => ScanDirection::Vertical,
                    "horizontal" | "x" => ScanDirection::Horizontal,
                    "polar" | "r" => ScanDirection::Polar,
                    _ => {
                        return Err(DslError::new(
                            line,
                            1,
                            format!(
                                "invalid dir `{val}` (expected vertical, horizontal, or polar)"
                            ),
                        ));
                    }
                });
            }
            "at" => out.at = Some(parse_expr_or_num(val)),
            "plane" => {
                out.plane = Some(match val.trim() {
                    "xy" | "xOy" => Plane3d::Xy,
                    "xz" | "xOz" => Plane3d::Xz,
                    "yz" | "yOz" => Plane3d::Yz,
                    _ => {
                        return Err(DslError::new(
                            line,
                            1,
                            format!("invalid plane `{val}` (expected xy, xz, or yz)"),
                        ));
                    }
                });
            }
            "coord" => out.coord = Some(parse_expr_or_num(val)),
            "drops" => {
                out.drops = Some(if let Ok(n) = val.parse::<usize>() {
                    DropsAttr::Count(n)
                } else {
                    match val.trim() {
                        "x" => DropsAttr::Axes { x: true, y: false },
                        "y" => DropsAttr::Axes { x: false, y: true },
                        "xy" | "yx" | "both" => DropsAttr::Axes { x: true, y: true },
                        "none" => DropsAttr::Axes { x: false, y: false },
                        _ => {
                            return Err(DslError::new(
                                line,
                                1,
                                format!(
                                    "invalid drops `{val}` (expected x, y, xy, none, or integer)"
                                ),
                            ));
                        }
                    }
                });
            }
            "drop_dash" => out.drop_dash = Some(parse_dash(val, line)?),
            "drop_color" => out.drop_color = Some(parse_color(val, line)?),
            "show_jumps" => out.show_jumps = Some(parse_bool(val, line, "show_jumps")?),
            "dot_radius" => out.dot_radius = Some(parse_f64(val, line, "dot_radius")?),
            "angle" => {
                let (a, b) = split_range_op(val).ok_or_else(|| {
                    DslError::new(
                        line,
                        1,
                        format!("expected `lo..hi` for `angle`, got `{val}`"),
                    )
                })?;
                out.angle = Some([parse_expr_or_num(a), parse_expr_or_num(b)]);
            }
            "marks" | "count" => {
                let m = val.parse::<u8>().map_err(|_| {
                    DslError::new(line, 1, format!("invalid {key} `{val}` (expected 1..=3)"))
                })?;
                if !(1..=3).contains(&m) {
                    return Err(DslError::new(
                        line,
                        1,
                        format!("{key} `{m}` out of range (expected 1..=3)"),
                    ));
                }
                out.marks = Some(m);
            }
            "radius" => {
                let r = parse_f64(val, line, "radius")?;
                if r <= 0.0 {
                    return Err(DslError::new(line, 1, "radius must be > 0"));
                }
                out.radius = Some(r);
            }
            "size" => {
                let sz = parse_f64(val, line, "size")?;
                if sz <= 0.0 {
                    return Err(DslError::new(line, 1, "size must be > 0"));
                }
                out.size = Some(sz);
            }
            "ticks" => {
                let t = val.parse::<u8>().map_err(|_| {
                    DslError::new(line, 1, format!("invalid ticks `{val}` (expected 0..=3)"))
                })?;
                if t > 3 {
                    return Err(DslError::new(line, 1, "ticks must be in 0..=3"));
                }
                out.ticks = Some(t);
            }
            "parallel" => {
                let p = val.parse::<u8>().map_err(|_| {
                    DslError::new(
                        line,
                        1,
                        format!("invalid parallel `{val}` (expected 0..=2)"),
                    )
                })?;
                if p > 2 {
                    return Err(DslError::new(line, 1, "parallel must be in 0..=2"));
                }
                out.parallel = Some(p);
            }
            "rot" => out.rot = Some(parse_expr_or_num(val)),
            "n" => {
                let count = val.parse::<usize>().map_err(|_| {
                    DslError::new(line, 1, format!("invalid n `{val}` (expected 1..=128)"))
                })?;
                if !(1..=128).contains(&count) {
                    return Err(DslError::new(
                        line,
                        1,
                        format!("n `{count}` out of range (expected 1..=128)"),
                    ));
                }
                out.n = Some(count);
            }
            "mode" => {
                if !allow_mode {
                    return Err(DslError::new(
                        line,
                        1,
                        format!(
                            "unsupported attribute `mode={}` on this statement",
                            val.trim()
                        ),
                    )
                    .with_hint("`mode=` is only supported on `riemann`, `lens`, and `mag_field`"));
                }
                out.mode_raw = Some(val.trim().to_owned());
            }
            "from" => out.from = Some(unquote(val)),
            "coils" => {
                let c = val.parse::<usize>().map_err(|_| {
                    DslError::new(line, 1, format!("invalid coils `{val}` (expected 1..=32)"))
                })?;
                if !(1..=32).contains(&c) {
                    return Err(DslError::new(
                        line,
                        1,
                        format!("coils `{c}` out of range (expected 1..=32)"),
                    ));
                }
                out.coils = Some(c);
            }
            "levels" => {
                let vt = val.trim();
                if let Some(inner) = vt.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    let mut list = Vec::new();
                    for item in split_top_level(inner, ',') {
                        let item = item.trim();
                        if !item.is_empty() {
                            list.push(parse_expr_or_num(item));
                        }
                    }
                    if list.is_empty() {
                        return Err(DslError::new(
                            line,
                            1,
                            "contour `levels=[...]` requires at least one value",
                        ));
                    }
                    out.levels = Some(list);
                } else if let Some((lo_s, hi_s)) = split_range_op(vt) {
                    let lo = parse_f64(lo_s, line, "levels")?;
                    let hi = parse_f64(hi_s, line, "levels")?;
                    if lo >= hi {
                        return Err(DslError::new(
                            line,
                            1,
                            "contour `levels=lo..hi` requires lo < hi",
                        ));
                    }
                    out.level_range = Some([lo, hi]);
                } else if !vt.is_empty() {
                    out.levels = Some(vec![parse_expr_or_num(vt)]);
                } else {
                    return Err(DslError::new(
                        line,
                        1,
                        "expected `levels=[v1, v2, ...]` or `levels=lo..hi`",
                    ));
                }
            }
            "steps" => {
                let s = val.trim().parse::<usize>().map_err(|_| {
                    DslError::new(
                        line,
                        1,
                        format!("invalid steps `{val}` (expected 8..=1000)"),
                    )
                })?;
                if !(8..=1_000).contains(&s) {
                    return Err(DslError::new(
                        line,
                        1,
                        format!("steps `{s}` out of range (expected 8..=1000)"),
                    ));
                }
                out.steps = Some(s);
            }
            "bw" | "bar_width" => {
                let w = parse_f64(val, line, "bw")?;
                if w <= 0.0 {
                    return Err(DslError::new(line, 1, "bar width `bw` must be > 0"));
                }
                out.bar_width = Some(w);
            }
            "smooth" => out.smooth = parse_bool(val, line, "smooth")?,
            "closed" => out.closed = parse_bool(val, line, "closed")?,
            "visible" => out.visible = Some(parse_bool(val, line, "visible")?),
            "step" => {
                if out.has_only_attr {
                    return Err(DslError::new(
                        line,
                        1,
                        "cannot combine `step=` and `only=` on the same node",
                    )
                    .with_code("E_DSL_SYNTAX"));
                }
                out.has_step_attr = true;
                if let Some((lhs, rhs)) = val.split_once("..") {
                    let lhs_t = lhs.trim();
                    let rhs_t = rhs.trim();
                    if rhs_t.contains("..") || (lhs_t.is_empty() && rhs_t.is_empty()) {
                        return Err(DslError::new(
                            line,
                            1,
                            format!(
                                "invalid step range `{val}` (expected `a..b`, `a..`, or `..b` in 1..={MAX_STEPS})"
                            ),
                        )
                        .with_code("E_INVALID_VALUE"));
                    }
                    let start = if lhs_t.is_empty() {
                        None
                    } else {
                        Some(parse_step_num(lhs_t, line, "step")?)
                    };
                    let end = if rhs_t.is_empty() {
                        None
                    } else {
                        Some(parse_step_num(rhs_t, line, "step")?)
                    };
                    if let (Some(s), Some(e)) = (start, end)
                        && s > e
                    {
                        return Err(DslError::new(
                            line,
                            1,
                            format!("step range `{s}..{e}` requires start <= end"),
                        )
                        .with_code("E_INVALID_VALUE"));
                    }
                    out.step = start;
                    out.step_end = end;
                } else {
                    let s = parse_step_num(val, line, "step")?;
                    out.step = Some(s);
                    out.step_end = None;
                }
            }
            "only" => {
                if out.has_step_attr {
                    return Err(DslError::new(
                        line,
                        1,
                        "cannot combine `step=` and `only=` on the same node",
                    )
                    .with_code("E_DSL_SYNTAX"));
                }
                out.has_only_attr = true;
                let s = parse_step_num(val, line, "only")?;
                out.step = Some(s);
                out.step_end = Some(s);
            }
            _ => {
                return Err(DslError::new(line, 1, format!("unknown attribute `{key}`"))
                    .with_code("E_UNKNOWN_OPTION")
                    .with_suggestions(suggest_closest(key, ATTR_KEYS, 2)));
            }
        }
    }
    Ok(out)
}

fn parse_step_num(val: &str, line: usize, attr_name: &str) -> Result<u32, DslError> {
    let s = val.parse::<u32>().map_err(|_| {
        DslError::new(
            line,
            1,
            format!("invalid {attr_name} `{val}` (expected integer in 1..={MAX_STEPS})"),
        )
        .with_code("E_INVALID_VALUE")
    })?;
    if s == 0 || s > MAX_STEPS as u32 {
        return Err(DslError::new(
            line,
            1,
            format!("{attr_name} `{s}` out of range (expected 1..={MAX_STEPS})"),
        )
        .with_code("E_INVALID_VALUE"));
    }
    Ok(s)
}

pub(super) fn parse_color(s: &str, line: usize) -> Result<ColorSpec, DslError> {
    let t = unquote(s);
    let role = match t.as_str() {
        "canvas_bg" | "bg" => Some(ColorRole::CanvasBg),
        "axis" => Some(ColorRole::Axis),
        "grid" => Some(ColorRole::Grid),
        "primary_curve" | "primary" => Some(ColorRole::PrimaryCurve),
        "secondary_curve" | "secondary" => Some(ColorRole::SecondaryCurve),
        "tertiary_curve" | "tertiary" => Some(ColorRole::TertiaryCurve),
        "accent" => Some(ColorRole::Accent),
        "auxiliary" | "aux" => Some(ColorRole::Auxiliary),
        "shaded_fill" | "shaded" => Some(ColorRole::ShadedFill),
        "point_fill" => Some(ColorRole::PointFill),
        "point_stroke" => Some(ColorRole::PointStroke),
        "label_text" | "text" => Some(ColorRole::LabelText),
        _ => None,
    };
    if let Some(r) = role {
        Ok(ColorSpec::Role(r))
    } else if is_valid_hex_color(&t) {
        Ok(ColorSpec::Hex(t))
    } else {
        Err(DslError::new(line, 1, format!("invalid color `{t}`"))
            .with_code("E_INVALID_COLOR")
            .with_hint("use a semantic role (e.g. primary_curve, accent) or #RRGGBB")
            .with_suggestions(suggest_closest(&t, COLOR_ROLES, 3)))
    }
}

pub(super) fn parse_dash(s: &str, line: usize) -> Result<DashPattern, DslError> {
    match s.trim() {
        "solid" => Ok(DashPattern::Solid),
        "dashed" => Ok(DashPattern::Dashed),
        "dotted" => Ok(DashPattern::Dotted),
        _ => Err(DslError::new(
            line,
            1,
            format!("invalid dash `{s}` (expected solid, dashed, or dotted)"),
        )),
    }
}

pub(super) fn parse_marker(s: &str, line: usize) -> Result<PointMarker, DslError> {
    match s.trim() {
        "solid" | "filled" => Ok(PointMarker::Solid),
        "hollow" | "open" => Ok(PointMarker::Hollow),
        "none" => Ok(PointMarker::None),
        "cross" | "x" => Ok(PointMarker::Cross),
        "plus" | "+" => Ok(PointMarker::Plus),
        "square" | "sq" => Ok(PointMarker::Square),
        "circle_cross" | "otimes" => Ok(PointMarker::CircleCross),
        "circle_dot" | "odot" => Ok(PointMarker::CircleDot),
        _ => Err(DslError::new(
            line,
            1,
            format!(
                "invalid marker `{s}` (expected solid, hollow, none, cross, plus, square, otimes, or odot)"
            ),
        )),
    }
}

pub(super) fn parse_pattern(s: &str, line: usize) -> Result<FillPattern, DslError> {
    let t = s.trim();
    if t == "solid" {
        return Ok(FillPattern::Solid);
    }
    if t == "hatch" {
        return Ok(FillPattern::Hatch {
            angle_deg: 45.0,
            spacing_px: 7.0,
            stroke_width: 1.2,
        });
    }
    if t == "crosshatch" {
        return Ok(FillPattern::Crosshatch {
            angle_deg: 45.0,
            spacing_px: 7.0,
            stroke_width: 1.2,
        });
    }
    if t == "dots" {
        return Ok(FillPattern::Dots {
            spacing_px: 7.0,
            radius_px: 1.2,
        });
    }
    if let Some(inner) = strip_call(t, "hatch") {
        let args = split_top_level(inner, ',');
        let angle_deg = args
            .first()
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "angle"))
            .transpose()?
            .unwrap_or(45.0);
        let spacing_px = args
            .get(1)
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "spacing"))
            .transpose()?
            .unwrap_or(7.0);
        let stroke_width = args
            .get(2)
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "stroke_width"))
            .transpose()?
            .unwrap_or(1.2);
        return Ok(FillPattern::Hatch {
            angle_deg,
            spacing_px,
            stroke_width,
        });
    }
    if let Some(inner) = strip_call(t, "crosshatch") {
        let args = split_top_level(inner, ',');
        let angle_deg = args
            .first()
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "angle"))
            .transpose()?
            .unwrap_or(45.0);
        let spacing_px = args
            .get(1)
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "spacing"))
            .transpose()?
            .unwrap_or(7.0);
        let stroke_width = args
            .get(2)
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "stroke_width"))
            .transpose()?
            .unwrap_or(1.2);
        return Ok(FillPattern::Crosshatch {
            angle_deg,
            spacing_px,
            stroke_width,
        });
    }
    if let Some(inner) = strip_call(t, "dots") {
        let args = split_top_level(inner, ',');
        let spacing_px = args
            .first()
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "spacing"))
            .transpose()?
            .unwrap_or(7.0);
        let radius_px = args
            .get(1)
            .filter(|a| !a.is_empty())
            .map(|a| parse_f64(a, line, "radius"))
            .transpose()?
            .unwrap_or(1.2);
        return Ok(FillPattern::Dots {
            spacing_px,
            radius_px,
        });
    }
    Err(
        DslError::new(line, 1, format!("invalid fill pattern `{t}`"))
            .with_hint("expected solid, hatch, crosshatch, or dots"),
    )
}

pub(super) fn parse_label_pos(s: &str, line: usize) -> Result<LabelPlacement, DslError> {
    let t = s.trim();
    if let Some(inner) = strip_call(t, "fixed") {
        let args = split_top_level(inner, ',');
        if args.len() != 2 {
            return Err(DslError::new(line, 1, "fixed(dx, dy) requires 2 numbers"));
        }
        return Ok(LabelPlacement::Fixed {
            dx_px: parse_f64(args[0], line, "dx")?,
            dy_px: parse_f64(args[1], line, "dy")?,
        });
    }
    let dir = match t {
        "n" => Direction8::N,
        "ne" => Direction8::Ne,
        "e" => Direction8::E,
        "se" => Direction8::Se,
        "s" => Direction8::S,
        "sw" => Direction8::Sw,
        "w" => Direction8::W,
        "nw" => Direction8::Nw,
        _ => {
            return Err(DslError::new(line, 1, format!("invalid label pos `{t}`"))
                .with_hint("expected n, ne, e, se, s, sw, w, nw, or fixed(dx,dy)"));
        }
    };
    Ok(LabelPlacement::Auto {
        prefer: Some(dir),
        offset_px: 8.0,
    })
}

pub(super) fn parse_line_span(s: &str, line: usize) -> Result<LineSpan, DslError> {
    let t = s.trim();
    if t == "infinite" || t == "inf" {
        return Ok(LineSpan::Keyword(LineSpanKeyword::Infinite));
    }
    if let Some(inner) = strip_call(t, "local") {
        let args = split_top_level(inner, ',');
        if args.len() == 1 {
            let v = parse_f64(args[0], line, "dx")?;
            return Ok(LineSpan::Local {
                dx_neg: v,
                dx_pos: v,
            });
        }
        if args.len() != 2 {
            return Err(DslError::new(
                line,
                1,
                "local(dx) or local(dx_neg, dx_pos) requires 1 or 2 numbers",
            ));
        }
        return Ok(LineSpan::Local {
            dx_neg: parse_f64(args[0], line, "dx_neg")?,
            dx_pos: parse_f64(args[1], line, "dx_pos")?,
        });
    }
    if let Some(inner) = strip_call(t, "radius") {
        return Ok(LineSpan::Radius {
            radius: parse_f64(inner, line, "radius")?,
        });
    }
    if let Ok(v) = parse_f64(t, line, "span")
        && v > 0.0
    {
        return Ok(LineSpan::Local {
            dx_neg: v,
            dx_pos: v,
        });
    }
    Err(DslError::new(line, 1, format!("invalid span `{t}`")))
}
