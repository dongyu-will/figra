import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import ts from 'typescript';

import {
  FigraWasm,
  configureFigraRuntime,
  createMacroPlugin,
  displayListToSvg,
  getDefaultWasmUrl,
  getFigraPluginRevision,
  getRegisteredFigraPlugins,
  getSharedFigraRuntime,
  observeHostTheme,
  registerFigraElement,
  registerFigraPlugin,
  resolveColor,
  resolveHostTheme,
  storyboardFramesToSvg,
  unregisterFigraPlugin,
} from '../dist/index.js';
import {
  detectStreamingFigraFence,
  escapeHtmlAttr,
  markdownItFigra,
  parseFigraFenceMeta,
  remarkFigra,
  renderFigraBlockHtml,
} from '../dist/markdown.js';

const REQUIRED_WASM_FUNCTION_EXPORTS = [
  'alloc',
  'dealloc',
  'figra_session_create',
  'figra_session_set_metrics',
  'figra_session_set_viewport',
  'figra_session_set_theme',
  'figra_session_set_param_raw',
  'figra_session_set_free_point_raw',
  'figra_session_render',
  'figra_session_hit_test_filtered',
  'figra_session_destroy',
  'figra_session_set_camera3d_raw',
  'figra_compile_dsl',
  'figra_audit_dsl',
  'figra_audit_scene',
  'figra_storyboard_create',
  'figra_storyboard_push_frame',
  'figra_storyboard_finish',
  'figra_storyboard_destroy',
  'figra_free_result',
];

function encodeUleb128(value) {
  const bytes = [];
  let v = value >>> 0;
  do {
    let b = v & 0x7f;
    v >>>= 7;
    if (v !== 0) b |= 0x80;
    bytes.push(b);
  } while (v !== 0);
  return bytes;
}

function encodeWasmSection(id, payload) {
  return [id, ...encodeUleb128(payload.length), ...payload];
}

function buildMockWasmBinary(exportFunctionNames, { includeMemory = true } = {}) {
  const utf8 = new TextEncoder();
  const out = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
  const hasFuncs = exportFunctionNames.length > 0;

  if (hasFuncs) {
    // Type section: 1 type () -> ()
    out.push(...encodeWasmSection(1, [0x01, 0x60, 0x00, 0x00]));
    // Function section: 1 function of type 0
    out.push(...encodeWasmSection(3, [0x01, 0x00]));
  }
  if (includeMemory) {
    // Memory section: 1 memory with min 1 page
    out.push(...encodeWasmSection(5, [0x01, 0x00, 0x01]));
  }

  const exportEntries = [];
  if (includeMemory) {
    const nameBytes = [...utf8.encode('memory')];
    exportEntries.push([...encodeUleb128(nameBytes.length), ...nameBytes, 0x02, 0x00]);
  }
  for (const name of exportFunctionNames) {
    const nameBytes = [...utf8.encode(name)];
    exportEntries.push([...encodeUleb128(nameBytes.length), ...nameBytes, 0x00, 0x00]);
  }
  if (exportEntries.length > 0) {
    const payload = [...encodeUleb128(exportEntries.length), ...exportEntries.flat()];
    out.push(...encodeWasmSection(7, payload));
  }

  if (hasFuncs) {
    // Code section: 1 empty function body (0 locals, end)
    out.push(...encodeWasmSection(10, [0x01, 0x02, 0x00, 0x0b]));
  }

  return new Uint8Array(out);
}

test('SSR safety: importing and calling SDK entrypoints in Node without DOM does not throw', async () => {
  assert.equal(typeof window, 'undefined');
  assert.equal(typeof document, 'undefined');
  assert.doesNotThrow(() => registerFigraElement());
  assert.equal(resolveHostTheme(null), 'light');
  const stop = observeHostTheme(null, () => {});
  assert.doesNotThrow(() => stop());

  const prev = getDefaultWasmUrl();
  assert.match(prev, /\/wasm\/figra\.wasm$/);
  configureFigraRuntime({ wasmUrl: '/a.wasm' });
  assert.equal(getDefaultWasmUrl(), '/a.wasm');
  configureFigraRuntime({ wasmSource: new Uint8Array([0, 97, 115, 109]) });
  configureFigraRuntime({ wasmUrl: '/b.wasm' });
  // Requesting explicit '/a.wasm' after wasmSource + URL change must NOT return cached '/a.wasm' from source
  const explicitA = getSharedFigraRuntime('/a.wasm');
  const defaultB = getSharedFigraRuntime();
  assert.notEqual(explicitA, defaultB);
  await assert.rejects(explicitA);
  await assert.rejects(defaultB);
  configureFigraRuntime({ wasmUrl: prev });
});

test('Published declarations compile cleanly under TypeScript NodeNext moduleResolution', () => {
  const consumerFile = path.resolve('__figra_nodenext_consumer.mts');
  const compilerOpts = {
    module: ts.ModuleKind.NodeNext,
    moduleResolution: ts.ModuleResolutionKind.NodeNext,
    strict: true,
    noEmit: true,
    skipLibCheck: true,
    types: [],
  };
  const host = ts.createCompilerHost(compilerOpts);
  const origGetSourceFile = host.getSourceFile.bind(host);
  const consumerCode = `
    import { configureFigraRuntime, registerFigraElement, displayListToSvg } from './dist/index.js';
    import { markdownItFigra, remarkFigra } from './dist/markdown.js';
    registerFigraElement();
    configureFigraRuntime({ wasmUrl: '/figra.wasm' });
    void displayListToSvg;
    void markdownItFigra;
    void remarkFigra;
  `;
  host.getSourceFile = (fileName, languageVersion, ...rest) => {
    if (path.resolve(fileName) === consumerFile) {
      return ts.createSourceFile(fileName, consumerCode, languageVersion);
    }
    return origGetSourceFile(fileName, languageVersion, ...rest);
  };
  const program = ts.createProgram([consumerFile], compilerOpts, host);
  const diagnostics = ts
    .getPreEmitDiagnostics(program)
    .map((d) => `${d.code}: ${ts.flattenDiagnosticMessageText(d.messageText, ' ')}`);
  assert.deepEqual(diagnostics, []);
});

test('storyboardFramesToSvg handles empty frame lists without requiring WASM', () => {
  const emptySvg = storyboardFramesToSvg([], { title: 'Empty' });
  assert.match(emptySvg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" width="320" height="120"/);
  assert.match(emptySvg, /<title>Empty<\/title>/);
});

test('SVG export renders primitives, patterns, clipPath, and math labels in both modes', async () => {
  const wasm = await FigraWasm.load(fs.readFileSync(path.resolve('wasm/figra.wasm')));
  const dl = {
    width: 400,
    height: 300,
    theme: 'light',
    background: 'canvas_bg',
    plot_clip_rect: { x: 40, y: 20, width: 320, height: 240 },
    world_x_range: [-2, 2],
    world_y_range: [-1, 3],
    items: [
      {
        kind: 'fill',
        source: 'area1',
        clipped: true,
        commands: [
          { op: 'move_to', x: 50, y: 200 },
          { op: 'line_to', x: 200, y: 80 },
          { op: 'line_to', x: 200, y: 200 },
          { op: 'close' },
        ],
        fill: {
          color: 'shaded_fill',
          opacity: 0.4,
          background_opacity: 0.12,
          pattern: { hatch: { angle_deg: 45, spacing_px: 7, stroke_width: 1.2 } },
        },
      },
      {
        kind: 'fill',
        source: 'dots1',
        clipped: true,
        commands: [
          { op: 'move_to', x: 210, y: 200 },
          { op: 'line_to', x: 290, y: 200 },
          { op: 'line_to', x: 290, y: 120 },
          { op: 'close' },
        ],
        fill: {
          color: 'accent',
          opacity: 0.5,
          pattern: { dots: { spacing_px: 8, radius_px: 1.4 } },
        },
      },
      {
        kind: 'path',
        source: 'curve1',
        clipped: true,
        commands: [
          { op: 'move_to', x: 50, y: 200 },
          { op: 'quad_to', cx: 125, cy: 140, x: 200, y: 80 },
        ],
        stroke: { color: 'primary_curve', width: 2.2, dash: 'dashed', opacity: 1 },
      },
      {
        kind: 'point_marker',
        source: 'P',
        center: { x: 200, y: 80 },
        radius_px: 4,
        shape: 'hollow',
        fill: 'accent',
        stroke: null,
      },
      {
        kind: 'arrow_head',
        source: 'vec',
        tip: { x: 250, y: 100 },
        dir: [1, 0],
        size_px: 8,
        color: 'accent',
      },
      {
        kind: 'math_label',
        source: 'L1',
        box_rect: { x: 206, y: 66, width: 64, height: 22 },
        baseline_y: 82,
        anchor: { x: 200, y: 80 },
        latex: '\\frac{\\pi}{2} + x^2',
        font_size: 14,
        color: 'label_text',
      },
    ],
  };

  const svgFo = displayListToSvg(dl, { labelMode: 'foreignObject', title: 'Test Diagram' });
  assert.match(svgFo, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/);
  assert.match(svgFo, /<title>Test Diagram<\/title>/);
  assert.match(svgFo, /<clipPath id="figra-clip">/);
  assert.match(svgFo, /<pattern id="figra-pat-1"/);
  assert.match(svgFo, /<pattern id="figra-pat-2"/);
  assert.match(svgFo, /stroke-dasharray="6 4"/);
  assert.match(svgFo, /<circle cx="200" cy="80"/);
  assert.match(svgFo, /<polygon points="250,100 240\.8,103\.36 243\.008,100 240\.8,96\.64"/);
  assert.match(svgFo, /<foreignObject /);
  assert.match(svgFo, /text-shadow:/);
  assert.match(svgFo, /<math /);

  const svgText = displayListToSvg(dl, { labelMode: 'text' });
  assert.doesNotMatch(svgText, /<foreignObject /);
  assert.match(svgText, /<text x="206" y="82"/);
  assert.match(svgText, /paint-order="stroke fill"/);
  assert.match(svgText, /\(π\)\/\(2\)/);
  assert.equal(
    wasm.latexToUnicode('\\in \\infty \\int \\frac{\\frac{a}{b}}{c}'),
    '∈ ∞ ∫ ((a)/(b))/(c)',
  );

  const dlWithAxis = {
    ...dl,
    items: [
      ...dl.items,
      {
        kind: 'math_label',
        source: null,
        box_rect: { x: 300, y: 220, width: 12, height: 14 },
        baseline_y: 232,
        anchor: { x: 300, y: 220 },
        latex: 'x',
        font_size: 13,
        color: 'axis',
      },
    ],
  };
  const svgAxesOnly = displayListToSvg(dlWithAxis, { labelMode: 'text', labels: 'axes' });
  assert.match(svgAxesOnly, /<text x="300" y="232"[^>]*>x<\/text>/);
  assert.doesNotMatch(svgAxesOnly, /\(π\)\/\(2\)/);

  const svgNoLabels = displayListToSvg(dlWithAxis, { labelMode: 'text', labels: 'none' });
  assert.doesNotMatch(svgNoLabels, /<text /);

  const dlWithCallout = {
    ...dlWithAxis,
    items: [
      ...dlWithAxis.items,
      {
        kind: 'path',
        source: 'note',
        clipped: false,
        label_bound: true,
        commands: [
          { op: 'move_to', x: 90, y: 110 },
          { op: 'line_to', x: 140, y: 130 },
        ],
        stroke: { color: 'accent', width: 1.2, dash: 'solid', opacity: 0.45 },
      },
      {
        kind: 'arrow_head',
        source: 'note',
        tip: { x: 140, y: 130 },
        dir: [0.928, 0.371],
        size_px: 6,
        color: 'accent',
        opacity: 0.35,
        label_bound: true,
      },
    ],
  };
  const svgCalloutAll = displayListToSvg(dlWithCallout, { labelMode: 'text', labels: 'all' });
  assert.match(svgCalloutAll, /fill-opacity="0\.35"/);
  const svgCalloutNone = displayListToSvg(dlWithCallout, { labelMode: 'text', labels: 'none' });
  assert.doesNotMatch(svgCalloutNone, /fill-opacity="0\.35"/);
  assert.doesNotMatch(svgCalloutNone, /M 90 110 L 140 130/);

  // Storyboard column normalization handles fractional and non-positive values without throwing
  const sbInputs = [
    { step: 1, title: 'A', displayList: dl },
    { step: 2, title: 'B', displayList: dl },
    { step: 3, title: 'C', displayList: dl },
    { step: 4, title: 'D', displayList: dl },
  ];
  for (const columns of [2.5, -1, 0]) {
    const sb = storyboardFramesToSvg(sbInputs, { labelMode: 'text', columns });
    assert.match(sb, /^<svg /);
  }

  // Large 64-frame storyboard (>8 MiB aggregate JSON) succeeds via streaming builder
  const vfAudit = wasm.auditDsl(
    'size 480 320\nrange x -2..2 y -2..2\nvector_field vf: (-y, x), grid=24x24, normalize',
  );
  assert.ok(vfAudit.display_list);
  const largeFrames = Array.from({ length: 64 }, (_, idx) => ({
    step: idx + 1,
    displayList: vfAudit.display_list,
  }));
  const largeJsonBytes = JSON.stringify(largeFrames).length;
  assert.ok(largeJsonBytes > 8 * 1024 * 1024, `expected > 8 MiB payload, got ${largeJsonBytes}`);
  const largeSbSvg = storyboardFramesToSvg(largeFrames, { labelMode: 'text', wasm });
  assert.equal(largeSbSvg.match(/<svg /g)?.length, 65);

  // Loading an older WASM runtime without optional SVG exports does not clobber default SVG capability,
  // and explicit options.wasm overrides the default runtime.
  const minimalWasm = await FigraWasm.load(buildMockWasmBinary(REQUIRED_WASM_FUNCTION_EXPORTS));
  assert.equal(minimalWasm.supportsSvgExport(), false);
  assert.match(displayListToSvg(dl, { labelMode: 'text' }), /^<svg /);
  assert.throws(
    () => displayListToSvg(dl, { labelMode: 'text', wasm: minimalWasm }),
    /figra_render_display_list_svg/,
  );
});

test('Markdown helpers and plugins escape attrs, detect streaming fences (incl. blockquotes), and replace remark HAST nodes', () => {
  const escaped = escapeHtmlAttr('a < "b" & \'c\'\nd');
  assert.equal(escaped, 'a &lt; &quot;b&quot; &amp; &#39;c&#39;&#10;d');

  assert.deepEqual(
    detectStreamingFigraFence('Hello\n```figra\nf(x) = x^2\n```'),
    { isUnclosed: false, openFenceIndex: -1, partialDsl: '' },
  );
  assert.deepEqual(
    detectStreamingFigraFence('Intro\n```figra\nf(x) = x^2\narea D'),
    { isUnclosed: true, openFenceIndex: 1, partialDsl: 'f(x) = x^2\narea D' },
  );

  const html = renderFigraBlockHtml('f(x) = x^2\nrange auto', { theme: 'auto', lightbox: true });
  assert.match(html, /^<figra-diagram /);
  assert.match(html, /theme="auto"/);
  assert.match(html, /lightbox/);
  assert.match(html, /scroll-guard/);
  assert.match(html, /dsl="f\(x\) = x\^2&#10;range auto"/);

  let streaming = true;
  const coreRules = [];
  const md = {
    core: { ruler: { push: (name, fn) => coreRules.push({ name, fn }) } },
    renderer: { rules: {} },
  };
  markdownItFigra(md, { isStreaming: () => streaming, theme: 'dark' });

  // Blockquoted unclosed figra fence with token.map
  const blockquoteUnclosed = [
    { type: 'fence', info: 'figra', markup: '```', map: [0, 2], content: 'f(x) = x' },
  ];
  coreRules[0].fn({ src: '> ```figra\n> f(x) = x', tokens: blockquoteUnclosed });
  assert.match(md.renderer.rules.fence(blockquoteUnclosed, 0, {}, {}, {}), /figra-streaming-placeholder/);

  // Blockquoted closed figra fence with token.map
  const blockquoteClosed = [
    { type: 'fence', info: 'figra', markup: '```', map: [0, 3], content: 'f(x) = x' },
  ];
  coreRules[0].fn({ src: '> ```figra\n> f(x) = x\n> ```', tokens: blockquoteClosed });
  assert.match(md.renderer.rules.fence(blockquoteClosed, 0, {}, {}, {}), /<figra-diagram /);

  streaming = false;
  const closedTokens = [
    { type: 'fence', info: 'figra', markup: '```', map: [0, 3], content: 'f(x) = x^2' },
    { type: 'fence', info: 'js', markup: '```', map: [3, 6], content: 'const x = 1;' },
  ];
  coreRules[0].fn({ src: '```figra\nf(x) = x^2\n```\n```js\nconst x = 1;\n```', tokens: closedTokens });
  assert.match(md.renderer.rules.fence(closedTokens, 0, {}, {}, {}), /<figra-diagram /);
  assert.equal(
    md.renderer.rules.fence(closedTokens, 1, {}, {}, {}),
    '<pre><code>const x = 1;</code></pre>',
  );

  const htmlTree = {
    type: 'root',
    children: [{ type: 'code', lang: 'figra', value: 'f(x) = sin(x)' }],
  };
  remarkFigra({ mode: 'html', theme: 'light' })(htmlTree);
  assert.equal(htmlTree.children[0].type, 'html');
  assert.match(htmlTree.children[0].value, /<figra-diagram .*theme="light"/);

  const hastTree = {
    type: 'root',
    children: [{ type: 'code', lang: 'figra', value: 'f(x) = cos(x)' }],
  };
  remarkFigra({ mode: 'hast', theme: 'auto', interactive: true })(hastTree);
  const transformed = hastTree.children[0];
  assert.equal(transformed.type, 'figraDiagram');
  assert.equal('value' in transformed, false);
  assert.deepEqual(transformed.data.hChildren, []);
  assert.equal(transformed.data.hName, 'figra-diagram');
  assert.equal(transformed.data.hProperties.dsl, 'f(x) = cos(x)');
  assert.equal(transformed.data.hProperties.interactive, '');
});

test('renderFigraBlockHtml and FigraDiagramElement support transparent and labels attributes', async () => {
  const { renderFigraBlockHtml } = await import('../dist/markdown.js');
  const { FigraDiagramElement } = await import('../dist/index.js');
  const html = renderFigraBlockHtml('f(x) = x^2', { transparent: true, labels: 'none' });
  assert.match(html, /\btransparent\b/);
  assert.match(html, /\blabels="none"/);
  assert.ok(FigraDiagramElement.observedAttributes.includes('transparent'));
  assert.ok(FigraDiagramElement.observedAttributes.includes('labels'));
  assert.ok(FigraDiagramElement.observedAttributes.includes('step'));
  assert.ok(FigraDiagramElement.observedAttributes.includes('highlight'));
  assert.ok(FigraDiagramElement.observedAttributes.includes('step-controls'));
  assert.ok(FigraDiagramElement.observedAttributes.includes('click-highlight'));
});

test('Built dist bundles reference wasm/figra.wasm without base64 inlining', () => {
  const distDir = path.resolve('dist');
  const jsFiles = fs.readdirSync(distDir).filter((f) => f.endsWith('.js'));
  assert.ok(jsFiles.length > 0);
  let sawBundledUrl = false;
  for (const file of jsFiles) {
    const content = fs.readFileSync(path.join(distDir, file), 'utf8');
    assert.equal(content.includes('data:application/wasm'), false, `${file} must not inline base64 WASM`);
    if (content.includes('wasm/figra.wasm')) {
      sawBundledUrl = true;
    }
  }
  assert.equal(sawBundledUrl, true, 'dist/*.js should reference ../wasm/figra.wasm');
});

test('WASM runtime rejects pathological DSL with E_RESOURCE_LIMIT', async () => {
  const wasmBytes = fs.readFileSync(path.resolve('wasm/figra.wasm'));
  const wasm = await FigraWasm.load(wasmBytes);

  let bomb = 'x';
  for (let i = 0; i < 24; i += 1) {
    bomb = `\\sqrt[5]{${bomb}}`;
  }
  const resBomb = wasm.auditDsl(`f(x) = ${bomb}`);
  assert.equal(resBomb.compile.ok, false);
  assert.ok(resBomb.compile.errors.some((e) => e.code === 'E_RESOURCE_LIMIT'));

  const resBigCanvas = wasm.auditDsl('size 10000 10000\nf(x) = x');
  assert.equal(resBigCanvas.compile.ok, false);
  assert.ok(resBigCanvas.compile.errors.some((e) => e.code === 'E_RESOURCE_LIMIT'));

  const hugePayload = 'a'.repeat(520 * 1024);
  const origExports = wasm._exports;
  let allocCalls = 0;
  const wrappedExports = Object.create(null);
  for (const key of Object.getOwnPropertyNames(origExports)) {
    wrappedExports[key] = origExports[key];
  }
  wrappedExports.alloc = (len) => {
    allocCalls += 1;
    return origExports.alloc(len);
  };
  wasm._exports = wrappedExports;
  try {
    assert.throws(() => wasm.compileDsl(hugePayload), /exceeds limit/);
    assert.equal(allocCalls, 0, 'oversized payload must be rejected before calling WASM alloc');
  } finally {
    wasm._exports = origExports;
  }

  // Narrow responsive viewport with proportionally adapted padding renders cleanly
  const scene = wasm.compileDsl('size 600 150\nrange x -2..2 y -1..1\nf(x) = x^2');
  const { session } = wasm.createSession(scene);
  try {
    session.setViewport({
      width: 200,
      height: 50,
      x_range: [-2, 2],
      y_range: [-1, 1],
      padding: { top: 8, right: 9.33, bottom: 9.33, left: 10.67 },
    });
    const dl = session.render();
    assert.equal(dl.width, 200);
    assert.equal(dl.height, 50);
  } finally {
    session.dispose();
  }
});

test('Renderer parity: Rust and JS palettes match 100%, and SVG patterns/backgrounds align', () => {
  const paletteRs = fs.readFileSync(
    path.resolve('../../crates/figra-svg/src/palette.rs'),
    'utf8',
  );
  const toSnake = (s) => s.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase();
  const extractBlock = (themeVariant) => {
    const start = paletteRs.indexOf(`ThemeMode::${themeVariant}`);
    assert.ok(start >= 0, `missing ThemeMode::${themeVariant}`);
    const slice = paletteRs.slice(start);
    const matches = [...slice.matchAll(/ColorRole::(\w+)\s*=>\s*"(#[0-9a-fA-F]+)"/g)];
    const map = new Map();
    for (const m of matches) {
      const role = toSnake(m[1]);
      if (!map.has(role)) map.set(role, m[2]);
    }
    return map;
  };

  for (const [themeVariant, themeName] of [
    ['Light', 'light'],
    ['Dark', 'dark'],
  ]) {
    const rustMap = extractBlock(themeVariant);
    assert.equal(rustMap.size, 12, `expected 12 color roles in ${themeVariant}`);
    for (const [role, hex] of rustMap.entries()) {
      assert.equal(
        resolveColor(role, themeName),
        hex,
        `palette mismatch for ${themeName}.${role}`,
      );
    }
  }

  const dl = {
    width: 300,
    height: 200,
    theme: 'light',
    background: 'canvas_bg',
    plot_clip_rect: null,
    world_x_range: [0, 3],
    world_y_range: [0, 2],
    items: [
      {
        kind: 'fill',
        source: 'r1',
        clipped: false,
        commands: [
          { op: 'move_to', x: 20, y: 20 },
          { op: 'line_to', x: 120, y: 20 },
          { op: 'line_to', x: 120, y: 120 },
          { op: 'close' },
        ],
        fill: {
          color: 'primary_curve',
          opacity: 0.5,
          pattern: { crosshatch: { angle_deg: 30, spacing_px: 8, stroke_width: 1 } },
        },
      },
      {
        kind: 'point_marker',
        source: 'h1',
        center: { x: 80, y: 80 },
        radius_px: 4,
        shape: 'hollow',
        fill: 'accent',
        stroke: null,
      },
      {
        kind: 'math_label',
        source: 'h1',
        box_rect: { x: 90, y: 70, width: 20, height: 14 },
        baseline_y: 82,
        anchor: { x: 80, y: 80 },
        latex: '\\pi',
        font_size: 13,
        color: 'label_text',
      },
    ],
  };

  const svgOpaque = displayListToSvg(dl, { labelMode: 'text' });
  assert.match(svgOpaque, /<line x1="0" y1="4" x2="8" y2="4"/);
  assert.match(svgOpaque, /<line x1="4" y1="0" x2="4" y2="8"/);
  assert.doesNotMatch(svgOpaque, /y1="0"[^>]*y2="0"/);
  assert.match(svgOpaque, /data-latex="\\pi"/);
  assert.match(svgOpaque, /<rect x="0" y="0" width="300" height="200" fill="#ffffff"/);

  const svgTrans = displayListToSvg(dl, { labelMode: 'text', background: false });
  assert.doesNotMatch(svgTrans, /<rect x="0" y="0" width="300" height="200" fill="#ffffff"/);
  assert.match(svgTrans, /<mask id="figra-hole-1" maskUnits="userSpaceOnUse"/);
  assert.match(svgTrans, /<g mask="url\(#figra-hole-1\)">/);
  assert.match(svgTrans, /<circle cx="80" cy="80" r="4" fill="none"/);
  assert.match(svgTrans, /stroke-opacity="0\.78"/);
});

test('Extended v0.3 point_marker shapes render across TS SVG export', () => {
  const shapes = ['cross', 'plus', 'square', 'circle_cross', 'circle_dot'];
  const dl = {
    width: 300,
    height: 160,
    theme: 'light',
    background: 'canvas_bg',
    plot_clip_rect: { x: 20, y: 20, width: 260, height: 120 },
    world_x_range: [0.01, 1000],
    world_y_range: [-60, 10],
    items: shapes.map((shape, idx) => ({
      kind: 'point_marker',
      source: `p${idx}`,
      center: { x: 50 + idx * 45, y: 80 },
      radius_px: 5,
      shape,
      fill: 'accent',
      stroke: null,
    })),
  };
  const svg = displayListToSvg(dl, { labelMode: 'text' });
  assert.match(svg, /<rect x="/);
  assert.match(svg, /stroke-linecap="round"/);
  assert.match(svg, /r="1\.7"/);
});

test('WASM teaching session controls and SVG opacity alignment work end-to-end', async () => {
  const wasmBytes = fs.readFileSync(path.resolve('wasm/figra.wasm'));
  const wasm = await FigraWasm.load(wasmBytes);

  const dsl = [
    'range x -3..3 y -2..5',
    'step 1 "Base parabola" focus=f',
    'step 2 "Point & tangent" focus=P,T',
    'f(x) = 0.5*x^2, step=1',
    'point P = on(f, 1.5), step=2, "P"',
    'tangent T of f at P, step=2',
  ].join('\n');
  const scene = wasm.compileDsl(dsl);
  const { session } = wasm.createSession(scene);
  try {
    const s0 = session.getTeachingState();
    assert.equal(s0.max_step, 2);
    assert.equal(s0.active_step ?? null, null);
    assert.equal(s0.steps.length, 2);
    assert.ok(Array.isArray(s0.highlighted_nodes));
    assert.equal(typeof s0.visibility_overrides, 'object');
    assert.notEqual(s0.visibility_overrides, null);

    session.setActiveStep(1, true);
    const s1 = session.getTeachingState();
    assert.equal(s1.active_step, 1);
    assert.deepEqual(s1.highlighted_nodes, ['f']);
    const dl1 = session.render();
    assert.ok(dl1.items.some((it) => it.source === 'f'));
    assert.ok(!dl1.items.some((it) => it.source === 'P'));

    session.setActiveStep(2, true);
    const dl2 = session.render();
    assert.ok(dl2.items.some((it) => it.source === 'P'));
    assert.ok(dl2.items.some((it) => it.source === 'f' && it.kind === 'path' && it.stroke.opacity < 0.35));

    session.setNodeVisible('T', false);
    const dlHide = session.render();
    assert.ok(!dlHide.items.some((it) => it.source === 'T'));
    session.resetVisibility();
    const dlRestored = session.render();
    assert.ok(dlRestored.items.some((it) => it.source === 'T'));

    session.setHighlightedNodes(['f']);
    const dlDim = session.render();
    const svgText = displayListToSvg(dlDim, { labelMode: 'text' });
    const svgFo = displayListToSvg(dlDim, { labelMode: 'foreignObject' });
    assert.match(svgText, /opacity="0\.28"[^>]*data-latex="P"/);
    assert.match(svgFo, /opacity:0\.28;/);
    assert.match(svgText, /fill-opacity="0\.25"/);
  } finally {
    session.dispose();
  }

  // Legacy WASM build without teaching exports safely reports hasTeachingSupport() === false
  const legacyWasm = Object.assign(Object.create(Object.getPrototypeOf(wasm)), wasm, {
    _exports: {
      ...wasm._exports,
      figra_session_get_teaching_state: undefined,
      figra_session_set_active_step: undefined,
      figra_session_set_highlighted_nodes: undefined,
      figra_session_set_node_visible: undefined,
      figra_session_reset_visibility: undefined,
    },
  });
  const { session: legacySession } = legacyWasm.createSession(scene);
  try {
    assert.equal(legacySession.hasTeachingSupport(), false);
    assert.throws(() => legacySession.getTeachingState(), /does not support/);
  } finally {
    legacySession.dispose();
  }
});

test('Multi-frame WASM lifetimes/overrides, storyboardFramesToSvg, and markdown fence meta', async () => {
  const wasmBytes = fs.readFileSync(path.resolve('wasm/figra.wasm'));
  const wasm = await FigraWasm.load(wasmBytes);

  const dsl = [
    'range auto',
    'param a = 1 in -3..3',
    'step 1 "a = -1" set a=-1 focus=f',
    'step 2 "a = 0" set a=0 focus=[f, T]',
    'step 3 "a = 1" set a=1 focus=[f, R]',
    'f(x) = x^2 - a on -2..2',
    'point T = (0, 0), only=2, "T"',
    'point R = (1, 0), step=3.., "R"',
    'point Aux = (-1, 2), step=1..2',
  ].join('\n');

  const scene = wasm.compileDsl(dsl);
  const { session } = wasm.createSession(scene);
  const frames = [];
  try {
    const s0 = session.getTeachingState();
    assert.equal(s0.max_step, 3);
    assert.equal(s0.steps[0].params?.a, -1);
    assert.equal(s0.steps[2].params?.a, 1);

    let firstXRange = null;
    for (let k = 1; k <= s0.max_step; k += 1) {
      session.setActiveStep(k, true);
      const dl = session.render();
      if (firstXRange === null) {
        firstXRange = dl.world_x_range;
      } else {
        assert.deepEqual(dl.world_x_range, firstXRange);
      }
      frames.push({
        step: k,
        title: s0.steps[k - 1]?.title,
        displayList: dl,
      });
    }
    assert.ok(frames[0].displayList.items.some((it) => it.source === 'Aux'));
    assert.ok(!frames[0].displayList.items.some((it) => it.source === 'T'));
    assert.ok(frames[1].displayList.items.some((it) => it.source === 'T'));
    assert.ok(!frames[2].displayList.items.some((it) => it.source === 'Aux'));
    assert.ok(frames[2].displayList.items.some((it) => it.source === 'R'));
  } finally {
    session.dispose();
  }

  const sbSvg = storyboardFramesToSvg(frames, { labelMode: 'text', columns: 3 });
  assert.match(sbSvg, /<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/);
  assert.equal(sbSvg.match(/<svg /g)?.length, 4);
  assert.match(sbSvg, /figra-sb-s1-0-clip/);
  assert.match(sbSvg, /figra-sb-s2-1-clip/);
  assert.match(sbSvg, /figra-sb-s3-2-clip/);

  // Markdown fence metadata parsing for storyboard and step
  assert.deepEqual(parseFigraFenceMeta('figra storyboard cols=2'), {
    lang: 'figra',
    layout: 'storyboard',
    columns: 2,
    step: undefined,
  });
  assert.deepEqual(parseFigraFenceMeta('figra step=3'), {
    lang: 'figra',
    layout: undefined,
    columns: undefined,
    step: 3,
  });

  const mdHtml = renderFigraBlockHtml('range auto\ny=x', {
    layout: 'storyboard',
    columns: 2,
    step: 1,
  });
  assert.match(mdHtml, /layout="storyboard"/);
  assert.match(mdHtml, /columns="2"/);
  assert.match(mdHtml, /step="1"/);

  const remarkTree = {
    type: 'root',
    children: [
      {
        type: 'code',
        lang: 'figra',
        meta: 'storyboard cols=2',
        value: 'step 1 "A"\nf(x)=x',
      },
    ],
  };
  remarkFigra({ mode: 'hast' })(remarkTree);
  assert.equal(remarkTree.children[0].data.hProperties.layout, 'storyboard');
  assert.equal(remarkTree.children[0].data.hProperties.columns, '2');

  const mdTokens = [{ info: 'figra storyboard cols=3', content: 'step 1 "A"\nf(x)=x' }];
  const fakeMd = { renderer: { rules: {} } };
  markdownItFigra(fakeMd);
  const renderedFence = fakeMd.renderer.rules.fence(mdTokens, 0, {}, {}, {});
  assert.match(renderedFence, /layout="storyboard"/);
  assert.match(renderedFence, /columns="3"/);
});

test('SDK plugin & macro layer transforms custom domain syntax and scenes', async () => {
  const wasmBytes = fs.readFileSync(path.resolve('wasm/figra.wasm'));
  const wasm = await FigraWasm.load(wasmBytes);

  const rev0 = getFigraPluginRevision();
  const chemPlugin = createMacroPlugin('chemistry-ring', {
    benzene: (args) => {
      const [cxRaw, cyRaw] = args.split(',').map((s) => Number(s.trim()));
      const cx = Number.isFinite(cxRaw) ? cxRaw : 0;
      const cy = Number.isFinite(cyRaw) ? cyRaw : 0;
      const r = 1.0;
      const verts = Array.from({ length: 6 }, (_, i) => {
        const th = (Math.PI / 6) + (i * Math.PI) / 3;
        return `(${(cx + r * Math.cos(th)).toFixed(4)}, ${(cy + r * Math.sin(th)).toFixed(4)})`;
      }).join(', ');
      return [
        `polygon (${verts}), c=primary, f=shaded, fop=0.12`,
        `circle ((${cx}, ${cy}), 0.56), c=accent, dashed`,
      ].join('\n');
    },
  });
  let sceneHookCalled = false;
  const tagPlugin = {
    name: 'scene-tagger',
    transformScene(scene) {
      sceneHookCalled = true;
      return scene;
    },
  };

  registerFigraPlugin(chemPlugin);
  registerFigraPlugin(tagPlugin);
  assert.equal(getRegisteredFigraPlugins().length, 2);
  assert.ok(getFigraPluginRevision() > rev0);

  try {
    const dsl = [
      'range x=-2..2 y=-2..2 lock',
      'axes off',
      'benzene 0, 0',
    ].join('\n');
    const scene = wasm.compileDsl(dsl);
    assert.ok(sceneHookCalled, 'transformScene must execute during compileDsl');
    assert.ok(scene.nodes.some((n) => n.kind === 'polygon'));
    assert.ok(scene.nodes.some((n) => n.kind === 'circle'));

    const audit = wasm.auditDsl(dsl);
    assert.equal(audit.compile.ok, true);
    assert.notEqual(audit.quality?.status, 'fail');

    const badScenePlugin = {
      name: 'bad-scene-injector',
      transformScene(sc) {
        return {
          ...sc,
          nodes: [
            ...sc.nodes,
            { id: 'bad_seg', kind: 'segment', a: 'MissingNodeA', b: [1, 1] },
          ],
        };
      },
    };
    registerFigraPlugin(badScenePlugin);
    const badAudit = wasm.auditDsl(dsl);
    assert.equal(badAudit.compile.ok, true);
    assert.ok(badAudit.compile.scene.nodes.some((n) => n.id === 'bad_seg'));
    assert.ok(
      typeof badAudit.runtime_error === 'string' && badAudit.runtime_error.length > 0,
      'auditDsl must evaluate scenes mutated by transformScene plugins',
    );
    assert.equal(unregisterFigraPlugin('bad-scene-injector'), true);

    // Step-dependent tangent point succeeds when step 1 overrides px outside circle before first render
    const stepDsl = [
      'range x -4..4 y -3..3',
      'param px = 0.5',
      'step 1 "Exterior" set px=3',
      'circle C = ((0, 0), 1)',
      'point P = (px, 0)',
      'point T = tangent_pt(P, C, 1)',
    ].join('\n');
    const stepScene = wasm.compileDsl(stepDsl);
    const { session: sDefault } = wasm.createSession(stepScene);
    try {
      assert.throws(() => sDefault.render(), /tangent/i);
    } finally {
      sDefault.dispose();
    }
    const { session: sStepped } = wasm.createSession(stepScene);
    try {
      sStepped.setActiveStep(1, true);
      const dlStepped = sStepped.render();
      assert.ok(dlStepped.items.some((it) => it.source === 'T'));
    } finally {
      sStepped.dispose();
    }
  } finally {
    unregisterFigraPlugin('bad-scene-injector');
    assert.equal(unregisterFigraPlugin('chemistry-ring'), true);
    assert.equal(unregisterFigraPlugin('scene-tagger'), true);
    assert.equal(unregisterFigraPlugin('missing-plugin'), false);
    assert.equal(getRegisteredFigraPlugins().length, 0);
  }
});

test('Session-direct SVG/storyboard exports avoid DisplayList round-trips and primitive scalar setters work', async () => {
  const wasm = await FigraWasm.load(fs.readFileSync(path.resolve('wasm/figra.wasm')));
  assert.ok(wasm._exports.memory instanceof WebAssembly.Memory);
  for (const exportName of REQUIRED_WASM_FUNCTION_EXPORTS) {
    assert.equal(
      typeof wasm._exports[exportName],
      'function',
      `bundled wasm/figra.wasm must export required function ${exportName}`,
    );
  }
  assert.equal(typeof wasm._exports.figra_session_export_svg, 'function');
  assert.equal(typeof wasm._exports.figra_storyboard_push_session_frame, 'function');

  // Incompatible custom WASM binaries lacking required direct or streaming exports fail fast in FigraWasm.load
  await assert.rejects(
    FigraWasm.load(
      buildMockWasmBinary(
        REQUIRED_WASM_FUNCTION_EXPORTS.filter((name) => name !== 'figra_session_set_param_raw'),
      ),
    ),
    /figra_session_set_param_raw/,
  );
  await assert.rejects(
    FigraWasm.load(
      buildMockWasmBinary(
        REQUIRED_WASM_FUNCTION_EXPORTS.filter((name) => name !== 'figra_storyboard_create'),
      ),
    ),
    /figra_storyboard_create/,
  );
  await assert.rejects(
    FigraWasm.load(new Uint8Array([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00])),
    /memory/,
  );

  const dsl = [
    'size 460 300',
    'range x -3..3 y -2..5',
    'param a = 1.0 in -4..4',
    'step 1 "Curve" focus=f',
    'step 2 "Point" focus=[f, P]',
    'f(x) = a * x^2 on -3..3, step=1, label="y=ax^2"',
    'point P = (1, 1), interactive, step=2, label="P"',
  ].join('\n');
  const scene = wasm.compileDsl(dsl);
  const { session } = wasm.createSession(scene);
  try {
    // Primitive scalar setters update state and reject non-finite inputs
    session.setParam('a', 0.5);
    session.setFreePoint('P', 1.25, 0.75);
    assert.throws(() => session.setParam('a', Number.NaN));
    assert.throws(() => session.setParam('a', Number.POSITIVE_INFINITY));
    assert.throws(() => session.setFreePoint('P', Number.NaN, 0));

    const dl = session.render();

    // hitTest routes directly through figra_session_hit_test_filtered with includeLabels flag (1 or 0)
    const origExportsForHitTest = wasm._exports;
    const hitTestCalls = [];
    wasm._exports = {
      ...origExportsForHitTest,
      figra_session_hit_test_filtered: (...args) => {
        hitTestCalls.push(args);
        return origExportsForHitTest.figra_session_hit_test_filtered(...args);
      },
    };
    try {
      const pointMarker = dl.items.find((it) => it.kind === 'point_marker' && it.source === 'P');
      assert.ok(pointMarker);
      const hitWithLabels = session.hitTest(pointMarker.center.x, pointMarker.center.y, 12, true);
      const hitWithoutLabels = session.hitTest(
        pointMarker.center.x,
        pointMarker.center.y,
        12,
        false,
      );
      assert.equal(hitTestCalls.length, 2);
      assert.equal(hitTestCalls[0][4], 1);
      assert.equal(hitTestCalls[1][4], 0);
      assert.ok(hitWithLabels);
      assert.ok(hitWithoutLabels);
    } finally {
      wasm._exports = origExportsForHitTest;
    }

    // Direct session SVG export matches legacy DisplayList JSON export byte-for-byte
    const legacyText = displayListToSvg(dl, { labelMode: 'text', title: 'Parity', wasm });
    const legacyFo = displayListToSvg(dl, { labelMode: 'foreignObject', title: 'Parity', wasm });

    // Verify session-direct export calls figra_session_export_svg and does not call figra_render_display_list_svg
    const origExports = wasm._exports;
    let legacyExportCalls = 0;
    let directExportCalls = 0;
    wasm._exports = {
      ...origExports,
      figra_render_display_list_svg: (...args) => {
        legacyExportCalls += 1;
        return origExports.figra_render_display_list_svg(...args);
      },
      figra_session_export_svg: (...args) => {
        directExportCalls += 1;
        return origExports.figra_session_export_svg(...args);
      },
    };
    try {
      const directText = displayListToSvg(dl, { labelMode: 'text', title: 'Parity', session });
      const directFo = displayListToSvg(dl, {
        labelMode: 'foreignObject',
        title: 'Parity',
        session,
      });
      assert.equal(legacyExportCalls, 0);
      assert.equal(directExportCalls, 2);
      assert.equal(directText, legacyText);
      assert.equal(directFo, legacyFo);
    } finally {
      wasm._exports = origExports;
    }

    // Session-direct storyboard frame push matches legacy storyboard output byte-for-byte
    const { session: s1 } = wasm.createSession(scene);
    const { session: s2 } = wasm.createSession(scene);
    try {
      s1.setActiveStep(1, true);
      const dl1 = s1.render();
      s2.setActiveStep(2, true);
      const dl2 = s2.render();

      const legacySb = storyboardFramesToSvg(
        [
          { step: 1, title: 'Curve', displayList: dl1 },
          { step: 2, title: 'Point', displayList: dl2 },
        ],
        { labelMode: 'text', columns: 2, wasm },
      );

      let legacyPushCalls = 0;
      let directPushCalls = 0;
      wasm._exports = {
        ...origExports,
        figra_storyboard_push_frame: (...args) => {
          legacyPushCalls += 1;
          return origExports.figra_storyboard_push_frame(...args);
        },
        figra_storyboard_push_session_frame: (...args) => {
          directPushCalls += 1;
          return origExports.figra_storyboard_push_session_frame(...args);
        },
      };
      try {
        const directSb = storyboardFramesToSvg(
          [
            { step: 1, title: 'Curve', displayList: dl1, session: s1 },
            { step: 2, title: 'Point', displayList: dl2, session: s2 },
          ],
          { labelMode: 'text', columns: 2, wasm },
        );
        assert.equal(legacyPushCalls, 0);
        assert.equal(directPushCalls, 2);
        assert.equal(directSb, legacySb);
      } finally {
        wasm._exports = origExports;
      }
    } finally {
      s1.dispose();
      s2.dispose();
    }
  } finally {
    session.dispose();
  }

  // 3D camera primitive setter
  const scene3d = wasm.compileDsl(
    'size 420 300\ncamera yaw=-45 pitch=20 zoom=1.0\nsolid cube = box((0,0,0), (1,1,1))',
  );
  const { session: s3d } = wasm.createSession(scene3d);
  try {
    s3d.setCamera3D(30, -10, 1.5);
    const dl3d = s3d.render();
    assert.ok(dl3d.items.length > 0);
    assert.throws(() => s3d.setCamera3D(Number.NaN, 20, 1.0));
    assert.throws(() => s3d.setCamera3D(20, 20, 0));
  } finally {
    s3d.dispose();
  }
});
