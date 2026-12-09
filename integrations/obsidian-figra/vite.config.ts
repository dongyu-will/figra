import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '../..');
const requireFromPkg = createRequire(path.resolve(repoRoot, 'packages/figra/package.json'));
const katexCssPath = requireFromPkg.resolve('katex/dist/katex.min.css');
const katexDistDir = path.dirname(katexCssPath);
const katexPkgDir = path.dirname(katexDistDir);

export default {
  publicDir: false,
  resolve: {
    alias: {
      figra: path.resolve(repoRoot, 'packages/figra/dist/index.js'),
      katex: katexPkgDir,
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
      name: 'strip-bundled-wasm-url-for-obsidian',
      enforce: 'pre',
      transform(code: string, id: string) {
        if (!id.replace(/\\/g, '/').includes('/packages/figra/dist/')) {
          return null;
        }
        const pattern = /new URL\((['"])\.\.\/wasm\/figra\.wasm\1,\s*import\.meta\.url\)\.href/g;
        if (!pattern.test(code)) {
          return null;
        }
        return {
          code: code.replace(pattern, '"/figra.wasm"'),
          map: null,
        };
      },
    },
    {
      name: 'copy-figra-wasm-and-manifest',
      closeBundle() {
        const outDir = path.resolve(__dirname, 'dist');
        fs.mkdirSync(outDir, { recursive: true });
        fs.copyFileSync(
          path.resolve(__dirname, 'manifest.json'),
          path.join(outDir, 'manifest.json'),
        );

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

        const wasmFile = path.resolve(repoRoot, 'packages/figra/wasm/figra.wasm');
        if (!fs.existsSync(wasmFile)) {
          throw new Error(
            `Missing offline WASM binary at ${wasmFile}. Run \`pnpm build:wasm\` first.`,
          );
        }
        fs.copyFileSync(wasmFile, path.join(outDir, 'figra.wasm'));
      },
    },
  ],
};
