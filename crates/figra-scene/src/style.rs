use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorRole {
    CanvasBg,
    Axis,
    Grid,
    PrimaryCurve,
    SecondaryCurve,
    TertiaryCurve,
    Accent,
    Auxiliary,
    ShadedFill,
    PointFill,
    PointStroke,
    LabelText,
}

/// Order matters for `#[serde(untagged)]`: `Role` MUST precede `Hex`,
/// and `validate()` verifies `Hex` is a valid `#RGB`/`#RRGGBB`/`#RRGGBBAA` string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ColorSpec {
    Role(ColorRole),
    Hex(String),
}

impl ColorSpec {
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Role(_) => true,
            Self::Hex(s) => is_valid_hex_color(s),
        }
    }
}

pub fn is_valid_hex_color(s: &str) -> bool {
    let Some(hex) = s.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashPattern {
    #[default]
    Solid,
    Dashed,
    Dotted,
    Custom(Vec<f64>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StrokeStyle {
    pub color: ColorSpec,
    pub width: f64,
    pub dash: DashPattern,
    pub opacity: f64,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            color: ColorSpec::Role(ColorRole::PrimaryCurve),
            width: 2.0,
            dash: DashPattern::Solid,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillPattern {
    #[default]
    Solid,
    Hatch {
        #[serde(default = "default_hatch_angle")]
        angle_deg: f64,
        #[serde(default = "default_hatch_spacing")]
        spacing_px: f64,
        #[serde(default = "default_hatch_width")]
        stroke_width: f64,
    },
    Crosshatch {
        #[serde(default = "default_hatch_angle")]
        angle_deg: f64,
        #[serde(default = "default_hatch_spacing")]
        spacing_px: f64,
        #[serde(default = "default_hatch_width")]
        stroke_width: f64,
    },
    Dots {
        #[serde(default = "default_dot_spacing")]
        spacing_px: f64,
        #[serde(default = "default_dot_radius")]
        radius_px: f64,
    },
}

fn default_hatch_angle() -> f64 {
    45.0
}

fn default_hatch_spacing() -> f64 {
    7.0
}

fn default_hatch_width() -> f64 {
    1.2
}

fn default_dot_spacing() -> f64 {
    7.0
}

fn default_dot_radius() -> f64 {
    1.2
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FillStyle {
    pub color: ColorSpec,
    pub opacity: f64,
    pub pattern: FillPattern,
    pub background_opacity: f64,
}

impl Default for FillStyle {
    fn default() -> Self {
        Self {
            color: ColorSpec::Role(ColorRole::ShadedFill),
            opacity: 0.25,
            pattern: FillPattern::Solid,
            background_opacity: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointMarker {
    #[default]
    Solid,
    Hollow,
    None,
    Cross,
    Plus,
    Square,
    CircleCross,
    CircleDot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PointStyle {
    pub color: ColorSpec,
    pub stroke_color: Option<ColorSpec>,
    pub radius_px: f64,
}

impl Default for PointStyle {
    fn default() -> Self {
        Self {
            color: ColorSpec::Role(ColorRole::PointFill),
            stroke_color: Some(ColorSpec::Role(ColorRole::PointStroke)),
            radius_px: 3.8,
        }
    }
}
