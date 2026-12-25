#![forbid(unsafe_code)]

pub mod latex;
pub mod palette;

use crate::latex::latex_to_svg_markup;
use crate::palette::{PaletteOverrides, resolve_color};
use figra_core::{
    CompiledScene, CoreError, DisplayItem, DisplayList, HeuristicLabelMeasurer, PathCommand,
    SceneSession, StrokePaint,
};
use figra_scene::{
    ColorRole, ColorSpec, DashPattern, FillPattern, PointMarker, Scene, ScreenPoint, ThemeMode,
};
use std::collections::HashMap;
use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SvgLabelMode {
    #[default]
    UnicodeText,
    RawLatex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelVisibility {
    #[default]
    All,
    Axes,
    None,
}

impl LabelVisibility {
    pub fn allows_node_label(self, has_source: bool) -> bool {
        match self {
            Self::All => true,
            Self::Axes => !has_source,
            Self::None => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SvgOptions {
    pub title: Option<String>,
    pub label_mode: SvgLabelMode,
    pub labels: LabelVisibility,
    pub include_xml_header: bool,
    pub background: bool,
    pub font_family: String,
    pub id_prefix: Option<String>,
    pub palette_overrides: Option<PaletteOverrides>,
}

impl Default for SvgOptions {
    fn default() -> Self {
        Self {
            title: None,
            label_mode: SvgLabelMode::UnicodeText,
            labels: LabelVisibility::All,
            include_xml_header: false,
            background: true,
            font_family: "KaTeX_Main, 'Times New Roman', Georgia, serif".to_owned(),
            id_prefix: None,
            palette_overrides: None,
        }
    }
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_owned();
    }
    let rounded = (v * 1000.0).round() / 1000.0;
    let normalized = if rounded == 0.0 { 0.0 } else { rounded };
    if (normalized.fract()).abs() < 1e-9 {
        format!("{normalized:.0}")
    } else {
        let mut s = format!("{normalized:.3}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

fn is_valid_xml_char(ch: char) -> bool {
    let code = ch as u32;
    matches!(code, 0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if !is_valid_xml_char(ch) {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn sanitize_id_prefix(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() || !out.as_bytes()[0].is_ascii_alphabetic() {
        format!("figra-{out}")
    } else {
        out
    }
}

fn default_id_prefix(dl: &DisplayList) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let feed = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(&mut hash, &dl.width.to_bits().to_le_bytes());
    feed(&mut hash, &dl.height.to_bits().to_le_bytes());
    feed(
        &mut hash,
        match dl.theme {
            ThemeMode::Light => b"L",
            ThemeMode::Dark => b"D",
        },
    );
    feed(&mut hash, &dl.items.len().to_le_bytes());
    for item in &dl.items {
        match item {
            DisplayItem::Path { commands, .. } => {
                feed(&mut hash, b"P");
                feed(&mut hash, &commands.len().to_le_bytes());
            }
            DisplayItem::Fill { commands, .. } => {
                feed(&mut hash, b"F");
                feed(&mut hash, &commands.len().to_le_bytes());
            }
            DisplayItem::PointMarker { center, .. } => {
                feed(&mut hash, b"M");
                feed(&mut hash, &center.x.to_bits().to_le_bytes());
                feed(&mut hash, &center.y.to_bits().to_le_bytes());
            }
            DisplayItem::ArrowHead { tip, .. } => {
                feed(&mut hash, b"A");
                feed(&mut hash, &tip.x.to_bits().to_le_bytes());
            }
            DisplayItem::MathLabel { latex, .. } => {
                feed(&mut hash, b"T");
                feed(&mut hash, latex.as_bytes());
            }
        }
    }
    format!("figra-{:08x}", (hash as u32))
}

fn commands_to_svg_path(commands: &[PathCommand]) -> String {
    let mut out = String::new();
    for (idx, cmd) in commands.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        match cmd {
            PathCommand::MoveTo { x, y } => {
                let _ = write!(out, "M {} {}", fmt_num(*x), fmt_num(*y));
            }
            PathCommand::LineTo { x, y } => {
                let _ = write!(out, "L {} {}", fmt_num(*x), fmt_num(*y));
            }
            PathCommand::QuadTo { cx, cy, x, y } => {
                let _ = write!(
                    out,
                    "Q {} {} {} {}",
                    fmt_num(*cx),
                    fmt_num(*cy),
                    fmt_num(*x),
                    fmt_num(*y)
                );
            }
            PathCommand::CubicTo {
                c1x,
                c1y,
                c2x,
                c2y,
                x,
                y,
            } => {
                let _ = write!(
                    out,
                    "C {} {} {} {} {} {}",
                    fmt_num(*c1x),
                    fmt_num(*c1y),
                    fmt_num(*c2x),
                    fmt_num(*c2y),
                    fmt_num(*x),
                    fmt_num(*y)
                );
            }
            PathCommand::Close => out.push('Z'),
        }
    }
    out
}

fn dash_array_attr(dash: &DashPattern) -> String {
    match dash {
        DashPattern::Solid => String::new(),
        DashPattern::Dashed => " stroke-dasharray=\"6 4\"".to_owned(),
        DashPattern::Dotted => " stroke-dasharray=\"2 3.5\"".to_owned(),
        DashPattern::Custom(arr) if !arr.is_empty() => {
            let joined: Vec<String> = arr.iter().map(|v| fmt_num(*v)).collect();
            format!(" stroke-dasharray=\"{}\"", joined.join(" "))
        }
        DashPattern::Custom(_) => String::new(),
    }
}

fn pattern_key(pattern: &FillPattern, color: &str, opacity: f64) -> String {
    let op = fmt_num(opacity);
    match pattern {
        FillPattern::Solid => String::new(),
        FillPattern::Hatch {
            angle_deg,
            spacing_px,
            stroke_width,
        } => format!(
            "h|{}|{}|{}|{}|{}",
            color,
            op,
            fmt_num(*angle_deg),
            fmt_num(*spacing_px),
            fmt_num(*stroke_width)
        ),
        FillPattern::Crosshatch {
            angle_deg,
            spacing_px,
            stroke_width,
        } => format!(
            "c|{}|{}|{}|{}|{}",
            color,
            op,
            fmt_num(*angle_deg),
            fmt_num(*spacing_px),
            fmt_num(*stroke_width)
        ),
        FillPattern::Dots {
            spacing_px,
            radius_px,
        } => format!(
            "d|{}|{}|{}|{}",
            color,
            op,
            fmt_num(*spacing_px),
            fmt_num(*radius_px)
        ),
    }
}

fn build_pattern_def(id: &str, pattern: &FillPattern, color: &str, opacity: f64) -> String {
    let esc_color = escape_xml(color);
    let op = fmt_num(opacity);
    match pattern {
        FillPattern::Solid => String::new(),
        FillPattern::Dots {
            spacing_px,
            radius_px,
        } => {
            let sp = spacing_px.max(2.0);
            let r = radius_px.max(0.5);
            let c = fmt_num(sp / 2.0);
            let sp_s = fmt_num(sp);
            format!(
                "<pattern id=\"{id}\" width=\"{sp_s}\" height=\"{sp_s}\" patternUnits=\"userSpaceOnUse\">\
                 <circle cx=\"{c}\" cy=\"{c}\" r=\"{}\" fill=\"{esc_color}\" fill-opacity=\"{op}\" />\
                 </pattern>",
                fmt_num(r)
            )
        }
        FillPattern::Hatch {
            angle_deg,
            spacing_px,
            stroke_width,
        }
        | FillPattern::Crosshatch {
            angle_deg,
            spacing_px,
            stroke_width,
        } => {
            let sp = spacing_px.max(2.0);
            let sw = stroke_width.max(0.5);
            let half = fmt_num(sp / 2.0);
            let sp_s = fmt_num(sp);
            let sw_s = fmt_num(sw);
            let rot = fmt_num(-angle_deg);
            let cross = if matches!(pattern, FillPattern::Crosshatch { .. }) {
                format!(
                    "<line x1=\"{half}\" y1=\"0\" x2=\"{half}\" y2=\"{sp_s}\" stroke=\"{esc_color}\" stroke-width=\"{sw_s}\" stroke-opacity=\"{op}\" />"
                )
            } else {
                String::new()
            };
            format!(
                "<pattern id=\"{id}\" width=\"{sp_s}\" height=\"{sp_s}\" patternUnits=\"userSpaceOnUse\" patternTransform=\"rotate({rot})\">\
                 <line x1=\"0\" y1=\"{half}\" x2=\"{sp_s}\" y2=\"{half}\" stroke=\"{esc_color}\" stroke-width=\"{sw_s}\" stroke-opacity=\"{op}\" />\
                 {cross}\
                 </pattern>"
            )
        }
    }
}

pub fn render_display_list_svg(dl: &DisplayList, options: &SvgOptions) -> String {
    render_display_list_svg_with_label_overrides(dl, options, None)
}

/// Render a `DisplayList` to SVG, optionally substituting pre-rendered SVG
/// fragments (such as browser KaTeX `<foreignObject>` blocks) for specific
/// `DisplayItem::MathLabel` entries keyed by their index in `dl.items`.
pub fn render_display_list_svg_with_label_overrides(
    dl: &DisplayList,
    options: &SvgOptions,
    label_overrides: Option<&HashMap<usize, String>>,
) -> String {
    let prefix = options
        .id_prefix
        .as_deref()
        .map(sanitize_id_prefix)
        .unwrap_or_else(|| default_id_prefix(dl));
    let (defs, body) = render_display_list_svg_parts(dl, options, &prefix, label_overrides);

    let mut out = String::with_capacity(body.len() + defs.len() + 256);
    if options.include_xml_header {
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    }
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
        fmt_num(dl.width),
        fmt_num(dl.height),
        fmt_num(dl.width),
        fmt_num(dl.height)
    );
    if let Some(title) = &options.title {
        let _ = write!(out, "<title>{}</title>", escape_xml(title));
    }
    if !defs.is_empty() {
        let _ = write!(out, "<defs>{defs}</defs>");
    }
    out.push_str(&body);
    out.push_str("</svg>");
    out
}

#[derive(Debug, Clone, Copy)]
struct MaskCircle {
    cx: f64,
    cy: f64,
    r: f64,
}

struct ActiveHoleMask {
    id: String,
    cutouts: Vec<MaskCircle>,
}

fn circles_overlap(a: MaskCircle, b: MaskCircle) -> bool {
    if !a.cx.is_finite()
        || !a.cy.is_finite()
        || !a.r.is_finite()
        || !b.cx.is_finite()
        || !b.cy.is_finite()
        || !b.r.is_finite()
    {
        return true;
    }
    let dx = a.cx - b.cx;
    let dy = a.cy - b.cy;
    let r_sum = a.r.max(0.0) + b.r.max(0.0);
    let dist_sq = dx * dx + dy * dy;
    let r_sum_sq = r_sum * r_sum;
    !dist_sq.is_finite() || !r_sum_sq.is_finite() || dist_sq <= r_sum_sq
}

fn marker_bounding_circle(
    center: ScreenPoint,
    radius_px: f64,
    shape: PointMarker,
    stroke: Option<&StrokePaint>,
) -> MaskCircle {
    if !center.x.is_finite()
        || !center.y.is_finite()
        || !radius_px.is_finite()
        || stroke.is_some_and(|s| !s.width.is_finite())
    {
        return MaskCircle {
            cx: f64::NAN,
            cy: f64::NAN,
            r: f64::NAN,
        };
    }
    let r = radius_px.max(0.0);
    let stroke_half = stroke.map_or(0.0, |s| s.width.max(0.0) * 0.5);
    let bound_r = match shape {
        PointMarker::Solid => r + stroke_half,
        PointMarker::Hollow => {
            let sw_half = stroke.map_or(0.9, |s| s.width.max(0.0) * 0.5);
            r + sw_half
        }
        PointMarker::Square => (r * 0.88 + stroke_half) * std::f64::consts::SQRT_2,
        PointMarker::Cross => {
            let d = r * 0.85;
            let sw = (r * 0.42).clamp(1.6, 2.6);
            d * std::f64::consts::SQRT_2 + sw * 0.5
        }
        PointMarker::Plus => {
            let d = r;
            let sw = (r * 0.42).clamp(1.6, 2.6);
            d + sw * 0.5
        }
        PointMarker::CircleCross => {
            let outer = r + 0.8;
            let inner = r * 0.68 * std::f64::consts::SQRT_2 + 0.75;
            outer.max(inner)
        }
        PointMarker::CircleDot => {
            let outer = r + 0.8;
            let inner = (r * 0.34).max(1.4);
            outer.max(inner)
        }
        PointMarker::None => 0.0,
    };
    MaskCircle {
        cx: center.x,
        cy: center.y,
        r: bound_r,
    }
}

fn flush_active_mask(
    defs: &mut String,
    active_mask: &mut Option<ActiveHoleMask>,
    trailing_markers: &mut Vec<MaskCircle>,
    width: f64,
    height: f64,
) {
    if let Some(mask) = active_mask.take() {
        let w = fmt_num(width);
        let h = fmt_num(height);
        let _ = write!(
            defs,
            "<mask id=\"{}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\"><rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"white\" />",
            mask.id
        );
        for cutout in mask.cutouts {
            let _ = write!(
                defs,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"black\" />",
                fmt_num(cutout.cx),
                fmt_num(cutout.cy),
                fmt_num(cutout.r)
            );
        }
        defs.push_str("</mask>");
    }
    trailing_markers.clear();
}

fn render_display_list_svg_parts(
    dl: &DisplayList,
    options: &SvgOptions,
    prefix: &str,
    label_overrides: Option<&HashMap<usize, String>>,
) -> (String, String) {
    let overrides = options.palette_overrides.as_ref();
    let mut defs = String::new();
    let clip_id = format!("{prefix}-clip");
    if let Some(r) = &dl.plot_clip_rect {
        let _ = write!(
            defs,
            "<clipPath id=\"{clip_id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" /></clipPath>",
            fmt_num(r.x),
            fmt_num(r.y),
            fmt_num(r.width),
            fmt_num(r.height)
        );
    }

    let mut pattern_ids: HashMap<String, String> = HashMap::new();
    let mut pat_seq = 0usize;
    let mut hole_seq = 0usize;
    let mut opened_masks: Vec<String> = Vec::new();
    let mut active_mask: Option<ActiveHoleMask> = None;
    let mut trailing_markers: Vec<MaskCircle> = Vec::new();
    let mut body = String::new();

    if options.background {
        let bg = escape_xml(resolve_color(&dl.background, dl.theme, overrides));
        let _ = write!(
            body,
            "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{bg}\" />",
            fmt_num(dl.width),
            fmt_num(dl.height)
        );
    }

    for (item_idx, item) in dl.items.iter().enumerate() {
        let is_clipped = match item {
            DisplayItem::Path { clipped, .. } | DisplayItem::Fill { clipped, .. } => {
                *clipped && dl.plot_clip_rect.is_some()
            }
            _ => false,
        };
        let clip_attr = if is_clipped {
            format!(" clip-path=\"url(#{clip_id})\"")
        } else {
            String::new()
        };

        match item {
            DisplayItem::Fill { commands, fill, .. } => {
                let d = commands_to_svg_path(commands);
                if d.is_empty() {
                    continue;
                }
                flush_active_mask(
                    &mut defs,
                    &mut active_mask,
                    &mut trailing_markers,
                    dl.width,
                    dl.height,
                );
                let fill_color = resolve_color(&fill.color, dl.theme, overrides);
                let esc_color = escape_xml(fill_color);
                if matches!(fill.pattern, FillPattern::Solid) {
                    let _ = write!(
                        body,
                        "<path d=\"{d}\" fill=\"{esc_color}\" fill-opacity=\"{}\" fill-rule=\"evenodd\"{clip_attr} />",
                        fmt_num(fill.opacity)
                    );
                } else {
                    if fill.background_opacity > 0.0 {
                        let _ = write!(
                            body,
                            "<path d=\"{d}\" fill=\"{esc_color}\" fill-opacity=\"{}\" fill-rule=\"evenodd\"{clip_attr} />",
                            fmt_num(fill.background_opacity)
                        );
                    }
                    let key = pattern_key(&fill.pattern, fill_color, fill.opacity);
                    let pat_id = if let Some(existing) = pattern_ids.get(&key) {
                        existing.clone()
                    } else {
                        pat_seq += 1;
                        let id = format!("{prefix}-pat-{pat_seq}");
                        defs.push_str(&build_pattern_def(
                            &id,
                            &fill.pattern,
                            fill_color,
                            fill.opacity,
                        ));
                        pattern_ids.insert(key, id.clone());
                        id
                    };
                    let _ = write!(
                        body,
                        "<path d=\"{d}\" fill=\"url(#{pat_id})\" fill-rule=\"evenodd\"{clip_attr} />"
                    );
                }
            }
            DisplayItem::Path {
                source,
                commands,
                stroke,
                label_bound,
                ..
            } => {
                if *label_bound && !options.labels.allows_node_label(source.is_some()) {
                    continue;
                }
                let d = commands_to_svg_path(commands);
                if d.is_empty() {
                    continue;
                }
                flush_active_mask(
                    &mut defs,
                    &mut active_mask,
                    &mut trailing_markers,
                    dl.width,
                    dl.height,
                );
                let stroke_color = escape_xml(resolve_color(&stroke.color, dl.theme, overrides));
                let dash = dash_array_attr(&stroke.dash);
                let _ = write!(
                    body,
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke_color}\" stroke-width=\"{}\" stroke-opacity=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash}{clip_attr} />",
                    fmt_num(stroke.width),
                    fmt_num(stroke.opacity)
                );
            }
            DisplayItem::PointMarker {
                center,
                radius_px,
                shape,
                fill,
                stroke,
                opacity,
                ..
            } => {
                if *shape == PointMarker::None {
                    continue;
                }
                let is_hollow_ring = matches!(
                    shape,
                    PointMarker::Hollow | PointMarker::CircleCross | PointMarker::CircleDot
                );
                if is_hollow_ring && !options.background && !body.is_empty() {
                    let cutout = MaskCircle {
                        cx: center.x,
                        cy: center.y,
                        r: *radius_px,
                    };
                    let can_coalesce = active_mask.is_some()
                        && !trailing_markers
                            .iter()
                            .any(|&marker| circles_overlap(cutout, marker));
                    if can_coalesce {
                        if let Some(mask) = active_mask.as_mut() {
                            mask.cutouts.push(cutout);
                        }
                    } else {
                        flush_active_mask(
                            &mut defs,
                            &mut active_mask,
                            &mut trailing_markers,
                            dl.width,
                            dl.height,
                        );
                        hole_seq += 1;
                        let mask_id = format!("{prefix}-hole-{hole_seq}");
                        opened_masks.push(mask_id.clone());
                        body.push_str("</g>");
                        active_mask = Some(ActiveHoleMask {
                            id: mask_id,
                            cutouts: vec![cutout],
                        });
                    }
                }
                let sym_color = stroke
                    .as_ref()
                    .map(|s| resolve_color(&s.color, dl.theme, overrides))
                    .unwrap_or_else(|| resolve_color(fill, dl.theme, overrides));
                let op = opacity.clamp(0.0, 1.0);
                let has_op = (op - 1.0).abs() > 1e-6;
                let fill_op_attr = if has_op {
                    format!(" fill-opacity=\"{}\"", fmt_num(op))
                } else {
                    String::new()
                };
                let stroke_op_attr = if has_op {
                    format!(" stroke-opacity=\"{}\"", fmt_num(op))
                } else {
                    String::new()
                };
                let stroke_attr = if let Some(s) = stroke {
                    let eff_op = (s.opacity * op).clamp(0.0, 1.0);
                    format!(
                        " stroke=\"{}\" stroke-width=\"{}\" stroke-opacity=\"{}\"",
                        escape_xml(resolve_color(&s.color, dl.theme, overrides)),
                        fmt_num(s.width),
                        fmt_num(eff_op)
                    )
                } else if is_hollow_ring {
                    format!(
                        " stroke=\"{}\" stroke-width=\"1.8\"{stroke_op_attr}",
                        escape_xml(resolve_color(fill, dl.theme, overrides))
                    )
                } else {
                    String::new()
                };
                match shape {
                    PointMarker::Solid => {
                        let fill_hex = resolve_color(fill, dl.theme, overrides);
                        let _ = write!(
                            body,
                            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"{fill_op_attr}{stroke_attr} />",
                            fmt_num(center.x),
                            fmt_num(center.y),
                            fmt_num(*radius_px),
                            escape_xml(fill_hex)
                        );
                    }
                    PointMarker::Hollow => {
                        let fill_hex = if options.background {
                            resolve_color(&dl.background, dl.theme, overrides)
                        } else {
                            "none"
                        };
                        let _ = write!(
                            body,
                            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"{stroke_attr} />",
                            fmt_num(center.x),
                            fmt_num(center.y),
                            fmt_num(*radius_px),
                            escape_xml(fill_hex)
                        );
                    }
                    PointMarker::Square => {
                        let fill_hex = resolve_color(fill, dl.theme, overrides);
                        let half = *radius_px * 0.88;
                        let _ = write!(
                            body,
                            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"{fill_op_attr}{stroke_attr} />",
                            fmt_num(center.x - half),
                            fmt_num(center.y - half),
                            fmt_num(half * 2.0),
                            fmt_num(half * 2.0),
                            escape_xml(fill_hex)
                        );
                    }
                    PointMarker::Cross => {
                        let d = *radius_px * 0.85;
                        let sw = (*radius_px * 0.42).clamp(1.6, 2.6);
                        let _ = write!(
                            body,
                            "<path d=\"M {} {} L {} {} M {} {} L {} {}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\"{stroke_op_attr} />",
                            fmt_num(center.x - d),
                            fmt_num(center.y - d),
                            fmt_num(center.x + d),
                            fmt_num(center.y + d),
                            fmt_num(center.x - d),
                            fmt_num(center.y + d),
                            fmt_num(center.x + d),
                            fmt_num(center.y - d),
                            escape_xml(sym_color),
                            fmt_num(sw)
                        );
                    }
                    PointMarker::Plus => {
                        let d = *radius_px;
                        let sw = (*radius_px * 0.42).clamp(1.6, 2.6);
                        let _ = write!(
                            body,
                            "<path d=\"M {} {} L {} {} M {} {} L {} {}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\"{stroke_op_attr} />",
                            fmt_num(center.x - d),
                            fmt_num(center.y),
                            fmt_num(center.x + d),
                            fmt_num(center.y),
                            fmt_num(center.x),
                            fmt_num(center.y - d),
                            fmt_num(center.x),
                            fmt_num(center.y + d),
                            escape_xml(sym_color),
                            fmt_num(sw)
                        );
                    }
                    PointMarker::CircleCross => {
                        let fill_hex = if options.background {
                            resolve_color(&dl.background, dl.theme, overrides)
                        } else {
                            "none"
                        };
                        let d = *radius_px * 0.68;
                        let _ = write!(
                            body,
                            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"{stroke_op_attr} /><path d=\"M {} {} L {} {} M {} {} L {} {}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" stroke-linecap=\"round\"{stroke_op_attr} />",
                            fmt_num(center.x),
                            fmt_num(center.y),
                            fmt_num(*radius_px),
                            escape_xml(fill_hex),
                            escape_xml(sym_color),
                            fmt_num(center.x - d),
                            fmt_num(center.y - d),
                            fmt_num(center.x + d),
                            fmt_num(center.y + d),
                            fmt_num(center.x - d),
                            fmt_num(center.y + d),
                            fmt_num(center.x + d),
                            fmt_num(center.y - d),
                            escape_xml(sym_color)
                        );
                    }
                    PointMarker::CircleDot => {
                        let fill_hex = if options.background {
                            resolve_color(&dl.background, dl.theme, overrides)
                        } else {
                            "none"
                        };
                        let inner_r = (*radius_px * 0.34).max(1.4);
                        let _ = write!(
                            body,
                            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"{stroke_op_attr} /><circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"{fill_op_attr} />",
                            fmt_num(center.x),
                            fmt_num(center.y),
                            fmt_num(*radius_px),
                            escape_xml(fill_hex),
                            escape_xml(sym_color),
                            fmt_num(center.x),
                            fmt_num(center.y),
                            fmt_num(inner_r),
                            escape_xml(sym_color)
                        );
                    }
                    PointMarker::None => unreachable!(),
                }
                if active_mask.is_some() {
                    trailing_markers.push(marker_bounding_circle(
                        *center,
                        *radius_px,
                        *shape,
                        stroke.as_ref(),
                    ));
                }
            }
            DisplayItem::ArrowHead {
                source,
                tip,
                dir,
                size_px,
                color,
                opacity,
                label_bound,
            } => {
                if *label_bound && !options.labels.allows_node_label(source.is_some()) {
                    continue;
                }
                flush_active_mask(
                    &mut defs,
                    &mut active_mask,
                    &mut trailing_markers,
                    dl.width,
                    dl.height,
                );
                let [ux, uy] = *dir;
                let px = -uy;
                let py = ux;
                let len = *size_px * 1.15;
                let half_w = *size_px * 0.42;
                let bx = tip.x - ux * len;
                let by = tip.y - uy * len;
                let nx = tip.x - ux * (len * 0.76);
                let ny = tip.y - uy * (len * 0.76);
                let pts = format!(
                    "{},{} {},{} {},{} {},{}",
                    fmt_num(tip.x),
                    fmt_num(tip.y),
                    fmt_num(bx + px * half_w),
                    fmt_num(by + py * half_w),
                    fmt_num(nx),
                    fmt_num(ny),
                    fmt_num(bx - px * half_w),
                    fmt_num(by - py * half_w)
                );
                let op_attr = if (*opacity - 1.0).abs() > 1e-6 {
                    format!(" fill-opacity=\"{}\"", fmt_num(*opacity))
                } else {
                    String::new()
                };
                let _ = write!(
                    body,
                    "<polygon points=\"{pts}\" fill=\"{}\"{op_attr} />",
                    escape_xml(resolve_color(color, dl.theme, overrides))
                );
            }
            DisplayItem::MathLabel {
                source,
                box_rect,
                baseline_y,
                latex,
                font_size,
                color,
                opacity,
                ..
            } => {
                if !options.labels.allows_node_label(source.is_some()) {
                    continue;
                }
                if let Some(custom) = label_overrides.and_then(|map| map.get(&item_idx)) {
                    if !custom.is_empty() {
                        flush_active_mask(
                            &mut defs,
                            &mut active_mask,
                            &mut trailing_markers,
                            dl.width,
                            dl.height,
                        );
                        body.push_str(custom);
                    }
                    continue;
                }
                flush_active_mask(
                    &mut defs,
                    &mut active_mask,
                    &mut trailing_markers,
                    dl.width,
                    dl.height,
                );
                let inner_markup = match options.label_mode {
                    SvgLabelMode::UnicodeText => latex_to_svg_markup(latex, *font_size, escape_xml),
                    SvgLabelMode::RawLatex => escape_xml(latex),
                };
                let halo_hex = escape_xml(resolve_color(&dl.background, dl.theme, overrides));
                let halo_opacity = if options.background { "0.9" } else { "0.78" };
                let op_attr = if (*opacity - 1.0).abs() > 1e-6 {
                    format!(" opacity=\"{}\"", fmt_num(*opacity))
                } else {
                    String::new()
                };
                let _ = write!(
                    body,
                    "<text x=\"{}\" y=\"{}\" fill=\"{}\" paint-order=\"stroke fill\" stroke=\"{halo_hex}\" stroke-width=\"3.2\" stroke-linejoin=\"round\" stroke-opacity=\"{halo_opacity}\" font-size=\"{}\" font-family=\"{}\"{op_attr} data-latex=\"{}\">{inner_markup}</text>",
                    fmt_num(box_rect.x),
                    fmt_num(*baseline_y),
                    escape_xml(resolve_color(color, dl.theme, overrides)),
                    fmt_num(*font_size),
                    escape_xml(&options.font_family),
                    escape_xml(latex)
                );
            }
        }
    }

    flush_active_mask(
        &mut defs,
        &mut active_mask,
        &mut trailing_markers,
        dl.width,
        dl.height,
    );

    if !opened_masks.is_empty() {
        let prefix_cap: usize = opened_masks
            .iter()
            .map(|id| "<g mask=\"url(#)\">".len() + id.len())
            .sum();
        let mut wrapped = String::with_capacity(prefix_cap + body.len());
        for mask_id in opened_masks.iter().rev() {
            let _ = write!(wrapped, "<g mask=\"url(#{mask_id})\">");
        }
        wrapped.push_str(&body);
        body = wrapped;
    }

    (defs, body)
}

#[derive(Debug, Clone)]
pub struct StoryboardFrame {
    pub step: u32,
    pub title: Option<String>,
    pub display_list: DisplayList,
}

#[derive(Debug, Clone)]
pub struct StoryboardOptions {
    pub columns: Option<usize>,
    pub gap_px: f64,
    pub outer_padding_px: f64,
    pub header_height_px: f64,
    pub panel_radius_px: f64,
    pub show_step_badges: bool,
    pub svg: SvgOptions,
}

impl Default for StoryboardOptions {
    fn default() -> Self {
        Self {
            columns: None,
            gap_px: 16.0,
            outer_padding_px: 16.0,
            header_height_px: 34.0,
            panel_radius_px: 8.0,
            show_step_badges: true,
            svg: SvgOptions::default(),
        }
    }
}

pub fn resolve_storyboard_columns(frame_count: usize, explicit: Option<usize>) -> usize {
    if frame_count == 0 {
        return 1;
    }
    if let Some(c) = explicit {
        return c.clamp(1, 6).min(frame_count);
    }
    match frame_count {
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 2,
        _ => 3,
    }
}

pub fn render_storyboard_svg(frames: &[StoryboardFrame], options: &StoryboardOptions) -> String {
    render_storyboard_svg_with_label_overrides(frames, options, None)
}

/// Render storyboard frames to a multi-panel SVG grid, optionally substituting
/// per-frame pre-rendered SVG label fragments keyed by each frame's `items` index.
pub fn render_storyboard_svg_with_label_overrides(
    frames: &[StoryboardFrame],
    options: &StoryboardOptions,
    frame_label_overrides: Option<&[HashMap<usize, String>]>,
) -> String {
    if frames.is_empty() {
        let mut out = String::new();
        if options.svg.include_xml_header {
            out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        }
        out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"320\" height=\"120\" viewBox=\"0 0 320 120\">");
        if let Some(title) = &options.svg.title {
            let _ = write!(out, "<title>{}</title>", escape_xml(title));
        }
        out.push_str("</svg>");
        return out;
    }

    let cols = resolve_storyboard_columns(frames.len(), options.columns);
    let rows = frames.len().div_ceil(cols);
    let cell_w = frames
        .iter()
        .map(|f| f.display_list.width.max(1.0))
        .fold(0.0_f64, f64::max);
    let cell_h = frames
        .iter()
        .map(|f| f.display_list.height.max(1.0))
        .fold(0.0_f64, f64::max);
    let has_header = options.show_step_badges || frames.iter().any(|f| f.title.is_some());
    let header_h = if has_header {
        options.header_height_px.max(24.0)
    } else {
        0.0
    };
    let gap = options.gap_px.max(0.0);
    let pad = options.outer_padding_px.max(0.0);
    let radius = options.panel_radius_px.max(0.0);
    let panel_h = header_h + cell_h;
    let total_w = pad * 2.0 + cols as f64 * cell_w + (cols.saturating_sub(1)) as f64 * gap;
    let total_h = pad * 2.0 + rows as f64 * panel_h + (rows.saturating_sub(1)) as f64 * gap;

    let theme = frames[0].display_list.theme;
    let overrides = options.svg.palette_overrides.as_ref();
    let canvas_bg = escape_xml(resolve_color(
        &ColorSpec::Role(ColorRole::CanvasBg),
        theme,
        overrides,
    ));
    let grid_col = escape_xml(resolve_color(
        &ColorSpec::Role(ColorRole::Grid),
        theme,
        overrides,
    ));
    let badge_bg = escape_xml(resolve_color(
        &ColorSpec::Role(ColorRole::PrimaryCurve),
        theme,
        overrides,
    ));
    let badge_fg = escape_xml(resolve_color(
        &ColorSpec::Role(ColorRole::PointStroke),
        theme,
        overrides,
    ));
    let label_col = escape_xml(resolve_color(
        &ColorSpec::Role(ColorRole::LabelText),
        theme,
        overrides,
    ));

    let root_prefix = options
        .svg
        .id_prefix
        .as_deref()
        .map(sanitize_id_prefix)
        .unwrap_or_else(|| format!("{}-sb", default_id_prefix(&frames[0].display_list)));

    let mut defs = String::new();
    let mut body = String::new();

    if options.svg.background {
        let _ = write!(
            body,
            "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{canvas_bg}\" />",
            fmt_num(total_w),
            fmt_num(total_h)
        );
    }

    for (idx, frame) in frames.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let px = pad + col as f64 * (cell_w + gap);
        let py = pad + row as f64 * (panel_h + gap);

        let panel_clip_id = format!("{root_prefix}-panel-{idx}");
        let _ = write!(
            defs,
            "<clipPath id=\"{panel_clip_id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\" /></clipPath>",
            fmt_num(px),
            fmt_num(py),
            fmt_num(cell_w),
            fmt_num(panel_h),
            fmt_num(radius),
            fmt_num(radius)
        );

        let _ = write!(body, "<g clip-path=\"url(#{panel_clip_id})\">");
        if options.svg.background {
            let _ = write!(
                body,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{canvas_bg}\" />",
                fmt_num(px),
                fmt_num(py),
                fmt_num(cell_w),
                fmt_num(panel_h)
            );
        }

        if header_h > 0.0 {
            let hdr_clip_id = format!("{root_prefix}-hdr-{idx}");
            let hdr_pad = 10.0;
            let _ = write!(
                defs,
                "<clipPath id=\"{hdr_clip_id}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" /></clipPath>",
                fmt_num(px + hdr_pad),
                fmt_num(py),
                fmt_num((cell_w - hdr_pad * 2.0).max(0.0)),
                fmt_num(header_h)
            );
            let _ = write!(body, "<g clip-path=\"url(#{hdr_clip_id})\">");
            let mut text_x = px + hdr_pad;
            if options.show_step_badges {
                let badge_w = if frame.step >= 10 { 26.0 } else { 22.0 };
                let badge_h = 20.0;
                let bx = px + hdr_pad;
                let by = py + 0.5 * (header_h - badge_h);
                let _ = write!(
                    body,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"6\" fill=\"{badge_bg}\" />",
                    fmt_num(bx),
                    fmt_num(by),
                    fmt_num(badge_w),
                    fmt_num(badge_h)
                );
                let _ = write!(
                    body,
                    "<text x=\"{}\" y=\"{}\" fill=\"{badge_fg}\" font-size=\"12\" font-weight=\"600\" font-family=\"system-ui, -apple-system, sans-serif\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>",
                    fmt_num(bx + 0.5 * badge_w),
                    fmt_num(py + 0.5 * header_h),
                    frame.step
                );
                text_x = bx + badge_w + 8.0;
            }
            let fallback_caption;
            let caption = match frame.title.as_deref() {
                Some(t) if !t.trim().is_empty() => t,
                _ => {
                    fallback_caption = format!("Step {}", frame.step);
                    &fallback_caption
                }
            };
            let title_markup = match options.svg.label_mode {
                SvgLabelMode::UnicodeText => latex_to_svg_markup(caption, 13.0, escape_xml),
                SvgLabelMode::RawLatex => escape_xml(caption),
            };
            let _ = write!(
                body,
                "<text x=\"{}\" y=\"{}\" fill=\"{label_col}\" font-size=\"13\" font-weight=\"500\" font-family=\"{}\" dominant-baseline=\"central\">{title_markup}</text>",
                fmt_num(text_x),
                fmt_num(py + 0.5 * header_h),
                escape_xml(&options.svg.font_family)
            );
            body.push_str("</g>");
            let _ = write!(
                body,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{grid_col}\" stroke-width=\"1\" />",
                fmt_num(px),
                fmt_num(py + header_h),
                fmt_num(px + cell_w),
                fmt_num(py + header_h)
            );
        }

        let fw = frame.display_list.width.max(1.0);
        let fh = frame.display_list.height.max(1.0);
        let fx = px + 0.5 * (cell_w - fw);
        let fy = py + header_h + 0.5 * (cell_h - fh);
        let frame_prefix = format!("{root_prefix}-s{}-{idx}", frame.step);
        let frame_overrides = frame_label_overrides.and_then(|slice| slice.get(idx));
        let (f_defs, f_body) = render_display_list_svg_parts(
            &frame.display_list,
            &options.svg,
            &frame_prefix,
            frame_overrides,
        );
        let _ = write!(
            body,
            "<svg x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
            fmt_num(fx),
            fmt_num(fy),
            fmt_num(fw),
            fmt_num(fh),
            fmt_num(fw),
            fmt_num(fh)
        );
        if !f_defs.is_empty() {
            let _ = write!(body, "<defs>{f_defs}</defs>");
        }
        body.push_str(&f_body);
        body.push_str("</svg></g>");

        let _ = write!(
            body,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"none\" stroke=\"{grid_col}\" stroke-width=\"1\" />",
            fmt_num(px),
            fmt_num(py),
            fmt_num(cell_w),
            fmt_num(panel_h),
            fmt_num(radius),
            fmt_num(radius)
        );
    }

    let mut out = String::with_capacity(body.len() + defs.len() + 256);
    if options.svg.include_xml_header {
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    }
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
        fmt_num(total_w),
        fmt_num(total_h),
        fmt_num(total_w),
        fmt_num(total_h)
    );
    if let Some(title) = &options.svg.title {
        let _ = write!(out, "<title>{}</title>", escape_xml(title));
    }
    if !defs.is_empty() {
        let _ = write!(out, "<defs>{defs}</defs>");
    }
    out.push_str(&body);
    out.push_str("</svg>");
    out
}

pub fn render_scene_svg(
    scene: Scene,
    theme: Option<ThemeMode>,
    options: &SvgOptions,
) -> Result<String, CoreError> {
    let compiled = CompiledScene::compile(scene)?;
    let mut session = SceneSession::new(compiled);
    if let Some(t) = theme {
        session.set_theme(t);
    }
    let (include_axis_labels, include_node_labels) = match options.labels {
        LabelVisibility::All => (true, true),
        LabelVisibility::Axes => (true, false),
        LabelVisibility::None => (false, false),
    };
    let dl = session.render_for_labels(
        &HeuristicLabelMeasurer,
        include_axis_labels,
        include_node_labels,
    )?;
    Ok(render_display_list_svg(&dl, options))
}

pub fn render_scene_step_svg(
    scene: Scene,
    step: u32,
    theme: Option<ThemeMode>,
    options: &SvgOptions,
) -> Result<String, CoreError> {
    let compiled = CompiledScene::compile(scene)?;
    let mut session = SceneSession::new(compiled);
    if let Some(t) = theme {
        session.set_theme(t);
    }
    let (include_axis_labels, include_node_labels) = match options.labels {
        LabelVisibility::All => (true, true),
        LabelVisibility::Axes => (true, false),
        LabelVisibility::None => (false, false),
    };
    let frames = session.render_step_frames(
        &HeuristicLabelMeasurer,
        Some(&[step]),
        include_axis_labels,
        include_node_labels,
    )?;
    Ok(render_display_list_svg(&frames[0].display_list, options))
}

pub fn render_scene_storyboard_svg(
    scene: Scene,
    theme: Option<ThemeMode>,
    steps: Option<&[u32]>,
    options: &StoryboardOptions,
) -> Result<String, CoreError> {
    let compiled = CompiledScene::compile(scene)?;
    let mut session = SceneSession::new(compiled);
    if let Some(t) = theme {
        session.set_theme(t);
    }
    let (include_axis_labels, include_node_labels) = match options.svg.labels {
        LabelVisibility::All => (true, true),
        LabelVisibility::Axes => (true, false),
        LabelVisibility::None => (false, false),
    };
    let rendered = session.render_step_frames(
        &HeuristicLabelMeasurer,
        steps,
        include_axis_labels,
        include_node_labels,
    )?;
    let frames: Vec<StoryboardFrame> = rendered
        .into_iter()
        .map(|f| StoryboardFrame {
            step: f.step,
            title: f.title,
            display_list: f.display_list,
        })
        .collect();
    Ok(render_storyboard_svg(&frames, options))
}

#[cfg(test)]
mod tests {
    use super::*;
    use figra_scene::{ColorRole, ColorSpec, ScreenPoint, ScreenRect};

    fn sample_display_list() -> DisplayList {
        DisplayList {
            width: 480.0,
            height: 320.0,
            theme: ThemeMode::Light,
            background: ColorSpec::Role(ColorRole::CanvasBg),
            plot_clip_rect: Some(ScreenRect::new(40.0, 20.0, 400.0, 260.0)),
            world_x_range: [-2.0, 2.0],
            world_y_range: [-1.0, 3.0],
            resolved_camera3d: None,
            items: vec![
                DisplayItem::Fill {
                    source: Some("hatch".into()),
                    clipped: true,
                    commands: vec![
                        PathCommand::MoveTo { x: 60.0, y: 200.0 },
                        PathCommand::LineTo { x: 180.0, y: 100.0 },
                        PathCommand::LineTo { x: 180.0, y: 200.0 },
                        PathCommand::Close,
                    ],
                    fill: figra_core::FillPaint {
                        color: ColorSpec::Role(ColorRole::ShadedFill),
                        opacity: 0.4,
                        pattern: FillPattern::Hatch {
                            angle_deg: 45.0,
                            spacing_px: 7.0,
                            stroke_width: 1.2,
                        },
                        background_opacity: 0.1,
                    },
                },
                DisplayItem::Fill {
                    source: Some("dots".into()),
                    clipped: true,
                    commands: vec![
                        PathCommand::MoveTo { x: 200.0, y: 200.0 },
                        PathCommand::LineTo { x: 260.0, y: 140.0 },
                        PathCommand::LineTo { x: 260.0, y: 200.0 },
                        PathCommand::Close,
                    ],
                    fill: figra_core::FillPaint {
                        color: ColorSpec::Role(ColorRole::Accent),
                        opacity: 0.5,
                        pattern: FillPattern::Dots {
                            spacing_px: 6.0,
                            radius_px: 1.5,
                        },
                        background_opacity: 0.0,
                    },
                },
                DisplayItem::Path {
                    source: Some("curve".into()),
                    clipped: true,
                    commands: vec![
                        PathCommand::MoveTo { x: 60.0, y: 200.0 },
                        PathCommand::CubicTo {
                            c1x: 100.0,
                            c1y: 120.0,
                            c2x: 150.0,
                            c2y: 90.0,
                            x: 240.0,
                            y: 80.0,
                        },
                    ],
                    stroke: figra_core::StrokePaint {
                        color: ColorSpec::Role(ColorRole::PrimaryCurve),
                        width: 2.2,
                        dash: DashPattern::Dashed,
                        opacity: 1.0,
                    },
                    label_bound: false,
                },
                DisplayItem::PointMarker {
                    source: Some("P".into()),
                    center: ScreenPoint::new(180.0, 100.0),
                    radius_px: 4.0,
                    shape: PointMarker::Hollow,
                    fill: ColorSpec::Role(ColorRole::Accent),
                    stroke: None,
                    opacity: 1.0,
                },
                DisplayItem::ArrowHead {
                    source: Some("arr".into()),
                    tip: ScreenPoint::new(240.0, 80.0),
                    dir: [1.0, 0.0],
                    size_px: 8.0,
                    color: ColorSpec::Role(ColorRole::Accent),
                    opacity: 1.0,
                    label_bound: false,
                },
                DisplayItem::MathLabel {
                    source: Some("L".into()),
                    box_rect: ScreenRect::new(190.0, 84.0, 60.0, 20.0),
                    baseline_y: 100.0,
                    anchor: ScreenPoint::new(180.0, 100.0),
                    latex: "\\frac{\\pi}{2} + \\sin(x) < 3".to_owned(),
                    font_size: 14.0,
                    color: ColorSpec::Role(ColorRole::LabelText),
                    opacity: 1.0,
                },
            ],
        }
    }

    #[test]
    fn renders_all_svg_primitives_patterns_and_escaping() {
        let dl = sample_display_list();
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                title: Some("Sample <Plot> & Co".to_owned()),
                include_xml_header: true,
                id_prefix: Some("chart1".to_owned()),
                ..Default::default()
            },
        );
        assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg "));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains("<title>Sample &lt;Plot&gt; &amp; Co</title>"));
        assert!(svg.contains("<clipPath id=\"chart1-clip\">"));
        assert!(svg.contains("<pattern id=\"chart1-pat-1\""));
        assert!(svg.contains("<pattern id=\"chart1-pat-2\""));
        assert!(svg.contains("y1=\"3.5\""));
        assert!(svg.contains("stroke-dasharray=\"6 4\""));
        assert!(svg.contains("<circle cx=\"180\" cy=\"100\""));
        assert!(svg.contains("<polygon points=\"240,80 230.8,83.36 233.008,80 230.8,76.64\""));
        assert!(svg.contains("paint-order=\"stroke fill\" stroke=\"#ffffff\""));
        assert!(svg.contains("(π)/(2) + sin(x) &lt; 3"));
        assert!(!svg.contains("NaN"));
        assert!(!svg.contains("inf"));
    }

    #[test]
    fn renders_tspan_sub_sup_and_unified_dark_bg() {
        let mut dl = sample_display_list();
        dl.theme = ThemeMode::Dark;
        dl.items.push(DisplayItem::MathLabel {
            source: Some("Dxy".into()),
            box_rect: ScreenRect::new(120.0, 210.0, 32.0, 18.0),
            baseline_y: 224.0,
            anchor: ScreenPoint::new(120.0, 210.0),
            latex: "D_{xy}".to_owned(),
            font_size: 14.0,
            color: ColorSpec::Role(ColorRole::LabelText),
            opacity: 1.0,
        });
        let svg = render_display_list_svg(&dl, &SvgOptions::default());
        assert!(svg.contains("fill=\"#18181b\""));
        assert!(svg.contains("D<tspan dy=\""));
        assert!(svg.contains("font-size=\"72%\">xy</tspan>"));
    }

    #[test]
    fn isolates_default_ids_and_strips_xml_invalid_control_chars() {
        let dl1 = sample_display_list();
        let mut dl2 = sample_display_list();
        dl2.width = 520.0;
        let svg1 = render_display_list_svg(&dl1, &SvgOptions::default());
        let svg2 = render_display_list_svg(&dl2, &SvgOptions::default());
        assert_ne!(default_id_prefix(&dl1), default_id_prefix(&dl2));
        assert!(svg1.contains(&format!("clipPath id=\"{}-clip\"", default_id_prefix(&dl1))));
        assert!(svg2.contains(&format!("clipPath id=\"{}-clip\"", default_id_prefix(&dl2))));

        let svg_ctrl = render_display_list_svg(
            &dl1,
            &SvgOptions {
                title: Some("Bad\u{000B}Title\u{0000}Text".to_owned()),
                ..Default::default()
            },
        );
        assert!(svg_ctrl.contains("<title>BadTitleText</title>"));
    }

    #[test]
    fn supports_transparent_dark_raw_latex_and_guards_non_finite() {
        let mut dl = sample_display_list();
        dl.theme = ThemeMode::Dark;
        dl.items.push(DisplayItem::PointMarker {
            source: None,
            center: ScreenPoint::new(f64::NAN, -0.0),
            radius_px: 3.0,
            shape: PointMarker::Solid,
            fill: ColorSpec::Hex("#ff00aa".to_owned()),
            stroke: None,
            opacity: 1.0,
        });
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                label_mode: SvgLabelMode::RawLatex,
                ..Default::default()
            },
        );
        assert!(!svg.contains("fill=\"#18181b\""));
        assert!(svg.contains("\\frac{\\pi}{2}"));
        assert!(svg.contains("fill=\"#ff00aa\""));
        assert!(!svg.contains("NaN"));
    }

    #[test]
    fn label_visibility_filters_axis_and_node_labels() {
        let mut dl = sample_display_list();
        dl.items.push(DisplayItem::MathLabel {
            source: None,
            box_rect: ScreenRect::new(300.0, 220.0, 12.0, 14.0),
            baseline_y: 232.0,
            anchor: ScreenPoint::new(300.0, 220.0),
            latex: "x".to_owned(),
            font_size: 13.0,
            color: ColorSpec::Role(ColorRole::Axis),
            opacity: 1.0,
        });

        let svg_all = render_display_list_svg(&dl, &SvgOptions::default());
        assert!(svg_all.contains("data-latex=\"x\""));
        assert!(svg_all.contains("data-latex=\"\\frac{\\pi}{2} + \\sin(x) &lt; 3\""));

        let svg_axes = render_display_list_svg(
            &dl,
            &SvgOptions {
                labels: LabelVisibility::Axes,
                ..Default::default()
            },
        );
        assert!(svg_axes.contains("data-latex=\"x\""));
        assert!(!svg_axes.contains("data-latex=\"\\frac{\\pi}{2} + \\sin(x) &lt; 3\""));

        let svg_none = render_display_list_svg(
            &dl,
            &SvgOptions {
                labels: LabelVisibility::None,
                ..Default::default()
            },
        );
        assert!(!svg_none.contains("<text "));

        // label_bound path/arrow_head follow label visibility, and translucent ArrowHead emits fill-opacity
        dl.items.push(DisplayItem::Path {
            source: Some("note".into()),
            commands: vec![
                PathCommand::MoveTo { x: 100.0, y: 100.0 },
                PathCommand::LineTo { x: 140.0, y: 120.0 },
            ],
            stroke: figra_core::StrokePaint {
                color: ColorSpec::Role(ColorRole::Accent),
                width: 1.2,
                dash: DashPattern::Solid,
                opacity: 0.5,
            },
            clipped: false,
            label_bound: true,
        });
        dl.items.push(DisplayItem::ArrowHead {
            source: Some("note".into()),
            tip: ScreenPoint::new(140.0, 120.0),
            dir: [0.8944, 0.4472],
            size_px: 6.0,
            color: ColorSpec::Role(ColorRole::Accent),
            opacity: 0.35,
            label_bound: true,
        });
        let svg_with_callout = render_display_list_svg(&dl, &SvgOptions::default());
        assert!(svg_with_callout.contains("fill-opacity=\"0.35\""));
        let svg_hidden_callout = render_display_list_svg(
            &dl,
            &SvgOptions {
                labels: LabelVisibility::Axes,
                ..Default::default()
            },
        );
        assert!(!svg_hidden_callout.contains("fill-opacity=\"0.35\""));
    }

    #[test]
    fn transparent_hollow_marker_masks_prior_geometry() {
        let mut dl = sample_display_list();
        dl.items.push(DisplayItem::PointMarker {
            source: Some("H".into()),
            center: ScreenPoint::new(200.0, 200.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        let prefix = default_id_prefix(&dl);
        assert!(svg.contains(&format!(
            "<mask id=\"{prefix}-hole-1\" maskUnits=\"userSpaceOnUse\""
        )));
        assert!(svg.contains(&format!("<g mask=\"url(#{prefix}-hole-1)\">")));
        assert!(svg.contains("<circle cx=\"200\" cy=\"200\" r=\"5\" fill=\"none\""));
    }

    #[test]
    fn renders_all_extended_point_markers() {
        let mut dl = sample_display_list();
        for (i, shape) in [
            PointMarker::Cross,
            PointMarker::Plus,
            PointMarker::Square,
            PointMarker::CircleCross,
            PointMarker::CircleDot,
        ]
        .into_iter()
        .enumerate()
        {
            dl.items.push(DisplayItem::PointMarker {
                source: Some(figra_scene::NodeId::new(format!("m{i}"))),
                center: ScreenPoint::new(100.0 + i as f64 * 25.0, 180.0),
                radius_px: 5.0,
                shape,
                fill: ColorSpec::Role(ColorRole::Accent),
                stroke: None,
                opacity: 1.0,
            });
        }
        let svg = render_display_list_svg(&dl, &SvgOptions::default());
        assert!(svg.contains("<rect x="));
        assert!(svg.contains("stroke-linecap=\"round\""));
        assert!(svg.contains("r=\"1.7\""));
    }

    #[test]
    fn dimmed_markers_and_labels_emit_svg_opacity_and_opaque_items_omit_it() {
        let mut dl = sample_display_list();
        let opaque_svg = render_display_list_svg(&dl, &SvgOptions::default());
        assert!(
            !opaque_svg
                .contains("<circle cx=\"180\" cy=\"100\" r=\"4\" fill=\"#ffffff\" fill-opacity=")
        );
        assert!(!opaque_svg.contains(" opacity=\"1\""));

        dl.items.push(DisplayItem::PointMarker {
            source: Some("DimSolid".into()),
            center: ScreenPoint::new(90.0, 90.0),
            radius_px: 4.0,
            shape: PointMarker::Solid,
            fill: ColorSpec::Role(ColorRole::PrimaryCurve),
            stroke: None,
            opacity: 0.25,
        });
        dl.items.push(DisplayItem::PointMarker {
            source: Some("DimHollow".into()),
            center: ScreenPoint::new(110.0, 90.0),
            radius_px: 4.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 0.25,
        });
        dl.items.push(DisplayItem::MathLabel {
            source: Some("DimLbl".into()),
            box_rect: ScreenRect::new(120.0, 80.0, 20.0, 14.0),
            baseline_y: 92.0,
            anchor: ScreenPoint::new(120.0, 80.0),
            latex: "Q".to_owned(),
            font_size: 13.0,
            color: ColorSpec::Role(ColorRole::LabelText),
            opacity: 0.28,
        });
        let svg = render_display_list_svg(&dl, &SvgOptions::default());
        assert!(svg.contains("fill-opacity=\"0.25\""));
        assert!(svg.contains("stroke-opacity=\"0.25\""));
        assert!(svg.contains(" opacity=\"0.28\" data-latex=\"Q\""));
    }

    #[test]
    fn storyboard_renders_grid_with_isolated_ids_and_headers() {
        assert_eq!(resolve_storyboard_columns(1, None), 1);
        assert_eq!(resolve_storyboard_columns(2, None), 2);
        assert_eq!(resolve_storyboard_columns(3, None), 3);
        assert_eq!(resolve_storyboard_columns(4, None), 2);
        assert_eq!(resolve_storyboard_columns(5, None), 3);
        assert_eq!(resolve_storyboard_columns(3, Some(5)), 3);

        let mut dl1 = sample_display_list();
        dl1.width = 400.0;
        dl1.height = 300.0;
        let mut dl2 = sample_display_list();
        dl2.width = 400.0;
        dl2.height = 300.0;
        let mut dl3 = sample_display_list();
        dl3.width = 400.0;
        dl3.height = 300.0;
        let mut dl4 = sample_display_list();
        dl4.width = 400.0;
        dl4.height = 300.0;

        let frames = vec![
            StoryboardFrame {
                step: 1,
                title: Some("a < 0".to_owned()),
                display_list: dl1,
            },
            StoryboardFrame {
                step: 2,
                title: Some("a = 0".to_owned()),
                display_list: dl2,
            },
            StoryboardFrame {
                step: 3,
                title: Some("x^2 + \\pi".to_owned()),
                display_list: dl3,
            },
            StoryboardFrame {
                step: 4,
                title: None,
                display_list: dl4,
            },
        ];

        let svg = render_storyboard_svg(
            &frames,
            &StoryboardOptions {
                svg: SvgOptions {
                    id_prefix: Some("sb".to_owned()),
                    title: Some("Case split".to_owned()),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        // 4 frames -> 2x2 grid: w = 16*2 + 400*2 + 16 = 848, h = 16*2 + (300+34)*2 + 16 = 716
        assert!(svg.contains("width=\"848\" height=\"716\" viewBox=\"0 0 848 716\""));
        assert!(svg.contains("<title>Case split</title>"));
        assert!(svg.contains("<clipPath id=\"sb-s1-0-clip\">"));
        assert!(svg.contains("<clipPath id=\"sb-s2-1-clip\">"));
        assert!(svg.contains("<clipPath id=\"sb-s3-2-clip\">"));
        assert!(svg.contains("<clipPath id=\"sb-s4-3-clip\">"));
        assert!(svg.contains("a &lt; 0"));
        assert!(svg.contains("x<tspan"));
        assert!(svg.contains(">Step 4<"));
        assert_eq!(svg.matches("<svg ").count(), 5);
    }

    #[test]
    fn storyboard_supports_dark_and_transparent_modes() {
        let mut dl = sample_display_list();
        dl.theme = ThemeMode::Dark;
        let frames = vec![StoryboardFrame {
            step: 1,
            title: Some("Dark frame".to_owned()),
            display_list: dl,
        }];
        let svg_dark = render_storyboard_svg(&frames, &StoryboardOptions::default());
        assert!(svg_dark.contains("fill=\"#18181b\" />"));

        let svg_trans = render_storyboard_svg(
            &frames,
            &StoryboardOptions {
                svg: SvgOptions {
                    background: false,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        assert!(!svg_trans.contains("fill=\"#18181b\" />"));
    }

    fn max_g_mask_nesting_depth(svg: &str) -> usize {
        let mut depth = 0usize;
        let mut max_depth = 0usize;
        let mut rest = svg;
        while !rest.is_empty() {
            let next_open = rest.find("<g mask=\"url(#");
            let next_close = rest.find("</g>");
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    depth += 1;
                    max_depth = max_depth.max(depth);
                    rest = &rest[o + "<g mask=\"url(#".len()..];
                }
                (_, Some(c)) => {
                    depth = depth.saturating_sub(1);
                    rest = &rest[c + "</g>".len()..];
                }
                (Some(o), None) => {
                    depth += 1;
                    max_depth = max_depth.max(depth);
                    rest = &rest[o + "<g mask=\"url(#".len()..];
                }
                (None, None) => break,
            }
        }
        max_depth
    }

    fn base_curve_display_list() -> DisplayList {
        let mut dl = sample_display_list();
        dl.items.clear();
        dl.items.push(DisplayItem::Path {
            source: Some("curve".into()),
            commands: vec![
                PathCommand::MoveTo { x: 20.0, y: 150.0 },
                PathCommand::LineTo { x: 380.0, y: 150.0 },
            ],
            stroke: StrokePaint {
                color: ColorSpec::Role(ColorRole::PrimaryCurve),
                width: 2.0,
                dash: DashPattern::Solid,
                opacity: 1.0,
            },
            clipped: true,
            label_bound: false,
        });
        dl
    }

    #[test]
    fn coalesces_disjoint_hollow_markers_into_single_mask() {
        let mut dl = base_curve_display_list();
        let markers = [
            (60.0, 150.0, PointMarker::Hollow),
            (140.0, 150.0, PointMarker::CircleCross),
            (220.0, 150.0, PointMarker::CircleDot),
            (300.0, 150.0, PointMarker::Hollow),
        ];
        for (i, (x, y, shape)) in markers.into_iter().enumerate() {
            dl.items.push(DisplayItem::PointMarker {
                source: Some(figra_scene::NodeId::new(format!("h{i}"))),
                center: ScreenPoint::new(x, y),
                radius_px: 5.0,
                shape,
                fill: ColorSpec::Role(ColorRole::Accent),
                stroke: None,
                opacity: 1.0,
            });
        }
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        let prefix = default_id_prefix(&dl);
        assert_eq!(svg.matches("<mask ").count(), 1);
        assert_eq!(svg.matches("fill=\"black\" />").count(), markers.len());
        assert_eq!(svg.matches("<g mask=\"url(#").count(), 1);
        assert_eq!(max_g_mask_nesting_depth(&svg), 1);
        assert!(svg.contains(&format!("<mask id=\"{prefix}-hole-1\"")));
        assert!(!svg.contains(&format!("{prefix}-hole-2")));
    }

    #[test]
    fn coalesces_alternating_hollow_and_solid_markers() {
        let mut dl = base_curve_display_list();
        for i in 0..5 {
            let x = 50.0 + i as f64 * 60.0;
            dl.items.push(DisplayItem::PointMarker {
                source: Some(figra_scene::NodeId::new(format!("jump_h_{i}"))),
                center: ScreenPoint::new(x, 120.0),
                radius_px: 4.5,
                shape: PointMarker::Hollow,
                fill: ColorSpec::Role(ColorRole::PrimaryCurve),
                stroke: None,
                opacity: 1.0,
            });
            dl.items.push(DisplayItem::PointMarker {
                source: Some(figra_scene::NodeId::new(format!("jump_s_{i}"))),
                center: ScreenPoint::new(x, 180.0),
                radius_px: 4.5,
                shape: PointMarker::Solid,
                fill: ColorSpec::Role(ColorRole::PrimaryCurve),
                stroke: None,
                opacity: 1.0,
            });
        }
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        assert_eq!(svg.matches("<mask ").count(), 1);
        assert_eq!(svg.matches("fill=\"black\" />").count(), 5);
        assert_eq!(max_g_mask_nesting_depth(&svg), 1);
    }

    #[test]
    fn splits_mask_layers_for_overlapping_hollow_markers() {
        let mut dl = base_curve_display_list();
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h1".into()),
            center: ScreenPoint::new(150.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        // Overlaps h1's painted stroke (distance 6.0 <= 5.9 + 5.0 = 10.9).
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h2".into()),
            center: ScreenPoint::new(156.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::PrimaryCurve),
            stroke: None,
            opacity: 1.0,
        });
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        let prefix = default_id_prefix(&dl);
        assert_eq!(svg.matches("<mask ").count(), 2);
        assert_eq!(svg.matches("fill=\"black\" />").count(), 2);
        assert_eq!(max_g_mask_nesting_depth(&svg), 2);
        assert!(svg.contains(&format!(
            "<g mask=\"url(#{prefix}-hole-2)\"><g mask=\"url(#{prefix}-hole-1)\">"
        )));
    }

    #[test]
    fn translucent_halo_behind_hollow_marker_stays_masked() {
        let mut dl = base_curve_display_list();
        // Earlier disjoint hollow marker activates hole-1.
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h0".into()),
            center: ScreenPoint::new(60.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::PrimaryCurve),
            stroke: None,
            opacity: 1.0,
        });
        // Highlighted hollow marker emits a translucent solid halo directly before the hollow ring.
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h1".into()),
            center: ScreenPoint::new(200.0, 150.0),
            radius_px: 9.5,
            shape: PointMarker::Solid,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 0.24,
        });
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h1".into()),
            center: ScreenPoint::new(200.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        let prefix = default_id_prefix(&dl);
        assert_eq!(svg.matches("<mask ").count(), 2);
        assert_eq!(max_g_mask_nesting_depth(&svg), 2);
        let halo_pos = svg
            .find("cx=\"200\" cy=\"150\" r=\"9.5\"")
            .expect("halo circle present");
        let hollow_pos = svg
            .find("cx=\"200\" cy=\"150\" r=\"5\" fill=\"none\"")
            .expect("hollow circle present");
        let between = &svg[halo_pos..hollow_pos];
        assert!(
            between.contains("</g>"),
            "halo must be closed inside {prefix}-hole-2 before the hollow ring is drawn"
        );
    }

    #[test]
    fn flushes_active_mask_on_intervening_path_or_label() {
        let mut dl = base_curve_display_list();
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h1".into()),
            center: ScreenPoint::new(60.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        dl.items.push(DisplayItem::Path {
            source: Some("mid_path".into()),
            commands: vec![
                PathCommand::MoveTo { x: 100.0, y: 120.0 },
                PathCommand::LineTo { x: 260.0, y: 180.0 },
            ],
            stroke: StrokePaint {
                color: ColorSpec::Role(ColorRole::SecondaryCurve),
                width: 2.0,
                dash: DashPattern::Solid,
                opacity: 1.0,
            },
            clipped: false,
            label_bound: false,
        });
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h2".into()),
            center: ScreenPoint::new(180.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        dl.items.push(DisplayItem::MathLabel {
            source: Some("mid_lbl".into()),
            box_rect: ScreenRect::new(280.0, 140.0, 20.0, 14.0),
            baseline_y: 152.0,
            anchor: ScreenPoint::new(280.0, 140.0),
            latex: "P".to_owned(),
            font_size: 13.0,
            color: ColorSpec::Role(ColorRole::LabelText),
            opacity: 1.0,
        });
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h3".into()),
            center: ScreenPoint::new(320.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        assert_eq!(svg.matches("<mask ").count(), 3);
        assert_eq!(svg.matches("fill=\"black\" />").count(), 3);
        assert_eq!(max_g_mask_nesting_depth(&svg), 3);
    }

    #[test]
    fn non_finite_marker_coordinates_fall_back_to_separate_masks() {
        let mut dl = base_curve_display_list();
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h1".into()),
            center: ScreenPoint::new(60.0, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        dl.items.push(DisplayItem::PointMarker {
            source: Some("h_nan".into()),
            center: ScreenPoint::new(f64::NAN, 150.0),
            radius_px: 5.0,
            shape: PointMarker::Hollow,
            fill: ColorSpec::Role(ColorRole::Accent),
            stroke: None,
            opacity: 1.0,
        });
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        assert_eq!(svg.matches("<mask ").count(), 2);
        assert!(!svg.contains("NaN"));
    }

    #[test]
    fn coalesces_200_disjoint_hollow_markers_into_one_mask() {
        let dl = hollow_markers_benchmark_display_list(200);
        let svg = render_display_list_svg(
            &dl,
            &SvgOptions {
                background: false,
                ..Default::default()
            },
        );
        assert_eq!(svg.matches("<mask ").count(), 1);
        assert_eq!(svg.matches("fill=\"black\" />").count(), 200);
        assert_eq!(svg.matches("<g mask=\"url(#").count(), 1);
        assert_eq!(max_g_mask_nesting_depth(&svg), 1);
    }

    fn hollow_markers_benchmark_display_list(count: usize) -> DisplayList {
        let mut dl = sample_display_list();
        dl.items.clear();
        let mut commands = Vec::with_capacity(101);
        commands.push(PathCommand::MoveTo { x: 20.0, y: 150.0 });
        for i in 1..=100 {
            let x = 20.0 + (i as f64) * 3.6;
            let y = 150.0 + ((i as f64) * 0.2).sin() * 60.0;
            commands.push(PathCommand::LineTo { x, y });
        }
        dl.items.push(DisplayItem::Path {
            source: Some("bench_curve".into()),
            commands,
            stroke: figra_core::StrokePaint {
                color: ColorSpec::Role(ColorRole::PrimaryCurve),
                width: 2.0,
                dash: DashPattern::Solid,
                opacity: 1.0,
            },
            clipped: true,
            label_bound: false,
        });
        for i in 0..count {
            let col = i % 20;
            let row = i / 20;
            dl.items.push(DisplayItem::PointMarker {
                source: Some(figra_scene::NodeId::new(format!("h{i}"))),
                center: ScreenPoint::new(25.0 + col as f64 * 18.0, 25.0 + row as f64 * 25.0),
                radius_px: 4.5,
                shape: PointMarker::Hollow,
                fill: ColorSpec::Role(ColorRole::Accent),
                stroke: None,
                opacity: 1.0,
            });
        }
        dl
    }

    #[test]
    #[ignore]
    fn bench_transparent_200_hollow_markers() {
        let dl = hollow_markers_benchmark_display_list(200);
        let opts = SvgOptions {
            background: false,
            ..Default::default()
        };
        // Warmup
        let svg = render_display_list_svg(&dl, &opts);
        let mask_count = svg.matches("<mask ").count();
        let cutout_count = svg.matches("fill=\"black\" />").count();
        let g_mask_count = svg.matches("<g mask=\"url(#").count();
        let iterations = 50usize;
        let start = std::time::Instant::now();
        let mut total_bytes = 0usize;
        for _ in 0..iterations {
            let out = render_display_list_svg(&dl, &opts);
            total_bytes += out.len();
        }
        let elapsed = start.elapsed();
        let avg_us = elapsed.as_secs_f64() * 1e6 / iterations as f64;
        eprintln!(
            "K=200 transparent hollow markers: avg={avg_us:.1} us/render ({iterations} iters, total={elapsed:?}), masks={mask_count}, cutouts={cutout_count}, g_masks={g_mask_count}, svg_bytes={}",
            total_bytes / iterations
        );
    }
}
