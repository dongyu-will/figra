import fs from 'node:fs';
import { resolve } from 'node:path';
import { defineConfig, type Plugin } from 'vite';

function figraWasmAssetPlugin(): Plugin {
  const wasmPath = resolve(__dirname, '../../packages/figra/wasm/figra.wasm');

  return {
    name: 'figra-wasm-asset',
    configureServer(server) {
      server.middlewares.use('/figra.wasm', (_req, res) => {
        if (!fs.existsSync(wasmPath)) {
          res.statusCode = 404;
          res.end(`Missing WASM binary at ${wasmPath}. Run \`pnpm build:wasm\` first.`);
          return;
        }
        res.setHeader('Content-Type', 'application/wasm');
        fs.createReadStream(wasmPath).pipe(res);
      });
    },
    closeBundle() {
      if (!fs.existsSync(wasmPath)) {
        throw new Error(`Missing WASM binary at ${wasmPath}. Run \`pnpm build:wasm\` first.`);
      }
      const outDir = resolve(__dirname, 'dist');
      fs.mkdirSync(outDir, { recursive: true });
      fs.copyFileSync(wasmPath, resolve(outDir, 'figra.wasm'));
    },
  };
}

export default defineConfig({
  server: {
    fs: {
      allow: ['../..'],
    },
  },
  plugins: [figraWasmAssetPlugin()],
});
