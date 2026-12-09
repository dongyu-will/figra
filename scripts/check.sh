#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "[1/5] Rust formatting check..."
cargo fmt --all -- --check

echo "[2/5] Rust static lint/check..."
if cargo clippy --version >/dev/null 2>&1; then
  cargo clippy --workspace --all-targets -- -D warnings
else
  echo "  note: cargo-clippy not installed; running RUSTFLAGS='-D warnings' cargo check --workspace --all-targets"
  RUSTFLAGS="-D warnings" cargo check --workspace --all-targets
fi

echo "[3/5] figra-wasm feature matrix check..."
RUSTFLAGS="-D warnings" cargo check -p figra-wasm --no-default-features --all-targets
RUSTFLAGS="-D warnings" cargo check -p figra-wasm --no-default-features --features dsl --all-targets

echo "[4/5] Rust test suite (workspace + figra-wasm feature matrix)..."
cargo test --workspace
cargo test -p figra-wasm --no-default-features
cargo test -p figra-wasm --no-default-features --features dsl

echo "[5/5] Web check (typecheck + knip audit:unused + wasm + vite build)..."
pnpm --dir web check

echo "[figra check] ALL GATES PASSED"
