import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '../..');

export default {
  publicDir: false,
  resolve: {
    alias: {
      figra: path.resolve(repoRoot, 'web/dist/index.js'),
      katex: path.resolve(repoRoot, 'web/node_modules/katex'),
    },
  },
  build: {
    outDir: path.resolve(__dirname, 'dist'),
    emptyOutDir: true,
    lib: {
      entry: path.resolve(__dirname, 'src/main.ts'),
      formats: ['cjs'],
      fileName: () => 'main.js',
    },
    rollupOptions: {
      external: ['obsidian'],
    },
  },
  plugins: [
    {
      name: 'copy-figra-slim-wasm-and-manifest',
      closeBundle() {
        const outDir = path.resolve(__dirname, 'dist');
        fs.mkdirSync(outDir, { recursive: true });
        fs.copyFileSync(
          path.resolve(__dirname, 'manifest.json'),
          path.join(outDir, 'manifest.json'),
        );

        const katexDistDir = path.resolve(repoRoot, 'web/node_modules/katex/dist');
        const katexCssPath = path.join(katexDistDir, 'katex.min.css');
        if (!fs.existsSync(katexCssPath)) {
          throw new Error(`Missing KaTeX stylesheet at ${katexCssPath}`);
        }
        let katexCss = fs.readFileSync(katexCssPath, 'utf8');
        katexCss = katexCss.replace(
          /url\((fonts\/[^)]+\.woff2)\)\s*format\(["']woff2["']\)(?:,\s*url\([^)]+\)\s*format\(["'][^"']+["']\))*/g,
          (_match, relFontPath) => {
            const fontAbs = path.join(katexDistDir, relFontPath);
            if (!fs.existsSync(fontAbs)) {
              throw new Error(`Missing KaTeX font asset: ${fontAbs}`);
            }
            const b64 = fs.readFileSync(fontAbs).toString('base64');
            return `url("data:font/woff2;base64,${b64}") format("woff2")`;
          },
        );
        const pluginCss = fs.readFileSync(path.resolve(__dirname, 'styles.css'), 'utf8');
        fs.writeFileSync(path.join(outDir, 'styles.css'), `${katexCss}\n\n${pluginCss}`, 'utf8');

        const slimWasm = path.resolve(repoRoot, 'web/wasm/figra_wasm_slim.wasm');
        if (!fs.existsSync(slimWasm)) {
          throw new Error(
            `Missing offline WASM binary at ${slimWasm}. Run \`pnpm --dir web build:wasm:slim\` first.`,
          );
        }
        fs.copyFileSync(slimWasm, path.join(outDir, 'figra_wasm_slim.wasm'));
      },
    },
  ],
};
