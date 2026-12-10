use crate::error::DslError;
use figra_scene::ExprOrNum;

pub(super) fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' && in_quotes {
            escaped = true;
            continue;
        }
        if b == b'"' {
            in_quotes = !in_quotes;
            continue;
        }
        if b == b'#' && !in_quotes && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return &line[..i];
        }
    }
    line
}

pub const MAX_BRACE_DEPTH: i32 = 16;

fn update_brace_depth(s: &str, depth: &mut i32, line_no: usize) -> Result<(), DslError> {
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes {
            if ch == '{' {
                *depth += 1;
                if *depth > MAX_BRACE_DEPTH {
                    return Err(DslError::new(
                        line_no,
                        1,
                        format!("brace nesting depth exceeds limit ({MAX_BRACE_DEPTH})"),
                    )
                    .with_code("E_RESOURCE_LIMIT")
                    .with_hint("simplify nested brace blocks"));
                }
            } else if ch == '}' {
                *depth -= 1;
                if *depth < 0 {
                    return Err(DslError::new(line_no, 1, "unexpected closing `}`"));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn preprocess_statements(source: &str) -> Result<Vec<(usize, String)>, DslError> {
    let mut stmts = Vec::new();
    let mut buf = String::new();
    let mut start_line = 1usize;
    let mut depth = 0_i32;

    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let clean = strip_comment(raw).trim();
        if clean.is_empty() && depth == 0 {
            continue;
        }
        if buf.is_empty() {
            start_line = line_no;
        } else if !clean.is_empty() {
            buf.push(' ');
        }
        buf.push_str(clean);
        update_brace_depth(clean, &mut depth, line_no)?;
        if depth == 0 && !buf.trim().is_empty() {
            stmts.push((start_line, std::mem::take(&mut buf)));
        }
    }

    if depth != 0 {
        return Err(
            DslError::new(start_line, 1, "unclosed `{` block").with_hint("add a matching `}`")
        );
    }
    Ok(stmts)
}

pub(super) fn strip_kw<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

pub(super) fn pop_delim(stack: &mut Vec<char>, closing: char) {
    match closing {
        ')' | ']' => {
            if matches!(stack.last(), Some('(' | '[')) {
                stack.pop();
            }
        }
        '}' => {
            if matches!(stack.last(), Some('{')) {
                stack.pop();
            }
        }
        _ => {}
    }
}

pub(super) fn split_top_level(s: &str, delim: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut stack: Vec<char> = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start = 0usize;

    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        match ch {
            '(' | '[' | '{' => stack.push(ch),
            ')' | ']' | '}' => pop_delim(&mut stack, ch),
            _ if ch == delim && stack.is_empty() => {
                out.push(s[start..i].trim());
                start = i + ch.len_utf8();
            }
            _ => {}
        }
    }
    out.push(s[start..].trim());
    out
}

pub(super) fn find_top_level_str(s: &str, pat: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let pbytes = pat.as_bytes();
    if pbytes.is_empty() || bytes.len() < pbytes.len() {
        return None;
    }
    let mut stack: Vec<char> = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;

    for i in 0..=bytes.len() - pbytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' && in_quotes {
            escaped = true;
            continue;
        }
        if b == b'"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        if stack.is_empty() && &bytes[i..i + pbytes.len()] == pbytes {
            return Some(i);
        }
        match b {
            b'(' | b'[' | b'{' => stack.push(b as char),
            b')' | b']' | b'}' => pop_delim(&mut stack, b as char),
            _ => {}
        }
    }
    None
}

pub(super) fn split_space_tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut stack: Vec<char> = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start: Option<usize> = None;

    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            if start.is_none() {
                start = Some(i);
            }
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        match ch {
            '(' | '[' | '{' => stack.push(ch),
            ')' | ']' | '}' => pop_delim(&mut stack, ch),
            _ => {}
        }
        if ch.is_whitespace() && stack.is_empty() {
            if let Some(st) = start.take() {
                out.push(&s[st..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

pub(super) fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        t.to_owned()
    }
}

pub(super) fn parse_f64(s: &str, line: usize, field: &str) -> Result<f64, DslError> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| DslError::new(line, 1, format!("invalid number `{s}` for `{field}`")))
}

pub(super) fn parse_bool(s: &str, line: usize, field: &str) -> Result<bool, DslError> {
    match s.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(DslError::new(
            line,
            1,
            format!("expected `true` or `false` for `{field}`, got `{s}`"),
        )),
    }
}

fn has_single_outer_parens(t: &str) -> bool {
    if !t.starts_with('(') || !t.ends_with(')') {
        return false;
    }
    let mut stack: Vec<char> = Vec::new();
    let mut in_quotes = false;
    let mut escaped = false;
    let last_idx = t.len().saturating_sub(1);
    for (i, ch) in t.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        match ch {
            '(' | '[' | '{' => stack.push(ch),
            ')' | ']' | '}' => {
                pop_delim(&mut stack, ch);
                if stack.is_empty() && i != last_idx {
                    return false;
                }
            }
            _ => {}
        }
    }
    !in_quotes && stack.is_empty()
}

pub(super) fn strip_call<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let t = s.trim();
    let rest = t.strip_prefix(name)?.trim_start();
    if !has_single_outer_parens(rest) {
        return None;
    }
    Some(&rest[1..rest.len() - 1])
}

pub(super) fn strip_parens(s: &str) -> Option<&str> {
    let t = s.trim();
    if !has_single_outer_parens(t) {
        return None;
    }
    Some(&t[1..t.len() - 1])
}

pub(super) fn parse_expr_or_num(s: &str) -> ExprOrNum {
    let t = unquote(s);
    if let Ok(v) = t.parse::<f64>()
        && v.is_finite()
    {
        ExprOrNum::Num(v)
    } else {
        ExprOrNum::Expr(t)
    }
}

pub(super) fn split_range_op(s: &str) -> Option<(&str, &str)> {
    let idx = find_top_level_str(s, "..")?;
    Some((s[..idx].trim(), s[idx + 2..].trim()))
}

pub(super) fn parse_const_expr_f64(s: &str, line: usize, field: &str) -> Result<f64, DslError> {
    let t = s.trim();
    if let Ok(v) = t.parse::<f64>()
        && v.is_finite()
    {
        return Ok(v);
    }
    let compiled = figra_expr::CompiledExpr::parse(t).map_err(|e| {
        let is_limit = matches!(e, figra_expr::ExprError::LimitExceeded(_));
        let err = DslError::new(
            line,
            1,
            format!("invalid constant expression `{t}` for `{field}`: {e}"),
        );
        if is_limit {
            err.with_code("E_RESOURCE_LIMIT")
                .with_hint("simplify or shorten the mathematical expression")
        } else {
            err.with_code("E_INVALID_EXPR")
        }
    })?;
    let val = compiled.eval(&figra_expr::EvalEnv::new());
    if !val.is_finite() {
        return Err(DslError::new(
            line,
            1,
            format!("expression `{t}` for `{field}` evaluated to non-finite value"),
        ));
    }
    Ok(val)
}

pub(super) fn parse_named_arg<'a>(args: &[&'a str], key: &str) -> Option<&'a str> {
    for arg in args {
        if let Some((k, v)) = arg.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim());
        }
    }
    None
}

pub(super) fn parse_named_range_pair(
    dom_str: &str,
    default_u: &str,
    default_v: &str,
    line: usize,
) -> Result<(String, [ExprOrNum; 2], String, [ExprOrNum; 2]), DslError> {
    let parts = split_top_level(dom_str, ',');
    if parts.len() == 1 {
        let rng = parts[0].trim();
        let (a, b) = split_range_op(rng).ok_or_else(|| {
            DslError::new(
                line,
                1,
                "expected `u=lo..hi, v=lo..hi` or shared `lo..hi` bounds",
            )
        })?;
        let pair = [parse_expr_or_num(a), parse_expr_or_num(b)];
        return Ok((
            default_u.to_owned(),
            pair.clone(),
            default_v.to_owned(),
            pair,
        ));
    }
    if parts.len() != 2 {
        return Err(DslError::new(
            line,
            1,
            "expected two domain bounds `u=lo..hi, v=lo..hi` or shared `lo..hi`",
        ));
    }
    let parse_one = |seg: &str, fallback_var: &str| -> Result<(String, [ExprOrNum; 2]), DslError> {
        let (var, rng) = if let Some((v, r)) = seg.split_once('=') {
            (v.trim().to_owned(), r.trim())
        } else {
            (fallback_var.to_owned(), seg.trim())
        };
        let (a, b) = split_range_op(rng).ok_or_else(|| {
            DslError::new(line, 1, format!("expected `lo..hi` range, got `{rng}`"))
        })?;
        Ok((var, [parse_expr_or_num(a), parse_expr_or_num(b)]))
    };
    let (u_var, u_range) = parse_one(parts[0], default_u)?;
    let (v_var, v_range) = parse_one(parts[1], default_v)?;
    Ok((u_var, u_range, v_var, v_range))
}
