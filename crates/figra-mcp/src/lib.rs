#![forbid(unsafe_code)]

use figra_cli::{RenderTarget, evaluate_dsl_item, render_source_to_svg_with_target};
use figra_core::QualityStatus;
use figra_dsl::compile_dsl_with_diagnostics;
use figra_scene::{MAX_STEPS, ThemeMode};
use figra_svg::{LabelVisibility, SvgLabelMode, SvgOptions};
use serde_json::{Map, Value, json};
use std::io::{BufRead, Write};

const LLMS_SPEC: &str = include_str!("../llms.txt");
const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-03-26", "2024-11-05"];
pub const MAX_MCP_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_OVERSIZED_DRAIN_BYTES: usize = 16 * 1024 * 1024;
const OVERSIZED_ID_PREFIX_BYTES: usize = 4096;

fn jsonrpc_ok(id: Value, result: Value) -> String {
    serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    }))
    .expect("json serialization")
}

fn jsonrpc_err(id: Value, code: i64, message: impl Into<String>) -> String {
    serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        },
    }))
    .expect("json serialization")
}

fn tool_result(text: String, structured: Value, is_error: bool) -> Value {
    let mut obj = Map::new();
    obj.insert(
        "content".to_owned(),
        json!([{ "type": "text", "text": text }]),
    );
    obj.insert("structuredContent".to_owned(), structured);
    if is_error {
        obj.insert("isError".to_owned(), Value::Bool(true));
    }
    Value::Object(obj)
}

fn extract_section(section: &str) -> Result<&'static str, String> {
    if section == "all" {
        return Ok(LLMS_SPEC);
    }
    if section == "2d" {
        let Some(start) = LLMS_SPEC.find("### 2D Curves, Regions & Calculus") else {
            return Ok(LLMS_SPEC);
        };
        let rest = &LLMS_SPEC[start..];
        let end = rest
            .find("### 3D Surfaces, Solids, Curves & Projections")
            .or_else(|| rest.find("\n## "))
            .unwrap_or(rest.len());
        return Ok(rest[..end].trim_end());
    }
    let needle = match section {
        "rules" => "## 2. Golden Rules",
        "3d" => "### 3D Surfaces, Solids, Curves & Projections",
        "examples" => "## 4. Complete Runnable Examples",
        "audit" => "## 6. Deterministic Audit & Self-Correction Loop",
        other => return Err(format!("unknown spec section `{other}`")),
    };
    let Some(start) = LLMS_SPEC.find(needle) else {
        return Ok(LLMS_SPEC);
    };
    let rest = &LLMS_SPEC[start..];
    let is_h3 = needle.starts_with("### ");
    let mut offset = 0usize;
    for (idx, line) in rest.split_inclusive('\n').enumerate() {
        if idx > 0 {
            let stop = if is_h3 {
                line.starts_with("## ") || line.starts_with("### ")
            } else {
                line.starts_with("## ")
            };
            if stop {
                return Ok(rest[..offset].trim_end());
            }
        }
        offset += line.len();
    }
    Ok(rest.trim_end())
}

fn optional_str_arg<'a>(
    args: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, (i64, String)> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err((-32602, format!("invalid `{key}` (expected string)"))),
    }
}

fn optional_bool_arg(args: &Map<String, Value>, key: &str) -> Result<bool, (i64, String)> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err((-32602, format!("invalid `{key}` (expected boolean)"))),
    }
}

fn optional_usize_arg(
    args: &Map<String, Value>,
    key: &str,
    min: usize,
    max: usize,
) -> Result<Option<usize>, (i64, String)> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            let Some(v) = n.as_u64() else {
                return Err((
                    -32602,
                    format!("invalid `{key}` (expected integer in {min}..={max})"),
                ));
            };
            let v_usize = usize::try_from(v).map_err(|_| {
                (
                    -32602,
                    format!("invalid `{key}` (expected integer in {min}..={max})"),
                )
            })?;
            if v_usize < min || v_usize > max {
                return Err((
                    -32602,
                    format!("`{key}` out of range (expected {min}..={max})"),
                ));
            }
            Ok(Some(v_usize))
        }
        Some(_) => Err((
            -32602,
            format!("invalid `{key}` (expected integer in {min}..={max})"),
        )),
    }
}

fn optional_steps_array_arg(
    args: &Map<String, Value>,
    key: &str,
) -> Result<Option<Vec<u32>>, (i64, String)> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(arr)) => {
            if arr.is_empty() {
                return Err((-32602, format!("`{key}` must not be empty")));
            }
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(v) = item.as_u64() else {
                    return Err((
                        -32602,
                        format!("invalid item in `{key}` (expected integer in 1..={MAX_STEPS})"),
                    ));
                };
                if v == 0 || v > MAX_STEPS as u64 {
                    return Err((
                        -32602,
                        format!("step `{v}` in `{key}` out of range (expected 1..={MAX_STEPS})"),
                    ));
                }
                out.push(v as u32);
            }
            Ok(Some(out))
        }
        Some(_) => Err((-32602, format!("invalid `{key}` (expected integer array)"))),
    }
}

fn handle_tool_call(name: &str, args: &Map<String, Value>) -> Result<Value, (i64, String)> {
    match name {
        "figra_compile" => {
            let dsl = args
                .get("dsl")
                .and_then(Value::as_str)
                .ok_or((-32602, "missing required string argument `dsl`".to_owned()))?;
            let report = compile_dsl_with_diagnostics(dsl);
            let structured = serde_json::to_value(&report)
                .map_err(|e| (-32603, format!("serialization error: {e}")))?;
            let summary = if report.ok {
                let n = report.scene.as_ref().map_or(0, |s| s.nodes.len());
                format!("Compiled successfully ({n} nodes).")
            } else {
                serde_json::to_string_pretty(&report.errors).unwrap_or_default()
            };
            Ok(tool_result(summary, structured, !report.ok))
        }
        "figra_audit" => {
            let dsl = args
                .get("dsl")
                .and_then(Value::as_str)
                .ok_or((-32602, "missing required string argument `dsl`".to_owned()))?;
            let report = evaluate_dsl_item("mcp_diagram", None, dsl);
            let is_err = !report.compile_ok
                || !report.runtime_ok
                || report.quality_status == Some(QualityStatus::Fail);
            let structured = serde_json::to_value(&report)
                .map_err(|e| (-32603, format!("serialization error: {e}")))?;
            let text = if let Some(prompt) = &report.self_correction_prompt {
                prompt.clone()
            } else {
                serde_json::to_string_pretty(&structured).unwrap_or_default()
            };
            Ok(tool_result(text, structured, is_err))
        }
        "figra_render_svg" => {
            let source = args.get("source").and_then(Value::as_str).ok_or((
                -32602,
                "missing required string argument `source`".to_owned(),
            ))?;
            let is_json = match optional_str_arg(args, "format")? {
                None | Some("dsl") => false,
                Some("json") => true,
                Some(other) => {
                    return Err((
                        -32602,
                        format!("invalid format `{other}` (expected `dsl` or `json`)"),
                    ));
                }
            };
            let theme = match optional_str_arg(args, "theme")? {
                None => None,
                Some("light") => Some(ThemeMode::Light),
                Some("dark") => Some(ThemeMode::Dark),
                Some(other) => {
                    return Err((
                        -32602,
                        format!("invalid theme `{other}` (expected `light` or `dark`)"),
                    ));
                }
            };
            let transparent = optional_bool_arg(args, "transparent")?;
            let raw_latex = optional_bool_arg(args, "raw_latex")?;
            let labels = match optional_str_arg(args, "labels")? {
                None | Some("all") => LabelVisibility::All,
                Some("axes") => LabelVisibility::Axes,
                Some("none" | "off") => LabelVisibility::None,
                Some(other) => {
                    return Err((
                        -32602,
                        format!("invalid labels `{other}` (expected `all`, `axes`, or `none`)"),
                    ));
                }
            };
            let strict = optional_bool_arg(args, "strict")?;
            let title = optional_str_arg(args, "title")?.map(str::to_owned);
            let step = optional_usize_arg(args, "step", 1, MAX_STEPS)?.map(|v| v as u32);
            let storyboard = optional_bool_arg(args, "storyboard")?;
            let columns = optional_usize_arg(args, "columns", 1, 6)?;
            let steps = optional_steps_array_arg(args, "steps")?;

            if step.is_some() && storyboard {
                return Err((
                    -32602,
                    "`step` and `storyboard` cannot both be specified".to_owned(),
                ));
            }
            if !storyboard && (columns.is_some() || steps.is_some()) {
                return Err((
                    -32602,
                    "`columns` and `steps` require `storyboard: true`".to_owned(),
                ));
            }

            let target = if let Some(s) = step {
                RenderTarget::Step(s)
            } else if storyboard {
                RenderTarget::Storyboard { steps, columns }
            } else {
                RenderTarget::Final
            };

            let svg_options = SvgOptions {
                title,
                background: !transparent,
                labels,
                label_mode: if raw_latex {
                    SvgLabelMode::RawLatex
                } else {
                    SvgLabelMode::UnicodeText
                },
                ..Default::default()
            };

            match render_source_to_svg_with_target(source, is_json, theme, &svg_options, &target) {
                Ok(rendered) => {
                    let failed_strict = strict && rendered.quality.status == QualityStatus::Fail;
                    let mut structured_obj = json!({
                        "svg": rendered.svg,
                        "quality": rendered.quality,
                        "self_correction_prompt": rendered.self_correction_prompt,
                    });
                    if storyboard {
                        structured_obj["frame_count"] = json!(rendered.frame_count);
                        structured_obj["step_qualities"] = json!(rendered.step_qualities);
                    }
                    if failed_strict {
                        let msg = rendered
                            .self_correction_prompt
                            .clone()
                            .unwrap_or_else(|| "Diagram failed strict quality audit".to_owned());
                        Ok(tool_result(msg, structured_obj, true))
                    } else {
                        Ok(tool_result(rendered.svg, structured_obj, false))
                    }
                }
                Err(err_prompt) => Ok(tool_result(
                    err_prompt.clone(),
                    json!({ "error": err_prompt }),
                    true,
                )),
            }
        }
        "figra_dsl_spec" => {
            let section = optional_str_arg(args, "section")?.unwrap_or("all");
            let text = extract_section(section).map_err(|msg| (-32602, msg))?;
            Ok(tool_result(
                text.to_owned(),
                json!({ "section": section, "content": text }),
                false,
            ))
        }
        other => Err((-32602, format!("unknown tool `{other}`"))),
    }
}

fn tools_list_payload() -> Value {
    json!({
        "tools": [
            {
                "name": "figra_compile",
                "description": "Compile Figra DSL source to Scene JSON and collect structured diagnostics and edit-distance suggestions.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "dsl": { "type": "string", "description": "Figra DSL source code." }
                    },
                    "required": ["dsl"],
                    "additionalProperties": false
                }
            },
            {
                "name": "figra_audit",
                "description": "Compile, evaluate, and run the 8-check deterministic Figra quality audit (auditing every step frame when steps are defined); returns QualityReport and self_correction_prompt on failure.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "dsl": { "type": "string", "description": "Figra DSL source code." }
                    },
                    "required": ["dsl"],
                    "additionalProperties": false
                }
            },
            {
                "name": "figra_render_svg",
                "description": "Render Figra DSL or Scene JSON directly into standalone SVG (or a multi-panel storyboard SVG grid when storyboard=true) with deterministic quality checks.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "source": { "type": "string", "description": "Figra DSL or Scene JSON text." },
                        "format": { "type": "string", "enum": ["dsl", "json"], "description": "Input format (default: dsl)." },
                        "theme": { "type": "string", "enum": ["light", "dark"], "description": "Target color theme." },
                        "transparent": { "type": "boolean", "description": "Omit canvas background rectangle." },
                        "title": { "type": "string", "description": "Optional SVG <title>." },
                        "raw_latex": { "type": "boolean", "description": "Keep raw LaTeX text instead of Unicode conversion." },
                        "labels": { "type": "string", "enum": ["all", "axes", "none"], "description": "Filter rendered labels (default: all)." },
                        "strict": { "type": "boolean", "description": "Treat quality fail status as a tool error." },
                        "step": { "type": "integer", "minimum": 1, "description": "Render a single step frame (1..=max_step)." },
                        "storyboard": { "type": "boolean", "description": "Render all (or selected) steps as a multi-panel storyboard SVG grid." },
                        "columns": { "type": "integer", "minimum": 1, "maximum": 6, "description": "Grid column count when storyboard=true." },
                        "steps": {
                            "type": "array",
                            "items": { "type": "integer", "minimum": 1 },
                            "description": "Optional subset of step numbers when storyboard=true."
                        }
                    },
                    "required": ["source"],
                    "additionalProperties": false
                }
            },
            {
                "name": "figra_dsl_spec",
                "description": "Retrieve the compact Figra DSL syntax specification, golden rules, examples, and self-correction guide.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "section": {
                            "type": "string",
                            "enum": ["all", "rules", "2d", "3d", "examples", "audit"],
                            "description": "Optional section filter (default: all)."
                        }
                    },
                    "additionalProperties": false
                }
            }
        ]
    })
}

enum BoundedLine {
    Eof,
    Line(String),
    Oversized {
        bytes: usize,
        drained_to_newline: bool,
        id: Option<Value>,
    },
    InvalidUtf8(std::string::FromUtf8Error),
}

fn parse_json_string_end(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some(i + 1),
            b'\\' => {
                i += 2;
            }
            0x00..=0x1f => return None,
            _ => i += 1,
        }
    }
    None
}

fn skip_json_value_end(bytes: &[u8], start: usize) -> Option<usize> {
    let &first = bytes.get(start)?;
    match first {
        b'"' => parse_json_string_end(bytes, start),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut i = start;
            while i < bytes.len() {
                match bytes[i] {
                    b'"' => i = parse_json_string_end(bytes, i)?,
                    b'{' | b'[' => {
                        depth += 1;
                        i += 1;
                    }
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        i += 1;
                        if depth == 0 {
                            return Some(i);
                        }
                    }
                    _ => i += 1,
                }
            }
            None
        }
        _ => {
            let mut i = start;
            while i < bytes.len()
                && !matches!(bytes[i], b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n')
            {
                i += 1;
            }
            if i == start { None } else { Some(i) }
        }
    }
}

fn extract_top_level_jsonrpc_id(prefix: &[u8]) -> Option<Value> {
    let mut i = 0usize;
    let skip_ws = |idx: &mut usize| {
        while *idx < prefix.len() && prefix[*idx].is_ascii_whitespace() {
            *idx += 1;
        }
    };
    skip_ws(&mut i);
    if prefix.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    loop {
        skip_ws(&mut i);
        if i >= prefix.len() || prefix[i] == b'}' {
            return None;
        }
        let key_end = parse_json_string_end(prefix, i)?;
        let key: String = serde_json::from_slice(&prefix[i..key_end]).ok()?;
        i = key_end;
        skip_ws(&mut i);
        if prefix.get(i) != Some(&b':') {
            return None;
        }
        i += 1;
        skip_ws(&mut i);
        let val_start = i;
        let val_end = skip_json_value_end(prefix, val_start)?;
        if key == "id" {
            let v: Value = serde_json::from_slice(&prefix[val_start..val_end]).ok()?;
            return match v {
                Value::Number(_) | Value::String(_) => Some(v),
                _ => None,
            };
        }
        i = val_end;
        skip_ws(&mut i);
        if prefix.get(i) == Some(&b',') {
            i += 1;
        } else {
            return None;
        }
    }
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
    max_drain_bytes: usize,
) -> std::io::Result<BoundedLine> {
    let mut buf = Vec::new();
    let mut id_prefix = Vec::with_capacity(OVERSIZED_ID_PREFIX_BYTES);
    let mut total_bytes = 0usize;
    let mut oversized = false;
    let mut found_newline = false;

    loop {
        let available = match reader.fill_buf() {
            Ok(chunk) => chunk,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            if total_bytes == 0 {
                return Ok(BoundedLine::Eof);
            }
            break;
        }

        let (slice, hit_nl, to_consume) = match available.iter().position(|&b| b == b'\n') {
            Some(pos) => (&available[..pos], true, pos + 1),
            None => (available, false, available.len()),
        };

        if id_prefix.len() < OVERSIZED_ID_PREFIX_BYTES {
            let take = slice.len().min(OVERSIZED_ID_PREFIX_BYTES - id_prefix.len());
            id_prefix.extend_from_slice(&slice[..take]);
        }

        total_bytes = total_bytes.saturating_add(slice.len());
        if !oversized {
            if buf.len().saturating_add(slice.len()) > max_bytes.saturating_add(1) {
                oversized = true;
                buf.clear();
                buf.shrink_to_fit();
            } else {
                buf.extend_from_slice(slice);
            }
        }

        reader.consume(to_consume);

        if hit_nl {
            found_newline = true;
            break;
        }

        if oversized && total_bytes >= max_drain_bytes {
            break;
        }
    }

    if !oversized {
        if found_newline && buf.last() == Some(&b'\r') {
            buf.pop();
            total_bytes = total_bytes.saturating_sub(1);
        }
        if buf.len() > max_bytes {
            oversized = true;
            buf.clear();
        }
    }

    if oversized {
        return Ok(BoundedLine::Oversized {
            bytes: total_bytes,
            drained_to_newline: found_newline,
            id: extract_top_level_jsonrpc_id(&id_prefix),
        });
    }

    match String::from_utf8(buf) {
        Ok(s) => Ok(BoundedLine::Line(s)),
        Err(e) => Ok(BoundedLine::InvalidUtf8(e)),
    }
}

pub fn serve_stdio<R: BufRead, W: Write>(mut reader: R, mut writer: W) -> std::io::Result<()> {
    serve_stdio_with_limits(
        &mut reader,
        &mut writer,
        MAX_MCP_LINE_BYTES,
        MAX_OVERSIZED_DRAIN_BYTES,
    )
}

fn serve_stdio_with_limits<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    max_line_bytes: usize,
    max_drain_bytes: usize,
) -> std::io::Result<()> {
    loop {
        match read_bounded_line(reader, max_line_bytes, max_drain_bytes)? {
            BoundedLine::Eof => break,
            BoundedLine::Oversized {
                bytes,
                drained_to_newline,
                id,
            } => {
                let msg = format!(
                    "invalid request: message size {bytes} bytes exceeds limit ({max_line_bytes})"
                );
                if drained_to_newline && let Some(req_id) = id {
                    let err = jsonrpc_err(req_id, -32600, msg);
                    writeln!(writer, "{err}")?;
                    writer.flush()?;
                    continue;
                }
                let err = jsonrpc_err(Value::Null, -32600, msg);
                writeln!(writer, "{err}")?;
                writer.flush()?;
                break;
            }
            BoundedLine::InvalidUtf8(e) => {
                let err = jsonrpc_err(
                    Value::Null,
                    -32700,
                    format!("parse error: invalid UTF-8 input: {e}"),
                );
                writeln!(writer, "{err}")?;
                writer.flush()?;
            }
            BoundedLine::Line(line) => {
                if let Some(resp) = handle_jsonrpc_line(&line) {
                    writeln!(writer, "{resp}")?;
                    writer.flush()?;
                }
            }
        }
    }
    Ok(())
}

pub fn handle_jsonrpc_line(line: &str) -> Option<String> {
    if line.len() > MAX_MCP_LINE_BYTES {
        let prefix = &line.as_bytes()[..line.len().min(OVERSIZED_ID_PREFIX_BYTES)];
        let id = extract_top_level_jsonrpc_id(prefix).unwrap_or(Value::Null);
        return Some(jsonrpc_err(
            id,
            -32600,
            format!(
                "invalid request: message size {} bytes exceeds limit ({MAX_MCP_LINE_BYTES})",
                line.len()
            ),
        ));
    }

    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let req: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => {
            return Some(jsonrpc_err(
                Value::Null,
                -32700,
                format!("parse error: {e}"),
            ));
        }
    };

    let Some(obj) = req.as_object() else {
        return Some(jsonrpc_err(
            Value::Null,
            -32600,
            "invalid request: expected object",
        ));
    };

    let id = obj.get("id")?.clone(); // JSON-RPC notification

    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(jsonrpc_err(
            id,
            -32600,
            "invalid request: jsonrpc must be \"2.0\"",
        ));
    }

    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(jsonrpc_err(id, -32600, "invalid request: missing method"));
    };

    let params = obj.get("params");

    match method {
        "initialize" => {
            let requested = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str);
            let negotiated = match requested {
                Some(v) if SUPPORTED_PROTOCOL_VERSIONS.contains(&v) => v,
                _ => DEFAULT_PROTOCOL_VERSION,
            };
            Some(jsonrpc_ok(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "figra-mcp",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": "Call figra_dsl_spec before writing diagrams, figra_audit to verify geometry and labels, and figra_render_svg to produce standalone SVG."
                }),
            ))
        }
        "ping" => Some(jsonrpc_ok(id, json!({}))),
        "tools/list" => Some(jsonrpc_ok(id, tools_list_payload())),
        "tools/call" => {
            let Some(p_obj) = params.and_then(Value::as_object) else {
                return Some(jsonrpc_err(id, -32602, "tools/call requires params object"));
            };
            let Some(name) = p_obj.get("name").and_then(Value::as_str) else {
                return Some(jsonrpc_err(id, -32602, "tools/call requires tool `name`"));
            };
            let empty_map = Map::new();
            let args = match p_obj.get("arguments") {
                None => &empty_map,
                Some(Value::Object(m)) => m,
                Some(_) => {
                    return Some(jsonrpc_err(
                        id,
                        -32602,
                        "tools/call `arguments` must be an object",
                    ));
                }
            };
            match handle_tool_call(name, args) {
                Ok(res) => Some(jsonrpc_ok(id, res)),
                Err((code, msg)) => Some(jsonrpc_err(id, code, msg)),
            }
        }
        other => Some(jsonrpc_err(
            id,
            -32601,
            format!("method not found: `{other}`"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_initialize_notification_ping_and_tools_list() {
        let init_resp = handle_jsonrpc_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{}}}"#,
        )
        .unwrap();
        let init: Value = serde_json::from_str(&init_resp).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "figra-mcp");
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");

        assert!(
            handle_jsonrpc_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );

        let ping: Value = serde_json::from_str(
            &handle_jsonrpc_line(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(ping["result"], json!({}));

        let list: Value = serde_json::from_str(
            &handle_jsonrpc_line(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#).unwrap(),
        )
        .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 4);
    }

    #[test]
    fn executes_all_four_tools_and_error_paths() {
        let spec_resp: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"figra_dsl_spec","arguments":{"section":"rules"}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(
            spec_resp["result"]["structuredContent"]["content"]
                .as_str()
                .unwrap()
                .contains("range auto")
        );

        let ok_audit: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"figra_audit","arguments":{"dsl":"size 480 320\nrange auto\nf(x) = x^2 on -2..2"}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            ok_audit["result"]["structuredContent"]["quality_status"],
            "pass"
        );
        assert!(ok_audit["result"].get("isError").is_none());

        let bad_compile: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"figra_compile","arguments":{"dsl":"segmnt s = A -- B"}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(bad_compile["result"]["isError"], true);
        assert_eq!(bad_compile["result"]["structuredContent"]["ok"], false);

        let svg_resp: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"figra_render_svg","arguments":{"source":"size 480 320\nrange auto\nf(x) = sin(x) on -pi..pi","theme":"dark","strict":true}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(svg_resp["result"].get("isError").is_none());
        assert!(
            svg_resp["result"]["structuredContent"]["svg"]
                .as_str()
                .unwrap()
                .starts_with("<svg ")
        );

        let strict_fail: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"figra_render_svg","arguments":{"source":"size 400 300\nrange x -2..2 y -2..2\nf(x) = x^2 + 100","strict":true}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(strict_fail["result"]["isError"], true);

        let init_unsupported: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":9,"method":"initialize","params":{"protocolVersion":"9999-01-01"}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(init_unsupported["result"]["protocolVersion"], "2025-03-26");

        let spec_3d: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":16,"method":"tools/call","params":{"name":"figra_dsl_spec","arguments":{"section":"3d"}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let spec_3d_txt = spec_3d["result"]["structuredContent"]["content"]
            .as_str()
            .unwrap();
        assert!(spec_3d_txt.contains("surface3d"));
        assert!(spec_3d_txt.contains("right_angle3d"));
        assert!(!spec_3d_txt.contains("## 4. Complete Runnable Examples"));

        let spec_2d: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":19,"method":"tools/call","params":{"name":"figra_dsl_spec","arguments":{"section":"2d"}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let spec_2d_txt = spec_2d["result"]["structuredContent"]["content"]
            .as_str()
            .unwrap();
        assert!(spec_2d_txt.contains("riemann"));
        assert!(spec_2d_txt.contains("ellipse"));
        assert!(spec_2d_txt.contains("vector_field"));
        assert!(spec_2d_txt.contains("callout"));
        assert!(!spec_2d_txt.contains("### 3D Surfaces"));

        let svg_no_labels: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":17,"method":"tools/call","params":{"name":"figra_render_svg","arguments":{"source":"size 480 320\nrange auto\naxes grid=true x=\"x\" y=\"y\" ticks=auto\nf(x) = sin(x) on -pi..pi, label=\"f\"","labels":"none"}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(
            !svg_no_labels["result"]["structuredContent"]["svg"]
                .as_str()
                .unwrap()
                .contains("<text ")
        );

        for invalid_arg in ["false", "123", "[]"] {
            let bad_labels: Value = serde_json::from_str(
                &handle_jsonrpc_line(&format!(
                    r#"{{"jsonrpc":"2.0","id":18,"method":"tools/call","params":{{"name":"figra_render_svg","arguments":{{"source":"f(x)=x","labels":{invalid_arg}}}}}}}"#
                ))
                .unwrap(),
            )
            .unwrap();
            assert_eq!(bad_labels["error"]["code"], -32602);
        }

        let unknown_tool: Value = serde_json::from_str(
            &handle_jsonrpc_line(
                r#"{"jsonrpc":"2.0","id":15,"method":"tools/call","params":{"name":"nope"}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(unknown_tool["error"]["code"], -32602);
    }

    #[test]
    fn packaged_llms_txt_matches_workspace_root() {
        let root_llms = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../llms.txt");
        if root_llms.is_file() {
            let root_content = std::fs::read_to_string(&root_llms).expect("read root llms.txt");
            assert_eq!(
                LLMS_SPEC, root_content,
                "crates/figra-mcp/llms.txt is out of sync with root llms.txt; run: cp llms.txt crates/figra-mcp/llms.txt"
            );
        } else {
            assert!(!LLMS_SPEC.is_empty());
        }
    }

    #[test]
    fn rejects_wrong_typed_optional_arguments_and_accepts_null_defaults() {
        let bad_render_cases = [
            ("format", "123"),
            ("format", "true"),
            ("theme", "42"),
            ("theme", "false"),
            ("transparent", "\"true\""),
            ("transparent", "1"),
            ("raw_latex", "\"yes\""),
            ("raw_latex", "0"),
            ("strict", "\"true\""),
            ("strict", "1"),
            ("title", "123"),
            ("title", "false"),
            ("title", "[]"),
        ];
        for (key, val) in bad_render_cases {
            let line = format!(
                r#"{{"jsonrpc":"2.0","id":20,"method":"tools/call","params":{{"name":"figra_render_svg","arguments":{{"source":"size 480 320\nrange auto\nf(x)=x^2 on -2..2","{key}":{val}}}}}}}"#
            );
            let resp: Value = serde_json::from_str(&handle_jsonrpc_line(&line).unwrap()).unwrap();
            assert_eq!(
                resp["error"]["code"], -32602,
                "expected -32602 for {key}={val}, got {resp}"
            );
        }

        for bad_section in ["123", "true", "{}", "[]"] {
            let line = format!(
                r#"{{"jsonrpc":"2.0","id":21,"method":"tools/call","params":{{"name":"figra_dsl_spec","arguments":{{"section":{bad_section}}}}}}}"#
            );
            let resp: Value = serde_json::from_str(&handle_jsonrpc_line(&line).unwrap()).unwrap();
            assert_eq!(
                resp["error"]["code"], -32602,
                "expected -32602 for section={bad_section}, got {resp}"
            );
        }

        // Explicit JSON null falls back to defaults for these optional arguments
        let null_render = handle_jsonrpc_line(
            r#"{"jsonrpc":"2.0","id":22,"method":"tools/call","params":{"name":"figra_render_svg","arguments":{"source":"size 480 320\nrange auto\naxes grid=true x=\"x\" y=\"y\" ticks=auto\nf(x)=x^2 on -2..2, label=\"f\"","format":null,"theme":null,"transparent":null,"raw_latex":null,"labels":null,"strict":null,"title":null}}}"#,
        )
        .unwrap();
        let null_render_v: Value = serde_json::from_str(&null_render).unwrap();
        assert!(null_render_v.get("error").is_none(), "{null_render_v}");
        let null_svg = null_render_v["result"]["structuredContent"]["svg"]
            .as_str()
            .unwrap();
        assert!(null_svg.starts_with("<svg "));
        assert!(null_svg.contains("<text "));

        let null_spec = handle_jsonrpc_line(
            r#"{"jsonrpc":"2.0","id":23,"method":"tools/call","params":{"name":"figra_dsl_spec","arguments":{"section":null}}}"#,
        )
        .unwrap();
        let null_spec_v: Value = serde_json::from_str(&null_spec).unwrap();
        assert!(null_spec_v.get("error").is_none(), "{null_spec_v}");
        assert_eq!(null_spec_v["result"]["structuredContent"]["section"], "all");

        // Storyboard and single-step rendering via MCP
        let sb_dsl = "range auto\nparam a = 1 in -2..2\nstep 1 \"a=-1\" set a=-1 focus=f\nstep 2 \"a=1\" set a=1 focus=f\nf(x)=x^2+a on -2..2";
        let sb_req = json!({
            "jsonrpc": "2.0",
            "id": 24,
            "method": "tools/call",
            "params": {
                "name": "figra_render_svg",
                "arguments": {
                    "source": sb_dsl,
                    "storyboard": true,
                    "columns": 2
                }
            }
        });
        let sb_resp: Value = serde_json::from_str(
            &handle_jsonrpc_line(&serde_json::to_string(&sb_req).unwrap()).unwrap(),
        )
        .unwrap();
        assert!(sb_resp.get("error").is_none(), "{sb_resp}");
        assert_eq!(sb_resp["result"]["structuredContent"]["frame_count"], 2);
        let sb_svg = sb_resp["result"]["structuredContent"]["svg"]
            .as_str()
            .unwrap();
        assert_eq!(sb_svg.matches("<svg ").count(), 3);

        // Invalid combination: step + storyboard
        let bad_combo = json!({
            "jsonrpc": "2.0",
            "id": 25,
            "method": "tools/call",
            "params": {
                "name": "figra_render_svg",
                "arguments": {
                    "source": sb_dsl,
                    "step": 1,
                    "storyboard": true
                }
            }
        });
        let bad_combo_resp: Value = serde_json::from_str(
            &handle_jsonrpc_line(&serde_json::to_string(&bad_combo).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(bad_combo_resp["error"]["code"], -32602);
    }

    #[test]
    fn rejects_oversized_scene_json_via_render_svg() {
        let oversized_scene = format!(
            "{{\"pad\":\"{}\"}}",
            "x".repeat(figra_scene::MAX_SCENE_JSON_BYTES)
        );
        let req = json!({
            "jsonrpc": "2.0",
            "id": 30,
            "method": "tools/call",
            "params": {
                "name": "figra_render_svg",
                "arguments": {
                    "source": oversized_scene,
                    "format": "json"
                }
            }
        });
        let line = serde_json::to_string(&req).unwrap();
        assert!(line.len() < MAX_MCP_LINE_BYTES);
        let resp: Value = serde_json::from_str(&handle_jsonrpc_line(&line).unwrap()).unwrap();
        assert_eq!(resp["result"]["isError"], true);
        let err_text = resp["result"]["structuredContent"]["error"]
            .as_str()
            .unwrap();
        assert!(
            err_text.contains("resource limit exceeded"),
            "unexpected error: {err_text}"
        );
    }

    #[test]
    fn serve_stdio_bounds_oversized_lines_and_recovers_or_aborts() {
        // 1. Direct handle_jsonrpc_line rejects oversized line with -32600 (correlating id if recoverable)
        let huge_direct = format!(
            r#"{{"jsonrpc":"2.0","id":39,"method":"ping","pad":"{}"}}"#,
            "a".repeat(MAX_MCP_LINE_BYTES + 1)
        );
        let direct_resp: Value =
            serde_json::from_str(&handle_jsonrpc_line(&huge_direct).unwrap()).unwrap();
        assert_eq!(direct_resp["id"], 39);
        assert_eq!(direct_resp["error"]["code"], -32600);

        // 2. Oversized newline-terminated request with recoverable top-level id drains cleanly,
        // replies with correlated id + -32600, and keeps transport open for subsequent ping.
        let mut input = Vec::with_capacity(MAX_MCP_LINE_BYTES + 256);
        input.extend_from_slice(br#"{"jsonrpc":"2.0","id":40,"pad":""#);
        input.extend(std::iter::repeat_n(b'x', MAX_MCP_LINE_BYTES + 64));
        input.extend_from_slice(br#""}"#);
        input.push(b'\n');
        input.extend_from_slice(br#"{"jsonrpc":"2.0","id":41,"method":"ping"}"#);
        input.push(b'\n');

        let mut output = Vec::new();
        serve_stdio(std::io::Cursor::new(input), &mut output).unwrap();
        let out_str = String::from_utf8(output).unwrap();
        let lines: Vec<&str> = out_str.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "expected correlated error + ping reply, got: {out_str}"
        );
        let err_v: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(err_v["id"], 40);
        assert_eq!(err_v["error"]["code"], -32600);
        let ok_v: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(ok_v["id"], 41);
        assert_eq!(ok_v["result"], json!({}));

        // 3. Oversized newline-terminated request without recoverable id emits id: null and closes
        // transport promptly instead of leaving callers waiting.
        let mut uncorr_in = Vec::with_capacity(MAX_MCP_LINE_BYTES + 256);
        uncorr_in.extend(std::iter::repeat_n(b'x', MAX_MCP_LINE_BYTES + 64));
        uncorr_in.push(b'\n');
        uncorr_in.extend_from_slice(br#"{"jsonrpc":"2.0","id":42,"method":"ping"}"#);
        uncorr_in.push(b'\n');
        let mut uncorr_out = Vec::new();
        serve_stdio(std::io::Cursor::new(uncorr_in), &mut uncorr_out).unwrap();
        let uncorr_str = String::from_utf8(uncorr_out).unwrap();
        let uncorr_lines: Vec<&str> = uncorr_str.lines().collect();
        assert_eq!(
            uncorr_lines.len(),
            1,
            "expected uncorrelated error and closed transport, got: {uncorr_str}"
        );
        let uncorr_v: Value = serde_json::from_str(uncorr_lines[0]).unwrap();
        assert_eq!(uncorr_v["id"], Value::Null);
        assert_eq!(uncorr_v["error"]["code"], -32600);

        // 4. Unbounded stream with no newline aborts safely after drain budget without hanging/OOM
        let infinite = std::io::BufReader::new(std::io::repeat(b'z'));
        let mut abort_out = Vec::new();
        serve_stdio(infinite, &mut abort_out).unwrap();
        let abort_str = String::from_utf8(abort_out).unwrap();
        let abort_lines: Vec<&str> = abort_str.lines().collect();
        assert_eq!(abort_lines.len(), 1);
        let abort_v: Value = serde_json::from_str(abort_lines[0]).unwrap();
        assert_eq!(abort_v["error"]["code"], -32600);

        // 5. CRLF line right at MAX_MCP_LINE_BYTES succeeds
        let base_ping = r#"{"jsonrpc":"2.0","id":43,"method":"ping"}"#;
        let mut exact = Vec::with_capacity(MAX_MCP_LINE_BYTES + 2);
        exact.extend_from_slice(base_ping.as_bytes());
        exact.extend(std::iter::repeat_n(
            b' ',
            MAX_MCP_LINE_BYTES - base_ping.len(),
        ));
        exact.extend_from_slice(b"\r\n");
        let mut exact_out = Vec::new();
        serve_stdio(std::io::Cursor::new(exact), &mut exact_out).unwrap();
        let exact_v: Value =
            serde_json::from_str(std::str::from_utf8(&exact_out).unwrap().trim()).unwrap();
        assert_eq!(exact_v["id"], 43);
        assert_eq!(exact_v["result"], json!({}));
    }
}
