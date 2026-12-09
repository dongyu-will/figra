use figra_scene::{ColorRole, ColorSpec, ThemeMode};
use std::collections::HashMap;

pub type PaletteOverrides = HashMap<ColorRole, String>;

const fn role_hex(role: ColorRole, theme: ThemeMode) -> &'static str {
    match theme {
        ThemeMode::Light => match role {
            ColorRole::CanvasBg => "#ffffff",
            ColorRole::Axis => "#334155",
            ColorRole::Grid => "#e2e8f0",
            ColorRole::PrimaryCurve => "#1d4ed8",
            ColorRole::SecondaryCurve => "#0f766e",
            ColorRole::TertiaryCurve => "#7c3aed",
            ColorRole::Accent => "#dc2626",
            ColorRole::Auxiliary => "#64748b",
            ColorRole::ShadedFill => "#2563eb",
            ColorRole::PointFill => "#1d4ed8",
            ColorRole::PointStroke => "#ffffff",
            ColorRole::LabelText => "#0f172a",
        },
        ThemeMode::Dark => match role {
            ColorRole::CanvasBg => "#0f172a",
            ColorRole::Axis => "#cbd5e1",
            ColorRole::Grid => "#1e293b",
            ColorRole::PrimaryCurve => "#60a5fa",
            ColorRole::SecondaryCurve => "#2dd4bf",
            ColorRole::TertiaryCurve => "#a78bfa",
            ColorRole::Accent => "#fb7185",
            ColorRole::Auxiliary => "#94a3b8",
            ColorRole::ShadedFill => "#3b82f6",
            ColorRole::PointFill => "#60a5fa",
            ColorRole::PointStroke => "#0f172a",
            ColorRole::LabelText => "#f1f5f9",
        },
    }
}

pub fn resolve_color<'a>(
    spec: &'a ColorSpec,
    theme: ThemeMode,
    overrides: Option<&'a PaletteOverrides>,
) -> &'a str {
    match spec {
        ColorSpec::Role(role) => {
            if let Some(ov) = overrides.and_then(|map| map.get(role))
                && !ov.is_empty()
            {
                return ov.as_str();
            }
            role_hex(*role, theme)
        }
        ColorSpec::Hex(hex) => hex.as_str(),
    }
}
