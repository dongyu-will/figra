#![forbid(unsafe_code)]

pub mod auto_viewport;
pub mod dag;
pub mod display;
pub mod geometry;
pub mod label;
pub mod placement;
mod poly2d;
pub mod quality;
pub mod scene3d;
pub mod session;
pub mod viewport;

pub use dag::{CompiledScene, CoreError};
pub use display::{
    DisplayItem, DisplayList, FillPaint, HitIndex, HitKind, HitResult, PathCommand, StrokePaint,
    TeachingNodeInfo, TeachingState, TeachingStepInfo,
};
pub use label::{
    HeuristicLabelMeasurer, LabelError, LabelMeasurer, LabelMetrics, LabelRequest,
    MAX_CACHED_METRICS, MapLabelMeasurer,
};
pub use quality::{
    QualityIssue, QualityMetrics, QualityReport, QualitySeverity, QualityStatus, RenderWithQuality,
};
pub use session::{
    EvaluatedNode, MAX_DISPLAY_ITEMS, MAX_PATH_COMMANDS, MAX_PENDING_LABELS, MAX_SCENE_CURVE_EVALS,
    SceneSession, StepFrameRender,
};
pub use viewport::ViewportTransform;
