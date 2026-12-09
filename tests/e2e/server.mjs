import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '../..');
const PORT = Number(process.env.FIGRA_E2E_PORT || 4174);

const MIME_TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.map': 'application/json; charset=utf-8',
};

const MOUNTS = [
  ['/packages/figra/', path.join(REPO_ROOT, 'packages/figra')],
  ['/katex/', path.join(REPO_ROOT, 'packages/figra/node_modules/katex/dist')],
  ['/playground/', path.join(REPO_ROOT, 'apps/playground/dist')],
];

function resolveFile(reqPath) {
  if (reqPath === '/harness.html' || reqPath === '/') {
    return path.join(__dirname, 'harness.html');
  }
  if (reqPath === '/playground') {
    return path.join(REPO_ROOT, 'apps/playground/dist/index.html');
  }
  for (const [prefix, dir] of MOUNTS) {
    if (reqPath.startsWith(prefix)) {
      let rel = reqPath.slice(prefix.length);
      if (rel === '' || rel.endsWith('/')) {
        rel = `${rel}index.html`;
      }
      const resolved = path.resolve(dir, rel);
      if (resolved === dir || resolved.startsWith(`${dir}${path.sep}`)) {
        return resolved;
      }
      return null;
    }
  }
  return null;
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url || '/', `http://127.0.0.1:${PORT}`);
  const filePath = resolveFile(decodeURIComponent(url.pathname));
  if (!filePath || !fs.existsSync(filePath) || fs.statSync(filePath).isDirectory()) {
    res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
    res.end('Not Found');
    return;
  }
  const ext = path.extname(filePath).toLowerCase();
  res.writeHead(200, {
    'content-type': MIME_TYPES[ext] || 'application/octet-stream',
    'cache-control': 'no-store',
  });
  fs.createReadStream(filePath).pipe(res);
});

server.listen(PORT, '127.0.0.1', () => {
  console.log(`[figra-e2e] static server listening on http://127.0.0.1:${PORT}`);
});
