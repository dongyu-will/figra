#![forbid(unsafe_code)]

use figra_cli::{evaluate_dsl_item, render_source_to_svg};
use figra_core::QualityStatus;
use figra_dsl::compile_dsl_with_diagnostics;
use figra_scene::ThemeMode;
use figra_svg::{LabelVisibility, SvgLabelMode, SvgOptions};
use serde_json::{Map, Value, json};

const LLMS_SPEC: &str = include_str!("../llms.txt");
const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-03-26", "2024-11-05"];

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
            let is_json = match args.get("format").and_then(Value::as_str) {
                None | Some("dsl") => false,
                Some("json") => true,
                Some(other) => {
                    return Err((
                        -32602,
                        format!("invalid format `{other}` (expected `dsl` or `json`)"),
                    ));
                }
            };
            let theme = match args.get("theme").and_then(Value::as_str) {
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
            let transparent = args
                .get("transparent")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let raw_latex = args
                .get("raw_latex")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let labels = match args.get("labels") {
                None => LabelVisibility::All,
                Some(Value::String(s)) => match s.as_str() {
                    "all" => LabelVisibility::All,
                    "axes" => LabelVisibility::Axes,
                    "none" | "off" => LabelVisibility::None,
                    other => {
                        return Err((
                            -32602,
                            format!("invalid labels `{other}` (expected `all`, `axes`, or `none`)"),
                        ));
                    }
                },
                Some(_) => {
                    return Err((
                        -32602,
                        "invalid labels (expected string: `all`, `axes`, or `none`)".to_owned(),
                    ));
                }
            };
            let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);
            let title = args.get("title").and_then(Value::as_str).map(str::to_owned);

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

            match render_source_to_svg(source, is_json, theme, &svg_options) {
                Ok(rendered) => {
                    let failed_strict = strict && rendered.quality.status == QualityStatus::Fail;
                    let structured = json!({
                        "svg": rendered.svg,
                        "quality": rendered.quality,
                        "self_correction_prompt": rendered.self_correction_prompt,
                    });
                    if failed_strict {
                        let msg = rendered
                            .self_correction_prompt
                            .clone()
                            .unwrap_or_else(|| "Diagram failed strict quality audit".to_owned());
                        Ok(tool_result(msg, structured, true))
                    } else {
                        Ok(tool_result(rendered.svg, structured, false))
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
            let section = args.get("section").and_then(Value::as_str).unwrap_or("all");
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
                "description": "Compile, evaluate, and run the 8-check deterministic Figra quality audit; returns QualityReport and self_correction_prompt on failure.",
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
                "description": "Render Figra DSL or Scene JSON directly into standalone SVG with deterministic quality checks.",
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
                        "strict": { "type": "boolean", "description": "Treat quality fail status as a tool error." }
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

pub fn handle_jsonrpc_line(line: &str) -> Option<String> {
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

        for invalid_arg in ["false", "null", "123"] {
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
}
