use super::tokens::{
    parse_bool, parse_const_expr_f64, parse_expr_or_num, parse_f64, split_range_op,
    split_space_tokens, split_top_level, strip_call, strip_parens, unquote,
};
use crate::error::DslError;
use figra_scene::{
    AxesConfig, AxesMode, AxisScale, Camera3D, MAX_STEP_TITLE_BYTES, MAX_STEPS, NodeId,
    Projection3D, StepCameraOverride, StepParamOverride, StepRangeOverride, StepSpec, TickMark,
    TickSpec, Viewport,
};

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

fn apply_axis_range(
    tok: &str,
    axis_name: &str,
    line: usize,
    range: &mut [f64; 2],
    auto: &mut bool,
) -> Result<(), DslError> {
    if tok == "auto" {
        *auto = true;
        return Ok(());
    }
    let (a, b) = split_range_op(tok).ok_or_else(|| {
        DslError::new(
            line,
            1,
            format!("expected `{axis_name} lo..hi` or `auto`, got `{tok}`"),
        )
    })?;
    *range = [
        parse_const_expr_f64(a, line, &format!("{axis_name}_min"))?,
        parse_const_expr_f64(b, line, &format!("{axis_name}_max"))?,
    ];
    *auto = false;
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
                apply_axis_range(tok, "x", line, &mut vp.x_range, &mut vp.auto_x)?;
            }
            "y" => {
                i += 1;
                let tok = tokens.get(i).ok_or_else(|| {
                    DslError::new(line, 1, "expected `lo..hi` or `auto` after `y`")
                })?;
                apply_axis_range(tok, "y", line, &mut vp.y_range, &mut vp.auto_y)?;
            }
            tok if tok.starts_with("x=") => {
                apply_axis_range(&tok[2..], "x", line, &mut vp.x_range, &mut vp.auto_x)?;
            }
            tok if tok.starts_with("y=") => {
                apply_axis_range(&tok[2..], "y", line, &mut vp.y_range, &mut vp.auto_y)?;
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
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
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
    let mut labeled_preset = false;
    let mut has_x = false;
    let mut has_y = false;
    let mut has_origin = false;
    for tok in split_space_tokens(t) {
        match tok {
            "numberline" | "number_line" => {
                cfg.mode = AxesMode::NumberLine;
                cfg.grid = false;
                cfg.y_label = None;
                continue;
            }
            "polar" => {
                cfg.mode = AxesMode::Polar;
                cfg.grid = true;
                continue;
            }
            "on" | "cartesian" => {
                cfg.mode = AxesMode::Cartesian2d;
                continue;
            }
            "semilogx" => {
                cfg.mode = AxesMode::Cartesian2d;
                cfg.x_scale = AxisScale::Log10;
                cfg.y_scale = AxisScale::Linear;
                continue;
            }
            "semilogy" => {
                cfg.mode = AxesMode::Cartesian2d;
                cfg.x_scale = AxisScale::Linear;
                cfg.y_scale = AxisScale::Log10;
                continue;
            }
            "loglog" => {
                cfg.mode = AxesMode::Cartesian2d;
                cfg.x_scale = AxisScale::Log10;
                cfg.y_scale = AxisScale::Log10;
                continue;
            }
            "xy" | "labeled" => {
                labeled_preset = true;
                continue;
            }
            "grid" => {
                cfg.grid = true;
                continue;
            }
            "nogrid" => {
                cfg.grid = false;
                continue;
            }
            "ticks" => {
                cfg.x_ticks = TickSpec::Auto;
                cfg.y_ticks = TickSpec::Auto;
                continue;
            }
            "noticks" => {
                cfg.x_ticks = TickSpec::None;
                cfg.y_ticks = TickSpec::None;
                continue;
            }
            "arrows" => {
                cfg.arrows = true;
                continue;
            }
            "noarrows" => {
                cfg.arrows = false;
                continue;
            }
            _ => {}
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
                has_x = true;
                let u = unquote(v);
                cfg.x_label = (!u.is_empty() && u != "none").then_some(u);
            }
            "y" => {
                has_y = true;
                let u = unquote(v);
                cfg.y_label = (!u.is_empty() && u != "none").then_some(u);
            }
            "origin" => {
                has_origin = true;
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
            "xscale" => cfg.x_scale = parse_axis_scale(v, line, "xscale")?,
            "yscale" => cfg.y_scale = parse_axis_scale(v, line, "yscale")?,
            other => {
                return Err(DslError::new(
                    line,
                    1,
                    format!("unknown axes option `{other}`"),
                ));
            }
        }
    }
    if labeled_preset {
        if !has_x {
            cfg.x_label = Some("x".to_owned());
        }
        if cfg.mode == AxesMode::NumberLine {
            if !has_origin {
                cfg.origin_label = Some("0".to_owned());
            }
        } else {
            if !has_y {
                cfg.y_label = Some("y".to_owned());
            }
            if !has_origin {
                cfg.origin_label = Some("O".to_owned());
            }
        }
    }
    Ok(Some(cfg))
}

fn parse_axis_scale(v: &str, line: usize, key: &str) -> Result<AxisScale, DslError> {
    match v.trim() {
        "linear" => Ok(AxisScale::Linear),
        "log" | "log10" => Ok(AxisScale::Log10),
        other => Err(DslError::new(
            line,
            1,
            format!("invalid {key} `{other}` (expected `linear` or `log10`)"),
        )),
    }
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
        match tok {
            "auto" => {
                cam.auto_fit = true;
                continue;
            }
            "axes" => {
                cam.show_axes = true;
                continue;
            }
            "noaxes" => {
                cam.show_axes = false;
                continue;
            }
            "ortho" | "orthographic" => {
                cam.projection = Projection3D::Orthographic;
                continue;
            }
            "persp" | "perspective" => {
                cam.projection = Projection3D::Perspective { distance: 10.0 };
                continue;
            }
            _ => {}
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

fn find_closing_quote(s: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
        if i == 0 {
            continue;
        }
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return Some(i);
        }
    }
    None
}

fn parse_focus_list(raw: &str, line: usize) -> Result<Vec<NodeId>, DslError> {
    let inner = raw
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(raw)
        .trim();
    if inner.is_empty() {
        return Err(
            DslError::new(line, 1, "`focus=` requires at least one node ID")
                .with_code("E_INVALID_VALUE"),
        );
    }
    let mut out = Vec::new();
    for part in split_top_level(inner, ',') {
        let id = part.trim();
        if id.is_empty() || id.chars().any(char::is_whitespace) {
            return Err(
                DslError::new(line, 1, format!("invalid node ID `{id}` in `focus=`"))
                    .with_code("E_INVALID_VALUE"),
            );
        }
        out.push(NodeId(id.to_owned()));
    }
    Ok(out)
}

fn starts_step_clause(s: &str) -> bool {
    let t = s.trim_start();
    if t.starts_with('"') || t.starts_with("focus=") {
        return true;
    }
    for kw in ["set", "range", "camera"] {
        if let Some(rest) = t.strip_prefix(kw)
            && (rest.starts_with('(')
                || (rest.starts_with(char::is_whitespace) && !rest.trim_start().is_empty()))
        {
            return true;
        }
    }
    false
}

fn strip_step_clause_kw<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    if rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == '(') {
        Some(rest.trim_start())
    } else {
        None
    }
}

fn scan_unparen_clause_end(s: &str) -> (&str, &str) {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let bytes = s.as_bytes();
    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_quotes {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }
        match ch {
            '"' => {
                if paren == 0 && bracket == 0 {
                    return (&s[..i], &s[i..]);
                }
                in_quotes = true;
            }
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            '[' => bracket += 1,
            ']' => bracket = (bracket - 1).max(0),
            c if paren == 0 && bracket == 0 && (c.is_whitespace() || c == ',') => {
                let mut next = i + c.len_utf8();
                while next < bytes.len()
                    && (bytes[next].is_ascii_whitespace() || bytes[next] == b',')
                {
                    next += 1;
                }
                if starts_step_clause(&s[next..]) {
                    return (&s[..i], &s[next..]);
                }
            }
            _ => {}
        }
    }
    (s, "")
}

fn extract_clause_body<'a>(
    after_kw: &'a str,
    kw: &str,
    line: usize,
) -> Result<(&'a str, &'a str), DslError> {
    if let Some(after_open) = after_kw.strip_prefix('(') {
        let mut depth = 1i32;
        let mut in_quotes = false;
        let mut escaped = false;
        for (i, ch) in after_open.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if in_quotes {
                if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_quotes = false;
                }
                continue;
            }
            match ch {
                '"' => in_quotes = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok((after_open[..i].trim(), after_open[i + 1..].trim()));
                    }
                }
                _ => {}
            }
        }
        return Err(
            DslError::new(line, 1, format!("unclosed `(` in `{kw}` clause"))
                .with_code("E_DSL_SYNTAX"),
        );
    }
    let (raw, rest) = scan_unparen_clause_end(after_kw);
    Ok((
        raw.trim_end_matches(|c: char| c.is_whitespace() || c == ',')
            .trim(),
        rest,
    ))
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
}

fn looks_like_inline_assign(s: &str) -> bool {
    let mut chars = s.char_indices();
    let Some((_, first)) = chars.next() else {
        return false;
    };
    if !is_ident_start(first) {
        return false;
    }
    for (idx, ch) in chars {
        if ch == '=' {
            return !s[idx + 1..].starts_with('=');
        }
        if !is_ident_char(ch) {
            return false;
        }
    }
    false
}

fn split_space_assignments(seg: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut prev_ws = false;
    for (i, ch) in seg.char_indices() {
        match ch {
            '(' => paren += 1,
            ')' => paren = (paren - 1).max(0),
            '[' => bracket += 1,
            ']' => bracket = (bracket - 1).max(0),
            c if paren == 0 && bracket == 0 && c.is_whitespace() => {
                prev_ws = true;
                continue;
            }
            _ => {
                if paren == 0 && bracket == 0 && prev_ws && looks_like_inline_assign(&seg[i..]) {
                    let piece = seg[start..i].trim();
                    if !piece.is_empty() {
                        parts.push(piece);
                    }
                    start = i;
                }
            }
        }
        prev_ws = false;
    }
    let tail = seg[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn parse_step_set_clause(
    body: &str,
    line: usize,
    out: &mut Vec<StepParamOverride>,
) -> Result<(), DslError> {
    if body.is_empty() {
        return Err(
            DslError::new(line, 1, "`set` requires `<param>=<value>` assignments")
                .with_code("E_DSL_SYNTAX"),
        );
    }
    for seg in split_top_level(body, ',') {
        let seg_t = seg.trim();
        if seg_t.is_empty() {
            continue;
        }
        for assign in split_space_assignments(seg_t) {
            let Some((lhs, rhs)) = assign.split_once('=') else {
                return Err(DslError::new(
                    line,
                    1,
                    format!("expected `<param>=<value>` in `set`, got `{assign}`"),
                )
                .with_code("E_DSL_SYNTAX"));
            };
            let param = lhs.trim();
            let val_str = rhs.trim();
            if param.is_empty() || val_str.is_empty() || param.chars().any(char::is_whitespace) {
                return Err(DslError::new(
                    line,
                    1,
                    format!("invalid assignment `{assign}` in `set`"),
                )
                .with_code("E_INVALID_VALUE"));
            }
            if out.iter().any(|p| p.param.0 == param) {
                return Err(
                    DslError::new(line, 1, format!("duplicate param `{param}` in `step`"))
                        .with_code("E_DSL_SYNTAX"),
                );
            }
            let value = parse_const_expr_f64(val_str, line, param)?;
            out.push(StepParamOverride {
                param: NodeId(param.to_owned()),
                value,
            });
        }
    }
    if out.is_empty() {
        return Err(
            DslError::new(line, 1, "`set` requires `<param>=<value>` assignments")
                .with_code("E_DSL_SYNTAX"),
        );
    }
    Ok(())
}

fn parse_step_range_clause(body: &str, line: usize) -> Result<StepRangeOverride, DslError> {
    if body.is_empty() {
        return Err(
            DslError::new(line, 1, "`range` requires `x=lo..hi` and/or `y=lo..hi`")
                .with_code("E_DSL_SYNTAX"),
        );
    }
    let mut x_range: Option<[f64; 2]> = None;
    let mut y_range: Option<[f64; 2]> = None;
    for comma_part in split_top_level(body, ',') {
        let tokens = split_space_tokens(comma_part.trim());
        let mut i = 0;
        while i < tokens.len() {
            let tok = tokens[i];
            if tok == "x" {
                i += 1;
                let rng = tokens.get(i).ok_or_else(|| {
                    DslError::new(line, 1, "expected `lo..hi` after `x` in step `range`")
                        .with_code("E_DSL_SYNTAX")
                })?;
                let mut auto = false;
                let mut vals = [0.0; 2];
                apply_axis_range(rng, "x", line, &mut vals, &mut auto)?;
                if auto {
                    return Err(
                        DslError::new(line, 1, "step `range` does not accept `auto`")
                            .with_code("E_INVALID_VALUE"),
                    );
                }
                x_range = Some(vals);
            } else if tok == "y" {
                i += 1;
                let rng = tokens.get(i).ok_or_else(|| {
                    DslError::new(line, 1, "expected `lo..hi` after `y` in step `range`")
                        .with_code("E_DSL_SYNTAX")
                })?;
                let mut auto = false;
                let mut vals = [0.0; 2];
                apply_axis_range(rng, "y", line, &mut vals, &mut auto)?;
                if auto {
                    return Err(
                        DslError::new(line, 1, "step `range` does not accept `auto`")
                            .with_code("E_INVALID_VALUE"),
                    );
                }
                y_range = Some(vals);
            } else if let Some(rng) = tok.strip_prefix("x=") {
                let mut auto = false;
                let mut vals = [0.0; 2];
                apply_axis_range(rng, "x", line, &mut vals, &mut auto)?;
                if auto {
                    return Err(
                        DslError::new(line, 1, "step `range` does not accept `auto`")
                            .with_code("E_INVALID_VALUE"),
                    );
                }
                x_range = Some(vals);
            } else if let Some(rng) = tok.strip_prefix("y=") {
                let mut auto = false;
                let mut vals = [0.0; 2];
                apply_axis_range(rng, "y", line, &mut vals, &mut auto)?;
                if auto {
                    return Err(
                        DslError::new(line, 1, "step `range` does not accept `auto`")
                            .with_code("E_INVALID_VALUE"),
                    );
                }
                y_range = Some(vals);
            } else {
                return Err(DslError::new(
                    line,
                    1,
                    format!("unexpected token `{tok}` in step `range`"),
                )
                .with_code("E_UNKNOWN_OPTION"));
            }
            i += 1;
        }
    }
    if x_range.is_none() && y_range.is_none() {
        return Err(
            DslError::new(line, 1, "`range` requires `x=lo..hi` and/or `y=lo..hi`")
                .with_code("E_DSL_SYNTAX"),
        );
    }
    Ok(StepRangeOverride { x_range, y_range })
}

fn parse_step_camera_clause(body: &str, line: usize) -> Result<StepCameraOverride, DslError> {
    if body.is_empty() {
        return Err(DslError::new(
            line,
            1,
            "`camera` requires `yaw=..`, `pitch=..`, or `zoom=..`",
        )
        .with_code("E_DSL_SYNTAX"));
    }
    let mut yaw_deg = None;
    let mut pitch_deg = None;
    let mut zoom = None;
    for comma_part in split_top_level(body, ',') {
        let trimmed = comma_part.trim();
        if trimmed.is_empty() {
            continue;
        }
        for assign in split_space_assignments(trimmed) {
            let Some((k, v)) = assign.split_once('=') else {
                return Err(DslError::new(
                    line,
                    1,
                    format!("expected `yaw=..|pitch=..|zoom=..` in step `camera`, got `{assign}`"),
                )
                .with_code("E_DSL_SYNTAX"));
            };
            match k.trim() {
                "yaw" => yaw_deg = Some(parse_const_expr_f64(v.trim(), line, "yaw")?),
                "pitch" => pitch_deg = Some(parse_const_expr_f64(v.trim(), line, "pitch")?),
                "zoom" => zoom = Some(parse_const_expr_f64(v.trim(), line, "zoom")?),
                other => {
                    return Err(DslError::new(
                        line,
                        1,
                        format!("unknown option `{other}` in step `camera`"),
                    )
                    .with_code("E_UNKNOWN_OPTION"));
                }
            }
        }
    }
    if yaw_deg.is_none() && pitch_deg.is_none() && zoom.is_none() {
        return Err(DslError::new(
            line,
            1,
            "`camera` requires `yaw=..`, `pitch=..`, or `zoom=..`",
        )
        .with_code("E_DSL_SYNTAX"));
    }
    Ok(StepCameraOverride {
        yaw_deg,
        pitch_deg,
        zoom,
    })
}

pub(super) fn parse_step_directive(rest: &str, line: usize) -> Result<StepSpec, DslError> {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return Err(DslError::new(
            line,
            1,
            "expected `step <n> [\"title\"] [set ...] [range ...] [camera ...] [focus=a,b]`",
        )
        .with_code("E_DSL_SYNTAX"));
    }
    let num_end = trimmed
        .find(|c: char| c.is_whitespace() || c == ',')
        .unwrap_or(trimmed.len());
    let num_tok = &trimmed[..num_end];
    let step = num_tok.parse::<u32>().map_err(|_| {
        DslError::new(
            line,
            1,
            format!("invalid step number `{num_tok}` (expected integer in 1..={MAX_STEPS})"),
        )
        .with_code("E_INVALID_VALUE")
    })?;
    if step == 0 || step > MAX_STEPS as u32 {
        return Err(DslError::new(
            line,
            1,
            format!("step `{step}` out of range (expected 1..={MAX_STEPS})"),
        )
        .with_code("E_INVALID_VALUE"));
    }

    let mut tail = trimmed[num_end..]
        .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
        .trim();
    let mut title: Option<String> = None;
    let mut focus: Vec<NodeId> = Vec::new();
    let mut params: Vec<StepParamOverride> = Vec::new();
    let mut range: Option<StepRangeOverride> = None;
    let mut camera: Option<StepCameraOverride> = None;

    while !tail.is_empty() {
        if tail.starts_with('"') {
            if title.is_some() {
                return Err(
                    DslError::new(line, 1, "duplicate title in `step` directive")
                        .with_code("E_DSL_SYNTAX"),
                );
            }
            let close_idx = find_closing_quote(tail).ok_or_else(|| {
                DslError::new(line, 1, "unterminated string literal in `step`")
                    .with_code("E_DSL_SYNTAX")
            })?;
            let parsed_title = unquote(&tail[..=close_idx]);
            if parsed_title.len() > MAX_STEP_TITLE_BYTES {
                return Err(DslError::new(
                    line,
                    1,
                    format!(
                        "step title length {} bytes exceeds limit ({MAX_STEP_TITLE_BYTES})",
                        parsed_title.len()
                    ),
                )
                .with_code("E_RESOURCE_LIMIT"));
            }
            title = Some(parsed_title);
            tail = tail[close_idx + 1..]
                .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
                .trim();
        } else if let Some(after_focus) = tail.strip_prefix("focus=") {
            if !focus.is_empty() {
                return Err(
                    DslError::new(line, 1, "duplicate `focus=` in `step` directive")
                        .with_code("E_DSL_SYNTAX"),
                );
            }
            let after_focus = after_focus.trim_start();
            let (raw_list, next_tail) = if after_focus.starts_with('[') {
                let Some(close_br) = after_focus.find(']') else {
                    return Err(DslError::new(line, 1, "unclosed `[` in `focus=`")
                        .with_code("E_DSL_SYNTAX"));
                };
                (&after_focus[..=close_br], &after_focus[close_br + 1..])
            } else {
                scan_unparen_clause_end(after_focus)
            };
            let list_trimmed = raw_list.trim_end_matches(|c: char| c.is_whitespace() || c == ',');
            focus = parse_focus_list(list_trimmed, line)?;
            tail = next_tail
                .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
                .trim();
        } else if let Some(after_set) = strip_step_clause_kw(tail, "set") {
            let (body, next_tail) = extract_clause_body(after_set, "set", line)?;
            parse_step_set_clause(body, line, &mut params)?;
            tail = next_tail
                .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
                .trim();
        } else if let Some(after_range) = strip_step_clause_kw(tail, "range") {
            if range.is_some() {
                return Err(
                    DslError::new(line, 1, "duplicate `range` in `step` directive")
                        .with_code("E_DSL_SYNTAX"),
                );
            }
            let (body, next_tail) = extract_clause_body(after_range, "range", line)?;
            range = Some(parse_step_range_clause(body, line)?);
            tail = next_tail
                .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
                .trim();
        } else if let Some(after_cam) = strip_step_clause_kw(tail, "camera") {
            if camera.is_some() {
                return Err(
                    DslError::new(line, 1, "duplicate `camera` in `step` directive")
                        .with_code("E_DSL_SYNTAX"),
                );
            }
            let (body, next_tail) = extract_clause_body(after_cam, "camera", line)?;
            camera = Some(parse_step_camera_clause(body, line)?);
            tail = next_tail
                .trim_start_matches(|c: char| c.is_whitespace() || c == ',')
                .trim();
        } else {
            return Err(
                DslError::new(line, 1, format!("unexpected clause `{tail}` in `step`"))
                    .with_code("E_UNKNOWN_OPTION")
                    .with_hint(
                        "expected `step <n> [\"title\"] [set ...] [range ...] [camera ...] [focus=id1,id2]`",
                    ),
            );
        }
    }

    Ok(StepSpec {
        step,
        title,
        focus,
        params,
        range,
        camera,
    })
}
