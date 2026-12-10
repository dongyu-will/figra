import { expect, test, type Page } from '@playwright/test';

interface DisplayPointItem {
  kind: 'point_marker';
  source: string | null;
  center: { x: number; y: number };
}

interface DisplayListLike {
  width: number;
  height: number;
  theme: 'light' | 'dark';
  plot_clip_rect?: { x: number; y: number; width: number; height: number } | null;
  world_x_range: [number, number];
  world_y_range: [number, number];
  resolved_camera3d?: {
    yaw_deg: number;
    pitch_deg: number;
    zoom: number;
  } | null;
  items: Array<DisplayPointItem | { kind: string; source?: string | null; commands?: unknown[] }>;
}

interface InteractionEventDetail {
  type: string;
  id?: string;
  world?: { x: number; y: number };
  world_x_range?: [number, number];
  world_y_range?: [number, number];
  yaw_deg?: number;
  pitch_deg?: number;
  zoom?: number;
  committed?: boolean;
  dl: DisplayListLike;
}

declare global {
  interface Window {
    __figraReady?: boolean;
    __lastDl?: DisplayListLike;
    __interactions?: InteractionEventDetail[];
  }
}

function attachErrorGuards(page: Page): () => void {
  const errors: string[] = [];
  page.on('pageerror', (err) => {
    errors.push(`pageerror: ${err.message}`);
  });
  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      errors.push(`console.error: ${msg.text()}`);
    }
  });
  return () => {
    expect(errors, `Unexpected browser errors:\n${errors.join('\n')}`).toEqual([]);
  };
}

async function openHarness(page: Page): Promise<void> {
  await page.goto('/harness.html');
  await page.waitForFunction(() => Boolean(window.__figraReady));
}

async function mountDiagram(
  page: Page,
  dsl: string,
  attrs: Record<string, string | boolean> = {},
  containerWidth?: number,
): Promise<void> {
  await page.evaluate(
    ({ src, attributes, boxWidth }) => {
      const stage = document.getElementById('stage')!;
      stage.innerHTML = '';
      window.__lastDl = undefined;
      window.__interactions = [];

      const host = document.createElement('div');
      if (boxWidth !== undefined) {
        host.style.width = `${boxWidth}px`;
      }

      const el = document.createElement('figra-diagram') as HTMLElement & { dsl: string };
      el.id = 'diagram';
      for (const [k, v] of Object.entries(attributes)) {
        if (v === true) el.setAttribute(k, '');
        else if (typeof v === 'string') el.setAttribute(k, v);
      }
      el.addEventListener('figra-rendered', (ev) => {
        window.__lastDl = (ev as CustomEvent<DisplayListLike>).detail;
      });
      el.addEventListener('figra-interaction', (ev) => {
        const detail = (ev as CustomEvent<InteractionEventDetail>).detail;
        window.__interactions?.push(detail);
        window.__lastDl = detail.dl;
      });
      el.dsl = src;
      host.appendChild(el);
      stage.appendChild(host);
    },
    { src: dsl, attributes: attrs, boxWidth: containerWidth },
  );
  await page.waitForFunction(() => Boolean(window.__lastDl));
}

test('free point and on-curve point dragging recalculates dependent geometry', async ({ page }) => {
  const assertNoErrors = attachErrorGuards(page);
  await openHarness(page);

  const dsl = [
    'size 520 360',
    'range x -3..4 y -2..6 aspect=lock',
    'f(x) = 0.5*x^2 on -2.5..3.5, color=primary_curve',
    'point P = (1, 1), interactive=true, color=accent, label="P"',
    'point Q = on(f, 1.5), interactive=true, color=secondary_curve, label="Q"',
    'circle c1 = center_radius(P, 0.6), color=accent',
    'tangent T of f at Q, span=local(0.8, 0.8), color=secondary_curve',
  ].join('\n');

  await mountDiagram(page, dsl, { interactive: true });

  const canvas = page.locator('#diagram canvas');
  const box = (await canvas.boundingBox())!;
  expect(box.width).toBe(520);

  const beforeP = await page.evaluate(() => {
    const pt = window.__lastDl!.items.find(
      (it): it is DisplayPointItem => it.kind === 'point_marker' && it.source === 'P',
    )!;
    const circ = window.__lastDl!.items.find(
      (it) => it.kind === 'path' && it.source === 'c1',
    ) as { commands: Array<{ x?: number; y?: number }> };
    return { pt: pt.center, circCmd0: circ.commands[0] };
  });

  await page.mouse.move(box.x + beforeP.pt.x, box.y + beforeP.pt.y);
  await page.mouse.down();
  await page.mouse.move(box.x + beforeP.pt.x + 55, box.y + beforeP.pt.y - 35, { steps: 6 });
  await page.mouse.up();

  await page.waitForFunction(() =>
    window.__interactions?.some((e) => e.type === 'point' && e.id === 'P' && e.committed),
  );

  const afterP = await page.evaluate(() => {
    const pt = window.__lastDl!.items.find(
      (it): it is DisplayPointItem => it.kind === 'point_marker' && it.source === 'P',
    )!;
    const circ = window.__lastDl!.items.find(
      (it) => it.kind === 'path' && it.source === 'c1',
    ) as { commands: Array<{ x?: number; y?: number }> };
    return { pt: pt.center, circCmd0: circ.commands[0] };
  });

  expect(Math.hypot(afterP.pt.x - beforeP.pt.x, afterP.pt.y - beforeP.pt.y)).toBeGreaterThan(20);
  expect(afterP.circCmd0.x).not.toBeCloseTo(beforeP.circCmd0.x!, 1);

  const beforeQ = await page.evaluate(() => {
    const pt = window.__lastDl!.items.find(
      (it): it is DisplayPointItem => it.kind === 'point_marker' && it.source === 'Q',
    )!;
    return pt.center;
  });

  await page.mouse.move(box.x + beforeQ.x, box.y + beforeQ.y);
  await page.mouse.down();
  await page.mouse.move(box.x + beforeQ.x + 45, box.y + beforeQ.y, { steps: 6 });
  await page.mouse.up();

  await page.waitForFunction(() =>
    window.__interactions?.some((e) => e.type === 'point' && e.id === 'Q' && e.committed),
  );

  const qWorld = await page.evaluate(() => {
    const dl = window.__lastDl!;
    const pt = dl.items.find(
      (it): it is DisplayPointItem => it.kind === 'point_marker' && it.source === 'Q',
    )!;
    const pr = dl.plot_clip_rect ?? { x: 0, y: 0, width: dl.width, height: dl.height };
    const [wx0, wx1] = dl.world_x_range;
    const [wy0, wy1] = dl.world_y_range;
    const x = wx0 + ((pt.center.x - pr.x) / Math.max(pr.width, 1)) * (wx1 - wx0);
    const y = wy0 + ((pr.y + pr.height - pt.center.y) / Math.max(pr.height, 1)) * (wy1 - wy0);
    return { x, y, screenX: pt.center.x };
  });
  expect(qWorld.screenX).toBeGreaterThan(beforeQ.x + 15);
  expect(Math.abs(qWorld.y - 0.5 * qWorld.x * qWorld.x)).toBeLessThan(0.05);

  assertNoErrors();
});

test('2D pan, wheel zoom, scroll-guard HUD, and double-click reset', async ({ page }) => {
  const assertNoErrors = attachErrorGuards(page);
  await openHarness(page);

  await mountDiagram(
    page,
    'size 500 320\nrange x -3..3 y -2..2\nf(x) = sin(x), color=primary_curve',
    { interactive: true, 'scroll-guard': true },
  );

  const canvas = page.locator('#diagram canvas');
  const box = (await canvas.boundingBox())!;
  const cx = box.x + box.width / 2;
  const cy = box.y + box.height / 2;

  // Unfocused wheel triggers scroll-guard HUD without zooming
  await page.mouse.move(cx, cy);
  await page.mouse.wheel(0, -180);
  await expect(page.locator('#diagram .figra-hud')).toHaveAttribute('data-visible', 'true');
  const rangeAfterGuardedWheel = await page.evaluate(() => window.__lastDl!.world_x_range);
  expect(rangeAfterGuardedWheel[0]).toBeCloseTo(-3, 5);
  expect(rangeAfterGuardedWheel[1]).toBeCloseTo(3, 5);

  // Click to focus canvas, then wheel zooms in
  await page.mouse.click(cx, cy);
  await page.mouse.wheel(0, -240);
  await page.waitForFunction(() => {
    const r = window.__lastDl!.world_x_range;
    return r[1] - r[0] < 5.8;
  });
  const rangeAfterZoom = await page.evaluate(() => window.__lastDl!.world_x_range);
  expect(rangeAfterZoom[1] - rangeAfterZoom[0]).toBeLessThan(5.8);

  // Drag background to pan
  await page.mouse.move(cx, cy);
  await page.mouse.down();
  await page.mouse.move(cx + 80, cy + 40, { steps: 6 });
  await page.mouse.up();
  await page.waitForFunction(() =>
    window.__interactions?.some((e) => e.type === 'viewport' && e.committed),
  );
  const rangeAfterPan = await page.evaluate(() => window.__lastDl!.world_x_range);
  expect(rangeAfterPan[0]).toBeLessThan(rangeAfterZoom[0] - 0.1);

  // Double-click resets back to initial range [-3, 3]
  await page.mouse.dblclick(cx, cy);
  await page.waitForFunction(() => {
    const r = window.__lastDl!.world_x_range;
    return Math.abs(r[0] - -3) < 1e-4 && Math.abs(r[1] - 3) < 1e-4;
  });

  assertNoErrors();
});

test('3D camera orbit, wheel zoom, and double-click reset', async ({ page }) => {
  const assertNoErrors = attachErrorGuards(page);
  await openHarness(page);

  await mountDiagram(
    page,
    [
      'size 480 340',
      'axes off',
      'camera auto yaw=-50 pitch=24 proj=persp(10) axes=true',
      'solid b = box((0,0,0),(1,1,1)), color=primary_curve, fill=primary_curve, fill_opacity=0.14',
    ].join('\n'),
    { interactive: true },
  );

  const initialCam = await page.evaluate(() => window.__lastDl!.resolved_camera3d!);
  const canvas = page.locator('#diagram canvas');
  const box = (await canvas.boundingBox())!;
  const cx = box.x + box.width / 2;
  const cy = box.y + box.height / 2;

  // Orbit drag
  await page.mouse.move(cx, cy);
  await page.mouse.down();
  await page.mouse.move(cx + 60, cy + 30, { steps: 6 });
  await page.mouse.up();
  await page.waitForFunction(() =>
    window.__interactions?.some((e) => e.type === 'camera3d' && e.committed),
  );
  const afterOrbit = await page.evaluate(() => window.__lastDl!.resolved_camera3d!);
  expect(Math.abs(afterOrbit.yaw_deg - initialCam.yaw_deg)).toBeGreaterThan(5);

  // Wheel zoom
  await page.mouse.click(cx, cy);
  await page.mouse.wheel(0, -220);
  await page.waitForFunction(
    (z0) => (window.__lastDl?.resolved_camera3d?.zoom ?? z0) > z0 + 0.05,
    afterOrbit.zoom,
  );

  // Double-click resets camera
  await page.mouse.dblclick(cx, cy);
  await page.waitForFunction(
    ({ y0, p0 }) => {
      const c = window.__lastDl?.resolved_camera3d;
      return c !== null && c !== undefined && Math.abs(c.yaw_deg - y0) < 0.1 && Math.abs(c.pitch_deg - p0) < 0.1;
    },
    { y0: initialCam.yaw_deg, p0: initialCam.pitch_deg },
  );

  assertNoErrors();
});

test('theme toggle updates DisplayList, DOM attributes, Canvas background, and Playground works end-to-end', async ({
  page,
}) => {
  const assertNoErrors = attachErrorGuards(page);
  await openHarness(page);

  await mountDiagram(
    page,
    'size 360 240\nrange x -2..2 y -1..2\nf(x) = x^2, color=primary_curve',
    { theme: 'light' },
  );

  const readCornerPixel = () =>
    page.evaluate(() => {
      const canvas = document.querySelector('#diagram canvas') as HTMLCanvasElement;
      const ctx = canvas.getContext('2d')!;
      return Array.from(ctx.getImageData(2, 2, 1, 1).data);
    });

  expect(await readCornerPixel()).toEqual([255, 255, 255, 255]);
  await expect(page.locator('#diagram .figra-view')).toHaveAttribute('data-figra-theme', 'light');

  await page.evaluate(() => {
    window.__lastDl = undefined;
    document.getElementById('diagram')!.setAttribute('theme', 'dark');
  });
  await page.waitForFunction(() => window.__lastDl?.theme === 'dark');
  await expect(page.locator('#diagram .figra-view')).toHaveAttribute('data-figra-theme', 'dark');
  expect(await readCornerPixel()).toEqual([24, 24, 27, 255]);

  await page.evaluate(() => {
    window.__lastDl = undefined;
    document.getElementById('diagram')!.setAttribute('theme', 'light');
  });
  await page.waitForFunction(() => window.__lastDl?.theme === 'light');
  expect(await readCornerPixel()).toEqual([255, 255, 255, 255]);

  // Playground smoke test: loads cleanly, toggles theme, compiles edited DSL
  await page.goto('/playground/');
  await expect(page.locator('.dsl-editor')).toBeVisible();
  await expect(page.locator('.dsl-studio figra-diagram canvas')).toBeVisible();
  await page.waitForFunction(() => {
    const c = document.querySelector('.dsl-studio figra-diagram canvas') as HTMLCanvasElement | null;
    return Boolean(c && c.width > 0 && c.height > 0);
  });

  await page.click('#theme-toggle');
  await expect(page.locator('.dsl-studio figra-diagram .figra-view')).toHaveAttribute(
    'data-figra-theme',
    'dark',
  );

  const editor = page.locator('.dsl-editor');
  await editor.fill('size 460 300\nrange auto\nf(x) = cos(x), color=primary_curve');
  await expect(page.locator('.quality-pill')).toHaveClass(/pass/);

  assertNoErrors();
});

test.describe('mobile and narrow responsive interactions', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test('narrow responsive container, touch-action, pan drag, and lightbox work on mobile', async ({
    page,
  }) => {
    const assertNoErrors = attachErrorGuards(page);
    await openHarness(page);

    // Wide-aspect diagram inside a 200px container (verifies proportional padding adaptation)
    await mountDiagram(
      page,
      'size 600 150\nrange x -2..2 y -1..1\nf(x) = x^2, color=primary_curve',
      { responsive: true, interactive: true, 'scroll-guard': true, lightbox: true },
      200,
    );

    const narrowBox = (await page.locator('#diagram canvas').boundingBox())!;
    expect(narrowBox.width).toBeLessThanOrEqual(200);
    expect(narrowBox.height).toBeGreaterThan(20);

    // Mount standard 320px mobile diagram to verify touchAction, drag pan, and Lightbox
    await mountDiagram(
      page,
      'size 500 320\nrange x -3..3 y -2..2\nf(x) = sin(x), color=primary_curve',
      { responsive: true, interactive: true, 'scroll-guard': true, lightbox: true },
      320,
    );

    const canvas = page.locator('#diagram canvas');
    await expect(canvas).toHaveCSS('touch-action', 'pan-y');

    const box = (await canvas.boundingBox())!;
    expect(box.width).toBeLessThanOrEqual(320);

    const cx = box.x + box.width / 2;
    const cy = box.y + box.height / 2;
    await page.touchscreen.tap(cx, cy);
    await expect(canvas).toHaveCSS('touch-action', 'none');

    const beforePan = await page.evaluate(() => window.__lastDl!.world_x_range);
    await page.mouse.move(cx, cy);
    await page.mouse.down();
    await page.mouse.move(cx + 50, cy + 20, { steps: 6 });
    await page.mouse.up();
    await page.waitForFunction(() =>
      window.__interactions?.some((e) => e.type === 'viewport' && e.committed),
    );
    const afterPan = await page.evaluate(() => window.__lastDl!.world_x_range);
    expect(afterPan[0]).toBeLessThan(beforePan[0] - 0.1);

    // Open Lightbox via expand button and close with Escape
    await page.locator('#diagram .figra-expand-btn').click();
    const lightbox = page.locator('dialog.figra-lightbox');
    await expect(lightbox).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(lightbox).toHaveCount(0);

    assertNoErrors();
  });
});

test('switching from tall 100x1000 scene to 800x200 in 600px container uses new aspect ratio', async ({
  page,
}) => {
  const assertNoErrors = attachErrorGuards(page);
  await openHarness(page);

  await mountDiagram(
    page,
    'size 100 1000\nrange x -2..2 y -2..2\nf(x) = x, color=primary_curve',
    {},
    600,
  );
  const initialDl = await page.evaluate(() => window.__lastDl!);
  expect(initialDl.width).toBe(100);
  expect(initialDl.height).toBe(1000);

  await page.evaluate(() => {
    const el = document.getElementById('diagram') as HTMLElement & { dsl: string };
    window.__lastDl = undefined;
    el.setAttribute('responsive', '');
    el.dsl = 'size 800 200\nrange x -2..2 y -2..2\nf(x) = x^2, color=primary_curve';
  });
  await page.waitForFunction(
    () => window.__lastDl && window.__lastDl.width === 600 && window.__lastDl.height === 150,
  );

  const switchedDl = await page.evaluate(() => window.__lastDl!);
  expect(switchedDl.width).toBe(600);
  expect(switchedDl.height).toBe(150);

  assertNoErrors();
});

test('teaching step playback, node visibility toggle, and click-highlight sync across Canvas and SVG', async ({
  page,
}) => {
  const assertNoErrors = attachErrorGuards(page);
  await openHarness(page);

  const dsl = [
    'size 520 360',
    'range x -3..3 y -2..5',
    'axes xy',
    'step 1 "Base parabola" focus=f',
    'step 2 "Point on curve" focus=P',
    'step 3 "Tangent line" focus=P,T',
    'f(x) = 0.5*x^2, c=primary, "f", step=1',
    'point P = on(f, 1.5), c=accent, "P", pos=nw, step=2',
    'tangent T of f at P, span=1.0, c=secondary, "T", step=3',
  ].join('\n');

  await mountDiagram(page, dsl, { 'step-controls': 'auto', 'click-highlight': true });

  const stepBar = page.locator('#diagram .figra-step-bar');
  await expect(stepBar).toBeVisible();
  const caption = stepBar.locator('[data-figra-step="caption"]');
  await expect(caption).toHaveText('All (3 steps)');

  const baseRanges = await page.evaluate(() => ({
    x: window.__lastDl!.world_x_range,
    y: window.__lastDl!.world_y_range,
  }));

  // Click Next -> Step 1
  await stepBar.locator('[data-figra-step="next"]').click();
  await expect(caption).toHaveText('Step 1 / 3 · Base parabola');
  const dl1 = await page.evaluate(() => window.__lastDl!);
  expect(dl1.world_x_range).toEqual(baseRanges.x);
  expect(dl1.world_y_range).toEqual(baseRanges.y);
  expect(dl1.items.some((it) => it.source === 'f')).toBe(true);
  expect(dl1.items.some((it) => it.source === 'P')).toBe(false);
  expect(dl1.items.some((it) => it.source === 'T')).toBe(false);

  // Focus diagram root & press ArrowRight -> Step 2 (P highlighted, f dimmed)
  await page.locator('#diagram .figra-view').focus();
  await page.keyboard.press('ArrowRight');
  await expect(caption).toHaveText('Step 2 / 3 · Point on curve');
  const step2Info = await page.evaluate(() => {
    const fLabel = document.querySelector('#diagram .figra-label[data-source="f"]') as HTMLElement | null;
    const pLabel = document.querySelector('#diagram .figra-label[data-source="P"]') as HTMLElement | null;
    return {
      fOpacity: fLabel ? Number(fLabel.style.opacity || '1') : 1,
      pOpacity: pLabel ? Number(pLabel.style.opacity || '1') : 1,
      hasT: window.__lastDl!.items.some((it) => it.source === 'T'),
    };
  });
  expect(step2Info.fOpacity).toBeLessThan(0.5);
  expect(step2Info.pOpacity).toBe(1);
  expect(step2Info.hasT).toBe(false);

  // Click All -> reveals everything and clears highlight
  await stepBar.locator('[data-figra-step="all"]').click();
  await expect(caption).toHaveText('All (3 steps)');
  const allOpacity = await page.evaluate(() => {
    const fLabel = document.querySelector('#diagram .figra-label[data-source="f"]') as HTMLElement | null;
    return fLabel ? Number(fLabel.style.opacity || '1') : 1;
  });
  expect(allOpacity).toBe(1);

  // Visibility toggle hides and restores node T
  await page.evaluate(() => {
    const el = document.getElementById('diagram') as HTMLElement & {
      setNodeVisible: (id: string, visible: boolean) => void;
    };
    el.setNodeVisible('T', false);
  });
  const hasTWhileHidden = await page.evaluate(() =>
    window.__lastDl!.items.some((it) => it.source === 'T'),
  );
  expect(hasTWhileHidden).toBe(false);
  await page.evaluate(() => {
    const el = document.getElementById('diagram') as HTMLElement & {
      setNodeVisible: (id: string, visible: boolean) => void;
    };
    el.setNodeVisible('T', true);
  });
  const hasTAfterRestore = await page.evaluate(() =>
    window.__lastDl!.items.some((it) => it.source === 'T'),
  );
  expect(hasTAfterRestore).toBe(true);

  // Click point P on canvas via click-highlight -> dims f and exports dimmed SVG opacity
  const pScreen = await page.evaluate(() => {
    const pt = window.__lastDl!.items.find(
      (it): it is DisplayPointItem => it.kind === 'point_marker' && it.source === 'P',
    );
    return pt ? pt.center : null;
  });
  expect(pScreen).not.toBeNull();
  const canvasBox = (await page.locator('#diagram canvas').boundingBox())!;
  await page.mouse.click(canvasBox.x + pScreen!.x, canvasBox.y + pScreen!.y);
  await page.waitForFunction(() =>
    window.__interactions?.some(
      (e) => e.type === 'highlight' && Array.isArray((e as { nodeIds?: string[] }).nodeIds),
    ),
  );

  const highlightExport = await page.evaluate(() => {
    const el = document.getElementById('diagram') as HTMLElement & {
      exportSvg: (opts?: { labelMode?: 'text' | 'foreignObject' }) => string | null;
    };
    const fLabel = document.querySelector('#diagram .figra-label[data-source="f"]') as HTMLElement | null;
    return {
      fOpacity: fLabel ? Number(fLabel.style.opacity || '1') : 1,
      svg: el.exportSvg({ labelMode: 'text' }) ?? '',
    };
  });
  expect(highlightExport.fOpacity).toBeLessThan(0.5);
  expect(highlightExport.svg).toContain('opacity="0.28"');

  // Keyboard Enter on Next button preserves focus inside step bar, and switching to a simpler scene clears stale step/highlight
  await page.locator('#diagram .figra-step-btn[data-figra-step="next"]').focus();
  await page.keyboard.press('Enter');
  const focusAfterNext1 = await page.evaluate(() => {
    const active = document.activeElement as HTMLElement | null;
    return {
      step: active?.dataset.figraStep ?? null,
      caption: document.querySelector('#diagram .figra-step-caption')?.textContent ?? null,
    };
  });
  expect(focusAfterNext1.step).toBe('next');
  expect(focusAfterNext1.caption).toContain('Step 1 / 3');

  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  const focusAtMax = await page.evaluate(() => {
    const active = document.activeElement as HTMLElement | null;
    return {
      step: active?.dataset.figraStep ?? null,
      inStepBar: Boolean(active?.closest('.figra-step-bar')),
      caption: document.querySelector('#diagram .figra-step-caption')?.textContent ?? null,
    };
  });
  expect(focusAtMax.inStepBar).toBe(true);
  expect(focusAtMax.step).toBe('prev');
  expect(focusAtMax.caption).toContain('Step 3 / 3');

  await page.evaluate(() => {
    const el = document.getElementById('diagram') as HTMLElement & {
      dsl: string | null;
      getTeachingState: () => { active_step?: number | null; highlighted_nodes: string[] } | null;
    };
    el.dsl = 'range x -2..2 y -2..2\ng(x) = x';
  });
  await page.waitForFunction(() =>
    window.__lastDl?.items.some((it) => it.source === 'g'),
  );
  const afterSwitch = await page.evaluate(() => {
    const el = document.getElementById('diagram') as HTMLElement & {
      getTeachingState: () => { active_step?: number | null; highlighted_nodes: string[] } | null;
    };
    return {
      state: el.getTeachingState(),
      hasStepBar: Boolean(document.querySelector('#diagram .figra-step-bar')),
    };
  });
  expect(afterSwitch.state?.active_step ?? null).toBeNull();
  expect(afterSwitch.state?.highlighted_nodes).toEqual([]);
  expect(afterSwitch.hasStepBar).toBe(false);

  assertNoErrors();
});
