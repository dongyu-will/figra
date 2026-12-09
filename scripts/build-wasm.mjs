#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');

const CARGO_OUT_WASM = path.join(
  REPO_ROOT,
  'target',
  'wasm32-unknown-unknown',
  'wasm-release',
  'figra_wasm.wasm',
);
const STAMP_PATH = path.join(
  REPO_ROOT,
  'target',
  'wasm32-unknown-unknown',
  'wasm-release',
  'figra_wasm.stamp',
);
const DEST_DIR = path.join(REPO_ROOT, 'packages', 'figra', 'wasm');
const DEST_WASM = path.join(DEST_DIR, 'figra.wasm');

const OPT_FLAGS = [
  '-Oz',
  '--enable-bulk-memory',
  '--enable-nontrapping-float-to-int',
  '--enable-sign-ext',
  '--enable-mutable-globals',
];

function sha256File(filePath) {
  return crypto.createHash('sha256').update(fs.readFileSync(filePath)).digest('hex');
}

const cargoBuild = spawnSync(
  'cargo',
  ['build', '--profile', 'wasm-release', '--target', 'wasm32-unknown-unknown', '-p', 'figra-wasm'],
  { cwd: REPO_ROOT, stdio: 'inherit' },
);
if (cargoBuild.status !== 0) {
  process.exit(cargoBuild.status ?? 1);
}

const rawSha = sha256File(CARGO_OUT_WASM);

const wasmOptCheck = spawnSync('wasm-opt', ['--version'], { encoding: 'utf8' });
const hasWasmOpt = wasmOptCheck.status === 0;
const wasmOptVersion = hasWasmOpt
  ? (wasmOptCheck.stdout || wasmOptCheck.stderr || 'wasm-opt').trim()
  : 'none';
const optFlagsStr = hasWasmOpt ? OPT_FLAGS.join(' ') : 'none';

if (fs.existsSync(DEST_WASM) && fs.existsSync(STAMP_PATH)) {
  try {
    const stamp = JSON.parse(fs.readFileSync(STAMP_PATH, 'utf8'));
    const destSha = sha256File(DEST_WASM);
    if (
      stamp &&
      stamp.rawSha === rawSha &&
      stamp.optVersion === wasmOptVersion &&
      stamp.optFlags === optFlagsStr &&
      stamp.destSha === destSha
    ) {
      console.log(
        '[build-wasm] packages/figra/wasm/figra.wasm is up to date (skipping copy & wasm-opt)',
      );
      process.exit(0);
    }
  } catch {
    // Re-publish if stamp is malformed or legacy format.
  }
}

fs.mkdirSync(DEST_DIR, { recursive: true });
const tmpWasm = path.join(DEST_DIR, `figra.wasm.tmp.${process.pid}`);

try {
  fs.copyFileSync(CARGO_OUT_WASM, tmpWasm);
  if (hasWasmOpt) {
    const optRes = spawnSync('wasm-opt', [...OPT_FLAGS, tmpWasm, '-o', tmpWasm], {
      cwd: REPO_ROOT,
      stdio: 'inherit',
    });
    if (optRes.status !== 0) {
      process.exit(optRes.status ?? 1);
    }
  }
  fs.renameSync(tmpWasm, DEST_WASM);
} finally {
  if (fs.existsSync(tmpWasm)) {
    fs.unlinkSync(tmpWasm);
  }
}

const destSha = sha256File(DEST_WASM);
fs.writeFileSync(
  STAMP_PATH,
  `${JSON.stringify({ rawSha, optVersion: wasmOptVersion, optFlags: optFlagsStr, destSha })}\n`,
  'utf8',
);
