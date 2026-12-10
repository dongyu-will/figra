# Security Policy

## Supported Versions

Security fixes are applied to the latest `0.3.x` release line on `main`.

| Version | Supported |
| --- | --- |
| `0.3.x` | Yes |
| `< 0.3.0` | No |

## Reporting a Vulnerability

If you believe you have found a security vulnerability in Figra, please report it **privately** rather than opening a public GitHub issue.

- **Preferred**: open a [GitHub Security Advisory](https://github.com/dongyu-will/figra/security/advisories/new) in this repository.

Please include:

- A clear description of the issue and its potential impact
- Minimal reproduction input (such as a Figra DSL snippet, Scene JSON, or Markdown input)
- Affected component (`figra-expr`, `figra-dsl`, `figra-core`, `figra-svg`, `figra-cli`, `figra-mcp`, `figra` Web SDK, or `obsidian-figra`) and version / commit SHA
- Any suggested mitigation, if known

## Scope Highlights

Reports involving untrusted input are especially valuable in the following areas:

- **Parser & Evaluator Safety**: unbounded recursion, stack overflow, or resource exhaustion (CPU/memory) from adversarial DSL or mathematical expressions (see [`docs/SAFETY_LIMITS.md`](docs/SAFETY_LIMITS.md) for documented caps)
- **Web SDK & SVG Output**: HTML/DOM injection or XSS in `<figra-diagram>`, `figra/markdown`, or generated SVG output
- **CLI & MCP Server**: unsafe path handling or unexpected crashes on malformed inputs

## Disclosure Process

After receiving a report, maintainers will:

1. Acknowledge receipt and begin triage
2. Develop and verify a fix with regression tests
3. Coordinate a patch release and publish an advisory when appropriate
