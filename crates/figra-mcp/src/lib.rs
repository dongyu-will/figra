#![forbid(unsafe_code)]

use figra_cli::{RenderTarget, evaluate_dsl_item, render_source_to_svg_with_target};
use figra_core::QualityStatus;
use figra_dsl::compile_dsl_with_diagnostics;
use figra_scene::{MAX_STEPS, ThemeMode};
use figra_svg::{LabelVisibility, SvgLabelMode, SvgOptions};
use rmcp::{
    ErrorData as McpError, ServerHandler, ServiceExt,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::async_rw::AsyncRwTransport,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Semaphore;

const LLMS_SPEC: &str = include_str!("../llms.txt");

/// Maximum JSON-RPC line size accepted over MCP stdio (accommodates escaped 1 MiB Scene JSON).
pub const MAX_MCP_LINE_BYTES: usize = 4 * 1024 * 1024;
const MAX_MCP_OVERSIZED_DRAIN_BYTES: usize = 16 * 1024 * 1024;

const SERVER_INSTRUCTIONS: &str = "Call figra_dsl_spec before writing diagrams, figra_audit to verify geometry and labels, and figra_render_svg to produce standalone SVG.";

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompileParams {
    /// Figra DSL source code.
    pub dsl: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditParams {
    /// Figra DSL source code.
    pub dsl: String,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RenderFormat {
    Dsl,
    Json,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RenderTheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RenderLabels {
    All,
    Axes,
    #[serde(alias = "off")]
    None,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderSvgParams {
    /// Figra DSL or Scene JSON text.
    pub source: String,
    /// Input format (default: dsl).
    #[serde(default)]
    pub format: Option<RenderFormat>,
    /// Target color theme.
    #[serde(default)]
    pub theme: Option<RenderTheme>,
    /// Omit canvas background rectangle.
    #[serde(default)]
    pub transparent: Option<bool>,
    /// Optional SVG `<title>`.
    #[serde(default)]
    pub title: Option<String>,
    /// Keep raw LaTeX text instead of Unicode conversion.
    #[serde(default)]
    pub raw_latex: Option<bool>,
    /// Filter rendered labels (default: all).
    #[serde(default)]
    pub labels: Option<RenderLabels>,
    /// Treat quality fail status as a tool error.
    #[serde(default)]
    pub strict: Option<bool>,
    /// Render a single step frame (1..=max_step).
    #[serde(default)]
    #[schemars(range(min = 1))]
    pub step: Option<usize>,
    /// Render all (or selected) steps as a multi-panel storyboard SVG grid.
    #[serde(default)]
    pub storyboard: Option<bool>,
    /// Grid column count when storyboard=true.
    #[serde(default)]
    #[schemars(range(min = 1, max = 6))]
    pub columns: Option<usize>,
    /// Optional subset of step numbers when storyboard=true.
    #[serde(default)]
    pub steps: Option<Vec<u32>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SpecSection {
    All,
    Rules,
    #[serde(rename = "2d")]
    TwoD,
    #[serde(rename = "3d")]
    ThreeD,
    Examples,
    Audit,
}

impl SpecSection {
    fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Rules => "rules",
            Self::TwoD => "2d",
            Self::ThreeD => "3d",
            Self::Examples => "examples",
            Self::Audit => "audit",
        }
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DslSpecParams {
    /// Optional section filter (default: all).
    #[serde(default)]
    pub section: Option<SpecSection>,
}

fn tool_result(text: String, structured: Value, is_error: bool) -> CallToolResult {
    let mut res = if is_error {
        CallToolResult::error(vec![ContentBlock::text(text)])
    } else {
        CallToolResult::success(vec![ContentBlock::text(text)])
    };
    res.structured_content = Some(structured);
    res
}

fn extract_section(section: SpecSection) -> &'static str {
    if matches!(section, SpecSection::All) {
        return LLMS_SPEC;
    }
    if matches!(section, SpecSection::TwoD) {
        let Some(start) = LLMS_SPEC.find("### 2D Curves, Regions & Calculus") else {
            return LLMS_SPEC;
        };
        let rest = &LLMS_SPEC[start..];
        let end = rest
            .find("### 3D Surfaces, Solids, Curves & Projections")
            .or_else(|| rest.find("\n## "))
            .unwrap_or(rest.len());
        return rest[..end].trim_end();
    }
    let needle = match section {
        SpecSection::Rules => "## 2. Golden Rules",
        SpecSection::ThreeD => "### 3D Surfaces, Solids, Curves & Projections",
        SpecSection::Examples => "## 4. Complete Runnable Examples",
        SpecSection::Audit => "## 6. Deterministic Audit & Self-Correction Loop",
        SpecSection::All | SpecSection::TwoD => unreachable!(),
    };
    let Some(start) = LLMS_SPEC.find(needle) else {
        return LLMS_SPEC;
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
                return rest[..offset].trim_end();
            }
        }
        offset += line.len();
    }
    rest.trim_end()
}

fn default_cpu_concurrency() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .max(1)
}

#[derive(Clone)]
pub struct FigraMcpServer {
    cpu_semaphore: Arc<Semaphore>,
}

impl Default for FigraMcpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl FigraMcpServer {
    #[cfg(test)]
    fn with_max_concurrency(max_concurrency: usize) -> Self {
        Self {
            cpu_semaphore: Arc::new(Semaphore::new(max_concurrency.max(1))),
        }
    }

    async fn run_blocking<F, T>(&self, work: F) -> Result<T, McpError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let permit = Arc::clone(&self.cpu_semaphore)
            .acquire_owned()
            .await
            .map_err(|e| {
                McpError::internal_error(format!("CPU worker semaphore closed: {e}"), None)
            })?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(|e| McpError::internal_error(format!("blocking task failed: {e}"), None))
    }
}

#[tool_router]
impl FigraMcpServer {
    pub fn new() -> Self {
        Self {
            cpu_semaphore: Arc::new(Semaphore::new(default_cpu_concurrency())),
        }
    }

    #[tool(
        name = "figra_compile",
        description = "Compile Figra DSL source to Scene JSON and collect structured diagnostics and edit-distance suggestions."
    )]
    async fn figra_compile(
        &self,
        Parameters(params): Parameters<CompileParams>,
    ) -> Result<CallToolResult, McpError> {
        let dsl = params.dsl;
        self.run_blocking(move || {
            let report = compile_dsl_with_diagnostics(&dsl);
            let structured = serde_json::to_value(&report)
                .map_err(|e| McpError::internal_error(format!("serialization error: {e}"), None))?;
            let summary = if report.ok {
                let n = report.scene.as_ref().map_or(0, |s| s.nodes.len());
                format!("Compiled successfully ({n} nodes).")
            } else {
                serde_json::to_string_pretty(&report.errors).unwrap_or_default()
            };
            Ok(tool_result(summary, structured, !report.ok))
        })
        .await?
    }

    #[tool(
        name = "figra_audit",
        description = "Compile, evaluate, and run the 8-check deterministic Figra quality audit (auditing every step frame when steps are defined); returns QualityReport and self_correction_prompt on failure."
    )]
    async fn figra_audit(
        &self,
        Parameters(params): Parameters<AuditParams>,
    ) -> Result<CallToolResult, McpError> {
        let dsl = params.dsl;
        self.run_blocking(move || {
            let report = evaluate_dsl_item("mcp_diagram", None, &dsl);
            let is_err = !report.compile_ok
                || !report.runtime_ok
                || report.quality_status == Some(QualityStatus::Fail);
            let structured = serde_json::to_value(&report)
                .map_err(|e| McpError::internal_error(format!("serialization error: {e}"), None))?;
            let text = if let Some(prompt) = &report.self_correction_prompt {
                prompt.clone()
            } else {
                serde_json::to_string_pretty(&structured).unwrap_or_default()
            };
            Ok(tool_result(text, structured, is_err))
        })
        .await?
    }

    #[tool(
        name = "figra_render_svg",
        description = "Render Figra DSL or Scene JSON directly into standalone SVG (or a multi-panel storyboard SVG grid when storyboard=true) with deterministic quality checks."
    )]
    async fn figra_render_svg(
        &self,
        Parameters(params): Parameters<RenderSvgParams>,
    ) -> Result<CallToolResult, McpError> {
        let is_json = matches!(params.format, Some(RenderFormat::Json));
        let theme = params.theme.map(|t| match t {
            RenderTheme::Light => ThemeMode::Light,
            RenderTheme::Dark => ThemeMode::Dark,
        });
        let transparent = params.transparent.unwrap_or(false);
        let raw_latex = params.raw_latex.unwrap_or(false);
        let labels = match params.labels.unwrap_or(RenderLabels::All) {
            RenderLabels::All => LabelVisibility::All,
            RenderLabels::Axes => LabelVisibility::Axes,
            RenderLabels::None => LabelVisibility::None,
        };
        let strict = params.strict.unwrap_or(false);
        let storyboard = params.storyboard.unwrap_or(false);

        let step = match params.step {
            None => None,
            Some(v) if (1..=MAX_STEPS).contains(&v) => Some(v as u32),
            Some(_) => {
                return Err(McpError::invalid_params(
                    format!("`step` out of range (expected 1..={MAX_STEPS})"),
                    None,
                ));
            }
        };

        let columns = match params.columns {
            None => None,
            Some(c) if (1..=6).contains(&c) => Some(c),
            Some(_) => {
                return Err(McpError::invalid_params(
                    "`columns` out of range (expected 1..=6)".to_owned(),
                    None,
                ));
            }
        };

        let steps = match params.steps {
            None => None,
            Some(arr) => {
                if arr.is_empty() {
                    return Err(McpError::invalid_params(
                        "`steps` must not be empty".to_owned(),
                        None,
                    ));
                }
                for &v in &arr {
                    if v == 0 || v as usize > MAX_STEPS {
                        return Err(McpError::invalid_params(
                            format!(
                                "step `{v}` in `steps` out of range (expected 1..={MAX_STEPS})"
                            ),
                            None,
                        ));
                    }
                }
                Some(arr)
            }
        };

        if step.is_some() && storyboard {
            return Err(McpError::invalid_params(
                "`step` and `storyboard` cannot both be specified".to_owned(),
                None,
            ));
        }
        if !storyboard && (columns.is_some() || steps.is_some()) {
            return Err(McpError::invalid_params(
                "`columns` and `steps` require `storyboard: true`".to_owned(),
                None,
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
            title: params.title,
            background: !transparent,
            labels,
            label_mode: if raw_latex {
                SvgLabelMode::RawLatex
            } else {
                SvgLabelMode::UnicodeText
            },
            ..Default::default()
        };

        let source = params.source;
        self.run_blocking(move || {
            match render_source_to_svg_with_target(&source, is_json, theme, &svg_options, &target) {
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
                        tool_result(msg, structured_obj, true)
                    } else {
                        tool_result(rendered.svg, structured_obj, false)
                    }
                }
                Err(err_prompt) => {
                    tool_result(err_prompt.clone(), json!({ "error": err_prompt }), true)
                }
            }
        })
        .await
    }

    #[tool(
        name = "figra_dsl_spec",
        description = "Retrieve the compact Figra DSL syntax specification, golden rules, examples, and self-correction guide."
    )]
    fn figra_dsl_spec(
        &self,
        Parameters(params): Parameters<DslSpecParams>,
    ) -> Result<CallToolResult, McpError> {
        let section = params.section.unwrap_or(SpecSection::All);
        let text = extract_section(section);
        Ok(tool_result(
            text.to_owned(),
            json!({ "section": section.as_str(), "content": text }),
            false,
        ))
    }
}

#[tool_handler]
impl ServerHandler for FigraMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("figra-mcp", env!("CARGO_PKG_VERSION")))
            .with_instructions(SERVER_INSTRUCTIONS)
    }
}

struct BoundedLineDrainReader<R> {
    inner: R,
    max_bytes: usize,
    consecutive_non_newline: usize,
}

impl<R> BoundedLineDrainReader<R> {
    fn new(inner: R, max_bytes: usize) -> Self {
        Self {
            inner,
            max_bytes,
            consecutive_non_newline: 0,
        }
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for BoundedLineDrainReader<R> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let before_len = buf.filled().len();
        let poll = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
        if let std::task::Poll::Ready(Ok(())) = &poll {
            let newly_filled = &buf.filled()[before_len..];
            for &byte in newly_filled {
                if byte == b'\n' {
                    self.consecutive_non_newline = 0;
                } else {
                    self.consecutive_non_newline = self.consecutive_non_newline.saturating_add(1);
                    if self.consecutive_non_newline > self.max_bytes {
                        return std::task::Poll::Ready(Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!(
                                "MCP line exceeded {} byte drain limit without newline",
                                self.max_bytes
                            ),
                        )));
                    }
                }
            }
        }
        poll
    }
}

/// Serve the Figra MCP server over arbitrary async byte streams with bounded JSON-RPC lines.
pub async fn serve_io<R, W>(
    read: R,
    write: W,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>>
where
    R: AsyncRead + Send + Unpin + 'static,
    W: AsyncWrite + Send + Unpin + 'static,
{
    let bounded_read = BoundedLineDrainReader::new(read, MAX_MCP_OVERSIZED_DRAIN_BYTES);
    let transport =
        AsyncRwTransport::new_server(bounded_read, write).with_max_line_length(MAX_MCP_LINE_BYTES);
    let running = FigraMcpServer::new().serve(transport).await?;
    running.waiting().await?;
    Ok(())
}

/// Serve the Figra MCP server over process stdin/stdout.
pub async fn serve_stdio() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (stdin, stdout) = rmcp::transport::stdio();
    serve_io(stdin, stdout).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    struct TestClient {
        reader: BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>,
        writer: tokio::io::WriteHalf<tokio::io::DuplexStream>,
        server_task: tokio::task::JoinHandle<()>,
    }

    impl TestClient {
        async fn spawn() -> Self {
            let (client_io, server_io) = tokio::io::duplex(MAX_MCP_LINE_BYTES + 65536);
            let (srv_r, srv_w) = tokio::io::split(server_io);
            let server_task = tokio::spawn(async move {
                let _ = serve_io(srv_r, srv_w).await;
            });
            let (cli_r, cli_w) = tokio::io::split(client_io);
            Self {
                reader: BufReader::new(cli_r),
                writer: cli_w,
                server_task,
            }
        }

        async fn send_raw(&mut self, line: &str) {
            self.writer.write_all(line.as_bytes()).await.unwrap();
            self.writer.write_all(b"\n").await.unwrap();
            self.writer.flush().await.unwrap();
        }

        async fn send_json(&mut self, msg: &Value) {
            let raw = serde_json::to_string(msg).unwrap();
            self.send_raw(&raw).await;
        }

        async fn read_response(&mut self) -> Value {
            let mut resp = String::new();
            let n = self.reader.read_line(&mut resp).await.unwrap();
            assert!(n > 0, "server closed stream unexpectedly");
            serde_json::from_str(resp.trim()).unwrap()
        }

        async fn send_request(&mut self, msg: &Value) -> Value {
            self.send_json(msg).await;
            self.read_response().await
        }

        async fn initialize(&mut self) -> Value {
            let init = self
                .send_request(&json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": "2025-03-26",
                        "capabilities": {},
                        "clientInfo": { "name": "test-client", "version": "0.1.0" }
                    }
                }))
                .await;
            self.send_raw(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .await;
            init
        }

        async fn shutdown(self) {
            drop(self.writer);
            drop(self.reader);
            let _ = self.server_task.await;
        }
    }

    #[tokio::test]
    async fn handles_initialize_ping_and_tools_list_with_schemars() {
        let mut client = TestClient::spawn().await;
        let init = client.initialize().await;
        assert_eq!(init["result"]["serverInfo"]["name"], "figra-mcp");
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert!(
            init["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("figra_dsl_spec")
        );

        let ping = client
            .send_request(&json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }))
            .await;
        assert_eq!(ping["result"], json!({}));

        let list = client
            .send_request(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }))
            .await;
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 4);

        let render_tool = tools
            .iter()
            .find(|t| t["name"] == "figra_render_svg")
            .expect("figra_render_svg in tools/list");
        let props = render_tool["inputSchema"]["properties"]
            .as_object()
            .expect("schemars properties");
        for expected in [
            "source",
            "format",
            "theme",
            "transparent",
            "title",
            "raw_latex",
            "labels",
            "strict",
            "step",
            "storyboard",
            "columns",
            "steps",
        ] {
            assert!(
                props.contains_key(expected),
                "missing schema prop `{expected}`"
            );
        }
        client.shutdown().await;
    }

    #[tokio::test]
    async fn executes_all_four_tools_and_error_paths() {
        let mut client = TestClient::spawn().await;
        client.initialize().await;

        let spec_resp = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 10, "method": "tools/call",
                "params": { "name": "figra_dsl_spec", "arguments": { "section": "rules" } }
            }))
            .await;
        assert!(
            spec_resp["result"]["structuredContent"]["content"]
                .as_str()
                .unwrap()
                .contains("range auto")
        );

        let ok_audit = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 11, "method": "tools/call",
                "params": { "name": "figra_audit", "arguments": { "dsl": "size 480 320\nrange auto\nf(x) = x^2 on -2..2" } }
            }))
            .await;
        assert_eq!(
            ok_audit["result"]["structuredContent"]["quality_status"],
            "pass"
        );
        assert_ne!(ok_audit["result"]["isError"], true);

        let bad_compile = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 12, "method": "tools/call",
                "params": { "name": "figra_compile", "arguments": { "dsl": "segmnt s = A -- B" } }
            }))
            .await;
        assert_eq!(bad_compile["result"]["isError"], true);
        assert_eq!(bad_compile["result"]["structuredContent"]["ok"], false);

        let svg_resp = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 13, "method": "tools/call",
                "params": { "name": "figra_render_svg", "arguments": {
                    "source": "size 480 320\nrange auto\nf(x) = sin(x) on -pi..pi",
                    "theme": "dark",
                    "strict": true
                }}
            }))
            .await;
        assert_ne!(svg_resp["result"]["isError"], true);
        assert!(
            svg_resp["result"]["structuredContent"]["svg"]
                .as_str()
                .unwrap()
                .starts_with("<svg ")
        );

        let strict_fail = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 14, "method": "tools/call",
                "params": { "name": "figra_render_svg", "arguments": {
                    "source": "size 400 300\nrange x -2..2 y -2..2\nf(x) = x^2 + 100",
                    "strict": true
                }}
            }))
            .await;
        assert_eq!(strict_fail["result"]["isError"], true);

        let spec_3d = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 16, "method": "tools/call",
                "params": { "name": "figra_dsl_spec", "arguments": { "section": "3d" } }
            }))
            .await;
        let spec_3d_txt = spec_3d["result"]["structuredContent"]["content"]
            .as_str()
            .unwrap();
        assert!(spec_3d_txt.contains("surface3d"));
        assert!(spec_3d_txt.contains("right_angle3d"));
        assert!(!spec_3d_txt.contains("## 4. Complete Runnable Examples"));

        let spec_2d = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 19, "method": "tools/call",
                "params": { "name": "figra_dsl_spec", "arguments": { "section": "2d" } }
            }))
            .await;
        let spec_2d_txt = spec_2d["result"]["structuredContent"]["content"]
            .as_str()
            .unwrap();
        assert!(spec_2d_txt.contains("riemann"));
        assert!(spec_2d_txt.contains("ellipse"));
        assert!(spec_2d_txt.contains("vector_field"));
        assert!(spec_2d_txt.contains("callout"));
        assert!(!spec_2d_txt.contains("### 3D Surfaces"));

        let svg_no_labels = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 17, "method": "tools/call",
                "params": { "name": "figra_render_svg", "arguments": {
                    "source": "size 480 320\nrange auto\naxes grid=true x=\"x\" y=\"y\" ticks=auto\nf(x) = sin(x) on -pi..pi, label=\"f\"",
                    "labels": "none"
                }}
            }))
            .await;
        assert!(
            !svg_no_labels["result"]["structuredContent"]["svg"]
                .as_str()
                .unwrap()
                .contains("<text ")
        );

        let unknown_tool = client
            .send_request(&json!({
                "jsonrpc": "2.0", "id": 15, "method": "tools/call",
                "params": { "name": "nope" }
            }))
            .await;
        assert_eq!(unknown_tool["error"]["code"], -32602);

        client.shutdown().await;
    }

    #[tokio::test]
    async fn rejects_wrong_typed_optional_arguments_accepts_null_and_renders_storyboard() {
        let mut client = TestClient::spawn().await;
        client.initialize().await;

        let bad_render_cases: &[(&str, Value)] = &[
            ("format", json!(123)),
            ("format", json!(true)),
            ("theme", json!(42)),
            ("theme", json!(false)),
            ("transparent", json!("true")),
            ("transparent", json!(1)),
            ("raw_latex", json!("yes")),
            ("raw_latex", json!(0)),
            ("strict", json!("true")),
            ("strict", json!(1)),
            ("title", json!(123)),
            ("labels", json!(false)),
            ("labels", json!(123)),
            ("labels", json!([])),
            ("unknown_field", json!(true)),
        ];
        for (idx, (key, val)) in bad_render_cases.iter().enumerate() {
            let mut args = serde_json::Map::new();
            args.insert(
                "source".to_owned(),
                json!("size 480 320\nrange auto\nf(x)=x^2 on -2..2"),
            );
            args.insert((*key).to_owned(), val.clone());
            let resp = client
                .send_request(&json!({
                    "jsonrpc": "2.0",
                    "id": 100 + idx,
                    "method": "tools/call",
                    "params": { "name": "figra_render_svg", "arguments": args }
                }))
                .await;
            let is_rejected =
                resp["error"]["code"] == -32602 || resp["result"]["isError"] == Value::Bool(true);
            assert!(
                is_rejected,
                "expected parameter rejection for {key}={val}, got {resp}"
            );
        }

        // Explicit JSON null falls back to defaults for optional arguments
        let null_render = client
            .send_request(&json!({
                "jsonrpc": "2.0",
                "id": 22,
                "method": "tools/call",
                "params": {
                    "name": "figra_render_svg",
                    "arguments": {
                        "source": "size 480 320\nrange auto\naxes grid=true x=\"x\" y=\"y\" ticks=auto\nf(x)=x^2 on -2..2, label=\"f\"",
                        "format": null,
                        "theme": null,
                        "transparent": null,
                        "raw_latex": null,
                        "labels": null,
                        "strict": null,
                        "title": null
                    }
                }
            }))
            .await;
        assert!(null_render.get("error").is_none(), "{null_render}");
        let null_svg = null_render["result"]["structuredContent"]["svg"]
            .as_str()
            .unwrap();
        assert!(null_svg.starts_with("<svg "));
        assert!(null_svg.contains("<text "));

        let null_spec = client
            .send_request(&json!({
                "jsonrpc": "2.0",
                "id": 23,
                "method": "tools/call",
                "params": { "name": "figra_dsl_spec", "arguments": { "section": null } }
            }))
            .await;
        assert!(null_spec.get("error").is_none(), "{null_spec}");
        assert_eq!(null_spec["result"]["structuredContent"]["section"], "all");

        // Storyboard rendering via MCP
        let sb_dsl = "range auto\nparam a = 1 in -2..2\nstep 1 \"a=-1\" set a=-1 focus=f\nstep 2 \"a=1\" set a=1 focus=f\nf(x)=x^2+a on -2..2";
        let sb_resp = client
            .send_request(&json!({
                "jsonrpc": "2.0",
                "id": 24,
                "method": "tools/call",
                "params": {
                    "name": "figra_render_svg",
                    "arguments": { "source": sb_dsl, "storyboard": true, "columns": 2 }
                }
            }))
            .await;
        assert!(sb_resp.get("error").is_none(), "{sb_resp}");
        assert_eq!(sb_resp["result"]["structuredContent"]["frame_count"], 2);
        let sb_svg = sb_resp["result"]["structuredContent"]["svg"]
            .as_str()
            .unwrap();
        assert_eq!(sb_svg.matches("<svg ").count(), 3);

        // Invalid combination: step + storyboard
        let bad_combo = client
            .send_request(&json!({
                "jsonrpc": "2.0",
                "id": 25,
                "method": "tools/call",
                "params": {
                    "name": "figra_render_svg",
                    "arguments": { "source": sb_dsl, "step": 1, "storyboard": true }
                }
            }))
            .await;
        assert_eq!(bad_combo["error"]["code"], -32602);

        client.shutdown().await;
    }

    #[tokio::test]
    async fn rejects_oversized_scene_json_and_bounds_oversized_mcp_lines() {
        let mut client = TestClient::spawn().await;
        client.initialize().await;

        let oversized_scene = format!(
            "{{\"pad\":\"{}\"}}",
            "x".repeat(figra_scene::MAX_SCENE_JSON_BYTES)
        );
        let resp = client
            .send_request(&json!({
                "jsonrpc": "2.0",
                "id": 30,
                "method": "tools/call",
                "params": {
                    "name": "figra_render_svg",
                    "arguments": { "source": oversized_scene, "format": "json" }
                }
            }))
            .await;
        assert_eq!(resp["result"]["isError"], true);
        let err_text = resp["result"]["structuredContent"]["error"]
            .as_str()
            .unwrap();
        assert!(
            err_text.contains("resource limit exceeded"),
            "unexpected error: {err_text}"
        );

        // Oversized MCP JSON-RPC line exceeding MAX_MCP_LINE_BYTES is rejected by rmcp transport
        let huge = format!(
            r#"{{"jsonrpc":"2.0","id":40,"method":"ping","pad":"{}"}}"#,
            "x".repeat(MAX_MCP_LINE_BYTES + 64)
        );
        client.send_raw(&huge).await;
        let mut line = String::new();
        let n = client.reader.read_line(&mut line).await.unwrap();
        if n > 0 {
            let err_v: Value = serde_json::from_str(line.trim()).unwrap();
            assert!(
                err_v.get("error").is_some(),
                "expected JSON-RPC error, got {err_v}"
            );
        }

        client.shutdown().await;
    }

    #[tokio::test]
    async fn bounded_line_drain_reader_aborts_unterminated_oversized_input() {
        use tokio::io::AsyncReadExt;

        let payload = vec![b'x'; 256];
        let mut reader = BoundedLineDrainReader::new(std::io::Cursor::new(payload), 128);
        let mut sink = [0u8; 64];
        let mut err = None;
        for _ in 0..8 {
            match reader.read(&mut sink).await {
                Ok(0) => break,
                Ok(_) => continue,
                Err(e) => {
                    err = Some(e);
                    break;
                }
            }
        }
        let err = err.expect("expected InvalidData error past drain limit");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }

    #[tokio::test]
    async fn closes_connection_when_unterminated_oversized_line_exceeds_drain_limit() {
        let mut client = TestClient::spawn().await;
        client.initialize().await;

        let chunk = vec![b'x'; 64 * 1024];
        let total_target = MAX_MCP_OVERSIZED_DRAIN_BYTES + 1024;
        let mut sent = 0usize;
        while sent < total_target {
            if client.writer.write_all(&chunk).await.is_err() {
                break;
            }
            sent += chunk.len();
        }
        let _ = client.writer.flush().await;

        // Keep client.writer open (no newline, no EOF): server must terminate on its own.
        let finished =
            tokio::time::timeout(std::time::Duration::from_secs(5), &mut client.server_task).await;
        assert!(
            finished.is_ok(),
            "server did not close within 5s on unterminated oversized MCP input"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn lightweight_requests_complete_before_concurrent_heavy_render() {
        let mut client = TestClient::spawn().await;
        client.initialize().await;

        let heavy_dsl = "\
size 800 600
camera auto
param a = 1 in 0.2..2.0
step 1 \"a=0.4\" set a=0.4
step 2 \"a=0.7\" set a=0.7
step 3 \"a=1.0\" set a=1.0
step 4 \"a=1.3\" set a=1.3
step 5 \"a=1.6\" set a=1.6
step 6 \"a=1.9\" set a=1.9
surface3d s1: z = a * sin(x * 1.5) * cos(y * 1.5) on -2.5..2.5, grid=24x24, \"s1\"
surface3d s2: z = -0.35 * (x^2 + y^2) + a on -2.5..2.5, grid=20x20, \"s2\"
";

        client
            .send_json(&json!({
                "jsonrpc": "2.0",
                "id": 201,
                "method": "tools/call",
                "params": {
                    "name": "figra_render_svg",
                    "arguments": {
                        "source": heavy_dsl,
                        "storyboard": true,
                        "columns": 3
                    }
                }
            }))
            .await;

        // Yield once so the server starts reading and dispatching the heavy render first.
        tokio::task::yield_now().await;

        client
            .send_json(&json!({ "jsonrpc": "2.0", "id": 202, "method": "ping" }))
            .await;
        client
            .send_json(&json!({
                "jsonrpc": "2.0",
                "id": 203,
                "method": "tools/call",
                "params": { "name": "figra_dsl_spec", "arguments": { "section": "rules" } }
            }))
            .await;

        let mut arrival_ids = Vec::with_capacity(3);
        let mut responses = std::collections::HashMap::new();
        for _ in 0..3 {
            let resp = client.read_response().await;
            let id = resp["id"].as_i64().expect("numeric response id");
            arrival_ids.push(id);
            responses.insert(id, resp);
        }

        assert_eq!(
            arrival_ids[2], 201,
            "expected ping (202) and figra_dsl_spec (203) to arrive before heavy render (201), got order: {arrival_ids:?}"
        );
        assert!(arrival_ids[..2].contains(&202));
        assert!(arrival_ids[..2].contains(&203));

        assert_eq!(responses[&202]["result"], json!({}));
        assert_eq!(
            responses[&203]["result"]["structuredContent"]["section"],
            "rules"
        );
        assert_ne!(responses[&201]["result"]["isError"], true);
        assert_eq!(
            responses[&201]["result"]["structuredContent"]["frame_count"],
            6
        );
        assert!(
            responses[&201]["result"]["structuredContent"]["svg"]
                .as_str()
                .unwrap()
                .starts_with("<svg ")
        );

        client.shutdown().await;
    }

    #[tokio::test(flavor = "current_thread")]
    async fn invalid_render_params_fail_before_acquiring_cpu_permit_and_closed_semaphore_maps_to_internal_error()
     {
        let server = FigraMcpServer::with_max_concurrency(1);
        let held_permit = Arc::clone(&server.cpu_semaphore)
            .acquire_owned()
            .await
            .expect("acquire sole permit");

        let invalid = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            server.figra_render_svg(Parameters(RenderSvgParams {
                source: "size 480 320\nrange auto\nf(x) = x^2".to_owned(),
                format: None,
                theme: None,
                transparent: None,
                title: None,
                raw_latex: None,
                labels: None,
                strict: None,
                step: Some(0),
                storyboard: None,
                columns: None,
                steps: None,
            })),
        )
        .await
        .expect("invalid params must not wait on semaphore");
        let err = invalid.expect_err("step=0 must fail with invalid_params");
        assert_eq!(err.code, rmcp::model::ErrorCode::INVALID_PARAMS);

        drop(held_permit);
        server.cpu_semaphore.close();
        let closed_err = server
            .figra_compile(Parameters(CompileParams {
                dsl: "size 480 320\nrange auto\nf(x) = x^2".to_owned(),
            }))
            .await
            .expect_err("closed semaphore must return internal_error");
        assert_eq!(closed_err.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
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
