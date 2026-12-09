use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Projection3D {
    #[default]
    Orthographic,
    Perspective {
        #[serde(default = "default_camera_distance")]
        distance: f64,
    },
}

fn default_camera_distance() -> f64 {
    10.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera3D {
    pub projection: Projection3D,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub target: [f64; 3],
    pub zoom: f64,
    pub show_axes: bool,
    pub axis_length: f64,
    pub auto_fit: bool,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            projection: Projection3D::Orthographic,
            yaw_deg: -55.0,
            pitch_deg: 24.0,
            target: [0.0, 0.0, 0.0],
            zoom: 1.0,
            show_axes: false,
            axis_length: 3.0,
            auto_fit: false,
        }
    }
}
