use crate::ExprOrNum;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickMark {
    pub value: ExprOrNum,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TickSpec {
    #[default]
    Auto,
    None,
    Pi,
    Step(f64),
    Explicit(Vec<TickMark>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisScale {
    #[default]
    Linear,
    Log10,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxesMode {
    #[default]
    Cartesian2d,
    NumberLine,
    Polar,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AxesConfig {
    pub mode: AxesMode,
    pub x_scale: AxisScale,
    pub y_scale: AxisScale,
    pub show_axes: bool,
    pub grid: bool,
    pub arrows: bool,
    pub x_label: Option<String>,
    pub y_label: Option<String>,
    pub origin_label: Option<String>,
    pub x_ticks: TickSpec,
    pub y_ticks: TickSpec,
    pub font_size: f64,
}

impl Default for AxesConfig {
    fn default() -> Self {
        Self {
            mode: AxesMode::Cartesian2d,
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            show_axes: true,
            grid: true,
            arrows: true,
            x_label: Some("x".to_owned()),
            y_label: Some("y".to_owned()),
            origin_label: Some("O".to_owned()),
            x_ticks: TickSpec::Auto,
            y_ticks: TickSpec::Auto,
            font_size: 13.0,
        }
    }
}
