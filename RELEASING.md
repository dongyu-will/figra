# Releasing Figra

This repository uses Git tags `vX.Y.Z` to trigger releases via [`.github/workflows/release.yml`](.github/workflows/release.yml), keeping the Rust workspace, Web SDK, Playground, Obsidian plugin, and release documentation aligned on a single version.

## Version Sources of Truth

| Location | Purpose |
| --- | --- |
| `VERSION` | Canonical single source of truth |
| `Cargo.toml` (`[workspace.package].version` & `[workspace.dependencies].figra-*`) | Rust workspace & internal crate versions |
| `Cargo.lock` | Locked Rust dependency graph & workspace package versions |
| `packages/figra/package.json` | `figra` npm SDK package version |
| `apps/playground/package.json` | `@figra/playground` workspace app version |
| `integrations/obsidian-figra/package.json` | Obsidian plugin npm manifest version |
| `integrations/obsidian-figra/manifest.json` | Obsidian community plugin manifest version |
| `README.md`, `README.zh-CN.md`, `packages/figra/README.md`, `docs/INTEGRATIONS.md` | Release download links & install snippets |

## Release Checklist

1. **Review `CHANGELOG.md`**:
   Ensure every user-visible change since the previous release is listed under `## [Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md).

2. **Synchronize the target version**:
   Run the sync script with the new SemVer version (for example `0.3.1`):
   ```bash
   pnpm version:sync 0.3.1
   ```
   This updates `VERSION`, `Cargo.toml`, all 4 JSON manifests, release links in README/integration docs, rolls `## [Unreleased]` to `## [0.3.1] - YYYY-MM-DD` (plus a fresh `## [Unreleased]` header) in `CHANGELOG.md`, and refreshes `Cargo.lock` via `cargo metadata`.
   *(Historical benchmark report lines such as `Verified **v0.3.0** metrics` and `benchmarks/README.md` are intentionally left untouched unless you re-run the benchmarks.)*

3. **Run local verification gates**:
   ```bash
   pnpm version:check
   cargo metadata --locked --format-version 1 > /dev/null
   ./scripts/check.sh
   pnpm test:e2e
   pnpm verify:pack
   ```

4. **Commit, tag, and push**:
   ```bash
   git add VERSION Cargo.toml Cargo.lock CHANGELOG.md \
     packages/figra/package.json \
     apps/playground/package.json \
     integrations/obsidian-figra/package.json \
     integrations/obsidian-figra/manifest.json \
     README.md README.zh-CN.md packages/figra/README.md docs/INTEGRATIONS.md
   git commit -m "chore(release): prepare v0.3.1"
   git tag v0.3.1
   git push origin main --tags
   ```

## Automated Release Pipeline

Pushing a `v*.*.*` tag runs `.github/workflows/release.yml`:

- **`verify`**: Validates `VERSION` consistency (`node scripts/set-version.mjs --check`), verifies `Cargo.lock` (`cargo metadata --locked`), runs `./scripts/check.sh`, 3-browser Playwright E2E, 64-scene benchmark + 38-scene semantic audits, and `pnpm verify:pack`.
- **`build-binaries`**: Builds `figra-cli` and `figra-mcp` archives for Linux (`x86_64`, `aarch64`), macOS (`aarch64`, `x86_64`), and Windows (`x86_64`).
- **`build-npm`**: Builds `wasm-opt`-optimized `packages/figra/wasm/figra.wasm` and packs `figra-<version>.tgz`.
- **`github-release`**: Generates `SHA256SUMS.txt` and creates the GitHub Release (skipped when triggered manually via `workflow_dispatch` with `dry_run: true`).
- **`publish-npm`**: Publishes `figra` to npm with `--provenance` when `NPM_TOKEN` is configured.

## Publishing Rust Crates to `crates.io` (Topological Order)

All 8 workspace crates carry `crates.io` metadata (`authors`, `license`, `repository`, `homepage`, `documentation`, `keywords`, `categories`, `description`). When publishing to `crates.io`, publish in dependency order so downstream crates resolve published upstream versions:

1. `figra-scene`
2. `figra-expr`
3. `figra-core`
4. `figra-dsl`
5. `figra-svg`
6. `figra-wasm`
7. `figra-cli`
8. `figra-mcp`
