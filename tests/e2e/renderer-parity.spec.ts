import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

const REPO_ROOT = path.resolve(__dirname, '../..');
let cliBin = '';

const PARITY_DSL = [
  'size 460 320',
  'range x -3..3 y -2..3 aspect=lock',
  'axes grid=true x="x" y="y" origin="O" ticks=auto',
  'f(x) = 0.35*x^2 - 0.5 on -2.5..2.5, color=primary_curve, label="f(x)"',
  'g(x) = 0.6*x + 0.8 on -2.5..2.5, color=secondary_curve, dash=dashed',
  'area A between g and f on -1.5..1.5, fill=shaded_fill, fill_opacity=0.28, pattern=hatch(45, 7)',
  'region R: x >= -2.2, x <= -0.8, y >= 0, y <= 1.6, fill=tertiary_curve, fill_opacity=0.35, pattern=crosshatch(30, 8), border=tertiary_curve',
  'region D: x >= 1.0, x <= 2.4, y >= -1.2, y <= 0.4, fill=accent, fill_opacity=0.45, pattern=dots(7, 1.4), border=accent',
  'point P = (0, 1), marker=solid, color=accent, label="P"',
  'segment s_thru_h = (-2.5, 0.2) -- (-0.5, 0.2), color=secondary_curve',
  'point H = (-1.5, 0.2), marker=hollow, color=primary_curve, label="H"',
  'segment s_dot = (-2.5, -1.2) -- (2.5, -1.2), dash=dotted, color=auxiliary',
  'vector v = (0, 0) -> (1.6, 1.4), color=accent',
].join('\n');

interface ParityDisplayList {
  width: number;
  height: number;
  items: Array<{
    kind: string;
    source?: string | null;
    center?: { x: number; y: number };
    box_rect?: { x: number; y: number; width: number; height: number };
  }>;
}

declare global {
  interface Window {
    __figraReady?: boolean;
    __lastDl?: ParityDisplayList;
  }
}

function attachErrorGuards(page: Page): () => void {
  const errors: string[] = [];
  page.on('pageerror', (err) => errors.push(`pageerror: ${err.message}`));
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(`console.error: ${msg.text()}`);
  });
  return () => expect(errors).toEqual([]);
}

function renderRustSvg(dsl: string, theme: 'light' | 'dark', transparent = false): string {
  const args = ['render', '-', '--theme', theme, '--labels', 'none'];
  if (transparent) args.push('--transparent');
  const res = spawnSync(cliBin, args, {
    cwd: REPO_ROOT,
    input: dsl,
    encoding: 'utf8',
  });
  if (res.status !== 0 || !res.stdout.includes('<svg')) {
    throw new Error(`figra-cli render failed (exit ${res.status}): ${res.stderr}`);
  }
  return res.stdout;
}

async function mountParityDiagram(
  page: Page,
  options: { theme: 'light' | 'dark'; labels: 'all' | 'none'; transparent?: boolean },
): Promise<void> {
  await page.goto('/harness.html');
  await page.waitForFunction(() => Boolean(window.__figraReady));
  await page.evaluate(
    ({ src, opts }) => {
      const stage = document.getElementById('stage')!;
      stage.innerHTML = '';
      window.__lastDl = undefined;

      const el = document.createElement('figra-diagram') as HTMLElement & { dsl: string };
      el.id = 'parity-diagram';
      el.setAttribute('theme', opts.theme);
      el.setAttribute('labels', opts.labels);
      if (opts.transparent) el.setAttribute('transparent', '');
      el.addEventListener('figra-rendered', (ev) => {
        window.__lastDl = (ev as CustomEvent<ParityDisplayList>).detail;
      });
      el.dsl = src;
      stage.appendChild(el);
    },
    { src: PARITY_DSL, opts: options },
  );
  await page.waitForFunction(() => Boolean(window.__lastDl));
}

test.beforeAll(() => {
  const exe = process.platform === 'win32' ? 'figra-cli.exe' : 'figra-cli';
  const candidate = path.join(REPO_ROOT, 'target/debug', exe);
  const built = spawnSync('cargo', ['build', '-q', '-p', 'figra-cli'], {
    cwd: REPO_ROOT,
    encoding: 'utf8',
  });
  if (built.status !== 0 || !fs.existsSync(candidate)) {
    throw new Error(`Failed to build figra-cli:\n${built.stderr}`);
  }
  cliBin = candidate;
});

test('Canvas and exported PNG match pixel-for-pixel across light, dark, and transparent modes', async ({
  page,
}) => {
  const assertNoErrors = attachErrorGuards(page);

  for (const cfg of [
    { theme: 'light' as const, labels: 'none' as const, transparent: false },
    { theme: 'dark' as const, labels: 'none' as const, transparent: false },
    { theme: 'light' as const, labels: 'none' as const, transparent: true },
  ]) {
    await mountParityDiagram(page, cfg);

    const rustTransparentSvg = cfg.transparent ? renderRustSvg(PARITY_DSL, cfg.theme, true) : '';

    const diff = await page.evaluate(async (rTransSvg) => {
      const el = document.getElementById('parity-diagram') as HTMLElement & {
        exportPng: (opts?: { scale?: number }) => Promise<Blob>;
        exportSvg: () => string;
      };
      const canvas = el.querySelector('canvas')!;
      const cCtx = canvas.getContext('2d')!;
      const cData = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height).data;

      const blob = await el.exportPng({ scale: 1 });
      const bmp = await createImageBitmap(blob);
      const pCanvas = document.createElement('canvas');
      pCanvas.width = bmp.width;
      pCanvas.height = bmp.height;
      const pCtx = pCanvas.getContext('2d')!;
      pCtx.drawImage(bmp, 0, 0);
      const pData = pCtx.getImageData(0, 0, pCanvas.width, pCanvas.height).data;

      let mismatch = 0;
      const total = canvas.width * canvas.height;
      for (let i = 0; i < cData.length; i += 4) {
        const ca = cData[i + 3];
        const pa = pData[i + 3];
        // Compare premultiplied RGB + alpha so 1-LSB PNG unpremultiply quantization
        // on low-alpha anti-aliased edge pixels does not amplify by 255/alpha.
        const d = Math.max(
          Math.abs((cData[i] * ca - pData[i] * pa) / 255),
          Math.abs((cData[i + 1] * ca - pData[i + 1] * pa) / 255),
          Math.abs((cData[i + 2] * ca - pData[i + 2] * pa) / 255),
          Math.abs(ca - pa),
        );
        if (d > 4) mismatch += 1;
      }

      const jsSvg = el.exportSvg();
      let hollowCenterAlphas: {
        canvas: number;
        png: number;
        jsSvg: number;
        rustSvg: number;
      } | null = null;
      if (rTransSvg) {
        const hItem = window.__lastDl!.items.find(
          (it) => it.kind === 'point_marker' && it.source === 'H',
        );
        const cx = Math.round(hItem!.center!.x);
        const cy = Math.round(hItem!.center!.y);
        const idx = (cy * canvas.width + cx) * 4 + 3;

        const rasterizeAlphaAt = async (svgText: string): Promise<number> => {
          const img = new Image();
          img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgText)}`;
          await img.decode();
          const sc = document.createElement('canvas');
          sc.width = canvas.width;
          sc.height = canvas.height;
          const sctx = sc.getContext('2d')!;
          sctx.drawImage(img, 0, 0, sc.width, sc.height);
          return sctx.getImageData(0, 0, sc.width, sc.height).data[idx];
        };

        hollowCenterAlphas = {
          canvas: cData[idx],
          png: pData[idx],
          jsSvg: await rasterizeAlphaAt(jsSvg),
          rustSvg: await rasterizeAlphaAt(rTransSvg),
        };
      }

      void cCtx;
      return {
        cWidth: canvas.width,
        cHeight: canvas.height,
        pWidth: pCanvas.width,
        pHeight: pCanvas.height,
        cCornerAlpha: cData[3],
        pCornerAlpha: pData[3],
        mismatchRatio: mismatch / total,
        svg: jsSvg,
        hollowCenterAlphas,
      };
    }, rustTransparentSvg);

    expect(diff.pWidth).toBe(diff.cWidth);
    expect(diff.pHeight).toBe(diff.cHeight);
    expect(diff.mismatchRatio).toBeLessThan(0.002);
    if (cfg.transparent) {
      expect(diff.cCornerAlpha).toBe(0);
      expect(diff.pCornerAlpha).toBe(0);
      expect(diff.svg).not.toContain('<rect x="0" y="0" width="460" height="320" fill="#ffffff"');
      expect(diff.svg).toContain('maskUnits="userSpaceOnUse"');
      expect(diff.hollowCenterAlphas).toEqual({
        canvas: 0,
        png: 0,
        jsSvg: 0,
        rustSvg: 0,
      });
    }
  }

  // Exported PNG with labels="all" renders visible glyphs inside every label box_rect
  await mountParityDiagram(page, { theme: 'light', labels: 'all', transparent: false });
  const labelCheck = await page.evaluate(async () => {
    const el = document.getElementById('parity-diagram') as HTMLElement & {
      exportPng: (opts?: { scale?: number }) => Promise<Blob>;
    };
    const dl = window.__lastDl!;
    const blob = await el.exportPng({ scale: 1 });
    const bmp = await createImageBitmap(blob);
    const cvs = document.createElement('canvas');
    cvs.width = bmp.width;
    cvs.height = bmp.height;
    const ctx = cvs.getContext('2d')!;
    ctx.drawImage(bmp, 0, 0);

    const emptyBoxes: number[] = [];
    const labelItems = dl.items.filter((it) => it.kind === 'math_label');
    labelItems.forEach((it, idx) => {
      const r = it.box_rect!;
      const x = Math.max(0, Math.floor(r.x));
      const y = Math.max(0, Math.floor(r.y));
      const w = Math.max(1, Math.min(cvs.width - x, Math.ceil(r.width)));
      const h = Math.max(1, Math.min(cvs.height - y, Math.ceil(r.height)));
      const data = ctx.getImageData(x, y, w, h).data;
      let nonWhite = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i] < 245 || data[i + 1] < 245 || data[i + 2] < 245) nonWhite += 1;
      }
      if (nonWhite === 0) emptyBoxes.push(idx);
    });
    return { width: cvs.width, height: cvs.height, labelCount: labelItems.length, emptyBoxes };
  });

  expect(labelCheck.width).toBe(460);
  expect(labelCheck.height).toBe(320);
  expect(labelCheck.labelCount).toBeGreaterThan(3);
  expect(labelCheck.emptyBoxes).toEqual([]);

  assertNoErrors();
});

test('Canvas, JS SVG, and Rust figra-svg match structurally and visually across light and dark themes', async ({
  page,
}) => {
  const assertNoErrors = attachErrorGuards(page);

  for (const theme of ['light', 'dark'] as const) {
    const rustSvg = renderRustSvg(PARITY_DSL, theme);
    await mountParityDiagram(page, { theme, labels: 'none' });

    const parity = await page.evaluate(async (rSvg) => {
      const el = document.getElementById('parity-diagram') as HTMLElement & {
        exportSvg: () => string;
      };
      const jsSvg = el.exportSvg();
      const canvas = el.querySelector('canvas')!;
      const cData = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height).data;

      const rasterizeSvg = async (svgText: string): Promise<Uint8ClampedArray> => {
        const img = new Image();
        img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgText)}`;
        await img.decode();
        const sc = document.createElement('canvas');
        sc.width = canvas.width;
        sc.height = canvas.height;
        const sctx = sc.getContext('2d')!;
        sctx.drawImage(img, 0, 0, sc.width, sc.height);
        return sctx.getImageData(0, 0, sc.width, sc.height).data;
      };

      const jsSvgData = await rasterizeSvg(jsSvg);
      const rustSvgData = await rasterizeSvg(rSvg);

      const diffRatio = (a: Uint8ClampedArray, b: Uint8ClampedArray, tol: number): number => {
        let mismatch = 0;
        const total = a.length / 4;
        for (let i = 0; i < a.length; i += 4) {
          const d = Math.max(
            Math.abs(a[i] - b[i]),
            Math.abs(a[i + 1] - b[i + 1]),
            Math.abs(a[i + 2] - b[i + 2]),
            Math.abs(a[i + 3] - b[i + 3]),
          );
          if (d > tol) mismatch += 1;
        }
        return mismatch / total;
      };

      return {
        jsSvg,
        canvasVsJsSvg: diffRatio(cData, jsSvgData, 24),
        jsSvgVsRustSvg: diffRatio(jsSvgData, rustSvgData, 24),
      };
    }, rustSvg);

    // Structural parity between JS SVG and Rust SVG
    expect(parity.jsSvg).toContain('viewBox="0 0 460 320"');
    expect(rustSvg).toContain('viewBox="0 0 460 320"');
    expect((parity.jsSvg.match(/<pattern /g) ?? []).length).toBe(3);
    expect((rustSvg.match(/<pattern /g) ?? []).length).toBe(3);
    expect(parity.jsSvg).toContain('rotate(-45)');
    expect(rustSvg).toContain('rotate(-45)');
    expect(parity.jsSvg).toContain('rotate(-30)');
    expect(rustSvg).toContain('rotate(-30)');

    // Pixel parity thresholds
    expect(parity.canvasVsJsSvg).toBeLessThan(0.03);
    expect(parity.jsSvgVsRustSvg).toBeLessThan(0.015);
  }

  assertNoErrors();
});
