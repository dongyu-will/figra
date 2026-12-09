use super::tokens::{
    parse_bool, parse_const_expr_f64, parse_expr_or_num, parse_f64, split_range_op,
    split_space_tokens, split_top_level, strip_call, strip_parens, unquote,
};
use crate::error::DslError;
use figra_scene::{AxesConfig, AxesMode, Camera3D, Projection3D, TickMark, TickSpec, Viewport};

pub(super) fn parse_size(rest: &str, line: usize, vp: &mut Viewport) -> Result<(), DslError> {
    let tokens: Vec<&str> = if rest.contains('x') && !rest.contains(' ') {
        rest.split('x').collect()
    } else {
        rest.split_whitespace().collect()
    };
    if tokens.len() != 2 {
        return Err(DslError::new(line, 1, "expected `size <width> <height>`"));
    }
    vp.width = parse_f64(tokens[0], line, "width")?;
    vp.height = parse_f64(tokens[1], line, "height")?;
    Ok(())
}

pub(super) fn parse_range(rest: &str, line: usize, vp: &mut Viewport) -> Result<(), DslError> {
    let tokens = split_space_tokens(rest);
    if tokens.is_empty() {
        return Err(DslError::new(
            line,
            1,
            "expected `auto` or `x lo..hi y lo..hi` after `range`",
        ));
    }
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i] {
            "auto" => {
                vp.auto_x = true;
                vp.auto_y = true;
            }
            "x" => {
                i += 1;
                let tok = tokens.get(i).ok_or_else(|| {
                    DslError::new(line, 1, "expected `lo..hi` or `auto` after `x`")
                })?;
                if *tok == "auto" {
                    vp.auto_x = true;
                } else {
                    let (a, b) = split_range_op(tok).ok_or_else(|| {
                        DslError::new(line, 1, format!("expected `lo..hi` or `auto`, got `{tok}`"))
                    })?;
                    vp.x_range = [
                        parse_const_expr_f64(a, line, "x_min")?,
                        parse_const_expr_f64(b, line, "x_max")?,
                    ];
                    vp.auto_x = false;
                }
            }
            "y" => {
                i += 1;
                let tok = tokens.get(i).ok_or_else(|| {
                    DslError::new(line, 1, "expected `lo..hi` or `auto` after `y`")
                })?;
                if *tok == "auto" {
                    vp.auto_y = true;
                } else {
                    let (a, b) = split_range_op(tok).ok_or_else(|| {
                        DslError::new(line, 1, format!("expected `lo..hi` or `auto`, got `{tok}`"))
                    })?;
                    vp.y_range = [
                        parse_const_expr_f64(a, line, "y_min")?,
                        parse_const_expr_f64(b, line, "y_max")?,
                    ];
                    vp.auto_y = false;
                }
            }
            "lock" | "aspect=lock" => vp.aspect_lock = true,
            "aspect=free" => vp.aspect_lock = false,
            other => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("unexpected token `{other}` in `range`"),
                )
                .with_hint("example: `range auto` or `range x -3..3 y -2..2 aspect=lock`"));
            }
        }
        i += 1;
    }
    Ok(())
}

pub(super) fn dsl_default_axes() -> AxesConfig {
    AxesConfig {
        mode: AxesMode::Cartesian2d,
        show_axes: true,
        grid: true,
        arrows: true,
        x_label: None,
        y_label: None,
        origin_label: None,
        x_ticks: TickSpec::None,
        y_ticks: TickSpec::None,
        font_size: 13.0,
    }
}

pub(super) fn parse_axes(rest: &str, line: usize) -> Result<Option<AxesConfig>, DslError> {
    let t = rest.trim();
    if t == "off" || t == "false" || t == "none" {
        return Ok(None);
    }
    let mut cfg = dsl_default_axes();
    for tok in split_space_tokens(t) {
        if tok == "numberline" || tok == "number_line" {
            cfg.mode = AxesMode::NumberLine;
            cfg.grid = false;
            cfg.y_label = None;
            continue;
        }
        if tok == "polar" {
            cfg.mode = AxesMode::Polar;
            cfg.grid = true;
            continue;
        }
        if tok == "on" || tok == "cartesian" {
            cfg.mode = AxesMode::Cartesian2d;
            continue;
        }
        let Some((k, v)) = tok.split_once('=') else {
            return Err(DslError::new(
                line,
                1,
                format!("unexpected token `{tok}` in `axes`"),
            ));
        };
        match k.trim() {
            "grid" => cfg.grid = parse_bool(v, line, "grid")?,
            "arrows" => cfg.arrows = parse_bool(v, line, "arrows")?,
            "x" => {
                let u = unquote(v);
                cfg.x_label = (!u.is_empty() && u != "none").then_some(u);
            }
            "y" => {
                let u = unquote(v);
                cfg.y_label = (!u.is_empty() && u != "none").then_some(u);
            }
            "origin" => {
                let u = unquote(v);
                cfg.origin_label = (!u.is_empty() && u != "none").then_some(u);
            }
            "xticks" => cfg.x_ticks = parse_ticks(v, line)?,
            "yticks" => cfg.y_ticks = parse_ticks(v, line)?,
            "ticks" => {
                let spec = parse_ticks(v, line)?;
                cfg.x_ticks = spec.clone();
                cfg.y_ticks = spec;
            }
            "font_size" => cfg.font_size = parse_f64(v, line, "font_size")?,
            other => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("unknown axes option `{other}`"),
                ));
            }
        }
    }
    Ok(Some(cfg))
}

pub(super) fn parse_ticks(v: &str, line: usize) -> Result<TickSpec, DslError> {
    let t = v.trim();
    if t == "auto" {
        return Ok(TickSpec::Auto);
    }
    if t == "none" || t == "off" {
        return Ok(TickSpec::None);
    }
    if t == "pi" {
        return Ok(TickSpec::Pi);
    }
    if let Some(inner) = strip_call(t, "step") {
        return Ok(TickSpec::Step(parse_const_expr_f64(inner, line, "step")?));
    }
    if let Some(inner) = strip_parens(t) {
        let mut marks = Vec::new();
        for item in split_top_level(inner, ',') {
            if item.is_empty() {
                continue;
            }
            if let Some((val_s, lbl_s)) = item.split_once(':') {
                marks.push(TickMark {
                    value: parse_expr_or_num(val_s),
                    label: Some(unquote(lbl_s)),
                });
            } else {
                marks.push(TickMark {
                    value: parse_expr_or_num(item),
                    label: None,
                });
            }
        }
        return Ok(TickSpec::Explicit(marks));
    }
    Err(DslError::new(line, 1, format!("invalid ticks `{t}`")))
}

pub(super) fn parse_camera3d(rest: &str, line: usize) -> Result<Camera3D, DslError> {
    let mut cam = Camera3D::default();
    for tok in split_space_tokens(rest) {
        if tok == "auto" {
            cam.auto_fit = true;
            continue;
        }
        let Some((k, v)) = tok.split_once('=') else {
            return Err(DslError::new(
                line,
                1,
                format!("expected `auto` or `key=value` in `camera`, got `{tok}`"),
            ));
        };
        match k.trim() {
            "auto" => cam.auto_fit = parse_bool(v, line, "auto")?,
            "yaw" => cam.yaw_deg = parse_f64(v, line, "yaw")?,
            "pitch" => cam.pitch_deg = parse_f64(v, line, "pitch")?,
            "zoom" => cam.zoom = parse_f64(v, line, "zoom")?,
            "axes" => cam.show_axes = parse_bool(v, line, "axes")?,
            "axis_len" => cam.axis_length = parse_f64(v, line, "axis_len")?,
            "proj" => {
                if v == "ortho" || v == "orthographic" {
                    cam.projection = Projection3D::Orthographic;
                } else if v == "persp" || v == "perspective" {
                    cam.projection = Projection3D::Perspective { distance: 10.0 };
                } else if let Some(d) = strip_call(v, "persp") {
                    cam.projection = Projection3D::Perspective {
                        distance: parse_f64(d, line, "distance")?,
                    };
                } else {
                    return Err(DslError::new(line, 1, format!("invalid proj `{v}`")));
                }
            }
            "target" => {
                let inner = strip_parens(v)
                    .ok_or_else(|| DslError::new(line, 1, "expected `target=(x,y,z)`"))?;
                let parts = split_top_level(inner, ',');
                if parts.len() != 3 {
                    return Err(DslError::new(line, 1, "expected 3 coordinates in target"));
                }
                cam.target = [
                    parse_f64(parts[0], line, "target.x")?,
                    parse_f64(parts[1], line, "target.y")?,
                    parse_f64(parts[2], line, "target.z")?,
                ];
            }
            other => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("unknown camera option `{other}`"),
                ));
            }
        }
    }
    Ok(cam)
}
