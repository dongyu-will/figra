use crate::NodeId;
use serde::{Deserialize, Serialize};

/// Either a numeric literal or a mathematical expression string (e.g. `"pi/3"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ExprOrNum {
    Num(f64),
    Expr(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointCoordRef {
    PointX(NodeId),
    PointY(NodeId),
}

/// Scalar reference used in bounds/ranges: numeric literal, point coordinate reference, or expression.
/// Order matters for `#[serde(untagged)]`: `PointCoord` must precede `Expr`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScalarRef {
    Num(f64),
    PointCoord(PointCoordRef),
    Expr(String),
}
