use crate::{ColorSpec, ExprOrNum, NodeId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction8 {
    N,
    #[default]
    Ne,
    E,
    Se,
    S,
    Sw,
    W,
    Nw,
}

impl Direction8 {
    pub const ALL: [Self; 8] = [
        Self::Ne,
        Self::Nw,
        Self::Se,
        Self::Sw,
        Self::N,
        Self::E,
        Self::S,
        Self::W,
    ];

    pub fn unit_vec(self) -> [f64; 2] {
        const INV_SQRT2: f64 = std::f64::consts::FRAC_1_SQRT_2;
        match self {
            Self::N => [0.0, -1.0],
            Self::Ne => [INV_SQRT2, -INV_SQRT2],
            Self::E => [1.0, 0.0],
            Self::Se => [INV_SQRT2, INV_SQRT2],
            Self::S => [0.0, 1.0],
            Self::Sw => [-INV_SQRT2, INV_SQRT2],
            Self::W => [-1.0, 0.0],
            Self::Nw => [-INV_SQRT2, -INV_SQRT2],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelPlacement {
    Auto {
        #[serde(default)]
        prefer: Option<Direction8>,
        #[serde(default = "default_offset_px")]
        offset_px: f64,
    },
    Fixed {
        dx_px: f64,
        dy_px: f64,
    },
}

fn default_offset_px() -> f64 {
    8.0
}

impl Default for LabelPlacement {
    fn default() -> Self {
        Self::Auto {
            prefer: None,
            offset_px: default_offset_px(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeLabel {
    pub latex: String,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub color: Option<ColorSpec>,
    #[serde(default)]
    pub placement: LabelPlacement,
    /// Optional parameter along a curve (x / t / theta) where the label is anchored.
    #[serde(default)]
    pub param: Option<ExprOrNum>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelAnchor {
    World { x: ExprOrNum, y: ExprOrNum },
    Node(NodeId),
    Midpoint([NodeId; 2]),
    RegionCentroid(NodeId),
}
