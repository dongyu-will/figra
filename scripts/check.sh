#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "[1/4] Rust formatting check..."
cargo fmt --all -- --check

echo "[2/4] Rust static lint/check..."
if cargo clippy --version >/dev/null 2>&1; then
  cargo clippy --workspace --all-targets -- -D warnings
  cargo clippy --target wasm32-unknown-unknown -p figra-abi -- -D warnings
else
  echo "  note: cargo-clippy not installed; running RUSTFLAGS='-D warnings' cargo check --workspace --all-targets"
  RUSTFLAGS="-D warnings" cargo check --workspace --all-targets
  RUSTFLAGS="-D warnings" cargo check --target wasm32-unknown-unknown -p figra-abi
fi

echo "[3/4] Rust workspace test suite..."
cargo test --workspace

echo "[4/4] JS/TS workspace check (wasm + sdk + playground + obsidian + typecheck + knip + test)..."
pnpm check

echo "[figra check] ALL GATES PASSED"
