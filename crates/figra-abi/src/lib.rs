#[cfg(target_arch = "wasm32")]
pub mod wasm_abi;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use figra_core::viewport::{ViewportTransform, unmap_axis};
use figra_core::{
    CompiledScene, DisplayItem as FigraDisplayItem, DisplayList as FigraDisplayList,
    HeuristicLabelMeasurer, HitKind, LabelError, LabelMeasurer, LabelMetrics, SceneSession,
};
use figra_dsl::compile_dsl_with_diagnostics;
use figra_scene::{
    AxisScale, Camera3D, ColorRole, DashPattern, FillPattern, NodeId, NodeKind, PointDef,
    PointMarker, ScreenPoint, ScreenRect, ThemeMode, Viewport,
};
use figra_svg::latex::latex_to_unicode;
use figra_svg::palette::{PaletteOverrides, resolve_color};
use ratex_layout::{LayoutOptions, layout as ratex_layout, to_display_list, validate_layout};
use ratex_parser::parse as ratex_parse;
use ratex_types::{
    Color as RatexColor, DisplayItem as RatexDisplayItem, MathStyle,
    PathCommand as RatexPathCommand,
};
use serde::{Deserialize, Serialize};

pub const MAX_ABI_REQUEST_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_MATH_LATEX_BYTES: usize = 32 * 1024;
pub const MAX_ABI_SESSIONS: usize = 32;

#[derive(Debug, Deserialize)]
pub struct MathReq {
    pub latex: String,
    #[serde(default)]
    pub display_mode: bool,
    #[serde(default = "default_math_font_size")]
    pub font_size: f64,
}

fn default_math_font_size() -> f64 {
    14.0
}

pub use figra_core::PathCommand as AbiPathCommand;

/// Math rendering item in baseline-origin DIP coordinates:
/// `x=0` is the left edge, `y=0` is the formula baseline, and `+y` goes downward.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MathItem {
    Glyph {
        x: f64,
        y: f64,
        scale: f64,
        font: String,
        char_code: u32,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    Line {
        x: f64,
        y: f64,
        width: f64,
        thickness: f64,
        #[serde(default)]
        dashed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
    Path {
        x: f64,
        y: f64,
        commands: Vec<AbiPathCommand>,
        fill: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MathResp {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default = "default_math_font_size")]
    pub font_size: f64,
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<MathItem>,
}

impl MathResp {
    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            font_size: default_math_font_size(),
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct FigraReq {
    pub dsl: String,
    #[serde(default)]
    pub theme: Option<ThemeMode>,
    #[serde(default)]
    pub palette: Option<HashMap<ColorRole, String>>,
    #[serde(default)]
    pub dedupe_math: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FigraErrorInfo {
    pub line: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FigraStroke {
    pub color: String,
    pub width: f64,
    pub dash: DashPattern,
    pub opacity: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FigraFill {
    pub color: String,
    pub opacity: f64,
    pub pattern: FillPattern,
    pub background_opacity: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FigraItem {
    Path {
        commands: Vec<AbiPathCommand>,
        stroke: FigraStroke,
        clipped: bool,
    },
    Fill {
        commands: Vec<AbiPathCommand>,
        fill: FigraFill,
        clipped: bool,
    },
    PointMarker {
        x: f64,
        y: f64,
        radius_px: f64,
        shape: PointMarker,
        fill: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stroke: Option<FigraStroke>,
        opacity: f64,
    },
    ArrowHead {
        tip_x: f64,
        tip_y: f64,
        dir: [f64; 2],
        size_px: f64,
        color: String,
        opacity: f64,
    },
    MathLabel {
        box_rect: ScreenRect,
        baseline_y: f64,
        font_size: f64,
        color: String,
        opacity: f64,
        latex: String,
        fallback_text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        math: Option<MathResp>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        math_ref: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct FigraMeta {
    pub has_3d: bool,
    pub param_count: usize,
    pub step_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParamSpec {
    pub id: String,
    pub label: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepInfo {
    pub step: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionState {
    pub has_3d: bool,
    pub has_interactive_points: bool,
    pub can_reset: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_step: Option<u32>,
    pub max_step: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamSpec>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HitInfo {
    pub node_id: String,
    pub kind: HitKind,
    pub interactive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionResp {
    pub ok: bool,
    #[serde(default)]
    pub handle: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<FigraErrorInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render: Option<FigraResp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<SessionState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit: Option<HitInfo>,
}

impl SessionResp {
    fn err(code: &str, msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            handle: 0,
            errors: vec![FigraErrorInfo {
                line: 1,
                code: code.to_owned(),
                message: msg.into(),
                hint: None,
            }],
            render: None,
            state: None,
            hit: None,
        }
    }

    fn err_list(errors: Vec<FigraErrorInfo>) -> Self {
        Self {
            ok: false,
            handle: 0,
            errors,
            render: None,
            state: None,
            hit: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionAction {
    Render,
    SetTheme {
        theme: ThemeMode,
        #[serde(default)]
        palette: Option<HashMap<ColorRole, String>>,
    },
    Pan {
        dx_px: f64,
        dy_px: f64,
    },
    Zoom {
        factor: f64,
        anchor_x: f64,
        anchor_y: f64,
    },
    Orbit {
        dx_px: f64,
        dy_px: f64,
    },
    HitTest {
        x: f64,
        y: f64,
        radius_px: f64,
    },
    DragPoint {
        id: String,
        x: f64,
        y: f64,
    },
    SetParam {
        id: String,
        value: f64,
    },
    SetStep {
        step: Option<u32>,
    },
    Reset,
}

#[derive(Debug, Deserialize)]
pub struct SessionActionReq {
    pub handle: u32,
    pub action: SessionAction,
}

#[derive(Debug, Clone, Serialize)]
pub struct FigraResp {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<FigraErrorInfo>,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plot_clip_rect: Option<ScreenRect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<FigraItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub math_table: Vec<MathResp>,
    pub meta: FigraMeta,
}

impl FigraResp {
    fn err(errors: Vec<FigraErrorInfo>) -> Self {
        Self {
            ok: false,
            errors,
            width: 0.0,
            height: 0.0,
            background: None,
            plot_clip_rect: None,
            items: Vec::new(),
            math_table: Vec::new(),
            meta: FigraMeta {
                has_3d: false,
                param_count: 0,
                step_count: 0,
            },
        }
    }
}

fn contains_non_katex_wide_char(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c as u32,
            0x2E80..=0x9FFF
                | 0xF900..=0xFAFF
                | 0xFE30..=0xFE4F
                | 0xFF00..=0xFFEF
                | 0x1F300..=0x1FAFF
                | 0x20000..=0x2FA1F
        )
    })
}

fn strip_outer_math(s: &str) -> &str {
    let t = s.trim();
    if let Some(inner) = t.strip_prefix("$$").and_then(|r| r.strip_suffix("$$")) {
        inner.trim()
    } else if let Some(inner) = t.strip_prefix('$').and_then(|r| r.strip_suffix('$')) {
        inner.trim()
    } else {
        t
    }
}

// Negative-channel sentinel used to distinguish inherited host ink from
// an explicit `\textcolor{black}{...}` or black `\colorbox` in RaTeX output.
const INHERITED_MATH_COLOR: RatexColor = RatexColor::new(-1.0, -1.0, -1.0, 1.0);

fn map_ratex_color(c: RatexColor) -> Option<String> {
    if c.r < 0.0 || c.g < 0.0 || c.b < 0.0 {
        return None;
    }
    let to_u8 = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round() as u8 };
    let r = to_u8(c.r);
    let g = to_u8(c.g);
    let b = to_u8(c.b);
    let a = to_u8(c.a);
    if a == 255 {
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    } else {
        Some(format!("#{r:02x}{g:02x}{b:02x}{a:02x}"))
    }
}

fn convert_ratex_path_cmd(cmd: &RatexPathCommand, scale: f64) -> AbiPathCommand {
    match *cmd {
        RatexPathCommand::MoveTo { x, y } => AbiPathCommand::MoveTo {
            x: x * scale,
            y: y * scale,
        },
        RatexPathCommand::LineTo { x, y } => AbiPathCommand::LineTo {
            x: x * scale,
            y: y * scale,
        },
        RatexPathCommand::QuadTo { x1, y1, x, y } => AbiPathCommand::QuadTo {
            cx: x1 * scale,
            cy: y1 * scale,
            x: x * scale,
            y: y * scale,
        },
        RatexPathCommand::CubicTo {
            x1,
            y1,
            x2,
            y2,
            x,
            y,
        } => AbiPathCommand::CubicTo {
            c1x: x1 * scale,
            c1y: y1 * scale,
            c2x: x2 * scale,
            c2y: y2 * scale,
            x: x * scale,
            y: y * scale,
        },
        RatexPathCommand::Close => AbiPathCommand::Close,
    }
}

const MAX_RATEX_CACHE_ENTRIES: usize = 512;
const MAX_CACHED_FORMULA_BYTES: usize = 1024;

#[derive(Debug, Clone)]
struct EmMathLayout {
    width_em: f64,
    ascent_em: f64,
    descent_em: f64,
    items: Vec<EmMathItem>,
}

#[derive(Debug, Clone)]
enum EmMathItem {
    Glyph {
        x_em: f64,
        y_em: f64,
        scale: f64,
        font: String,
        char_code: u32,
        text: String,
        color: Option<String>,
    },
    Line {
        x_em: f64,
        y_em: f64,
        width_em: f64,
        thickness_em: f64,
        dashed: bool,
        color: Option<String>,
    },
    Rect {
        x_em: f64,
        y_em: f64,
        width_em: f64,
        height_em: f64,
        color: Option<String>,
    },
    Path {
        x_em: f64,
        y_em: f64,
        commands: Vec<RatexPathCommand>,
        fill: bool,
        color: Option<String>,
    },
}

impl EmMathLayout {
    fn to_math_resp(&self, fs: f64) -> MathResp {
        let items = self
            .items
            .iter()
            .map(|item| match item {
                EmMathItem::Glyph {
                    x_em,
                    y_em,
                    scale,
                    font,
                    char_code,
                    text,
                    color,
                } => MathItem::Glyph {
                    x: x_em * fs,
                    y: y_em * fs,
                    scale: *scale,
                    font: font.clone(),
                    char_code: *char_code,
                    text: text.clone(),
                    color: color.clone(),
                },
                EmMathItem::Line {
                    x_em,
                    y_em,
                    width_em,
                    thickness_em,
                    dashed,
                    color,
                } => MathItem::Line {
                    x: x_em * fs,
                    y: y_em * fs,
                    width: width_em * fs,
                    thickness: thickness_em * fs,
                    dashed: *dashed,
                    color: color.clone(),
                },
                EmMathItem::Rect {
                    x_em,
                    y_em,
                    width_em,
                    height_em,
                    color,
                } => MathItem::Rect {
                    x: x_em * fs,
                    y: y_em * fs,
                    width: width_em * fs,
                    height: height_em * fs,
                    color: color.clone(),
                },
                EmMathItem::Path {
                    x_em,
                    y_em,
                    commands,
                    fill,
                    color,
                } => MathItem::Path {
                    x: x_em * fs,
                    y: y_em * fs,
                    commands: commands
                        .iter()
                        .map(|cmd| convert_ratex_path_cmd(cmd, fs))
                        .collect(),
                    fill: *fill,
                    color: color.clone(),
                },
            })
            .collect();
        MathResp {
            ok: true,
            error: None,
            font_size: fs,
            width: self.width_em * fs,
            ascent: self.ascent_em * fs,
            descent: self.descent_em * fs,
            items,
        }
    }
}

struct RatexCacheEntry {
    result: Result<Arc<EmMathLayout>, String>,
    last_used: u64,
}

#[derive(Default)]
struct RatexEmCache {
    clock: u64,
    entries: HashMap<(String, bool), RatexCacheEntry>,
}

impl RatexEmCache {
    fn get(&mut self, key: &(String, bool)) -> Option<Result<Arc<EmMathLayout>, String>> {
        if let Some(entry) = self.entries.get_mut(key) {
            self.clock = self.clock.wrapping_add(1);
            entry.last_used = self.clock;
            Some(entry.result.clone())
        } else {
            None
        }
    }

    fn insert(&mut self, key: (String, bool), result: Result<Arc<EmMathLayout>, String>) {
        if !self.entries.contains_key(&key)
            && self.entries.len() >= MAX_RATEX_CACHE_ENTRIES
            && let Some(evict_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
        {
            self.entries.remove(&evict_key);
        }
        self.clock = self.clock.wrapping_add(1);
        self.entries.insert(
            key,
            RatexCacheEntry {
                result,
                last_used: self.clock,
            },
        );
    }
}

static RATEX_CACHE: OnceLock<Mutex<RatexEmCache>> = OnceLock::new();

fn ratex_cache() -> &'static Mutex<RatexEmCache> {
    RATEX_CACHE.get_or_init(|| Mutex::new(RatexEmCache::default()))
}

#[cfg(test)]
thread_local! {
    static RATEX_LAYOUT_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn reset_ratex_layout_count() {
    RATEX_LAYOUT_CALLS.with(|c| c.set(0));
}

#[cfg(test)]
fn ratex_layout_count() -> usize {
    RATEX_LAYOUT_CALLS.with(|c| c.get())
}

#[cfg(test)]
fn ratex_cache_len() -> usize {
    ratex_cache()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .entries
        .len()
}

fn normalize_math_font_size(font_size: f64) -> f64 {
    if font_size.is_finite() && font_size > 0.0 {
        font_size.clamp(4.0, 256.0)
    } else {
        default_math_font_size()
    }
}

fn compute_em_math_layout(trimmed: &str, display_mode: bool) -> Result<EmMathLayout, String> {
    #[cfg(test)]
    RATEX_LAYOUT_CALLS.with(|c| c.set(c.get() + 1));

    let ast = ratex_parse(trimmed).map_err(|err| err.to_string())?;
    let style = if display_mode {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let options = LayoutOptions::default()
        .with_style(style)
        .with_color(INHERITED_MATH_COLOR);
    let tree = ratex_layout(&ast, &options);
    validate_layout(&tree).map_err(|err| err.to_string())?;

    let dl = to_display_list(&tree);
    let baseline_em = dl.height;
    let items = dl
        .items
        .into_iter()
        .map(|item| match item {
            RatexDisplayItem::GlyphPath {
                x,
                y,
                scale,
                font,
                char_code,
                color,
            } => EmMathItem::Glyph {
                x_em: x,
                y_em: y - baseline_em,
                scale,
                font,
                char_code,
                text: char::from_u32(char_code)
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
                color: map_ratex_color(color),
            },
            RatexDisplayItem::Line {
                x,
                y,
                width,
                thickness,
                color,
                dashed,
            } => EmMathItem::Line {
                x_em: x,
                y_em: y - baseline_em,
                width_em: width,
                thickness_em: thickness,
                dashed,
                color: map_ratex_color(color),
            },
            RatexDisplayItem::Rect {
                x,
                y,
                width,
                height,
                color,
            } => EmMathItem::Rect {
                x_em: x,
                y_em: y - baseline_em,
                width_em: width,
                height_em: height,
                color: map_ratex_color(color),
            },
            RatexDisplayItem::Path {
                x,
                y,
                commands,
                fill,
                color,
            } => EmMathItem::Path {
                x_em: x,
                y_em: y - baseline_em,
                commands,
                fill,
                color: map_ratex_color(color),
            },
        })
        .collect();

    Ok(EmMathLayout {
        width_em: dl.width,
        ascent_em: dl.height,
        descent_em: dl.depth,
        items,
    })
}

fn get_or_layout_em_math(trimmed: &str, display_mode: bool) -> Result<Arc<EmMathLayout>, String> {
    if trimmed.len() > MAX_CACHED_FORMULA_BYTES {
        return compute_em_math_layout(trimmed, display_mode).map(Arc::new);
    }
    let key = (trimmed.to_owned(), display_mode);
    if let Some(cached) = ratex_cache()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(&key)
    {
        return cached;
    }
    let computed = compute_em_math_layout(trimmed, display_mode).map(Arc::new);
    ratex_cache()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(key, computed.clone());
    computed
}

pub fn render_math(latex: &str, display_mode: bool, font_size: f64) -> MathResp {
    let trimmed = latex.trim();
    if trimmed.is_empty() {
        return MathResp::err("empty math expression");
    }
    if trimmed.len() > MAX_MATH_LATEX_BYTES {
        return MathResp::err(format!(
            "LaTeX input {} bytes exceeds limit ({MAX_MATH_LATEX_BYTES})",
            trimmed.len()
        ));
    }
    let fs = normalize_math_font_size(font_size);

    match get_or_layout_em_math(trimmed, display_mode) {
        Ok(layout) => layout.to_math_resp(fs),
        Err(err) => MathResp::err(err),
    }
}

pub fn serialize_math_error(msg: &str) -> String {
    serde_json::to_string(&MathResp::err(msg))
        .unwrap_or_else(|e| format!(r#"{{"ok":false,"error":"serialize failed: {e}"}}"#))
}

pub(crate) fn render_math_resp(req_json: &str) -> MathResp {
    if req_json.len() > MAX_ABI_REQUEST_BYTES {
        return MathResp::err(format!(
            "request {} bytes exceeds limit ({MAX_ABI_REQUEST_BYTES})",
            req_json.len()
        ));
    }
    match serde_json::from_str::<MathReq>(req_json) {
        Ok(req) => render_math(&req.latex, req.display_mode, req.font_size),
        Err(err) => MathResp::err(format!("invalid math request: {err}")),
    }
}

pub fn render_math_json(req_json: &str) -> String {
    let resp = render_math_resp(req_json);
    serde_json::to_string(&resp)
        .unwrap_or_else(|e| format!(r#"{{"ok":false,"error":"serialize failed: {e}"}}"#))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct RatexLabelMeasurer;

impl LabelMeasurer for RatexLabelMeasurer {
    fn measure(&self, latex: &str, font_size: f64) -> Result<LabelMetrics, LabelError> {
        let cleaned = strip_outer_math(latex).trim();
        if !cleaned.is_empty()
            && cleaned.len() <= MAX_MATH_LATEX_BYTES
            && !contains_non_katex_wide_char(cleaned)
        {
            let fs = normalize_math_font_size(font_size);
            if let Ok(layout) = get_or_layout_em_math(cleaned, false) {
                let width = layout.width_em * fs;
                let ascent = layout.ascent_em * fs;
                let descent = layout.descent_em * fs;
                if width > 0.0 && (ascent + descent) > 0.0 {
                    return Ok(LabelMetrics {
                        width,
                        ascent,
                        descent,
                    });
                }
            }
        }
        HeuristicLabelMeasurer.measure(latex, font_size)
    }
}

fn resolve_opt_palette(
    overrides: Option<&PaletteOverrides>,
    theme: ThemeMode,
    spec: &figra_scene::ColorSpec,
) -> String {
    resolve_color(spec, theme, overrides).to_owned()
}

fn display_list_to_figra_resp(
    dl: FigraDisplayList,
    overrides: Option<&PaletteOverrides>,
    meta: FigraMeta,
    dedupe_math: bool,
) -> FigraResp {
    let theme = dl.theme;
    let background = Some(resolve_opt_palette(overrides, theme, &dl.background));
    let mut math_table: Vec<MathResp> = Vec::new();
    let mut math_dedup: HashMap<(String, u64), Option<usize>> = HashMap::new();

    let items = dl
        .items
        .into_iter()
        .map(|item| match item {
            FigraDisplayItem::Path {
                commands,
                stroke,
                clipped,
                ..
            } => FigraItem::Path {
                commands,
                stroke: FigraStroke {
                    color: resolve_opt_palette(overrides, theme, &stroke.color),
                    width: stroke.width,
                    dash: stroke.dash,
                    opacity: stroke.opacity,
                },
                clipped,
            },
            FigraDisplayItem::Fill {
                commands,
                fill,
                clipped,
                ..
            } => FigraItem::Fill {
                commands,
                fill: FigraFill {
                    color: resolve_opt_palette(overrides, theme, &fill.color),
                    opacity: fill.opacity,
                    pattern: fill.pattern,
                    background_opacity: fill.background_opacity,
                },
                clipped,
            },
            FigraDisplayItem::PointMarker {
                center,
                radius_px,
                shape,
                fill,
                stroke,
                opacity,
                ..
            } => FigraItem::PointMarker {
                x: center.x,
                y: center.y,
                radius_px,
                shape,
                fill: resolve_opt_palette(overrides, theme, &fill),
                stroke: stroke.map(|s| FigraStroke {
                    color: resolve_opt_palette(overrides, theme, &s.color),
                    width: s.width,
                    dash: s.dash,
                    opacity: s.opacity,
                }),
                opacity,
            },
            FigraDisplayItem::ArrowHead {
                tip,
                dir,
                size_px,
                color,
                opacity,
                ..
            } => FigraItem::ArrowHead {
                tip_x: tip.x,
                tip_y: tip.y,
                dir,
                size_px,
                color: resolve_opt_palette(overrides, theme, &color),
                opacity,
            },
            FigraDisplayItem::MathLabel {
                box_rect,
                baseline_y,
                latex,
                font_size,
                color,
                opacity,
                ..
            } => {
                let cleaned = strip_outer_math(&latex);
                let (math, math_ref) =
                    if !cleaned.is_empty() && !contains_non_katex_wide_char(cleaned) {
                        if dedupe_math {
                            let key = (
                                cleaned.to_owned(),
                                normalize_math_font_size(font_size).to_bits(),
                            );
                            let idx = if let Some(&cached_idx) = math_dedup.get(&key) {
                                cached_idx
                            } else {
                                let m = render_math(cleaned, false, font_size);
                                let inserted = if m.ok {
                                    let i = math_table.len();
                                    math_table.push(m);
                                    Some(i)
                                } else {
                                    None
                                };
                                math_dedup.insert(key, inserted);
                                inserted
                            };
                            (None, idx)
                        } else {
                            let m = render_math(cleaned, false, font_size);
                            (m.ok.then_some(m), None)
                        }
                    } else {
                        (None, None)
                    };
                let fallback_text = latex_to_unicode(cleaned);
                FigraItem::MathLabel {
                    box_rect,
                    baseline_y,
                    font_size,
                    color: resolve_opt_palette(overrides, theme, &color),
                    opacity,
                    latex,
                    fallback_text,
                    math,
                    math_ref,
                }
            }
        })
        .collect();

    FigraResp {
        ok: true,
        errors: Vec::new(),
        width: dl.width,
        height: dl.height,
        background,
        plot_clip_rect: dl.plot_clip_rect,
        items,
        math_table,
        meta,
    }
}

fn compile_figra_scene(req: &FigraReq) -> Result<CompiledScene, Vec<FigraErrorInfo>> {
    let report = compile_dsl_with_diagnostics(&req.dsl);
    let Some(mut scene) = report.scene else {
        let errs = if report.errors.is_empty() {
            vec![FigraErrorInfo {
                line: 1,
                code: "E_DSL_SYNTAX".to_owned(),
                message: "DSL compile failed".to_owned(),
                hint: None,
            }]
        } else {
            report
                .errors
                .into_iter()
                .map(|e| FigraErrorInfo {
                    line: e.line,
                    code: e.code,
                    message: e.message,
                    hint: e.hint,
                })
                .collect()
        };
        return Err(errs);
    };

    if let Some(theme) = req.theme {
        scene.theme = theme;
    }

    CompiledScene::compile(scene).map_err(|err| {
        vec![FigraErrorInfo {
            line: 1,
            code: "E_CORE".to_owned(),
            message: err.to_string(),
            hint: None,
        }]
    })
}

fn scene_meta(compiled: &CompiledScene) -> FigraMeta {
    let scene = &compiled.scene;
    FigraMeta {
        has_3d: scene.camera3d.is_some(),
        param_count: scene
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, NodeKind::Param { .. }))
            .count(),
        step_count: scene.steps.len(),
    }
}

pub fn render_dsl(req: FigraReq) -> FigraResp {
    let compiled = match compile_figra_scene(&req) {
        Ok(c) => c,
        Err(errs) => return FigraResp::err(errs),
    };
    let meta = scene_meta(&compiled);
    let mut session = SceneSession::new(compiled);
    let dl = match session.render(&RatexLabelMeasurer) {
        Ok(dl) => dl,
        Err(err) => {
            return FigraResp::err(vec![FigraErrorInfo {
                line: 1,
                code: "E_CORE".to_owned(),
                message: err.to_string(),
                hint: None,
            }]);
        }
    };
    display_list_to_figra_resp(dl, req.palette.as_ref(), meta, req.dedupe_math)
}

struct SessionEntry {
    compiled: CompiledScene,
    session: SceneSession,
    theme: ThemeMode,
    palette: Option<PaletteOverrides>,
    dedupe_math: bool,
    meta: FigraMeta,
    has_interactive_points: bool,
    param_specs: Vec<ParamSpec>,
    last_world_x_range: [f64; 2],
    last_world_y_range: [f64; 2],
    last_width: f64,
    last_height: f64,
    last_camera3d: Option<Camera3D>,
    dirty: bool,
}

impl SessionEntry {
    fn from_compiled(
        compiled: CompiledScene,
        palette: Option<PaletteOverrides>,
        dedupe_math: bool,
    ) -> Self {
        let meta = scene_meta(&compiled);
        let theme = compiled.scene.theme;
        let has_interactive_points = compiled.scene.nodes.iter().any(|n| {
            n.interactive
                && matches!(
                    n.kind,
                    NodeKind::Point {
                        def: PointDef::Free { .. } | PointDef::OnCurve { .. },
                        ..
                    }
                )
        });
        let param_specs = compiled
            .scene
            .nodes
            .iter()
            .filter_map(|n| {
                let NodeKind::Param {
                    value,
                    min,
                    max,
                    step,
                } = n.kind
                else {
                    return None;
                };
                let lo = min.unwrap_or(value - 5.0);
                let mut hi = max.unwrap_or(value + 5.0);
                if hi <= lo {
                    hi = lo + 1.0;
                }
                let label = n
                    .label
                    .as_ref()
                    .map(|l| strip_outer_math(&l.latex))
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&n.id.0)
                    .to_owned();
                Some(ParamSpec {
                    id: n.id.0.clone(),
                    label,
                    value,
                    min: lo,
                    max: hi,
                    step: step.unwrap_or(0.0).max(0.0),
                })
            })
            .collect();
        let vp = compiled.scene.viewport.clone();
        let cam = compiled.scene.camera3d.clone();
        let session = SceneSession::new(compiled.clone());
        Self {
            compiled,
            session,
            theme,
            palette,
            dedupe_math,
            meta,
            has_interactive_points,
            param_specs,
            last_world_x_range: vp.x_range,
            last_world_y_range: vp.y_range,
            last_width: vp.width,
            last_height: vp.height,
            last_camera3d: cam,
            dirty: false,
        }
    }

    fn current_transform(&self) -> ViewportTransform {
        let mut vp: Viewport = self.session.viewport().clone();
        vp.width = self.last_width;
        vp.height = self.last_height;
        vp.x_range = self.last_world_x_range;
        vp.y_range = self.last_world_y_range;
        vp.auto_x = false;
        vp.auto_y = false;
        ViewportTransform::from_viewport_with_axes(&vp, self.compiled.scene.axes.as_ref())
    }

    fn state(&self) -> SessionState {
        let ts = self.session.teaching_state();
        let live_params = self.session.param_values();
        let params = self
            .param_specs
            .iter()
            .map(|spec| {
                let mut p = spec.clone();
                if let Some(&v) = live_params.get(&p.id) {
                    p.value = v;
                }
                p
            })
            .collect();
        let steps = ts
            .steps
            .into_iter()
            .map(|s| StepInfo {
                step: s.step,
                title: s.title,
            })
            .collect();
        SessionState {
            has_3d: self.meta.has_3d,
            has_interactive_points: self.has_interactive_points,
            can_reset: self.dirty,
            active_step: ts.active_step,
            max_step: ts.max_step,
            steps,
            params,
        }
    }

    fn render_resp(&mut self, handle: u32) -> SessionResp {
        let dl = match self.session.render(&RatexLabelMeasurer) {
            Ok(dl) => dl,
            Err(err) => return SessionResp::err("E_CORE", err.to_string()),
        };
        self.last_world_x_range = dl.world_x_range;
        self.last_world_y_range = dl.world_y_range;
        self.last_width = dl.width;
        self.last_height = dl.height;
        self.last_camera3d = dl
            .resolved_camera3d
            .clone()
            .or_else(|| self.session.camera3d().cloned());
        let render =
            display_list_to_figra_resp(dl, self.palette.as_ref(), self.meta, self.dedupe_math);
        SessionResp {
            ok: true,
            handle,
            errors: Vec::new(),
            render: Some(render),
            state: Some(self.state()),
            hit: None,
        }
    }
}

#[derive(Default)]
struct SessionStore {
    next_handle: u32,
    entries: HashMap<u32, SessionEntry>,
}

impl SessionStore {
    fn insert(&mut self, entry: SessionEntry) -> Result<u32, String> {
        if self.entries.len() >= MAX_ABI_SESSIONS {
            return Err(format!(
                "active session count exceeds limit ({MAX_ABI_SESSIONS}); close existing preview first"
            ));
        }
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        while self.entries.contains_key(&self.next_handle) {
            self.next_handle = self.next_handle.wrapping_add(1).max(1);
        }
        let handle = self.next_handle;
        self.entries.insert(handle, entry);
        Ok(handle)
    }
}

static SESSIONS: OnceLock<Mutex<SessionStore>> = OnceLock::new();

fn session_store() -> &'static Mutex<SessionStore> {
    SESSIONS.get_or_init(|| Mutex::new(SessionStore::default()))
}

fn serialize_session_resp(resp: &SessionResp) -> String {
    serde_json::to_string(resp).unwrap_or_else(|e| {
        format!(
            r#"{{"ok":false,"errors":[{{"line":1,"code":"E_SERIALIZE","message":"serialize failed: {e}"}}]}}"#
        )
    })
}

pub fn serialize_session_error(code: &str, msg: &str) -> String {
    serialize_session_resp(&SessionResp::err(code, msg))
}

pub(crate) fn session_create_resp(req_json: &str) -> SessionResp {
    if req_json.len() > MAX_ABI_REQUEST_BYTES {
        return SessionResp::err(
            "E_RESOURCE_LIMIT",
            format!(
                "request {} bytes exceeds limit ({MAX_ABI_REQUEST_BYTES})",
                req_json.len()
            ),
        );
    }
    let req: FigraReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(err) => {
            return SessionResp::err(
                "E_INVALID_REQUEST",
                format!("invalid session request: {err}"),
            );
        }
    };
    let compiled = match compile_figra_scene(&req) {
        Ok(c) => c,
        Err(errs) => return SessionResp::err_list(errs),
    };
    let entry = SessionEntry::from_compiled(compiled, req.palette, req.dedupe_math);
    let mut store = session_store()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let handle = match store.insert(entry) {
        Ok(h) => h,
        Err(msg) => return SessionResp::err("E_RESOURCE_LIMIT", msg),
    };
    let resp = store
        .entries
        .get_mut(&handle)
        .expect("inserted session")
        .render_resp(handle);
    if !resp.ok {
        store.entries.remove(&handle);
    }
    resp
}

pub fn session_create_json(req_json: &str) -> String {
    serialize_session_resp(&session_create_resp(req_json))
}

fn validate_viewport_with_scales(
    vp: &Viewport,
    x_scale: AxisScale,
    y_scale: AxisScale,
) -> Result<(), String> {
    figra_scene::validate_viewport(vp).map_err(|e| e.to_string())?;
    if x_scale == AxisScale::Log10 && vp.x_range[0] <= 0.0 {
        return Err("log10 x_range lower bound must remain strictly positive".to_owned());
    }
    if y_scale == AxisScale::Log10 && vp.y_range[0] <= 0.0 {
        return Err("log10 y_range lower bound must remain strictly positive".to_owned());
    }
    Ok(())
}

pub(crate) fn session_action_resp(req_json: &str) -> SessionResp {
    if req_json.len() > MAX_ABI_REQUEST_BYTES {
        return SessionResp::err(
            "E_RESOURCE_LIMIT",
            format!(
                "request {} bytes exceeds limit ({MAX_ABI_REQUEST_BYTES})",
                req_json.len()
            ),
        );
    }
    let req: SessionActionReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(err) => {
            return SessionResp::err(
                "E_INVALID_REQUEST",
                format!("invalid session action: {err}"),
            );
        }
    };

    let mut store = session_store()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let Some(entry) = store.entries.get_mut(&req.handle) else {
        return SessionResp::err(
            "E_INVALID_HANDLE",
            format!("invalid session handle {}", req.handle),
        );
    };

    match req.action {
        SessionAction::Render => entry.render_resp(req.handle),
        SessionAction::SetTheme { theme, palette } => {
            entry.theme = theme;
            entry.palette = palette;
            entry.session.set_theme(theme);
            entry.render_resp(req.handle)
        }
        SessionAction::Pan { dx_px, dy_px } => {
            if !dx_px.is_finite() || !dy_px.is_finite() {
                return SessionResp::err("E_INVALID_REQUEST", "pan delta must be finite");
            }
            if entry.meta.has_3d {
                return entry.render_resp(req.handle);
            }
            let tf = entry.current_transform();
            let u0 = tf.mapped_x_range[0];
            let u1 = tf.mapped_x_range[1];
            let v0 = tf.mapped_y_range[0];
            let v1 = tf.mapped_y_range[1];
            let du = (-dx_px / tf.plot_rect.width.max(1.0)) * (u1 - u0);
            let dv = (dy_px / tf.plot_rect.height.max(1.0)) * (v1 - v0);
            let mut vp = entry.session.viewport().clone();
            vp.x_range = [
                unmap_axis(u0 + du, tf.x_scale),
                unmap_axis(u1 + du, tf.x_scale),
            ];
            vp.y_range = [
                unmap_axis(v0 + dv, tf.y_scale),
                unmap_axis(v1 + dv, tf.y_scale),
            ];
            vp.auto_x = false;
            vp.auto_y = false;
            if let Err(err) = validate_viewport_with_scales(&vp, tf.x_scale, tf.y_scale) {
                return SessionResp::err("E_CORE", err);
            }
            entry.session.set_viewport(vp);
            entry.dirty = true;
            entry.render_resp(req.handle)
        }
        SessionAction::Zoom {
            factor,
            anchor_x,
            anchor_y,
        } => {
            if !factor.is_finite()
                || factor <= 0.0
                || !anchor_x.is_finite()
                || !anchor_y.is_finite()
            {
                return SessionResp::err(
                    "E_INVALID_REQUEST",
                    "zoom factor and anchor must be finite",
                );
            }
            let factor = factor.clamp(0.05, 20.0);
            if entry.meta.has_3d {
                let cam = entry.last_camera3d.clone().unwrap_or_default();
                let next_zoom = (cam.zoom * factor).clamp(0.1, 20.0);
                if let Err(err) = entry
                    .session
                    .set_camera3d(cam.yaw_deg, cam.pitch_deg, next_zoom)
                {
                    return SessionResp::err("E_CORE", err.to_string());
                }
                entry.dirty = true;
                return entry.render_resp(req.handle);
            }
            let tf = entry.current_transform();
            let fx = ((anchor_x - tf.plot_rect.x) / tf.plot_rect.width.max(1.0)).clamp(0.0, 1.0);
            let fy =
                ((tf.plot_rect.bottom() - anchor_y) / tf.plot_rect.height.max(1.0)).clamp(0.0, 1.0);
            let u0 = tf.mapped_x_range[0];
            let u1 = tf.mapped_x_range[1];
            let v0 = tf.mapped_y_range[0];
            let v1 = tf.mapped_y_range[1];
            let ua = u0 + fx * (u1 - u0);
            let va = v0 + fy * (v1 - v0);
            let scale = 1.0 / factor;
            let new_du = ((u1 - u0) * scale).max(1e-9);
            let new_dv = ((v1 - v0) * scale).max(1e-9);
            let mut vp = entry.session.viewport().clone();
            vp.x_range = [
                unmap_axis(ua - fx * new_du, tf.x_scale),
                unmap_axis(ua + (1.0 - fx) * new_du, tf.x_scale),
            ];
            vp.y_range = [
                unmap_axis(va - fy * new_dv, tf.y_scale),
                unmap_axis(va + (1.0 - fy) * new_dv, tf.y_scale),
            ];
            vp.auto_x = false;
            vp.auto_y = false;
            if let Err(err) = validate_viewport_with_scales(&vp, tf.x_scale, tf.y_scale) {
                return SessionResp::err("E_CORE", err);
            }
            entry.session.set_viewport(vp);
            entry.dirty = true;
            entry.render_resp(req.handle)
        }
        SessionAction::Orbit { dx_px, dy_px } => {
            if !dx_px.is_finite() || !dy_px.is_finite() {
                return SessionResp::err("E_INVALID_REQUEST", "orbit delta must be finite");
            }
            let cam = entry.last_camera3d.clone().unwrap_or_default();
            let next_yaw = cam.yaw_deg - dx_px * 0.5;
            let next_pitch = (cam.pitch_deg + dy_px * 0.45).clamp(-89.0, 89.0);
            if let Err(err) = entry.session.set_camera3d(next_yaw, next_pitch, cam.zoom) {
                return SessionResp::err("E_CORE", err.to_string());
            }
            entry.dirty = true;
            entry.render_resp(req.handle)
        }
        SessionAction::HitTest { x, y, radius_px } => {
            if !x.is_finite() || !y.is_finite() || !radius_px.is_finite() {
                return SessionResp::err(
                    "E_INVALID_REQUEST",
                    "hit_test coordinates must be finite",
                );
            }
            let hit = entry
                .session
                .hit_test(ScreenPoint::new(x, y), radius_px.max(1.0))
                .map(|h| HitInfo {
                    node_id: h.node_id.0,
                    kind: h.kind,
                    interactive: h.interactive,
                });
            SessionResp {
                ok: true,
                handle: req.handle,
                errors: Vec::new(),
                render: None,
                state: Some(entry.state()),
                hit,
            }
        }
        SessionAction::DragPoint { id, x, y } => {
            if !x.is_finite() || !y.is_finite() {
                return SessionResp::err(
                    "E_INVALID_REQUEST",
                    "drag_point coordinates must be finite",
                );
            }
            let tf = entry.current_transform();
            let wp = tf.screen_to_world(ScreenPoint::new(x, y));
            if let Err(err) = entry.session.set_point_drag(&NodeId(id), wp) {
                return SessionResp::err("E_CORE", err.to_string());
            }
            entry.dirty = true;
            entry.render_resp(req.handle)
        }
        SessionAction::SetParam { id, value } => {
            if !value.is_finite() {
                return SessionResp::err("E_INVALID_REQUEST", "param value must be finite");
            }
            if let Err(err) = entry.session.set_param(&NodeId(id), value) {
                return SessionResp::err("E_CORE", err.to_string());
            }
            entry.dirty = true;
            entry.render_resp(req.handle)
        }
        SessionAction::SetStep { step } => {
            if let Err(err) = entry.session.set_active_step(step, true) {
                return SessionResp::err("E_CORE", err.to_string());
            }
            entry.dirty = true;
            entry.render_resp(req.handle)
        }
        SessionAction::Reset => {
            entry.session = SceneSession::new(entry.compiled.clone());
            entry.session.set_theme(entry.theme);
            entry.dirty = false;
            entry.render_resp(req.handle)
        }
    }
}

pub fn session_action_json(req_json: &str) -> String {
    serialize_session_resp(&session_action_resp(req_json))
}

pub fn session_destroy(handle: u32) -> bool {
    let mut store = session_store()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    store.entries.remove(&handle).is_some()
}

pub fn serialize_dsl_error(code: &str, msg: &str) -> String {
    let resp = FigraResp::err(vec![FigraErrorInfo {
        line: 1,
        code: code.to_owned(),
        message: msg.to_owned(),
        hint: None,
    }]);
    serde_json::to_string(&resp).unwrap_or_else(|e| {
        format!(r#"{{"ok":false,"errors":[{{"line":1,"message":"serialize failed: {e}"}}]}}"#)
    })
}

pub(crate) fn render_dsl_resp(req_json: &str) -> FigraResp {
    if req_json.len() > MAX_ABI_REQUEST_BYTES {
        return FigraResp::err(vec![FigraErrorInfo {
            line: 1,
            code: "E_RESOURCE_LIMIT".to_owned(),
            message: format!(
                "request {} bytes exceeds limit ({MAX_ABI_REQUEST_BYTES})",
                req_json.len()
            ),
            hint: None,
        }]);
    }
    match serde_json::from_str::<FigraReq>(req_json) {
        Ok(req) => render_dsl(req),
        Err(err) => FigraResp::err(vec![FigraErrorInfo {
            line: 1,
            code: "E_INVALID_REQUEST".to_owned(),
            message: format!("invalid figra request: {err}"),
            hint: None,
        }]),
    }
}

pub fn render_dsl_json(req_json: &str) -> String {
    let resp = render_dsl_resp(req_json);
    serde_json::to_string(&resp).unwrap_or_else(|e| {
        format!(r#"{{"ok":false,"errors":[{{"line":1,"message":"serialize failed: {e}"}}]}}"#)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_math_expressions_with_ratex() {
        let cases = [
            (r"\frac{a+b}{c}", false),
            (r"\int_0^\pi e^{-x}\sin x\,dx", true),
            (r"\sqrt{x^2 + 1}", false),
            (r"\ce{H2O}", false),
            (r"\color{red}{x}", false),
        ];
        for (latex, display) in cases {
            let req = serde_json::json!({
                "latex": latex,
                "display_mode": display,
                "font_size": 16.0,
            })
            .to_string();
            let raw = render_math_json(&req);
            let resp: MathResp = serde_json::from_str(&raw).expect("valid JSON");
            assert!(resp.ok, "expected ok for {latex}, got {:?}", resp.error);
            assert!(resp.width > 0.0, "expected positive width for {latex}");
            assert!(
                resp.ascent + resp.descent > 0.0,
                "expected positive height for {latex}"
            );
            assert!(!resp.items.is_empty(), "expected items for {latex}");
            if latex.contains("red") {
                assert!(
                    resp.items.iter().any(|it| matches!(
                        it,
                        MathItem::Glyph { color: Some(c), .. } if c == "#ff0000"
                    )),
                    "expected explicit #ff0000 color item"
                );
            }
        }
    }

    #[test]
    fn invalid_latex_returns_error_gracefully() {
        let req = r#"{"latex":"\\frac{1}{","display_mode":false,"font_size":14}"#;
        let resp: MathResp = serde_json::from_str(&render_math_json(req)).unwrap();
        assert!(!resp.ok);
        assert!(resp.error.is_some());
    }

    #[test]
    fn renders_2d_3d_and_cjk_figra_dsl() {
        let dsl_2d = r#"
            size 540 360
            range x 0..3*pi y auto
            axes grid=true x="x" y="y"
            f(x) = e^{-x}\sin x on 0..3*pi, color=primary_curve, label="y=e^{-x}\\sin x", param=1.1
            area A1 between f and 0 on 0..pi, fill=shaded_fill, fill_opacity=0.28
        "#;
        let resp_light: serde_json::Value = serde_json::from_str(&render_dsl_json(
            &serde_json::json!({ "dsl": dsl_2d, "theme": "light" }).to_string(),
        ))
        .unwrap();
        assert_eq!(resp_light["ok"], true);
        assert!(resp_light["items"].as_array().unwrap().len() > 5);
        assert!(
            resp_light["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|it| it["kind"] == "math_label" && it["math"].is_object())
        );

        let resp_dark: serde_json::Value = serde_json::from_str(&render_dsl_json(
            &serde_json::json!({ "dsl": dsl_2d, "theme": "dark" }).to_string(),
        ))
        .unwrap();
        assert_eq!(resp_dark["ok"], true);
        assert_ne!(resp_light["background"], resp_dark["background"]);

        let dsl_3d = r#"
            size 480 340
            camera auto yaw=-52 pitch=25 proj=persp(10) axes=true
            surface3d par: z = x^2 + y^2 on -1.2..1.2, grid=8x8, color=primary_curve
            point P = (0, 0), label="极大值点"
        "#;
        let resp_3d: serde_json::Value = serde_json::from_str(&render_dsl_json(
            &serde_json::json!({ "dsl": dsl_3d, "theme": "light" }).to_string(),
        ))
        .unwrap();
        assert_eq!(resp_3d["ok"], true);
        assert_eq!(resp_3d["meta"]["has_3d"], true);
    }

    #[test]
    fn invalid_dsl_returns_line_errors() {
        let req = serde_json::json!({
            "dsl": "size 400 300\nsegment s = A -- B",
            "theme": "light"
        })
        .to_string();
        let resp: serde_json::Value = serde_json::from_str(&render_dsl_json(&req)).unwrap();
        assert_eq!(resp["ok"], false);
        let errs = resp["errors"].as_array().unwrap();
        assert!(!errs.is_empty());
        assert_eq!(errs[0]["line"], 2);
        assert!(errs[0]["code"].as_str().is_some_and(|c| !c.is_empty()));
    }

    #[test]
    fn preserves_dsl_theme_when_request_omits_override_and_rejects_oversized() {
        let dark_req = serde_json::json!({
            "dsl": "theme dark\nsize 400 300\nf(x) = x^2"
        })
        .to_string();
        let dark_resp: serde_json::Value =
            serde_json::from_str(&render_dsl_json(&dark_req)).unwrap();
        assert_eq!(dark_resp["ok"], true);
        assert_eq!(dark_resp["background"], "#18181b");

        let huge_latex = "x".repeat(MAX_MATH_LATEX_BYTES + 1);
        let math_resp = render_math(&huge_latex, false, 14.0);
        assert!(!math_resp.ok);
        assert!(math_resp.error.unwrap().contains("exceeds limit"));

        let huge_req = " ".repeat(MAX_ABI_REQUEST_BYTES + 1);
        let dsl_err: serde_json::Value = serde_json::from_str(&render_dsl_json(&huge_req)).unwrap();
        assert_eq!(dsl_err["ok"], false);
        assert_eq!(dsl_err["errors"][0]["code"], "E_RESOURCE_LIMIT");
    }

    #[test]
    fn session_lifecycle_2d_param_point_step_and_reset() {
        let dsl = r#"
            size 520 360
            range x -4..4 y -3..3
            axes grid=true x="x" y="y"
            param k = 1.0 in 0.5..3.0 step 0.5
            f(x) = k * x^2, color=primary_curve
            point P = (1, 1), interactive, color=accent
            step 1 "Base" focus=f
            step 2 "Point" focus=P
        "#;
        let create_raw =
            session_create_json(&serde_json::json!({ "dsl": dsl, "theme": "light" }).to_string());
        let created: serde_json::Value = serde_json::from_str(&create_raw).unwrap();
        assert_eq!(created["ok"], true);
        let handle = created["handle"].as_u64().unwrap() as u32;
        assert!(handle > 0);
        assert_eq!(created["state"]["has_3d"], false);
        assert_eq!(created["state"]["has_interactive_points"], true);
        assert_eq!(created["state"]["can_reset"], false);
        assert_eq!(created["state"]["max_step"], 2);
        assert_eq!(created["state"]["params"][0]["id"], "k");

        // Hit test at point P pixel coordinates
        let pt_item = created["render"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|it| it["kind"] == "point_marker")
            .unwrap();
        let px = pt_item["x"].as_f64().unwrap();
        let py = pt_item["y"].as_f64().unwrap();
        let hit_raw = session_action_json(
            &serde_json::json!({
                "handle": handle,
                "action": { "type": "hit_test", "x": px, "y": py, "radius_px": 14.0 }
            })
            .to_string(),
        );
        let hit_resp: serde_json::Value = serde_json::from_str(&hit_raw).unwrap();
        assert_eq!(hit_resp["ok"], true);
        assert_eq!(hit_resp["hit"]["node_id"], "P");
        assert_eq!(hit_resp["hit"]["interactive"], true);

        // Drag point P, change param, step, pan, zoom, set_theme
        for action in [
            serde_json::json!({ "type": "drag_point", "id": "P", "x": px + 30.0, "y": py - 20.0 }),
            serde_json::json!({ "type": "set_param", "id": "k", "value": 2.0 }),
            serde_json::json!({ "type": "set_step", "step": 1 }),
            serde_json::json!({ "type": "pan", "dx_px": 25.0, "dy_px": -15.0 }),
            serde_json::json!({ "type": "zoom", "factor": 1.25, "anchor_x": 260.0, "anchor_y": 180.0 }),
            serde_json::json!({ "type": "set_theme", "theme": "dark" }),
        ] {
            let res: serde_json::Value = serde_json::from_str(&session_action_json(
                &serde_json::json!({ "handle": handle, "action": action }).to_string(),
            ))
            .unwrap();
            assert_eq!(res["ok"], true, "action failed: {res}");
            assert_eq!(res["state"]["can_reset"], true);
        }

        // Reset clears dirty flag and restores param k to 1.0
        let reset_raw = session_action_json(
            &serde_json::json!({ "handle": handle, "action": { "type": "reset" } }).to_string(),
        );
        let reset_resp: serde_json::Value = serde_json::from_str(&reset_raw).unwrap();
        assert_eq!(reset_resp["ok"], true);
        assert_eq!(reset_resp["state"]["can_reset"], false);
        assert_eq!(reset_resp["state"]["params"][0]["value"], 1.0);
        assert!(reset_resp["state"]["active_step"].is_null());

        assert!(session_destroy(handle));
        assert!(!session_destroy(handle));

        let invalid: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({ "handle": handle, "action": { "type": "render" } }).to_string(),
        ))
        .unwrap();
        assert_eq!(invalid["ok"], false);
        assert_eq!(invalid["errors"][0]["code"], "E_INVALID_HANDLE");
    }

    #[test]
    fn session_3d_orbit_zoom_and_limit() {
        let dsl = r#"
            size 480 340
            camera auto yaw=-52 pitch=25 proj=persp(10) axes=true
            surface3d par: z = x^2 + y^2 on -1.2..1.2, grid=6x6, color=primary_curve
        "#;
        let create_raw =
            session_create_json(&serde_json::json!({ "dsl": dsl, "theme": "light" }).to_string());
        let created: serde_json::Value = serde_json::from_str(&create_raw).unwrap();
        assert_eq!(created["ok"], true);
        let handle = created["handle"].as_u64().unwrap() as u32;
        assert_eq!(created["state"]["has_3d"], true);

        let orbit: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({
                "handle": handle,
                "action": { "type": "orbit", "dx_px": 24.0, "dy_px": 12.0 }
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(orbit["ok"], true);
        assert_eq!(orbit["state"]["can_reset"], true);

        let zoom: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({
                "handle": handle,
                "action": { "type": "zoom", "factor": 1.2, "anchor_x": 240.0, "anchor_y": 170.0 }
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(zoom["ok"], true);

        let reset: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({ "handle": handle, "action": { "type": "reset" } }).to_string(),
        ))
        .unwrap();
        assert_eq!(reset["ok"], true);
        assert_eq!(reset["state"]["can_reset"], false);

        assert!(session_destroy(handle));
    }

    #[test]
    fn preserves_explicit_black_vs_inherited_math_color() {
        let resp = render_math(r"x + \textcolor{black}{y}", false, 16.0);
        assert!(resp.ok, "unexpected error: {:?}", resp.error);
        let glyphs: Vec<(String, Option<String>)> = resp
            .items
            .into_iter()
            .filter_map(|it| match it {
                MathItem::Glyph { text, color, .. } => Some((text, color)),
                _ => None,
            })
            .collect();
        assert!(
            glyphs.iter().any(|(t, c)| t == "x" && c.is_none()),
            "expected inherited default color for x, got {glyphs:?}"
        );
        assert!(
            glyphs
                .iter()
                .any(|(t, c)| t == "y" && c.as_deref() == Some("#000000")),
            "expected explicit #000000 for \\textcolor{{black}}{{y}}, got {glyphs:?}"
        );
    }

    #[test]
    fn session_3d_autofit_zoom_in_does_not_shrink_and_log_pan_rejects_underflow() {
        let dsl_3d = r#"
            size 480 340
            camera auto zoom=8 axes=false
            point3d P = (0.1, 0.2, 0.3)
            point3d Q = (0.2, 0.2, 0.3)
        "#;
        let created: serde_json::Value = serde_json::from_str(&session_create_json(
            &serde_json::json!({ "dsl": dsl_3d }).to_string(),
        ))
        .unwrap();
        assert_eq!(created["ok"], true, "3d create failed: {created}");
        let h3 = created["handle"].as_u64().unwrap() as u32;
        let pts_before: Vec<(f64, f64)> = created["render"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["kind"] == "point_marker")
            .map(|i| (i["x"].as_f64().unwrap(), i["y"].as_f64().unwrap()))
            .collect();
        let zoom: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({
                "handle": h3,
                "action": { "type": "zoom", "factor": 1.1, "anchor_x": 240.0, "anchor_y": 170.0 }
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(zoom["ok"], true);
        let pts_after: Vec<(f64, f64)> = zoom["render"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["kind"] == "point_marker")
            .map(|i| (i["x"].as_f64().unwrap(), i["y"].as_f64().unwrap()))
            .collect();
        let dist = |pts: &[(f64, f64)]| {
            let dx = pts[1].0 - pts[0].0;
            let dy = pts[1].1 - pts[0].1;
            (dx * dx + dy * dy).sqrt()
        };
        assert!(
            dist(&pts_after) >= dist(&pts_before) - 1e-6,
            "3d zoom-in shrank scene: before={} after={}",
            dist(&pts_before),
            dist(&pts_after)
        );
        assert!(session_destroy(h3));

        // Log-axis extreme pan underflow must be rejected cleanly without corrupting session.
        let dsl_log = r#"
            size 400 300
            range x 1..100 y 0..10
            axes semilogx
            f(x) = ln(x) on 1..100
        "#;
        let log_created: serde_json::Value = serde_json::from_str(&session_create_json(
            &serde_json::json!({ "dsl": dsl_log }).to_string(),
        ))
        .unwrap();
        assert_eq!(log_created["ok"], true, "log create failed: {log_created}");
        let h_log = log_created["handle"].as_u64().unwrap() as u32;
        let bad_pan: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({
                "handle": h_log,
                "action": { "type": "pan", "dx_px": 1_000_000.0, "dy_px": 0.0 }
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(bad_pan["ok"], false);
        let still_ok: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({ "handle": h_log, "action": { "type": "render" } }).to_string(),
        ))
        .unwrap();
        assert_eq!(still_ok["ok"], true);
        assert!(session_destroy(h_log));
    }

    #[test]
    fn session_store_enforces_max_capacity() {
        let compiled = compile_figra_scene(&FigraReq {
            dsl: "size 200 200\nf(x) = x".to_owned(),
            theme: None,
            palette: None,
            dedupe_math: false,
        })
        .unwrap();
        let mut store = SessionStore::default();
        let mut handles = Vec::with_capacity(MAX_ABI_SESSIONS);
        for _ in 0..MAX_ABI_SESSIONS {
            let entry = SessionEntry::from_compiled(compiled.clone(), None, false);
            handles.push(store.insert(entry).expect("slot within MAX_ABI_SESSIONS"));
        }
        let overflow_entry = SessionEntry::from_compiled(compiled, None, false);
        assert!(store.insert(overflow_entry).is_err());
        for h in handles {
            assert!(store.entries.remove(&h).is_some());
        }
    }

    #[test]
    fn ratex_em_cache_preserves_exact_output_across_font_sizes_and_modes() {
        let cases = [
            (r"\frac{a_{1}}{b_{2}} + \sqrt{x}", false, 14.0),
            (r"\frac{a_{1}}{b_{2}} + \sqrt{x}", false, 22.5),
            (r"\sum_{k=1}^{n} k^2", true, 18.0),
            (r"x + \textcolor{black}{y}", false, 16.0),
            (r"\text{中文}", false, 14.0),
            (r"\frac{1}{", false, 14.0),
        ];
        for (latex, display_mode, font_size) in cases {
            let fs = normalize_math_font_size(font_size);
            let expected = match compute_em_math_layout(latex.trim(), display_mode) {
                Ok(layout) => layout.to_math_resp(fs),
                Err(err) => MathResp::err(err),
            };
            let actual_first = render_math(latex, display_mode, font_size);
            let actual_second = render_math(latex, display_mode, font_size);
            assert_eq!(
                serde_json::to_string(&actual_first).unwrap(),
                serde_json::to_string(&expected).unwrap(),
                "first render mismatch for {latex}"
            );
            assert_eq!(
                serde_json::to_string(&actual_second).unwrap(),
                serde_json::to_string(&expected).unwrap(),
                "cached render mismatch for {latex}"
            );
        }
    }

    #[test]
    fn ratex_em_cache_layouts_each_unique_formula_once_across_session_actions() {
        let dsl = r#"
            size 420 300
            range x -4..4 y -4..4
            axes off
            point A = (-2, 1), label="u_{9911}+\alpha"
            point B = (0, 2), label="v_{9912}+\beta"
            point C = (2, -1), label="w_{9913}+\gamma"
        "#;
        reset_ratex_layout_count();
        let created: serde_json::Value = serde_json::from_str(&session_create_json(
            &serde_json::json!({ "dsl": dsl }).to_string(),
        ))
        .unwrap();
        assert_eq!(created["ok"], true, "create failed: {created}");
        assert_eq!(
            ratex_layout_count(),
            3,
            "expected each unique formula to lay out once on initial render"
        );
        let handle = created["handle"].as_u64().unwrap() as u32;

        reset_ratex_layout_count();
        for action in [
            serde_json::json!({ "type": "pan", "dx_px": 24.0, "dy_px": -12.0 }),
            serde_json::json!({ "type": "zoom", "factor": 1.2, "anchor_x": 210.0, "anchor_y": 150.0 }),
            serde_json::json!({ "type": "set_theme", "theme": "dark" }),
        ] {
            let resp: serde_json::Value = serde_json::from_str(&session_action_json(
                &serde_json::json!({ "handle": handle, "action": action }).to_string(),
            ))
            .unwrap();
            assert_eq!(resp["ok"], true, "action failed: {resp}");
        }
        assert_eq!(
            ratex_layout_count(),
            0,
            "expected zero RaTeX layouts on repeated Pan/Zoom/SetTheme"
        );
        assert!(session_destroy(handle));
    }

    #[test]
    fn ratex_em_cache_enforces_entry_cap() {
        for i in 0..(MAX_RATEX_CACHE_ENTRIES + 64) {
            let latex = format!("c_{{{i}}}");
            let resp = render_math(&latex, false, 14.0);
            assert!(resp.ok, "unexpected error for {latex}: {:?}", resp.error);
        }
        assert!(
            ratex_cache_len() <= MAX_RATEX_CACHE_ENTRIES,
            "cache exceeded cap: {} > {}",
            ratex_cache_len(),
            MAX_RATEX_CACHE_ENTRIES
        );
    }

    #[test]
    fn math_table_deduplication_deduplicates_repeated_labels_in_dsl_and_sessions() {
        let dsl = r#"
            size 520 340
            range x -4..4 y -3..3
            axes off
            point A = (-3, 1), label="\frac{\pi}{2} + \alpha"
            point B = (-1, 1), label="\frac{\pi}{2} + \alpha"
            point C = (1, 1), label="\frac{\pi}{2} + \alpha"
            point D = (3, 1), label="\frac{\pi}{2} + \alpha"
            point E = (0, -1), label="\sqrt{x^2 + 1}"
        "#;

        let inline_raw = render_dsl_json(&serde_json::json!({ "dsl": dsl }).to_string());
        let dedup_raw =
            render_dsl_json(&serde_json::json!({ "dsl": dsl, "dedupe_math": true }).to_string());
        assert!(
            dedup_raw.len() < inline_raw.len(),
            "expected deduped JSON ({}) to be smaller than inline JSON ({})",
            dedup_raw.len(),
            inline_raw.len()
        );

        let inline_v: serde_json::Value = serde_json::from_str(&inline_raw).unwrap();
        let dedup_v: serde_json::Value = serde_json::from_str(&dedup_raw).unwrap();
        assert!(inline_v.get("math_table").is_none());
        let table = dedup_v["math_table"].as_array().unwrap();
        assert_eq!(table.len(), 2, "expected 2 unique math layouts in table");

        let inline_labels: Vec<&serde_json::Value> = inline_v["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|it| it["kind"] == "math_label")
            .collect();
        let dedup_labels: Vec<&serde_json::Value> = dedup_v["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|it| it["kind"] == "math_label")
            .collect();
        assert_eq!(inline_labels.len(), 5);
        assert_eq!(dedup_labels.len(), 5);
        for (inl, ded) in inline_labels.iter().zip(dedup_labels.iter()) {
            assert!(inl["math"].is_object());
            assert!(inl.get("math_ref").is_none());
            assert!(ded.get("math").is_none());
            let idx = ded["math_ref"].as_u64().unwrap() as usize;
            assert_eq!(table[idx], inl["math"]);
        }

        // Interactive session preserves dedupe_math across actions
        let created: serde_json::Value = serde_json::from_str(&session_create_json(
            &serde_json::json!({ "dsl": dsl, "dedupe_math": true }).to_string(),
        ))
        .unwrap();
        assert_eq!(created["ok"], true);
        assert_eq!(created["render"]["math_table"].as_array().unwrap().len(), 2);
        let handle = created["handle"].as_u64().unwrap() as u32;
        let panned: serde_json::Value = serde_json::from_str(&session_action_json(
            &serde_json::json!({
                "handle": handle,
                "action": { "type": "pan", "dx_px": 10.0, "dy_px": 0.0 }
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(panned["ok"], true);
        assert_eq!(panned["render"]["math_table"].as_array().unwrap().len(), 2);
        assert!(session_destroy(handle));
    }

    #[test]
    fn abi_path_command_reexports_core_type_and_preserves_wire_tags() {
        assert_eq!(
            std::any::TypeId::of::<AbiPathCommand>(),
            std::any::TypeId::of::<figra_core::PathCommand>()
        );

        let cases: [(AbiPathCommand, serde_json::Value); 5] = [
            (
                figra_core::PathCommand::MoveTo { x: 1.5, y: -2.25 },
                serde_json::json!({ "op": "move_to", "x": 1.5, "y": -2.25 }),
            ),
            (
                figra_core::PathCommand::LineTo { x: 3.0, y: 4.5 },
                serde_json::json!({ "op": "line_to", "x": 3.0, "y": 4.5 }),
            ),
            (
                figra_core::PathCommand::QuadTo {
                    cx: 5.0,
                    cy: 6.0,
                    x: 7.0,
                    y: 8.0,
                },
                serde_json::json!({ "op": "quad_to", "cx": 5.0, "cy": 6.0, "x": 7.0, "y": 8.0 }),
            ),
            (
                figra_core::PathCommand::CubicTo {
                    c1x: 1.0,
                    c1y: 2.0,
                    c2x: 3.0,
                    c2y: 4.0,
                    x: 5.0,
                    y: 6.0,
                },
                serde_json::json!({
                    "op": "cubic_to",
                    "c1x": 1.0,
                    "c1y": 2.0,
                    "c2x": 3.0,
                    "c2y": 4.0,
                    "x": 5.0,
                    "y": 6.0
                }),
            ),
            (
                figra_core::PathCommand::Close,
                serde_json::json!({ "op": "close" }),
            ),
        ];

        for (cmd, expected_json) in cases {
            let serialized = serde_json::to_value(&cmd).unwrap();
            assert_eq!(serialized, expected_json);
            let round_tripped: AbiPathCommand = serde_json::from_value(serialized).unwrap();
            assert_eq!(round_tripped, cmd);
        }
    }
}
