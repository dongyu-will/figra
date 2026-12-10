#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..');
const PKG_DIR = path.join(REPO_ROOT, 'packages', 'figra');
const SKIP_BROWSER = process.argv.includes('--no-browser');

const MIME_TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.svg': 'image/svg+xml',
  '.json': 'application/json; charset=utf-8',
};

function run(cmd, args, opts = {}) {
  const res = spawnSync(cmd, args, {
    encoding: 'utf8',
    ...opts,
  });
  if (res.status !== 0) {
    throw new Error(
      `Command failed (${res.status}): ${cmd} ${args.join(' ')}\nstdout:\n${res.stdout ?? ''}\nstderr:\n${res.stderr ?? ''}`,
    );
  }
  return res;
}

function assert(cond, message) {
  if (!cond) {
    throw new Error(`Assertion failed: ${message}`);
  }
}

function getFirefoxLaunchOptions() {
  if (process.platform !== 'darwin' || process.env.CFFIXED_USER_HOME) {
    return undefined;
  }
  const isolatedHome = path.join(os.tmpdir(), 'figra-pw-firefox-home');
  fs.mkdirSync(isolatedHome, { recursive: true });
  return {
    env: {
      ...process.env,
      CFFIXED_USER_HOME: isolatedHome,
    },
  };
}

function startStaticServer(rootDir) {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const reqUrl = new URL(req.url || '/', 'http://127.0.0.1');
      let rel = decodeURIComponent(reqUrl.pathname).replace(/^\/+/, '');
      if (!rel || rel.endsWith('/')) rel = `${rel}index.html`;
      const fullPath = path.resolve(rootDir, rel);
      if (!fullPath.startsWith(rootDir + path.sep) && fullPath !== rootDir) {
        res.writeHead(403);
        res.end('Forbidden');
        return;
      }
      if (!fs.existsSync(fullPath) || fs.statSync(fullPath).isDirectory()) {
        res.writeHead(404);
        res.end('Not Found');
        return;
      }
      const ext = path.extname(fullPath).toLowerCase();
      res.writeHead(200, {
        'content-type': MIME_TYPES[ext] || 'application/octet-stream',
        'cache-control': 'no-store',
      });
      fs.createReadStream(fullPath).pipe(res);
    });
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      resolve({ server, port: addr.port });
    });
  });
}

async function main() {
  const pkgJson = JSON.parse(fs.readFileSync(path.join(PKG_DIR, 'package.json'), 'utf8'));
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'figra-pack-verify-'));
  const consumerDir = path.join(tmpRoot, 'consumer');
  fs.mkdirSync(consumerDir, { recursive: true });

  try {
    console.log(`[verify-pack] 1/5 Packing figra@${pkgJson.version}...`);
    const packRes = run('npm', ['pack', '--pack-destination', tmpRoot, '--json'], { cwd: PKG_DIR });
    const packMeta = JSON.parse(packRes.stdout);
    assert(Array.isArray(packMeta) && packMeta.length === 1, 'Expected single npm pack entry');
    const entry = packMeta[0];
    const tgzPath = path.join(tmpRoot, entry.filename);
    assert(fs.existsSync(tgzPath), `Tarball not found: ${tgzPath}`);

    const packedFiles = entry.files.map((f) => f.path);
    const forbidden = packedFiles.filter(
      (p) =>
        !(
          p === 'package.json' ||
          p === 'README.md' ||
          p === 'LICENSE-MIT' ||
          p === 'LICENSE-APACHE' ||
          p.startsWith('dist/') ||
          p === 'wasm/figra.wasm'
        ),
    );
    assert(
      forbidden.length === 0,
      `Tarball contains unexpected files: ${forbidden.join(', ')}`,
    );
    for (const required of [
      'package.json',
      'README.md',
      'LICENSE-MIT',
      'LICENSE-APACHE',
      'dist/index.js',
      'dist/index.d.ts',
      'dist/markdown.js',
      'dist/markdown.d.ts',
      'wasm/figra.wasm',
    ]) {
      assert(packedFiles.includes(required), `Missing required tarball file: ${required}`);
    }
    console.log(
      `[verify-pack]     Tarball verified (${entry.filename}, ${(entry.size / 1024).toFixed(1)} KiB compressed, ${packedFiles.length} files)`,
    );

    console.log('[verify-pack] 2/5 Installing packed tarball in standalone consumer project...');
    fs.writeFileSync(
      path.join(consumerDir, 'package.json'),
      `${JSON.stringify(
        {
          name: 'figra-standalone-consumer',
          private: true,
          type: 'module',
        },
        null,
        2,
      )}\n`,
      'utf8',
    );
    run('npm', ['install', '--no-audit', '--no-fund', tgzPath], { cwd: consumerDir });

    console.log('[verify-pack] 3/5 Verifying Node ESM imports, WASM loading & TypeScript types...');
    fs.writeFileSync(
      path.join(consumerDir, 'node-smoke.mjs'),
      `import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import { FigraWasm, displayListToSvg, getDefaultWasmUrl } from 'figra';
import { markdownItFigra, remarkFigra, renderFigraBlockHtml } from 'figra/markdown';

const wasmUrl = getDefaultWasmUrl();
const wasmPath = fileURLToPath(wasmUrl);
const wasmBytes = fs.readFileSync(wasmPath);
const wasm = await FigraWasm.load(wasmBytes);

const dsl = [
  'size 520 340',
  'range x=0.01..100 y=-45..5',
  'axes semilogx x="\\\\omega" y="|H|" ticks=auto',
  'f(x) = -10*log10(1 + x^2) on 0.01..100, c=primary, label="20\\\\log_{10}|H|"',
  'point Wc = (1, -3.01), c=accent, label="-3\\\\,\\\\mathrm{dB}", pos=sw',
].join('\\n');

const audit = wasm.auditDsl(dsl);
if (!audit.compile.ok || audit.runtime_error || audit.quality?.status === 'fail') {
  throw new Error('WASM audit failed: ' + JSON.stringify(audit));
}

const { session } = wasm.createSession(audit.compile.scene, { theme: 'light' });
const dl = session.render();
session.dispose();
const svg = displayListToSvg(dl);
if (!svg.includes('<svg') || !svg.includes('viewBox="0 0 520 340"')) {
  throw new Error('Unexpected SVG output');
}

const html = renderFigraBlockHtml(dsl, { theme: 'auto', lightbox: true });
if (!html.includes('<figra-diagram') || !html.includes('lightbox')) {
  throw new Error('Unexpected markdown HTML output');
}
if (typeof markdownItFigra !== 'function' || typeof remarkFigra !== 'function') {
  throw new Error('Missing markdown plugins');
}
console.log('[verify-pack]     Node ESM + WASM audit/render + markdown OK (' + svg.length + ' B SVG)');
`,
      'utf8',
    );
    const nodeSmoke = run(process.execPath, ['node-smoke.mjs'], { cwd: consumerDir });
    process.stdout.write(nodeSmoke.stdout);

    fs.writeFileSync(
      path.join(consumerDir, 'tsconfig.json'),
      `${JSON.stringify(
        {
          compilerOptions: {
            target: 'ES2022',
            module: 'ESNext',
            moduleResolution: 'bundler',
            strict: true,
            noEmit: true,
            lib: ['ES2022', 'DOM'],
          },
          include: ['src/**/*.ts'],
        },
        null,
        2,
      )}\n`,
      'utf8',
    );
    fs.mkdirSync(path.join(consumerDir, 'src'), { recursive: true });
    fs.writeFileSync(
      path.join(consumerDir, 'src', 'main.ts'),
      `import 'katex/dist/katex.min.css';
import {
  FigraDiagramElement,
  registerFigraElement,
  type DisplayList,
} from 'figra';
import { renderFigraBlockHtml } from 'figra/markdown';

registerFigraElement();

const dsl = [
  'size 480 320',
  'range auto',
  'axes xy ticks',
  'f(x) = e^{-0.3*x}*sin(2*x) on 0..3*pi, c=primary, label="y=e^{-0.3x}\\\\sin 2x"',
  'area of f on 0..pi/2, f=shaded, fop=0.25',
  'point P = (pi/4, e^{-0.3*pi/4}), c=accent, label="P"',
].join('\\n');

const app = document.getElementById('app')!;
app.innerHTML = renderFigraBlockHtml(dsl, {
  theme: 'light',
  lightbox: true,
  scrollGuard: true,
});

const el = app.querySelector('figra-diagram') as FigraDiagramElement;
el.addEventListener('figra-rendered', (ev: Event) => {
  const dl = (ev as CustomEvent<DisplayList>).detail;
  (window as unknown as { __verifiedDl?: DisplayList; __verifiedSvg?: string | null }).__verifiedDl = dl;
  (window as unknown as { __verifiedSvg?: string | null }).__verifiedSvg = el.exportSvg();
});
`,
      'utf8',
    );
    fs.writeFileSync(
      path.join(consumerDir, 'index.html'),
      `<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <title>Figra Standalone Consumer Test</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
`,
      'utf8',
    );

    const tscBin = path.join(REPO_ROOT, 'node_modules', '.bin', 'tsc');
    run(tscBin, ['--noEmit', '-p', path.join(consumerDir, 'tsconfig.json')], { cwd: consumerDir });
    console.log('[verify-pack]     TypeScript typecheck OK');

    console.log('[verify-pack] 4/5 Bundling standalone Vite app (zero-config WASM resolution)...');
    const viteBin = path.join(PKG_DIR, 'node_modules', '.bin', 'vite');
    run(viteBin, ['build'], { cwd: consumerDir });

    const distAssetsDir = path.join(consumerDir, 'dist', 'assets');
    const assets = fs.readdirSync(distAssetsDir);
    const wasmAsset = assets.find((f) => f.endsWith('.wasm'));
    assert(Boolean(wasmAsset), `Vite bundle did not emit a .wasm asset in ${distAssetsDir}`);
    console.log(`[verify-pack]     Vite production bundle OK (auto-emitted ${wasmAsset})`);

    if (SKIP_BROWSER) {
      console.log('[verify-pack] 5/5 Skipped browser verification (--no-browser)');
    } else {
      console.log(
        '[verify-pack] 5/5 Verifying built standalone bundle in Chromium, WebKit & Firefox...',
      );
      const pw = await import('@playwright/test');
      const { server, port } = await startStaticServer(path.join(consumerDir, 'dist'));
      try {
        const browsers = [
          { name: 'chromium', type: pw.chromium, opts: undefined },
          { name: 'webkit', type: pw.webkit, opts: undefined },
          { name: 'firefox', type: pw.firefox, opts: getFirefoxLaunchOptions() },
        ];
        for (const b of browsers) {
          const browser = await b.type.launch(b.opts);
          try {
            const page = await browser.newPage({ viewport: { width: 1024, height: 768 } });
            const errors = [];
            page.on('pageerror', (err) => errors.push(`pageerror: ${err.message}`));
            page.on('console', (msg) => {
              if (msg.type() === 'error') errors.push(`console.error: ${msg.text()}`);
            });
            page.on('response', (resp) => {
              if (resp.status() >= 400) {
                errors.push(`HTTP ${resp.status()} ${resp.url()}`);
              }
            });

            await page.goto(`http://127.0.0.1:${port}/`);
            await page.waitForFunction(() => Boolean(window.__verifiedDl), { timeout: 15_000 });
            const info = await page.evaluate(() => {
              const canvas = document.querySelector('figra-diagram canvas');
              const katexCount = document.querySelectorAll('figra-diagram .figra-label .katex').length;
              const dl = window.__verifiedDl;
              const svg = window.__verifiedSvg || '';
              return {
                canvasW: canvas ? canvas.width : 0,
                canvasH: canvas ? canvas.height : 0,
                katexCount,
                itemCount: dl?.items?.length ?? 0,
                hasSvg: svg.includes('<svg') && svg.includes('</svg>'),
              };
            });
            assert(info.canvasW > 0 && info.canvasH > 0, `${b.name}: empty canvas`);
            assert(info.katexCount > 0, `${b.name}: expected KaTeX labels, got 0`);
            assert(info.itemCount > 5, `${b.name}: too few display items (${info.itemCount})`);
            assert(info.hasSvg, `${b.name}: exportSvg() did not return valid SVG`);
            assert(errors.length === 0, `${b.name}: browser errors:\n${errors.join('\n')}`);
            console.log(
              `[verify-pack]     ${b.name}: OK (canvas ${info.canvasW}x${info.canvasH}, ${info.katexCount} KaTeX labels, ${info.itemCount} items, 0 errors)`,
            );
          } finally {
            await browser.close();
          }
        }
      } finally {
        server.close();
      }
    }

    console.log('[verify-pack] ALL DISTRIBUTION CHECKS PASSED');
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.message : String(err));
  process.exit(1);
});
