use figra_core::{
    CompiledScene, DisplayList, LabelMeasurer, LabelMetrics, LabelRequest, MapLabelMeasurer,
    QualityReport, SceneSession,
};
use figra_dsl::DslCompileReport;
use figra_scene::{NodeId, Scene, ScreenPoint, ThemeMode, Viewport, WorldPoint};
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
pub struct AuditSceneReq {
    pub scene: serde_json::Value,
    #[serde(default)]
    pub theme: Option<ThemeMode>,
    #[serde(default)]
    pub metrics: Option<Vec<MeasuredLabelInput>>,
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
}

#[derive(Default)]
struct SessionStore {
    next_handle: u32,
    entries: HashMap<u32, SessionEntry>,
}

const MAX_WASM_INPUT_BYTES: usize = 512 * 1024;
const MAX_ACTIVE_SESSIONS: usize = 128;
const MAX_METRICS_ENTRIES: usize = 512;

fn check_input_bytes(s: &str) -> Result<(), String> {
    if s.len() > MAX_WASM_INPUT_BYTES {
        return Err(format!(
            "input payload {} bytes exceeds limit ({MAX_WASM_INPUT_BYTES})",
            s.len()
        ));
    }
    Ok(())
}

impl SessionStore {
    fn insert(&mut self, entry: SessionEntry) -> Result<u32, String> {
        if self.entries.len() >= MAX_ACTIVE_SESSIONS {
            return Err(format!(
                "active session count exceeds limit ({MAX_ACTIVE_SESSIONS}); destroy unused sessions first"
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

fn serialize_ok<T: Serialize>(ok: T) -> String {
    serde_json::to_string(&Envelope::Ok { ok }).unwrap_or_else(|e| serialize_err(e.to_string()))
}

fn serialize_err(msg: String) -> String {
    serde_json::to_string(&Envelope::<()>::Err { error: msg })
        .unwrap_or_else(|_| r#"{"error":"serialization failure"}"#.to_owned())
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

pub fn session_create_json(req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let req: RenderSceneReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid request JSON: {e}")),
    };
    if let Some(vp) = &req.viewport
        && let Err(e) = figra_scene::validate_viewport(vp)
    {
        return serialize_err(e.to_string());
    }
    if let Some(items) = &req.metrics
        && items.len() > MAX_METRICS_ENTRIES
    {
        return serialize_err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let compiled = match CompiledScene::compile(req.scene) {
        Ok(c) => c,
        Err(e) => return serialize_err(e.to_string()),
    };

    let mut session = SceneSession::new(compiled);
    if let Some(vp) = req.viewport {
        session.set_viewport(vp);
    }
    if let Some(theme) = req.theme {
        session.set_theme(theme);
    }

    let labels = match session.extract_labels() {
        Ok(l) => l,
        Err(e) => return serialize_err(e.to_string()),
    };

    let mut measurer = MapLabelMeasurer::new();
    if let Some(items) = req.metrics {
        merge_metrics(&mut measurer, items);
    }

    let mut store = session_store().lock().unwrap();
    let handle = match store.insert(SessionEntry { session, measurer }) {
        Ok(h) => h,
        Err(e) => return serialize_err(e),
    };
    serialize_ok(SessionCreated { handle, labels })
}

pub fn session_set_metrics_json(handle: u32, req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let items: Vec<MeasuredLabelInput> = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid metrics JSON: {e}")),
    };
    if items.len() > MAX_METRICS_ENTRIES {
        return serialize_err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    merge_metrics(&mut entry.measurer, items);
    serialize_ok(true)
}

pub fn session_set_viewport_json(handle: u32, req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let vp: Viewport = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid viewport JSON: {e}")),
    };
    if let Err(e) = figra_scene::validate_viewport(&vp) {
        return serialize_err(e.to_string());
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    entry.session.set_viewport(vp);
    match entry.session.extract_labels() {
        Ok(labels) => serialize_ok(labels),
        Err(e) => serialize_err(e.to_string()),
    }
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
    1
}

pub fn session_set_param_json(handle: u32, req_json: &str) -> String {
    let req: SetParamReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid param JSON: {e}")),
    };
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    match entry.session.set_param(&NodeId(req.id), req.value) {
        Ok(()) => serialize_ok(true),
        Err(e) => serialize_err(e.to_string()),
    }
}

pub fn session_set_free_point_json(handle: u32, req_json: &str) -> String {
    let req: SetFreePointReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid point JSON: {e}")),
    };
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    match entry
        .session
        .set_point_drag(&NodeId(req.id), WorldPoint::new(req.x, req.y))
    {
        Ok(()) => serialize_ok(true),
        Err(e) => serialize_err(e.to_string()),
    }
}

pub fn session_set_camera3d_json(handle: u32, req_json: &str) -> String {
    let req: SetCamera3dReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid camera3d JSON: {e}")),
    };
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    match entry
        .session
        .set_camera3d(req.yaw_deg, req.pitch_deg, req.zoom)
    {
        Ok(()) => serialize_ok(true),
        Err(e) => serialize_err(e.to_string()),
    }
}

pub fn session_set_node_visible_json(handle: u32, req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let req: SetNodeVisibleReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid visibility JSON: {e}")),
    };
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    match entry.session.set_node_visible(&NodeId(req.id), req.visible) {
        Ok(()) => serialize_ok(true),
        Err(e) => serialize_err(e.to_string()),
    }
}

pub fn session_reset_visibility_json(handle: u32) -> String {
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    entry.session.reset_visibility();
    serialize_ok(true)
}

pub fn session_set_highlighted_nodes_json(handle: u32, req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let req: SetHighlightedNodesReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid highlight JSON: {e}")),
    };
    if req.ids.len() > figra_scene::MAX_NODES {
        return serialize_err(format!(
            "highlight node count {} exceeds limit ({})",
            req.ids.len(),
            figra_scene::MAX_NODES
        ));
    }
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    let ids = req.ids.into_iter().map(NodeId).collect();
    match entry.session.set_highlighted_nodes(ids) {
        Ok(()) => serialize_ok(true),
        Err(e) => serialize_err(e.to_string()),
    }
}

pub fn session_set_active_step_json(handle: u32, req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let req: SetActiveStepReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid step JSON: {e}")),
    };
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    match entry.session.set_active_step(req.step, req.auto_highlight) {
        Ok(()) => serialize_ok(true),
        Err(e) => serialize_err(e.to_string()),
    }
}

pub fn session_get_teaching_state_json(handle: u32) -> String {
    let store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    serialize_ok(entry.session.teaching_state())
}

pub fn session_render_json(handle: u32) -> String {
    let mut store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get_mut(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    let measurer: &dyn LabelMeasurer = &entry.measurer;
    match entry.session.render(measurer) {
        Ok(dl) => serialize_ok(dl),
        Err(e) => serialize_err(e.to_string()),
    }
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
    let store = session_store().lock().unwrap();
    let Some(entry) = store.entries.get(&handle) else {
        return serialize_err(format!("invalid session handle {handle}"));
    };
    serialize_ok(
        entry
            .session
            .hit_test_filtered(ScreenPoint::new(x, y), radius_px, include_labels),
    )
}

pub fn session_destroy(handle: u32) {
    let mut store = session_store().lock().unwrap();
    store.entries.remove(&handle);
}

pub fn compile_dsl_json(dsl_source: &str) -> String {
    if let Err(e) = check_input_bytes(dsl_source) {
        return serialize_err(e);
    }
    match figra_dsl::compile_dsl(dsl_source) {
        Ok(scene) => serialize_ok(scene),
        Err(err) => serialize_err(err.formatted()),
    }
}

fn run_scene_audit(
    scene: Scene,
    theme: Option<ThemeMode>,
    metrics: Option<Vec<MeasuredLabelInput>>,
) -> AuditSceneResult {
    match CompiledScene::compile(scene) {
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
            match session.render_with_quality(measurer) {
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
            }
        }
        Err(e) => AuditSceneResult {
            display_list: None,
            quality: None,
            runtime_error: Some(e.to_string()),
        },
    }
}

pub fn audit_dsl_json(req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let req: AuditDslReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid request JSON: {e}")),
    };
    if let Some(items) = &req.metrics
        && items.len() > MAX_METRICS_ENTRIES
    {
        return serialize_err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let compile = figra_dsl::compile_dsl_with_diagnostics(&req.dsl);
    let mut display_list: Option<DisplayList> = None;
    let mut quality = None;
    let mut runtime_error = None;

    if !req.skip_render
        && let Some(scene) = compile.scene.clone()
    {
        let res = run_scene_audit(scene, req.theme, req.metrics);
        display_list = res.display_list;
        quality = res.quality;
        runtime_error = res.runtime_error;
    }

    serialize_ok(AuditDslResult {
        compile,
        display_list,
        quality,
        runtime_error,
    })
}

pub fn audit_scene_json(req_json: &str) -> String {
    if let Err(e) = check_input_bytes(req_json) {
        return serialize_err(e);
    }
    let req: AuditSceneReq = match serde_json::from_str(req_json) {
        Ok(r) => r,
        Err(e) => return serialize_err(format!("invalid request JSON: {e}")),
    };
    if let Some(items) = &req.metrics
        && items.len() > MAX_METRICS_ENTRIES
    {
        return serialize_err(format!(
            "metrics entry count {} exceeds limit ({MAX_METRICS_ENTRIES})",
            items.len()
        ));
    }
    let scene: Scene = match serde_json::from_value(req.scene) {
        Ok(s) => s,
        Err(e) => {
            return serialize_ok(AuditSceneResult {
                display_list: None,
                quality: None,
                runtime_error: Some(format!("invalid scene: {e}")),
            });
        }
    };
    serialize_ok(run_scene_audit(scene, req.theme, req.metrics))
}

fn pack_string(s: String) -> u64 {
    let boxed: Box<[u8]> = s.into_bytes().into_boxed_slice();
    let len = boxed.len() as u32;
    let ptr = Box::into_raw(boxed) as *mut u8 as u32;
    ((ptr as u64) << 32) | (len as u64)
}

/// # Safety
/// Caller must ensure `[ptr, ptr + len)` is a valid readable slice when `len > 0`.
unsafe fn read_utf8_arg<'a>(ptr: *const u8, len: usize) -> Result<&'a str, String> {
    if ptr.is_null() || len == 0 {
        return Ok("");
    }
    if len > MAX_WASM_INPUT_BYTES {
        return Err(format!(
            "input payload {len} bytes exceeds limit ({MAX_WASM_INPUT_BYTES})"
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
/// `packed` must be a non-freed `(ptr << 32) | len` handle returned by a `figra_*` call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn figra_free_result(packed: u64) {
    let ptr = (packed >> 32) as usize as *mut u8;
    let len = (packed & 0xFFFF_FFFF) as usize;
    if ptr.is_null() || len == 0 {
        return;
    }
    // SAFETY: `pack_string` converted a `Box<[u8]>` of exact length `len` via `Box::into_raw`.
    unsafe {
        let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
        drop(Box::from_raw(slice_ptr));
    }
}

macro_rules! wasm_str_export {
    ($(#[$meta:meta])* $export_name:ident => $handler:ident) => {
        $(#[$meta])*
        /// # Safety
        /// `ptr` must point to `len` valid UTF-8 bytes.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $export_name(ptr: *const u8, len: usize) -> u64 {
            // SAFETY: Forwarded from caller contract.
            match unsafe { read_utf8_arg(ptr, len) } {
                Ok(arg) => pack_string($handler(arg)),
                Err(e) => pack_string(serialize_err(e)),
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
                Ok(arg) => pack_string($handler(handle, arg)),
                Err(e) => pack_string(serialize_err(e)),
            }
        }
    };
}

wasm_str_export!(figra_session_create => session_create_json);
wasm_handle_str_export!(figra_session_set_metrics => session_set_metrics_json);
wasm_handle_str_export!(figra_session_set_viewport => session_set_viewport_json);
wasm_handle_str_export!(figra_session_set_param => session_set_param_json);
wasm_handle_str_export!(figra_session_set_free_point => session_set_free_point_json);
wasm_handle_str_export!(figra_session_set_camera3d => session_set_camera3d_json);
wasm_handle_str_export!(figra_session_set_node_visible => session_set_node_visible_json);
wasm_handle_str_export!(figra_session_set_highlighted_nodes => session_set_highlighted_nodes_json);
wasm_handle_str_export!(figra_session_set_active_step => session_set_active_step_json);

wasm_str_export!(figra_compile_dsl => compile_dsl_json);
wasm_str_export!(figra_audit_dsl => audit_dsl_json);
wasm_str_export!(figra_audit_scene => audit_scene_json);

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_reset_visibility(handle: u32) -> u64 {
    pack_string(session_reset_visibility_json(handle))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_get_teaching_state(handle: u32) -> u64 {
    pack_string(session_get_teaching_state_json(handle))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_set_theme(handle: u32, theme_code: u32) -> u32 {
    session_set_theme(handle, theme_code)
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_render(handle: u32) -> u64 {
    pack_string(session_render_json(handle))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_hit_test(handle: u32, x: f64, y: f64, radius_px: f64) -> u64 {
    pack_string(session_hit_test_json(handle, x, y, radius_px))
}

#[unsafe(no_mangle)]
pub extern "C" fn figra_session_hit_test_filtered(
    handle: u32,
    x: f64,
    y: f64,
    radius_px: f64,
    include_labels: u32,
) -> u64 {
    pack_string(session_hit_test_filtered_json(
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
                })
                .expect("within MAX_ACTIVE_SESSIONS");
        }
        let overflow = isolated_store.insert(SessionEntry {
            session: SceneSession::new(compiled),
            measurer: MapLabelMeasurer::new(),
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
}
