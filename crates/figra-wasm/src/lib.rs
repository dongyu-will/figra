use figra_core::{
    CompiledScene, DisplayList, LabelMeasurer, LabelMetrics, LabelRequest, MapLabelMeasurer,
    QualityReport, SceneSession,
};
use figra_dsl::DslCompileReport;
use figra_scene::{NodeId, Scene, ScreenPoint, ThemeMode, Viewport, WorldPoint};
use figra_svg::{
    LabelVisibility, StoryboardFrame, StoryboardOptions, SvgLabelMode, SvgOptions,
    latex::latex_to_unicode, render_display_list_svg_with_label_overrides,
    render_storyboard_svg_with_label_overrides,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Deserialize)]
pub struct MeasuredLabelInput {
    pub latex: String,
    pub font_size: f64,
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
}

#[derive(Debug, Deserialize)]
pub struct RenderSceneReq {
    pub scene: Scene,
    #[serde(default)]
    pub viewport: Option<Viewport>,
    #[serde(default)]
    pub theme: Option<ThemeMode>,
    #[serde(default)]
    pub metrics: Option<Vec<MeasuredLabelInput>>,
}

#[derive(Debug, Deserialize)]
pub struct SetParamReq {
    pub id: String,
    pub value: f64,
}

#[derive(Debug, Deserialize)]
pub struct SetFreePointReq {
    pub id: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Deserialize)]
pub struct SetCamera3dReq {
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub zoom: f64,
}

#[derive(Debug, Deserialize)]
pub struct SetNodeVisibleReq {
    pub id: String,
    pub visible: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetHighlightedNodesReq {
    pub ids: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct SetActiveStepReq {
    pub step: Option<u32>,
    #[serde(default = "default_true")]
    pub auto_highlight: bool,
}

#[derive(Debug, Deserialize)]
pub struct AuditDslReq {
    pub dsl: String,
    #[serde(default)]
    pub theme: Option<ThemeMode>,
    #[serde(default)]
    pub metrics: Option<Vec<MeasuredLabelInput>>,
    #[serde(default)]
    pub skip_render: bool,
}

#[derive(Debug, Deserialize)]
pub struct AuditSceneReq<'a> {
    #[serde(borrow)]
    pub scene: &'a serde_json::value::RawValue,
    #[serde(default)]
    pub theme: Option<ThemeMode>,
    #[serde(default)]
    pub metrics: Option<Vec<MeasuredLabelInput>>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelVisibilityReq {
    All,
    Axes,
    None,
}

impl From<LabelVisibilityReq> for LabelVisibility {
    fn from(v: LabelVisibilityReq) -> Self {
        match v {
            LabelVisibilityReq::All => LabelVisibility::All,
            LabelVisibilityReq::Axes => LabelVisibility::Axes,
            LabelVisibilityReq::None => LabelVisibility::None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RenderDisplayListSvgReq {
    pub display_list: DisplayList,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default = "default_true")]
    pub background: bool,
    #[serde(default)]
    pub labels: Option<LabelVisibilityReq>,
    #[serde(default)]
    pub raw_latex: bool,
    #[serde(default)]
    pub id_prefix: Option<String>,
    #[serde(default)]
    pub label_overrides: Option<HashMap<usize, String>>,
}

#[derive(Debug, Deserialize)]
pub struct SessionExportSvgReq {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default = "default_true")]
    pub background: bool,
    #[serde(default)]
    pub labels: Option<LabelVisibilityReq>,
    #[serde(default)]
    pub raw_latex: bool,
    #[serde(default)]
    pub id_prefix: Option<String>,
    #[serde(default)]
    pub label_overrides: Option<HashMap<usize, String>>,
}

#[derive(Debug, Deserialize)]
pub struct StoryboardFrameReq {
    pub step: u32,
    #[serde(default)]
    pub title: Option<String>,
    pub display_list: DisplayList,
    #[serde(default)]
    pub label_overrides: Option<HashMap<usize, String>>,
}

#[derive(Debug, Deserialize)]
pub struct StoryboardSessionFrameReq {
    pub step: u32,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub label_overrides: Option<HashMap<usize, String>>,
}

#[derive(Debug, Deserialize)]
pub struct RenderStoryboardInitReq {
    #[serde(default)]
    pub columns: Option<usize>,
    #[serde(default)]
    pub gap_px: Option<f64>,
    #[serde(default)]
    pub outer_padding_px: Option<f64>,
    #[serde(default)]
    pub header_height_px: Option<f64>,
    #[serde(default)]
    pub panel_radius_px: Option<f64>,
    #[serde(default = "default_true")]
    pub show_step_badges: bool,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default = "default_true")]
    pub background: bool,
    #[serde(default)]
    pub labels: Option<LabelVisibilityReq>,
    #[serde(default)]
    pub raw_latex: bool,
    #[serde(default)]
    pub id_prefix: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RenderStoryboardSvgReq {
    pub frames: Vec<StoryboardFrameReq>,
    #[serde(flatten)]
    pub init: RenderStoryboardInitReq,
}

#[derive(Debug, Serialize)]
pub struct AuditSceneResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_list: Option<DisplayList>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<QualityReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AuditDslResult {
    pub compile: DslCompileReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_list: Option<DisplayList>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<QualityReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SessionCreated {
    pub handle: u32,
    pub labels: Vec<LabelRequest>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum Envelope<T> {
    Ok { ok: T },
    Err { error: String },
}

struct SessionEntry {
    session: SceneSession,
    measurer: MapLabelMeasurer,
    last_display_list: Option<DisplayList>,
}

#[derive(Default)]
struct SessionStore {
    next_handle: u32,
    entries: HashMap<u32, SessionEntry>,
}

const MAX_WASM_INPUT_BYTES: usize = 512 * 1024;
const MAX_WASM_SVG_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_ACTIVE_SESSIONS: usize = 128;
const MAX_ACTIVE_STORYBOARDS: usize = 16;
const MAX_STORYBOARD_FRAMES: usize = 128;
const MAX_METRICS_ENTRIES: usize = 512;

fn check_input_bytes(s: &str) -> Result<(), String> {
    check_input_bytes_limit(s, MAX_WASM_INPUT_BYTES)
}

fn check_input_bytes_limit(s: &str, max_bytes: usize) -> Result<(), String> {
    if s.len() > max_bytes {
        return Err(format!(
            "input payload {} bytes exceeds limit ({max_bytes})",
            s.len()
        ));
    }
    Ok(())
}

fn allocate_handle<T>(
    entries: &mut HashMap<u32, T>,
    next_handle: &mut u32,
    entry: T,
    max_active: usize,
    limit_err: String,
) -> Result<u32, String> {
    if entries.len() >= max_active {
        return Err(limit_err);
    }
    *next_handle = next_handle.wrapping_add(1).max(1);
    while entries.contains_key(next_handle) {
        *next_handle = next_handle.wrapping_add(1).max(1);
    }
    let handle = *next_handle;
    entries.insert(handle, entry);
    Ok(handle)
}

impl SessionStore {
    fn insert(&mut self, entry: SessionEntry) -> Result<u32, String> {
        allocate_handle(
            &mut self.entries,
            &mut self.next_handle,
            entry,
            MAX_ACTIVE_SESSIONS,
            format!(
                "active session count exceeds limit ({MAX_ACTIVE_SESSIONS}); destroy unused sessions first"
            ),
        )
    }
}

struct StoryboardBuilderEntry {
    options: StoryboardOptions,
    frames: Vec<StoryboardFrame>,
    label_overrides: Vec<HashMap<usize, String>>,
    has_any_overrides: bool,
}

#[derive(Default)]
struct StoryboardStore {
    next_handle: u32,
    entries: HashMap<u32, StoryboardBuilderEntry>,
}

impl StoryboardStore {
    fn insert(&mut self, entry: StoryboardBuilderEntry) -> Result<u32, String> {
        allocate_handle(
            &mut self.entries,
            &mut self.next_handle,
            entry,
            MAX_ACTIVE_STORYBOARDS,
            format!(
                "active storyboard count exceeds limit ({MAX_ACTIVE_STORYBOARDS}); destroy unused storyboards first"
            ),
        )
    }
}

static SESSIONS: OnceLock<Mutex<SessionStore>> = OnceLock::new();
static STORYBOARDS: OnceLock<Mutex<StoryboardStore>> = OnceLock::new();

fn session_store() -> &'static Mutex<SessionStore> {
    SESSIONS.get_or_init(|| Mutex::new(SessionStore::default()))
}

fn storyboard_store() -> &'static Mutex<StoryboardStore> {
    STORYBOARDS.get_or_init(|| Mutex::new(StoryboardStore::default()))
}

fn serialize_ok<T: Serialize>(ok: T) -> String {
    serde_json::to_string(&Envelope::Ok { ok }).unwrap_or_else(|e| serialize_err(e.to_string()))
}

fn serialize_err(msg: String) -> String {
    serde_json::to_string(&Envelope::<()>::Err { error: msg })
        .unwrap_or_else(|_| r#"{"error":"serialization failure"}"#.to_owned())
}

fn serialize_result<T: Serialize>(res: Result<T, String>) -> String {
    match res {
        Ok(ok) => serialize_ok(ok),
        Err(err) => serialize_err(err),
    }
}

/// Reusable linear-memory scratch buffer for WASM JSON responses.
///
/// Single-active-result lifetime: each packed `(ptr << 32) | len` returned by a
/// `figra_*` export points directly into this buffer and remains valid until the
/// next `figra_*` call that writes a packed result. `figra_free_result` is a safe
/// no-op retained for ABI compatibility.
#[derive(Default)]
struct ScratchBuffer(Vec<u8>);

impl ScratchBuffer {
    fn write_envelope_ok<T: Serialize>(&mut self, ok: &T) -> u64 {
        self.0.clear();
        if let Err(e) = serde_json::to_writer(&mut self.0, &Envelope::Ok { ok }) {
            return self.write_envelope_err(&e.to_string());
        }
        self.pack_current()
    }

    fn write_envelope_err(&mut self, msg: &str) -> u64 {
        self.0.clear();
        if serde_json::to_writer(
            &mut self.0,
            &Envelope::<()>::Err {
                error: msg.to_owned(),
            },
        )
        .is_err()
        {
            self.0.clear();
            self.0
                .extend_from_slice(br#"{"error":"serialization failure"}"#);
        }
        self.pack_current()
    }

    fn pack_current(&self) -> u64 {
        let len = self.0.len() as u32;
        let ptr = if len == 0 {
            0
        } else {
            self.0.as_ptr() as usize as u32
        };
        ((ptr as u64) << 32) | (len as u64)
    }
}

static SCRATCH_BUF: OnceLock<Mutex<ScratchBuffer>> = OnceLock::new();

fn scratch_buf() -> &'static Mutex<ScratchBuffer> {
    SCRATCH_BUF.get_or_init(|| Mutex::new(ScratchBuffer::default()))
}

fn pack_ok<T: Serialize>(ok: &T) -> u64 {
    let mut buf = scratch_buf()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    buf.write_envelope_ok(ok)
}

fn pack_err(msg: &str) -> u64 {
    let mut buf = scratch_buf()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    buf.write_envelope_err(msg)
}

fn pack_result<T: Serialize>(res: Result<T, String>) -> u64 {
    match res {
        Ok(ok) => pack_ok(&ok),
        Err(err) => pack_err(&err),
    }
}

fn merge_metrics(measurer: &mut MapLabelMeasurer, items: Vec<MeasuredLabelInput>) {
    for m in items {
        measurer.insert(
            m.latex,
            m.font_size,
            LabelMetrics {
                width: m.width,
                ascent: m.ascent,
                descent: m.descent,
            },
        );
    }
}

fn session_create_inner(req_json: &str) -> Result<SessionCreated, String> {
    check_input_bytes(req_json)?;
    let req: RenderSceneReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if let Some(vp) = &req.viewport {
        figra_scene::validate_viewport(vp).map_err(|e| e.to_string())?;
    }
    if let Some(items) = &req.metrics
        && items.len() > MAX_METRICS_ENTRIES
    {
        return Err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let compiled = CompiledScene::compile(req.scene).map_err(|e| e.to_string())?;

    let mut session = SceneSession::new(compiled);
    if let Some(vp) = req.viewport {
        session.set_viewport(vp);
    }
    if let Some(theme) = req.theme {
        session.set_theme(theme);
    }

    let labels = session.extract_labels().map_err(|e| e.to_string())?;

    let mut measurer = MapLabelMeasurer::new();
    if let Some(items) = req.metrics {
        merge_metrics(&mut measurer, items);
    }

    let mut store = session_store().lock().unwrap();
    let handle = store.insert(SessionEntry {
        session,
        measurer,
        last_display_list: None,
    })?;
    Ok(SessionCreated { handle, labels })
}

pub fn session_create_json(req_json: &str) -> String {
    serialize_result(session_create_inner(req_json))
}

fn session_set_metrics_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    check_input_bytes(req_json)?;
    let items: Vec<MeasuredLabelInput> =
        serde_json::from_str(req_json).map_err(|e| format!("invalid metrics JSON: {e}"))?;
    if items.len() > MAX_METRICS_ENTRIES {
        return Err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    merge_metrics(&mut entry.measurer, items);
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_set_metrics_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_metrics_inner(handle, req_json))
}

fn session_set_viewport_inner(handle: u32, req_json: &str) -> Result<Vec<LabelRequest>, String> {
    check_input_bytes(req_json)?;
    let vp: Viewport =
        serde_json::from_str(req_json).map_err(|e| format!("invalid viewport JSON: {e}"))?;
    figra_scene::validate_viewport(&vp).map_err(|e| e.to_string())?;
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    entry.session.set_viewport(vp);
    entry.last_display_list = None;
    entry.session.extract_labels().map_err(|e| e.to_string())
}

pub fn session_set_viewport_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_viewport_inner(handle, req_json))
}

pub fn session_set_theme(handle: u32, theme_code: u32) -> u32 {
    let theme = if theme_code == 1 {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return 0;
    };
    entry.session.set_theme(theme);
    entry.last_display_list = None;
    1
}

pub fn session_set_param_raw(handle: u32, id: &str, value: f64) -> u32 {
    if id.is_empty() || !value.is_finite() {
        return 0;
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return 0;
    };
    match entry.session.set_param(&NodeId(id.to_owned()), value) {
        Ok(()) => {
            entry.last_display_list = None;
            1
        }
        Err(_) => 0,
    }
}

pub fn session_set_free_point_raw(handle: u32, id: &str, x: f64, y: f64) -> u32 {
    if id.is_empty() || !x.is_finite() || !y.is_finite() {
        return 0;
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return 0;
    };
    match entry
        .session
        .set_point_drag(&NodeId(id.to_owned()), WorldPoint::new(x, y))
    {
        Ok(()) => {
            entry.last_display_list = None;
            1
        }
        Err(_) => 0,
    }
}

pub fn session_set_camera3d_raw(handle: u32, yaw_deg: f64, pitch_deg: f64, zoom: f64) -> u32 {
    if !yaw_deg.is_finite() || !pitch_deg.is_finite() || !zoom.is_finite() || zoom <= 0.0 {
        return 0;
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return 0;
    };
    match entry.session.set_camera3d(yaw_deg, pitch_deg, zoom) {
        Ok(()) => {
            entry.last_display_list = None;
            1
        }
        Err(_) => 0,
    }
}

fn session_set_param_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    let req: SetParamReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid param JSON: {e}"))?;
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    entry
        .session
        .set_param(&NodeId(req.id), req.value)
        .map_err(|e| e.to_string())?;
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_set_param_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_param_inner(handle, req_json))
}

fn session_set_free_point_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    let req: SetFreePointReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid point JSON: {e}"))?;
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    entry
        .session
        .set_point_drag(&NodeId(req.id), WorldPoint::new(req.x, req.y))
        .map_err(|e| e.to_string())?;
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_set_free_point_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_free_point_inner(handle, req_json))
}

fn session_set_camera3d_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    let req: SetCamera3dReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid camera3d JSON: {e}"))?;
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    entry
        .session
        .set_camera3d(req.yaw_deg, req.pitch_deg, req.zoom)
        .map_err(|e| e.to_string())?;
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_set_camera3d_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_camera3d_inner(handle, req_json))
}

fn session_set_node_visible_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    check_input_bytes(req_json)?;
    let req: SetNodeVisibleReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid visibility JSON: {e}"))?;
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    entry
        .session
        .set_node_visible(&NodeId(req.id), req.visible)
        .map_err(|e| e.to_string())?;
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_set_node_visible_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_node_visible_inner(handle, req_json))
}

fn session_reset_visibility_inner(handle: u32) -> Result<bool, String> {
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    entry.session.reset_visibility();
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_reset_visibility_json(handle: u32) -> String {
    serialize_result(session_reset_visibility_inner(handle))
}

fn session_set_highlighted_nodes_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    check_input_bytes(req_json)?;
    let req: SetHighlightedNodesReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid highlight JSON: {e}"))?;
    if req.ids.len() > figra_scene::MAX_NODES {
        return Err(format!(
            "highlight node count {} exceeds limit ({})",
            req.ids.len(),
            figra_scene::MAX_NODES
        ));
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    let ids = req.ids.into_iter().map(NodeId).collect();
    entry
        .session
        .set_highlighted_nodes(ids)
        .map_err(|e| e.to_string())?;
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_set_highlighted_nodes_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_highlighted_nodes_inner(handle, req_json))
}

fn session_set_active_step_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    check_input_bytes(req_json)?;
    let req: SetActiveStepReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid step JSON: {e}"))?;
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    entry
        .session
        .set_active_step(req.step, req.auto_highlight)
        .map_err(|e| e.to_string())?;
    entry.last_display_list = None;
    Ok(true)
}

pub fn session_set_active_step_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_set_active_step_inner(handle, req_json))
}

fn session_get_teaching_state_inner(handle: u32) -> Result<figra_core::TeachingState, String> {
    let store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    Ok(entry.session.teaching_state())
}

pub fn session_get_teaching_state_json(handle: u32) -> String {
    serialize_result(session_get_teaching_state_inner(handle))
}

fn with_session_render<R>(
    handle: u32,
    on_ok: impl FnOnce(&DisplayList) -> R,
    on_err: impl FnOnce(String) -> R,
) -> R {
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return on_err(format!("invalid session handle {handle}"));
    };
    let measurer: &dyn LabelMeasurer = &entry.measurer;
    match entry.session.render(measurer) {
        Ok(dl) => {
            entry.last_display_list = Some(dl);
            on_ok(entry.last_display_list.as_ref().expect("just stored"))
        }
        Err(e) => on_err(e.to_string()),
    }
}

pub fn session_render_json(handle: u32) -> String {
    with_session_render(handle, |dl| serialize_ok(dl), serialize_err)
}

fn session_export_svg_inner(handle: u32, req_json: &str) -> Result<String, String> {
    check_input_bytes_limit(req_json, MAX_WASM_SVG_INPUT_BYTES)?;
    let req: SessionExportSvgReq = serde_json::from_str(req_json)
        .map_err(|e| format!("invalid session SVG export request JSON: {e}"))?;
    let options = SvgOptions {
        title: req.title,
        background: req.background,
        labels: req.labels.map(Into::into).unwrap_or(LabelVisibility::All),
        label_mode: if req.raw_latex {
            SvgLabelMode::RawLatex
        } else {
            SvgLabelMode::UnicodeText
        },
        id_prefix: req.id_prefix,
        ..Default::default()
    };
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    if entry.last_display_list.is_none() {
        let measurer: &dyn LabelMeasurer = &entry.measurer;
        let dl = entry.session.render(measurer).map_err(|e| e.to_string())?;
        entry.last_display_list = Some(dl);
    }
    let dl = entry.last_display_list.as_ref().expect("populated above");
    Ok(render_display_list_svg_with_label_overrides(
        dl,
        &options,
        req.label_overrides.as_ref(),
    ))
}

pub fn session_export_svg_json(handle: u32, req_json: &str) -> String {
    serialize_result(session_export_svg_inner(handle, req_json))
}

fn session_hit_test_filtered_inner(
    handle: u32,
    x: f64,
    y: f64,
    radius_px: f64,
    include_labels: bool,
) -> Result<Option<figra_core::HitResult>, String> {
    let store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get(&handle) else {
        return Err(format!("invalid session handle {handle}"));
    };
    Ok(entry
        .session
        .hit_test_filtered(ScreenPoint::new(x, y), radius_px, include_labels))
}

pub fn session_hit_test_json(handle: u32, x: f64, y: f64, radius_px: f64) -> String {
    session_hit_test_filtered_json(handle, x, y, radius_px, true)
}

pub fn session_hit_test_filtered_json(
    handle: u32,
    x: f64,
    y: f64,
    radius_px: f64,
    include_labels: bool,
) -> String {
    serialize_result(session_hit_test_filtered_inner(
        handle,
        x,
        y,
        radius_px,
        include_labels,
    ))
}

pub fn session_destroy(handle: u32) {
    let mut store = session_store().lock().unwrap();
    store.entries.remove(&handle);
}

fn compile_dsl_inner(dsl_source: &str) -> Result<Scene, String> {
    check_input_bytes(dsl_source)?;
    figra_dsl::compile_dsl(dsl_source).map_err(|err| err.formatted())
}

pub fn compile_dsl_json(dsl_source: &str) -> String {
    serialize_result(compile_dsl_inner(dsl_source))
}

fn run_scene_audit_returning_scene(
    scene: Scene,
    theme: Option<ThemeMode>,
    metrics: Option<Vec<MeasuredLabelInput>>,
) -> (Scene, AuditSceneResult) {
    match CompiledScene::compile_or_return(scene) {
        Ok(compiled) => {
            let mut session = SceneSession::new(compiled);
            if let Some(theme) = theme {
                session.set_theme(theme);
            }
            let mut map_measurer = MapLabelMeasurer::new();
            if let Some(items) = metrics {
                merge_metrics(&mut map_measurer, items);
            }
            let measurer: &dyn LabelMeasurer = &map_measurer;
            let result = match session.render_with_quality(measurer) {
                Ok(res) => AuditSceneResult {
                    display_list: Some(res.display_list),
                    quality: Some(res.quality),
                    runtime_error: None,
                },
                Err(e) => AuditSceneResult {
                    display_list: None,
                    quality: None,
                    runtime_error: Some(e.to_string()),
                },
            };
            (session.into_scene(), result)
        }
        Err(boxed) => {
            let (scene, e) = *boxed;
            (
                scene,
                AuditSceneResult {
                    display_list: None,
                    quality: None,
                    runtime_error: Some(e.to_string()),
                },
            )
        }
    }
}

fn run_scene_audit(
    scene: Scene,
    theme: Option<ThemeMode>,
    metrics: Option<Vec<MeasuredLabelInput>>,
) -> AuditSceneResult {
    run_scene_audit_returning_scene(scene, theme, metrics).1
}

fn audit_dsl_inner(req_json: &str) -> Result<AuditDslResult, String> {
    check_input_bytes(req_json)?;
    let req: AuditDslReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if let Some(items) = &req.metrics
        && items.len() > MAX_METRICS_ENTRIES
    {
        return Err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let mut compile = figra_dsl::compile_dsl_with_diagnostics(&req.dsl);
    let mut display_list: Option<DisplayList> = None;
    let mut quality = None;
    let mut runtime_error = None;

    if !req.skip_render
        && let Some(scene) = compile.scene.take()
    {
        let (scene, res) = run_scene_audit_returning_scene(scene, req.theme, req.metrics);
        compile.scene = Some(scene);
        display_list = res.display_list;
        quality = res.quality;
        runtime_error = res.runtime_error;
    }

    Ok(AuditDslResult {
        compile,
        display_list,
        quality,
        runtime_error,
    })
}

pub fn audit_dsl_json(req_json: &str) -> String {
    serialize_result(audit_dsl_inner(req_json))
}

fn audit_scene_inner(req_json: &str) -> Result<AuditSceneResult, String> {
    check_input_bytes(req_json)?;
    let req: AuditSceneReq<'_> =
        serde_json::from_str(req_json).map_err(|e| format!("invalid request JSON: {e}"))?;
    if let Some(items) = &req.metrics
        && items.len() > MAX_METRICS_ENTRIES
    {
        return Err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let scene: Scene = match serde_json::from_str(req.scene.get()) {
        Ok(s) => s,
        Err(e) => {
            return Ok(AuditSceneResult {
                display_list: None,
                quality: None,
                runtime_error: Some(format!("invalid scene: {e}")),
            });
        }
    };
    Ok(run_scene_audit(scene, req.theme, req.metrics))
}

pub fn audit_scene_json(req_json: &str) -> String {
    serialize_result(audit_scene_inner(req_json))
}

fn render_display_list_svg_inner(req_json: &str) -> Result<String, String> {
    check_input_bytes_limit(req_json, MAX_WASM_SVG_INPUT_BYTES)?;
    let req: RenderDisplayListSvgReq = serde_json::from_str(req_json)
        .map_err(|e| format!("invalid SVG export request JSON: {e}"))?;
    let options = SvgOptions {
        title: req.title,
        background: req.background,
        labels: req.labels.map(Into::into).unwrap_or(LabelVisibility::All),
        label_mode: if req.raw_latex {
            SvgLabelMode::RawLatex
        } else {
            SvgLabelMode::UnicodeText
        },
        id_prefix: req.id_prefix,
        ..Default::default()
    };
    Ok(render_display_list_svg_with_label_overrides(
        &req.display_list,
        &options,
        req.label_overrides.as_ref(),
    ))
}

pub fn render_display_list_svg_json(req_json: &str) -> String {
    serialize_result(render_display_list_svg_inner(req_json))
}

fn build_storyboard_options(req: RenderStoryboardInitReq) -> StoryboardOptions {
    let defaults = StoryboardOptions::default();
    StoryboardOptions {
        columns: req.columns,
        gap_px: req.gap_px.unwrap_or(defaults.gap_px),
        outer_padding_px: req.outer_padding_px.unwrap_or(defaults.outer_padding_px),
        header_height_px: req.header_height_px.unwrap_or(defaults.header_height_px),
        panel_radius_px: req.panel_radius_px.unwrap_or(defaults.panel_radius_px),
        show_step_badges: req.show_step_badges,
        svg: SvgOptions {
            title: req.title,
            background: req.background,
            labels: req.labels.map(Into::into).unwrap_or(LabelVisibility::All),
            label_mode: if req.raw_latex {
                SvgLabelMode::RawLatex
            } else {
                SvgLabelMode::UnicodeText
            },
            id_prefix: req.id_prefix,
            ..Default::default()
        },
    }
}

fn push_storyboard_frame(entry: &mut StoryboardBuilderEntry, frame: StoryboardFrameReq) {
    if let Some(map) = frame.label_overrides {
        if !map.is_empty() {
            entry.has_any_overrides = true;
        }
        entry.label_overrides.push(map);
    } else {
        entry.label_overrides.push(HashMap::new());
    }
    entry.frames.push(StoryboardFrame {
        step: frame.step,
        title: frame.title,
        display_list: frame.display_list,
    });
}

fn render_storyboard_svg_inner(req_json: &str) -> Result<String, String> {
    check_input_bytes_limit(req_json, MAX_WASM_SVG_INPUT_BYTES)?;
    let req: RenderStoryboardSvgReq = serde_json::from_str(req_json)
        .map_err(|e| format!("invalid storyboard SVG request JSON: {e}"))?;
    let mut entry = StoryboardBuilderEntry {
        options: build_storyboard_options(req.init),
        frames: Vec::with_capacity(req.frames.len()),
        label_overrides: Vec::with_capacity(req.frames.len()),
        has_any_overrides: false,
    };
    for frame in req.frames {
        push_storyboard_frame(&mut entry, frame);
    }
    Ok(render_storyboard_svg_with_label_overrides(
        &entry.frames,
        &entry.options,
        entry
            .has_any_overrides
            .then_some(entry.label_overrides.as_slice()),
    ))
}

pub fn render_storyboard_svg_json(req_json: &str) -> String {
    serialize_result(render_storyboard_svg_inner(req_json))
}

fn storyboard_create_inner(req_json: &str) -> Result<u32, String> {
    check_input_bytes(req_json)?;
    let req: RenderStoryboardInitReq =
        serde_json::from_str(req_json).map_err(|e| format!("invalid storyboard init JSON: {e}"))?;
    let entry = StoryboardBuilderEntry {
        options: build_storyboard_options(req),
        frames: Vec::new(),
        label_overrides: Vec::new(),
        has_any_overrides: false,
    };
    let mut store = storyboard_store().lock().unwrap();
    store.insert(entry)
}

pub fn storyboard_create_json(req_json: &str) -> String {
    serialize_result(storyboard_create_inner(req_json))
}

fn storyboard_push_frame_inner(handle: u32, req_json: &str) -> Result<bool, String> {
    check_input_bytes_limit(req_json, MAX_WASM_SVG_INPUT_BYTES)?;
    let frame: StoryboardFrameReq = serde_json::from_str(req_json)
        .map_err(|e| format!("invalid storyboard frame JSON: {e}"))?;
    let mut store = storyboard_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return Err(format!("invalid storyboard handle {handle}"));
    };
    if entry.frames.len() >= MAX_STORYBOARD_FRAMES {
        return Err(format!(
            "storyboard frame count exceeds limit ({MAX_STORYBOARD_FRAMES})"
        ));
    }
    push_storyboard_frame(entry, frame);
    Ok(true)
}

pub fn storyboard_push_frame_json(handle: u32, req_json: &str) -> String {
    serialize_result(storyboard_push_frame_inner(handle, req_json))
}

fn storyboard_push_session_frame_inner(
    storyboard_handle: u32,
    session_handle: u32,
    req_json: &str,
) -> Result<bool, String> {
    check_input_bytes_limit(req_json, MAX_WASM_SVG_INPUT_BYTES)?;
    let req: StoryboardSessionFrameReq = serde_json::from_str(req_json)
        .map_err(|e| format!("invalid storyboard session frame JSON: {e}"))?;
    // Clone retained DisplayList from session store before locking storyboard store
    // to keep lock acquisition strictly single-lock at a time.
    let display_list = {
        let mut sessions = session_store().lock().unwrap();
        let Some(entry) = sessions.entries.get_mut(&session_handle) else {
            return Err(format!("invalid session handle {session_handle}"));
        };
        if entry.last_display_list.is_none() {
            let measurer: &dyn LabelMeasurer = &entry.measurer;
            let dl = entry.session.render(measurer).map_err(|e| e.to_string())?;
            entry.last_display_list = Some(dl);
        }
        entry
            .last_display_list
            .as_ref()
            .expect("populated above")
            .clone()
    };
    let mut store = storyboard_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&storyboard_handle) else {
        return Err(format!("invalid storyboard handle {storyboard_handle}"));
    };
    if entry.frames.len() >= MAX_STORYBOARD_FRAMES {
        return Err(format!(
            "storyboard frame count exceeds limit ({MAX_STORYBOARD_FRAMES})"
        ));
    }
    push_storyboard_frame(
        entry,
        StoryboardFrameReq {
            step: req.step,
            title: req.title,
            display_list,
            label_overrides: req.label_overrides,
        },
    );
    Ok(true)
}

pub fn storyboard_push_session_frame_json(
    storyboard_handle: u32,
    session_handle: u32,
    req_json: &str,
) -> String {
    serialize_result(storyboard_push_session_frame_inner(
        storyboard_handle,
        session_handle,
        req_json,
    ))
}

fn storyboard_finish_inner(handle: u32) -> Result<String, String> {
    let entry = {
        let mut store = storyboard_store().lock().unwrap();
        store.entries.remove(&handle)
    };
    let Some(entry) = entry else {
        return Err(format!("invalid storyboard handle {handle}"));
    };
    Ok(render_storyboard_svg_with_label_overrides(
        &entry.frames,
        &entry.options,
        entry
            .has_any_overrides
            .then_some(entry.label_overrides.as_slice()),
    ))
}

pub fn storyboard_finish_json(handle: u32) -> String {
    serialize_result(storyboard_finish_inner(handle))
}

pub fn storyboard_destroy(handle: u32) {
    let mut store = storyboard_store().lock().unwrap();
    store.entries.remove(&handle);
}

fn latex_to_unicode_inner(latex: &str) -> Result<String, String> {
    check_input_bytes(latex)?;
    Ok(latex_to_unicode(latex))
}

pub fn latex_to_unicode_json(latex: &str) -> String {
    serialize_result(latex_to_unicode_inner(latex))
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` is a valid readable slice when `len > 0`.
unsafe fn read_utf8_arg<'a>(ptr: *const u8, len: usize) -> Result<&'a str, String> {
    // SAFETY: Forwarded from caller contract.
    unsafe { read_utf8_arg_limit(ptr, len, MAX_WASM_INPUT_BYTES) }
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` is a valid readable slice when `len > 0`.
unsafe fn read_utf8_arg_limit<'a>(
    ptr: *const u8,
    len: usize,
    max_bytes: usize,
) -> Result<&'a str, String> {
    if ptr.is_null() || len == 0 {
        return Ok("");
    }
    if len > max_bytes {
        return Err(format!(
            "input payload {len} bytes exceeds limit ({max_bytes})"
        ));
    }
    // SAFETY: Caller guarantees `[ptr, ptr + len)` is valid for reads.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(bytes).map_err(|e| format!("invalid UTF-8: {e}"))
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let boxed = vec![0u8; len].into_boxed_slice();
    Box::into_raw(boxed) as *mut u8
}

/// # Safety
/// `ptr` must have been returned by `alloc(len)` and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    // SAFETY: Caller passes the exact `(ptr, len)` allocated via `alloc`.
    unsafe {
        let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
        drop(Box::from_raw(slice_ptr));
    }
}

/// # Safety
/// `packed` must be a `(ptr << 32) | len` handle returned by a `figra_*` call.
///
/// Results live in a reusable linear-memory scratch buffer (single-active-result
/// lifetime: valid until the next `figra_*` call returning a packed result), so
/// `figra_free_result` is a safe no-op kept for ABI compatibility.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_free_result(_packed: u64) {}

macro_rules! wasm_str_export {
    ($(#[$meta:meta])* $export_name:ident => $handler:ident) => {
        $(#[$meta])*
        /// # Safety
        /// `ptr` must point to `len` valid UTF-8 bytes.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $export_name(ptr: *const u8, len: usize) -> u64 {
            // SAFETY: Forwarded from caller contract.
            match unsafe { read_utf8_arg(ptr, len) } {
                Ok(arg) => pack_result($handler(arg)),
                Err(e) => pack_err(&e),
            }
        }
    };
}

macro_rules! wasm_handle_str_export {
    ($export_name:ident => $handler:ident) => {
        /// # Safety
        /// `ptr` must point to `len` valid UTF-8 bytes.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $export_name(handle: u32, ptr: *const u8, len: usize) -> u64 {
            // SAFETY: Forwarded from caller contract.
            match unsafe { read_utf8_arg(ptr, len) } {
                Ok(arg) => pack_result($handler(handle, arg)),
                Err(e) => pack_err(&e),
            }
        }
    };
}

wasm_str_export!(figra_session_create => session_create_inner);
wasm_handle_str_export!(figra_session_set_metrics => session_set_metrics_inner);
wasm_handle_str_export!(figra_session_set_viewport => session_set_viewport_inner);
wasm_handle_str_export!(figra_session_set_param => session_set_param_inner);
wasm_handle_str_export!(figra_session_set_free_point => session_set_free_point_inner);
wasm_handle_str_export!(figra_session_set_camera3d => session_set_camera3d_inner);
wasm_handle_str_export!(figra_session_set_node_visible => session_set_node_visible_inner);
wasm_handle_str_export!(figra_session_set_highlighted_nodes => session_set_highlighted_nodes_inner);
wasm_handle_str_export!(figra_session_set_active_step => session_set_active_step_inner);

wasm_str_export!(figra_compile_dsl => compile_dsl_inner);
wasm_str_export!(figra_audit_dsl => audit_dsl_inner);
wasm_str_export!(figra_audit_scene => audit_scene_inner);
wasm_str_export!(figra_latex_to_unicode => latex_to_unicode_inner);
wasm_str_export!(figra_storyboard_create => storyboard_create_inner);

/// # Safety
/// `ptr` must point to `len` valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_session_export_svg(handle: u32, ptr: *const u8, len: usize) -> u64 {
    // SAFETY: Forwarded from caller contract.
    match unsafe { read_utf8_arg_limit(ptr, len, MAX_WASM_SVG_INPUT_BYTES) } {
        Ok(arg) => pack_result(session_export_svg_inner(handle, arg)),
        Err(e) => pack_err(&e),
    }
}

/// # Safety
/// `ptr` must point to `len` valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_storyboard_push_frame(
    handle: u32,
    ptr: *const u8,
    len: usize,
) -> u64 {
    // SAFETY: Forwarded from caller contract.
    match unsafe { read_utf8_arg_limit(ptr, len, MAX_WASM_SVG_INPUT_BYTES) } {
        Ok(arg) => pack_result(storyboard_push_frame_inner(handle, arg)),
        Err(e) => pack_err(&e),
    }
}

/// # Safety
/// `ptr` must point to `len` valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_storyboard_push_session_frame(
    storyboard_handle: u32,
    session_handle: u32,
    ptr: *const u8,
    len: usize,
) -> u64 {
    // SAFETY: Forwarded from caller contract.
    match unsafe { read_utf8_arg_limit(ptr, len, MAX_WASM_SVG_INPUT_BYTES) } {
        Ok(arg) => pack_result(storyboard_push_session_frame_inner(
            storyboard_handle,
            session_handle,
            arg,
        )),
        Err(e) => pack_err(&e),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_storyboard_finish(handle: u32) -> u64 {
    pack_result(storyboard_finish_inner(handle))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_storyboard_destroy(handle: u32) {
    storyboard_destroy(handle);
}

/// # Safety
/// `ptr` must point to `len` valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_render_display_list_svg(ptr: *const u8, len: usize) -> u64 {
    // SAFETY: Forwarded from caller contract.
    match unsafe { read_utf8_arg_limit(ptr, len, MAX_WASM_SVG_INPUT_BYTES) } {
        Ok(arg) => pack_result(render_display_list_svg_inner(arg)),
        Err(e) => pack_err(&e),
    }
}

/// # Safety
/// `ptr` must point to `len` valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_render_storyboard_svg(ptr: *const u8, len: usize) -> u64 {
    // SAFETY: Forwarded from caller contract.
    match unsafe { read_utf8_arg_limit(ptr, len, MAX_WASM_SVG_INPUT_BYTES) } {
        Ok(arg) => pack_result(render_storyboard_svg_inner(arg)),
        Err(e) => pack_err(&e),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_reset_visibility(handle: u32) -> u64 {
    pack_result(session_reset_visibility_inner(handle))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_get_teaching_state(handle: u32) -> u64 {
    pack_result(session_get_teaching_state_inner(handle))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_set_theme(handle: u32, theme_code: u32) -> u32 {
    session_set_theme(handle, theme_code)
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_set_camera3d_raw(
    handle: u32,
    yaw_deg: f64,
    pitch_deg: f64,
    zoom: f64,
) -> u32 {
    session_set_camera3d_raw(handle, yaw_deg, pitch_deg, zoom)
}

/// # Safety
/// `id_ptr` must point to `id_len` valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_session_set_param_raw(
    handle: u32,
    id_ptr: *const u8,
    id_len: usize,
    value: f64,
) -> u32 {
    // SAFETY: Forwarded from caller contract.
    match unsafe { read_utf8_arg(id_ptr, id_len) } {
        Ok(id) => session_set_param_raw(handle, id, value),
        Err(_) => 0,
    }
}

/// # Safety
/// `id_ptr` must point to `id_len` valid UTF-8 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_session_set_free_point_raw(
    handle: u32,
    id_ptr: *const u8,
    id_len: usize,
    x: f64,
    y: f64,
) -> u32 {
    // SAFETY: Forwarded from caller contract.
    match unsafe { read_utf8_arg(id_ptr, id_len) } {
        Ok(id) => session_set_free_point_raw(handle, id, x, y),
        Err(_) => 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_render(handle: u32) -> u64 {
    with_session_render(handle, pack_ok, |e| pack_err(&e))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_hit_test(handle: u32, x: f64, y: f64, radius_px: f64) -> u64 {
    pack_result(session_hit_test_filtered_inner(
        handle, x, y, radius_px, true,
    ))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_hit_test_filtered(
    handle: u32,
    x: f64,
    y: f64,
    radius_px: f64,
    include_labels: u32,
) -> u64 {
    pack_result(session_hit_test_filtered_inner(
        handle,
        x,
        y,
        radius_px,
        include_labels != 0,
    ))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_destroy(handle: u32) {
    session_destroy(handle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_session_endpoints_work_on_golden_fixtures() {
        let fixtures = [
            "01_extrema_tangent.json",
            "02_integral_area.json",
            "03_asymptote_break.json",
            "04_polar_cardioid.json",
            "05_triangle_circumcircle.json",
            "06_normal_distribution.json",
        ];
        for name in fixtures {
            let path = format!(
                "{}/../../fixtures/golden/{name}",
                env!("CARGO_MANIFEST_DIR")
            );
            let scene_json = std::fs::read_to_string(&path).unwrap();

            let req = format!(
                r#"{{"scene":{scene_json},"theme":"dark","metrics":[{{"latex":"x","font_size":14,"width":10,"ascent":10,"descent":3}}]}}"#
            );
            let created_raw = session_create_json(&req);
            let created: serde_json::Value = serde_json::from_str(&created_raw).unwrap();
            let handle = created["ok"]["handle"]
                .as_u64()
                .unwrap_or_else(|| panic!("session_create failed for {name}: {created_raw}"))
                as u32;

            let res_render = session_render_json(handle);
            assert!(
                res_render.contains(r#""ok":"#),
                "session_render failed for {name}: {res_render}"
            );
            session_destroy(handle);
        }
    }

    #[test]
    fn stateful_session_lifecycle_works() {
        let path = format!(
            "{}/../../fixtures/golden/06_normal_distribution.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let scene_json = std::fs::read_to_string(&path).unwrap();

        let created_raw = session_create_json(&format!(r#"{{"scene":{scene_json}}}"#));
        let created: serde_json::Value = serde_json::from_str(&created_raw).unwrap();
        let handle = created["ok"]["handle"].as_u64().unwrap() as u32;
        assert!(created["ok"]["labels"].as_array().unwrap().len() >= 5);

        let metrics_res = session_set_metrics_json(
            handle,
            r#"[{"latex":"\\mu","font_size":11.5,"width":12,"ascent":8,"descent":3}]"#,
        );
        assert!(metrics_res.contains(r#""ok":true"#));

        assert_eq!(session_set_theme(handle, 1), 1);
        let dl1_raw = session_render_json(handle);
        let dl1: serde_json::Value = serde_json::from_str(&dl1_raw).unwrap();
        assert_eq!(dl1["ok"]["theme"], "dark");

        let vp_raw = session_set_viewport_json(
            handle,
            r#"{"width":360,"height":220,"x_range":[-3.6,3.6],"y_range":[-0.07,0.48]}"#,
        );
        assert!(vp_raw.contains(r#""ok":"#));

        let param_raw = session_set_param_json(handle, r#"{"id":"mu","value":0.5}"#);
        assert!(param_raw.contains(r#""ok":true"#));

        let dl2_raw = session_render_json(handle);
        let dl2: serde_json::Value = serde_json::from_str(&dl2_raw).unwrap();
        assert_eq!(dl2["ok"]["width"], 360.0);

        let hit_raw = session_hit_test_json(handle, 180.0, 110.0, 40.0);
        assert!(hit_raw.contains(r#""ok":"#));

        session_destroy(handle);
        assert_eq!(session_set_theme(handle, 0), 0);
        let dead_render = session_render_json(handle);
        assert!(dead_render.contains(r#""error":"#));
    }

    #[test]
    fn wasm_compile_dsl_and_camera3d_endpoints_work() {
        let dsl = r#"
            size 520 360
            range x -2..2 y -2..2 aspect=lock
            axes off
            camera yaw=-55 pitch=24 zoom=1.0
            solid cube = box((0,0,0), (1,1,1))
        "#;
        let compiled_raw = compile_dsl_json(dsl);
        let compiled: serde_json::Value = serde_json::from_str(&compiled_raw).unwrap();
        assert!(compiled.get("ok").is_some(), "dsl failed: {compiled_raw}");

        let scene_json = serde_json::to_string(&compiled["ok"]).unwrap();
        let created_raw = session_create_json(&format!(r#"{{"scene":{scene_json}}}"#));
        let created: serde_json::Value = serde_json::from_str(&created_raw).unwrap();
        let handle = created["ok"]["handle"].as_u64().unwrap() as u32;

        let cam_res =
            session_set_camera3d_json(handle, r#"{"yaw_deg":20,"pitch_deg":30,"zoom":1.2}"#);
        assert!(cam_res.contains(r#""ok":true"#));
        let dl_raw = session_render_json(handle);
        assert!(dl_raw.contains(r#""ok":"#));
        session_destroy(handle);

        let bad_dsl = compile_dsl_json("segment s = A -- B");
        assert!(bad_dsl.contains(r#""error":"#));
    }

    #[test]
    fn wasm_audit_dsl_endpoint_works() {
        let diag_raw = audit_dsl_json(
            &serde_json::json!({
                "dsl": "point A = (0,0), color=primry_curve\nsegmnt s = A -- B"
            })
            .to_string(),
        );
        let diag: serde_json::Value = serde_json::from_str(&diag_raw).unwrap();
        assert_eq!(diag["ok"]["compile"]["ok"], false);
        assert!(diag["ok"]["compile"]["errors"].as_array().unwrap().len() >= 2);

        let good_dsl = r#"
            size 540 360
            range auto
            f(x) = x^2 on -2..2, color=primary_curve
            point P = (1, 1), label="P(1,1)"
        "#;
        let audit_dsl_raw = audit_dsl_json(&serde_json::json!({ "dsl": good_dsl }).to_string());
        let audit_dsl: serde_json::Value = serde_json::from_str(&audit_dsl_raw).unwrap();
        assert_eq!(audit_dsl["ok"]["compile"]["ok"], true);
        assert_eq!(audit_dsl["ok"]["quality"]["status"], "pass");
        assert!(
            audit_dsl["ok"]["display_list"]["items"]
                .as_array()
                .is_some()
        );
    }

    #[test]
    fn wasm_resource_limits_reject_oversized_inputs_viewports_metrics_and_sessions() {
        // 1. Oversized DSL / JSON payload
        let huge_dsl = "a".repeat(MAX_WASM_INPUT_BYTES + 16);
        let compile_err = compile_dsl_json(&huge_dsl);
        assert!(compile_err.contains(r#""error":"#));

        let audit_err = audit_dsl_json(&huge_dsl);
        assert!(audit_err.contains(r#""error":"#));

        // 2. Oversized metrics array
        let path = format!(
            "{}/../../fixtures/golden/01_extrema_tangent.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let scene_json = std::fs::read_to_string(&path).unwrap();
        let created_raw = session_create_json(&format!(r#"{{"scene":{scene_json}}}"#));
        let created: serde_json::Value = serde_json::from_str(&created_raw).unwrap();
        let handle = created["ok"]["handle"].as_u64().unwrap() as u32;

        let too_many_metrics = serde_json::json!(
            (0..=MAX_METRICS_ENTRIES)
                .map(|i| serde_json::json!({
                    "latex": format!("x_{i}"),
                    "font_size": 12.0,
                    "width": 10.0,
                    "ascent": 8.0,
                    "descent": 2.0
                }))
                .collect::<Vec<_>>()
        )
        .to_string();
        let metrics_err = session_set_metrics_json(handle, &too_many_metrics);
        assert!(metrics_err.contains(r#""error":"#));

        // 3. Oversized viewport
        let vp_err = session_set_viewport_json(
            handle,
            r#"{"width":10000,"height":10000,"x_range":[-2,2],"y_range":[-2,2]}"#,
        );
        assert!(vp_err.contains(r#""error":"#));
        session_destroy(handle);

        // 4. Active session cap in an isolated SessionStore
        let scene = figra_scene::Scene::from_json_str(&scene_json).unwrap();
        let compiled = CompiledScene::compile(scene).unwrap();
        let mut isolated_store = SessionStore::default();
        for _ in 0..MAX_ACTIVE_SESSIONS {
            isolated_store
                .insert(SessionEntry {
                    session: SceneSession::new(compiled.clone()),
                    measurer: MapLabelMeasurer::new(),
                    last_display_list: None,
                })
                .expect("within MAX_ACTIVE_SESSIONS");
        }
        let overflow = isolated_store.insert(SessionEntry {
            session: SceneSession::new(compiled),
            measurer: MapLabelMeasurer::new(),
            last_display_list: None,
        });
        assert!(overflow.is_err());
    }

    #[test]
    fn wasm_teaching_endpoints_and_error_paths_work() {
        let dsl = r#"
            range x -3..3 y -2..4
            step 1 "Curve" focus=f
            step 2 "Point & tangent" focus=[P, T]
            f(x) = 0.5*x^2, step=1
            point P = on(f, 1.5), step=2, "P"
            tangent T of f at P, step=2
        "#;
        let compiled_raw = compile_dsl_json(dsl);
        let compiled: serde_json::Value = serde_json::from_str(&compiled_raw).unwrap();
        let scene_json = serde_json::to_string(&compiled["ok"]).unwrap();
        let created_raw = session_create_json(&format!(r#"{{"scene":{scene_json}}}"#));
        let created: serde_json::Value = serde_json::from_str(&created_raw).unwrap();
        let handle = created["ok"]["handle"].as_u64().unwrap() as u32;

        // Initial teaching state has 2 steps and no active step
        let state0: serde_json::Value =
            serde_json::from_str(&session_get_teaching_state_json(handle)).unwrap();
        assert_eq!(state0["ok"]["max_step"], 2);
        assert!(state0["ok"]["active_step"].is_null());
        assert!(state0["ok"]["highlighted_nodes"].is_array());
        assert!(state0["ok"]["visibility_overrides"].is_object());

        // Step 1 activates auto_highlight for f
        assert!(session_set_active_step_json(handle, r#"{"step":1}"#).contains(r#""ok":true"#));
        let state1: serde_json::Value =
            serde_json::from_str(&session_get_teaching_state_json(handle)).unwrap();
        assert_eq!(state1["ok"]["active_step"], 1);
        assert_eq!(state1["ok"]["highlighted_nodes"], serde_json::json!(["f"]));

        // Out-of-range step returns error
        assert!(session_set_active_step_json(handle, r#"{"step":9}"#).contains(r#""error":"#));

        // Reset back to full view and test explicit highlight + visibility
        assert!(session_set_active_step_json(handle, r#"{"step":null}"#).contains(r#""ok":true"#));
        assert!(
            session_set_highlighted_nodes_json(handle, r#"{"ids":["P"]}"#).contains(r#""ok":true"#)
        );
        assert!(
            session_set_highlighted_nodes_json(handle, r#"{"ids":["Missing"]}"#)
                .contains(r#""error":"#)
        );

        assert!(
            session_set_node_visible_json(handle, r#"{"id":"T","visible":false}"#)
                .contains(r#""ok":true"#)
        );
        assert!(
            session_set_node_visible_json(handle, r#"{"id":"Missing","visible":false}"#)
                .contains(r#""error":"#)
        );
        let state_vis: serde_json::Value =
            serde_json::from_str(&session_get_teaching_state_json(handle)).unwrap();
        let t_node = state_vis["ok"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "T")
            .unwrap();
        assert_eq!(t_node["visible"], false);

        assert!(session_reset_visibility_json(handle).contains(r#""ok":true"#));
        session_destroy(handle);
    }

    #[test]
    fn wasm_multiframe_lifetimes_and_param_overrides_work() {
        let dsl = r#"
            range auto
            param a = 1 in -3..3
            step 1 "Negative" set a=-1 focus=f
            step 2 "Positive" set a=2 focus=[f, P]
            f(x) = a*x on -2..2
            point P = (1, a), only=2
            point Aux = (0, a), step=1..1
        "#;
        let compiled_raw = compile_dsl_json(dsl);
        let compiled: serde_json::Value = serde_json::from_str(&compiled_raw).unwrap();
        assert!(compiled.get("ok").is_some(), "{compiled_raw}");
        let scene_json = serde_json::to_string(&compiled["ok"]).unwrap();
        let created_raw = session_create_json(&format!(r#"{{"scene":{scene_json}}}"#));
        let created: serde_json::Value = serde_json::from_str(&created_raw).unwrap();
        let handle = created["ok"]["handle"].as_u64().unwrap() as u32;

        let state0: serde_json::Value =
            serde_json::from_str(&session_get_teaching_state_json(handle)).unwrap();
        assert_eq!(state0["ok"]["max_step"], 2);
        assert_eq!(state0["ok"]["steps"][0]["params"]["a"], -1.0);
        assert_eq!(state0["ok"]["steps"][1]["params"]["a"], 2.0);
        let p_info = state0["ok"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "P")
            .unwrap();
        assert_eq!(p_info["step"], 2);
        assert_eq!(p_info["step_end"], 2);

        assert!(session_set_active_step_json(handle, r#"{"step":1}"#).contains(r#""ok":true"#));
        let dl1: serde_json::Value = serde_json::from_str(&session_render_json(handle)).unwrap();
        let items1 = dl1["ok"]["items"].as_array().unwrap();
        assert!(items1.iter().any(|it| it["source"] == "Aux"));
        assert!(!items1.iter().any(|it| it["source"] == "P"));

        assert!(session_set_active_step_json(handle, r#"{"step":2}"#).contains(r#""ok":true"#));
        let dl2: serde_json::Value = serde_json::from_str(&session_render_json(handle)).unwrap();
        let items2 = dl2["ok"]["items"].as_array().unwrap();
        assert!(!items2.iter().any(|it| it["source"] == "Aux"));
        assert!(items2.iter().any(|it| it["source"] == "P"));

        session_destroy(handle);

        // audit_dsl_json skip_render + audit_scene_json
        let skipped_raw = audit_dsl_json(
            &serde_json::json!({
                "dsl": "range x -2..2 y -2..2\nf(x) = x",
                "skip_render": true
            })
            .to_string(),
        );
        let skipped: serde_json::Value = serde_json::from_str(&skipped_raw).unwrap();
        assert_eq!(skipped["ok"]["compile"]["ok"], true);
        assert!(skipped["ok"].get("display_list").is_none());

        let mut bad_scene = skipped["ok"]["compile"]["scene"].clone();
        bad_scene["nodes"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "id": "bad_seg",
                "kind": "segment",
                "a": "MissingNodeA",
                "b": [1.0, 1.0]
            }));
        let scene_err_raw = audit_scene_json(
            &serde_json::json!({
                "scene": bad_scene
            })
            .to_string(),
        );
        let scene_err: serde_json::Value = serde_json::from_str(&scene_err_raw).unwrap();
        assert!(
            scene_err["ok"]["runtime_error"].as_str().is_some(),
            "expected runtime_error for invalid transformed scene: {scene_err_raw}"
        );
    }

    #[test]
    fn wasm_svg_and_latex_endpoints_match_figra_svg() {
        let audit_raw = audit_dsl_json(
            &serde_json::json!({
                "dsl": "size 420 280\nrange auto\nf(x) = x^2 on -2..2, label=\"\\frac{\\frac{a}{b}}{c}\""
            })
            .to_string(),
        );
        let audit: serde_json::Value = serde_json::from_str(&audit_raw).unwrap();
        let dl = audit["ok"]["display_list"].clone();

        let svg_raw = render_display_list_svg_json(
            &serde_json::json!({
                "display_list": dl,
                "title": "Wasm SVG",
                "id_prefix": "figra"
            })
            .to_string(),
        );
        let svg_v: serde_json::Value = serde_json::from_str(&svg_raw).unwrap();
        let svg = svg_v["ok"].as_str().unwrap();
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("<title>Wasm SVG</title>"));
        assert!(svg.contains("<clipPath id=\"figra-clip\">"));
        assert!(svg.contains("((a)/(b))/(c)"));

        let sb_raw = render_storyboard_svg_json(
            &serde_json::json!({
                "frames": [
                    { "step": 1, "title": "Step 1", "display_list": dl }
                ],
                "id_prefix": "figra-sb"
            })
            .to_string(),
        );
        let sb_v: serde_json::Value = serde_json::from_str(&sb_raw).unwrap();
        let sb_svg = sb_v["ok"].as_str().unwrap();
        assert!(sb_svg.contains("figra-sb-s1-0-clip"));

        // Streaming storyboard builder produces matching output and destroy frees unused handles
        let created_sb_raw = storyboard_create_json(
            &serde_json::json!({
                "columns": 2,
                "id_prefix": "figra-sb-stream"
            })
            .to_string(),
        );
        let created_sb: serde_json::Value = serde_json::from_str(&created_sb_raw).unwrap();
        let sb_handle = created_sb["ok"].as_u64().unwrap() as u32;
        assert!(
            storyboard_push_frame_json(
                sb_handle,
                &serde_json::json!({ "step": 1, "title": "Step 1", "display_list": dl })
                    .to_string()
            )
            .contains(r#""ok":true"#)
        );
        assert!(
            storyboard_push_frame_json(
                sb_handle,
                &serde_json::json!({ "step": 2, "title": "Step 2", "display_list": dl })
                    .to_string()
            )
            .contains(r#""ok":true"#)
        );
        let finished_raw = storyboard_finish_json(sb_handle);
        let finished: serde_json::Value = serde_json::from_str(&finished_raw).unwrap();
        let stream_svg = finished["ok"].as_str().unwrap();
        assert!(stream_svg.contains("figra-sb-stream-s1-0-clip"));
        assert!(stream_svg.contains("figra-sb-stream-s2-1-clip"));
        // Finish consumes handle; second finish returns error
        assert!(storyboard_finish_json(sb_handle).contains(r#""error":"#));

        let temp_sb_raw = storyboard_create_json("{}");
        let temp_sb: serde_json::Value = serde_json::from_str(&temp_sb_raw).unwrap();
        let temp_handle = temp_sb["ok"].as_u64().unwrap() as u32;
        storyboard_destroy(temp_handle);
        assert!(storyboard_finish_json(temp_handle).contains(r#""error":"#));

        let uni_raw = latex_to_unicode_json("\\in \\infty \\int \\frac{\\frac{a}{b}}{c}");
        let uni_v: serde_json::Value = serde_json::from_str(&uni_raw).unwrap();
        assert_eq!(uni_v["ok"], "∈ ∞ ∫ ((a)/(b))/(c)");
    }

    #[test]
    fn session_export_svg_and_storyboard_push_session_frame_match_legacy_byte_for_byte() {
        let dsl = r#"
            size 480 320
            range x -3..3 y -2..5
            step 1 "Curve" focus=f
            step 2 "Point" focus=[f, P]
            f(x) = 0.5*x^2 on -3..3, step=1, label="y=\frac{1}{2}x^2"
            point P = (1, 0.5), step=2, label="P(1,0.5)"
        "#;
        let compiled_raw = compile_dsl_json(dsl);
        let compiled: serde_json::Value = serde_json::from_str(&compiled_raw).unwrap();
        let scene_json = serde_json::to_string(&compiled["ok"]).unwrap();

        let created_raw = session_create_json(&format!(r#"{{"scene":{scene_json}}}"#));
        let created: serde_json::Value = serde_json::from_str(&created_raw).unwrap();
        let handle = created["ok"]["handle"].as_u64().unwrap() as u32;

        // Render and verify session_export_svg matches render_display_list_svg byte-for-byte
        let dl_raw = session_render_json(handle);
        let dl_v: serde_json::Value = serde_json::from_str(&dl_raw).unwrap();
        let dl = dl_v["ok"].clone();

        let label_idx = dl["items"]
            .as_array()
            .unwrap()
            .iter()
            .position(|it| it["kind"] == "math_label")
            .expect("expected math_label");
        let overrides = serde_json::json!({ label_idx.to_string(): "<g data-override=\"1\"/>" });

        let legacy_svg_raw = render_display_list_svg_json(
            &serde_json::json!({
                "display_list": dl,
                "title": "Direct Match",
                "background": true,
                "labels": "all",
                "id_prefix": "figra",
                "label_overrides": overrides,
            })
            .to_string(),
        );
        let direct_svg_raw = session_export_svg_json(
            handle,
            &serde_json::json!({
                "title": "Direct Match",
                "background": true,
                "labels": "all",
                "id_prefix": "figra",
                "label_overrides": overrides,
            })
            .to_string(),
        );
        assert_eq!(direct_svg_raw, legacy_svg_raw);

        // Mutate theme without calling session_render_json: export lazily re-renders
        assert_eq!(session_set_theme(handle, 1), 1);
        let lazy_dark_svg_raw = session_export_svg_json(handle, r#"{"id_prefix":"figra"}"#);
        let dark_dl_v: serde_json::Value =
            serde_json::from_str(&session_render_json(handle)).unwrap();
        let legacy_dark_svg_raw = render_display_list_svg_json(
            &serde_json::json!({
                "display_list": dark_dl_v["ok"],
                "id_prefix": "figra"
            })
            .to_string(),
        );
        assert_eq!(lazy_dark_svg_raw, legacy_dark_svg_raw);

        // Storyboard session-frame export matches legacy push_frame byte-for-byte
        let init = serde_json::json!({ "columns": 2, "id_prefix": "figra-sb" }).to_string();
        let sb_legacy = serde_json::from_str::<serde_json::Value>(&storyboard_create_json(&init))
            .unwrap()["ok"]
            .as_u64()
            .unwrap() as u32;
        let sb_direct = serde_json::from_str::<serde_json::Value>(&storyboard_create_json(&init))
            .unwrap()["ok"]
            .as_u64()
            .unwrap() as u32;

        for (step, title) in [(1_u32, "Curve"), (2_u32, "Point")] {
            assert!(
                session_set_active_step_json(
                    handle,
                    &serde_json::json!({ "step": step }).to_string()
                )
                .contains(r#""ok":true"#)
            );
            let step_dl_v: serde_json::Value =
                serde_json::from_str(&session_render_json(handle)).unwrap();
            assert!(
                storyboard_push_frame_json(
                    sb_legacy,
                    &serde_json::json!({
                        "step": step,
                        "title": title,
                        "display_list": step_dl_v["ok"]
                    })
                    .to_string()
                )
                .contains(r#""ok":true"#)
            );
            assert!(
                storyboard_push_session_frame_json(
                    sb_direct,
                    handle,
                    &serde_json::json!({
                        "step": step,
                        "title": title
                    })
                    .to_string()
                )
                .contains(r#""ok":true"#)
            );
        }
        assert_eq!(
            storyboard_finish_json(sb_direct),
            storyboard_finish_json(sb_legacy)
        );

        // Invalid handles return error
        assert!(session_export_svg_json(999_999, "{}").contains(r#""error":"#));
        session_destroy(handle);
    }

    #[test]
    fn primitive_scalar_setters_match_json_setters_and_reject_invalid_inputs() {
        let dsl_2d = r#"
            size 440 300
            range x -4..4 y -4..4
            param a = 1.0 in -5..5
            f(x) = a * x^2
            point P = (0.5, 0.5), interactive
        "#;
        let scene_2d = serde_json::to_string(
            &serde_json::from_str::<serde_json::Value>(&compile_dsl_json(dsl_2d)).unwrap()["ok"],
        )
        .unwrap();
        let h_raw = serde_json::from_str::<serde_json::Value>(&session_create_json(&format!(
            r#"{{"scene":{scene_2d}}}"#
        )))
        .unwrap()["ok"]["handle"]
            .as_u64()
            .unwrap() as u32;
        let h_json = serde_json::from_str::<serde_json::Value>(&session_create_json(&format!(
            r#"{{"scene":{scene_2d}}}"#
        )))
        .unwrap()["ok"]["handle"]
            .as_u64()
            .unwrap() as u32;

        // Valid updates match byte-for-byte
        assert_eq!(session_set_param_raw(h_raw, "a", 2.25), 1);
        assert!(
            session_set_param_json(h_json, r#"{"id":"a","value":2.25}"#).contains(r#""ok":true"#)
        );
        assert_eq!(session_set_free_point_raw(h_raw, "P", 1.5, -1.25), 1);
        assert!(
            session_set_free_point_json(h_json, r#"{"id":"P","x":1.5,"y":-1.25}"#)
                .contains(r#""ok":true"#)
        );
        assert_eq!(session_render_json(h_raw), session_render_json(h_json));

        // Reject non-finite floats, invalid handles, unknown/wrong-kind IDs
        assert_eq!(session_set_param_raw(h_raw, "a", f64::NAN), 0);
        assert_eq!(session_set_param_raw(h_raw, "a", f64::INFINITY), 0);
        assert_eq!(session_set_param_raw(h_raw, "a", f64::NEG_INFINITY), 0);
        assert_eq!(session_set_param_raw(h_raw, "P", 1.0), 0);
        assert_eq!(session_set_param_raw(h_raw, "", 1.0), 0);
        assert_eq!(session_set_param_raw(999_999, "a", 1.0), 0);

        assert_eq!(session_set_free_point_raw(h_raw, "P", f64::NAN, 0.0), 0);
        assert_eq!(
            session_set_free_point_raw(h_raw, "P", 0.0, f64::INFINITY),
            0
        );
        assert_eq!(session_set_free_point_raw(h_raw, "a", 1.0, 1.0), 0);
        assert_eq!(session_set_free_point_raw(999_999, "P", 1.0, 1.0), 0);

        session_destroy(h_raw);
        session_destroy(h_json);

        // 3D camera setter
        let dsl_3d = r#"
            size 440 300
            camera yaw=-45 pitch=20 zoom=1.0
            solid cube = box((0,0,0), (1,1,1))
        "#;
        let scene_3d = serde_json::to_string(
            &serde_json::from_str::<serde_json::Value>(&compile_dsl_json(dsl_3d)).unwrap()["ok"],
        )
        .unwrap();
        let h3_raw = serde_json::from_str::<serde_json::Value>(&session_create_json(&format!(
            r#"{{"scene":{scene_3d}}}"#
        )))
        .unwrap()["ok"]["handle"]
            .as_u64()
            .unwrap() as u32;
        let h3_json = serde_json::from_str::<serde_json::Value>(&session_create_json(&format!(
            r#"{{"scene":{scene_3d}}}"#
        )))
        .unwrap()["ok"]["handle"]
            .as_u64()
            .unwrap() as u32;

        assert_eq!(session_set_camera3d_raw(h3_raw, 35.0, -15.0, 1.4), 1);
        assert!(
            session_set_camera3d_json(h3_json, r#"{"yaw_deg":35.0,"pitch_deg":-15.0,"zoom":1.4}"#)
                .contains(r#""ok":true"#)
        );
        assert_eq!(session_render_json(h3_raw), session_render_json(h3_json));

        assert_eq!(session_set_camera3d_raw(h3_raw, f64::NAN, 20.0, 1.0), 0);
        assert_eq!(
            session_set_camera3d_raw(h3_raw, 20.0, f64::INFINITY, 1.0),
            0
        );
        assert_eq!(session_set_camera3d_raw(h3_raw, 20.0, 20.0, 0.0), 0);
        assert_eq!(session_set_camera3d_raw(h3_raw, 20.0, 20.0, -1.0), 0);
        assert_eq!(session_set_camera3d_raw(999_999, 20.0, 20.0, 1.0), 0);

        session_destroy(h3_raw);
        session_destroy(h3_json);
    }

    #[test]
    fn audit_scene_and_dsl_preserve_outputs_and_errors_without_value_dom_or_clone() {
        // Valid audit_dsl_json retains compile.scene alongside display_list and quality
        let dsl_res: serde_json::Value = serde_json::from_str(&audit_dsl_json(
            &serde_json::json!({
                "dsl": "size 400 280\nrange auto\nf(x) = x^2 on -2..2\npoint P = (1, 1), label=\"P\""
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(dsl_res["ok"]["compile"]["ok"], true);
        assert!(dsl_res["ok"]["compile"]["scene"].is_object());
        assert!(dsl_res["ok"]["display_list"]["items"].is_array());
        assert_eq!(dsl_res["ok"]["quality"]["status"], "pass");

        // Valid audit_scene_json directly parses Scene from RawValue
        let scene_res: serde_json::Value = serde_json::from_str(&audit_scene_json(
            &serde_json::json!({
                "scene": dsl_res["ok"]["compile"]["scene"],
                "theme": "dark"
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(scene_res["ok"]["display_list"]["theme"], "dark");
        assert_eq!(scene_res["ok"]["quality"]["status"], "pass");
        assert!(scene_res["ok"].get("runtime_error").is_none());

        // Invalid scene schema returns ok.runtime_error ("invalid scene: ...")
        let bad_schema: serde_json::Value = serde_json::from_str(&audit_scene_json(
            r#"{"scene":{"viewport":"not_a_viewport","nodes":[]}}"#,
        ))
        .unwrap();
        assert!(
            bad_schema["ok"]["runtime_error"]
                .as_str()
                .is_some_and(|s| s.starts_with("invalid scene:"))
        );

        // Malformed outer JSON returns top-level error
        let malformed: serde_json::Value =
            serde_json::from_str(&audit_scene_json("{not valid json")).unwrap();
        assert!(
            malformed["error"]
                .as_str()
                .is_some_and(|s| s.contains("invalid request JSON"))
        );
    }

    #[test]
    fn scratch_buffer_reuses_allocation_without_shrink_copies() {
        let mut scratch = ScratchBuffer::default();
        let big_payload = "x".repeat(16 * 1024);
        let packed1 = scratch.write_envelope_ok(&big_payload);
        let ptr1 = (packed1 >> 32) as u32;
        let len1 = (packed1 & 0xFFFF_FFFF) as usize;
        let cap1 = scratch.0.capacity();
        assert!(len1 > 16 * 1024);
        assert!(cap1 >= len1);

        // Subsequent smaller write must reuse the exact same allocation with zero shrink-to-fit copy
        let packed2 = scratch.write_envelope_ok(&true);
        let ptr2 = (packed2 >> 32) as u32;
        let len2 = (packed2 & 0xFFFF_FFFF) as usize;
        assert_eq!(ptr2, ptr1);
        assert_eq!(scratch.0.capacity(), cap1);
        assert_eq!(&scratch.0[..len2], br#"{"ok":true}"#);

        // Subsequent error write also reuses capacity
        let packed3 = scratch.write_envelope_err("boom");
        let ptr3 = (packed3 >> 32) as u32;
        let len3 = (packed3 & 0xFFFF_FFFF) as usize;
        assert_eq!(ptr3, ptr1);
        assert_eq!(scratch.0.capacity(), cap1);
        assert_eq!(&scratch.0[..len3], br#"{"error":"boom"}"#);
    }
}
