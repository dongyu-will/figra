import { resolve } from 'node:path';
import { defineConfig, type Plugin } from 'vite';

function preserveBundledWasmUrlPlugin(): Plugin {
  let replaced = 0;

  return {
    name: 'preserve-bundled-wasm-url',
    renderChunk(code) {
      const pattern = /(['"])__FIGRA_BUNDLED_WASM_URL__\1/g;
      if (!pattern.test(code)) {
        return null;
      }
      replaced += 1;
      return {
        code: code.replace(pattern, 'new URL("../wasm/figra.wasm", import.meta.url).href'),
        map: null,
      };
    },
    generateBundle() {
      if (replaced === 0) {
        this.error('Expected __FIGRA_BUNDLED_WASM_URL__ sentinel in bundle output.');
      }
    },
  };
}

export default defineConfig({
  publicDir: false,
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: true,
    lib: {
      entry: {
        index: resolve(__dirname, 'src/index.ts'),
        markdown: resolve(__dirname, 'src/markdown.ts'),
      },
      formats: ['es'],
      fileName: (_format, entryName) => `${entryName}.js`,
    },
    rollupOptions: {
      external: ['katex'],
    },
  },
  plugins: [preserveBundledWasmUrlPlugin()],
});
