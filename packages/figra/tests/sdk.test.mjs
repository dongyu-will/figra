import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import ts from 'typescript';

import {
  configureFigraRuntime,
  displayListToSvg,
  getDefaultWasmUrl,
  getSharedFigraRuntime,
  observeHostTheme,
  registerFigraElement,
  resolveHostTheme,
} from '../dist/index.js';
import {
  detectStreamingFigraFence,
  escapeHtmlAttr,
  markdownItFigra,
  remarkFigra,
  renderFigraBlockHtml,
} from '../dist/markdown.js';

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

test('SVG export renders primitives, patterns, clipPath, and math labels in both modes', () => {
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
  assert.match(svgFo, /<clipPath id="figra-plot-clip">/);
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
