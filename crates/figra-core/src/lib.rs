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
};
pub use label::{
    HeuristicLabelMeasurer, LabelError, LabelMeasurer, LabelMetrics, LabelRequest, MapLabelMeasurer,
};
pub use quality::{
    QualityIssue, QualityMetrics, QualityReport, QualitySeverity, QualityStatus, RenderWithQuality,
};
pub use session::{EvaluatedNode, SceneSession};
pub use viewport::ViewportTransform;
