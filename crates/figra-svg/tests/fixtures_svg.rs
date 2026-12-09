use figra_scene::{Scene, ThemeMode};
use figra_svg::{SvgOptions, render_scene_svg};
use std::path::PathBuf;

#[test]
fn all_21_json_fixtures_render_to_clean_svg_in_light_and_dark_themes() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut files = Vec::new();
    for dir in ["golden", "calculus", "interactive", "subjects"] {
        for entry in std::fs::read_dir(base.join(dir)).expect("fixture dir exists") {
            let p = entry.unwrap().path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                files.push(p);
            }
        }
    }
    files.sort();
    assert_eq!(files.len(), 21);

    for path in files {
        let json = std::fs::read_to_string(&path).unwrap();
        for theme in [ThemeMode::Light, ThemeMode::Dark] {
            let scene = Scene::from_json_str(&json).unwrap();
            let svg = render_scene_svg(scene, Some(theme), &SvgOptions::default()).unwrap();
            assert!(svg.starts_with("<svg "), "{path:?} missing <svg");
            assert!(svg.ends_with("</svg>"), "{path:?} missing </svg>");
            assert!(!svg.contains("NaN"), "{path:?} contains NaN");
            assert!(!svg.contains("Infinity"), "{path:?} contains Infinity");
        }
    }
}
