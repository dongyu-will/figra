import assert from 'node:assert/strict';
import test from 'node:test';

import { FigraDiagramElement, FigraView, KatexMeasurer } from '../dist/index.js';

function createMockStyle() {
  const customProps = new Map();
  const removedProps = [];
  return {
    customProps,
    removedProps,
    setProperty(name, value) {
      customProps.set(name, value);
    },
    getPropertyValue(name) {
      return customProps.get(name) ?? '';
    },
    removeProperty(name) {
      customProps.delete(name);
      removedProps.push(name);
    },
  };
}

function createMockCanvasContext(ops) {
  return {
    globalAlpha: 1,
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    lineCap: 'butt',
    lineJoin: 'miter',
    globalCompositeOperation: 'source-over',
    save() {
      ops.push({ op: 'save' });
    },
    restore() {
      ops.push({ op: 'restore' });
    },
    scale(x, y) {
      ops.push({ op: 'scale', x, y });
    },
    clearRect(x, y, w, h) {
      ops.push({ op: 'clearRect', x, y, w, h });
    },
    fillRect(x, y, w, h) {
      ops.push({ op: 'fillRect', x, y, w, h, fillStyle: this.fillStyle });
    },
    beginPath() {},
    closePath() {},
    rect() {},
    clip() {},
    moveTo() {},
    lineTo() {},
    quadraticCurveTo() {},
    bezierCurveTo() {},
    arc() {},
    setLineDash() {},
    stroke() {
      ops.push({ op: 'stroke', strokeStyle: this.strokeStyle, lineWidth: this.lineWidth });
    },
    fill() {
      ops.push({ op: 'fill', fillStyle: this.fillStyle });
    },
  };
}

function installMockDom(dpr = 1) {
  const prevWindow = globalThis.window;
  const prevDocument = globalThis.document;
  const prevCustomEvent = globalThis.CustomEvent;
  const prevDevicePixelRatio = globalThis.devicePixelRatio;

  class MockNode {
    constructor(tagName) {
      this.tagName = tagName;
      this.children = [];
      this.style = createMockStyle();
      this.dataset = {};
      this.className = '';
      this.textContent = '';
      this.listeners = new Map();
      this._innerHTML = '';
      this.classList = {
        add() {},
        remove() {},
        toggle() {},
        contains() {
          return false;
        },
      };
      this.width = 0;
      this.height = 0;
      this.parentElement = null;
      this.canvasOps = [];
      this._ctx = tagName === 'canvas' ? createMockCanvasContext(this.canvasOps) : null;
    }
    get childNodes() {
      return this.children;
    }
    get innerHTML() {
      return this._innerHTML;
    }
    set innerHTML(val) {
      this._innerHTML = val;
      if (val === '') {
        this.children = [];
      }
    }
    appendChild(child) {
      if (child.tagName === '#fragment') {
        for (const grand of child.children) {
          this.children.push(grand);
          grand.parentElement = this;
        }
        child.children = [];
        return child;
      }
      this.children.push(child);
      child.parentElement = this;
      return child;
    }
    append(...nodes) {
      for (const n of nodes) this.appendChild(n);
    }
    remove() {
      if (this.parentElement) {
        const idx = this.parentElement.children.indexOf(this);
        if (idx >= 0) this.parentElement.children.splice(idx, 1);
        this.parentElement = null;
      }
    }
    removeAttribute() {}
    setAttribute() {}
    focus() {}
    addEventListener(type, fn) {
      let list = this.listeners.get(type);
      if (!list) {
        list = [];
        this.listeners.set(type, list);
      }
      list.push(fn);
    }
    dispatchEvent(ev) {
      const list = this.listeners.get(ev.type) ?? [];
      for (const fn of list) fn(ev);
      return true;
    }
    querySelectorAll(selector) {
      const cls = selector.startsWith('.') ? selector.slice(1) : null;
      const out = [];
      const walk = (node) => {
        for (const child of node.children) {
          if (cls && child.className.split(/\s+/).includes(cls)) {
            out.push(child);
          }
          walk(child);
        }
      };
      walk(this);
      return out;
    }
    getContext(kind) {
      return kind === '2d' ? this._ctx : null;
    }
    getBoundingClientRect() {
      return { left: 0, top: 0, right: 40, bottom: 20, width: 40, height: 20 };
    }
  }

  class MockCustomEvent {
    constructor(type, init = {}) {
      this.type = type;
      this.detail = init.detail;
      this.bubbles = Boolean(init.bubbles);
      this.composed = Boolean(init.composed);
    }
  }

  const head = new MockNode('head');
  const body = new MockNode('body');
  const mockDocument = {
    head,
    body,
    activeElement: null,
    createElement(tag) {
      return new MockNode(tag);
    },
    createTextNode(text) {
      const node = new MockNode('#text');
      node.textContent = String(text);
      return node;
    },
    createDocumentFragment() {
      return new MockNode('#fragment');
    },
    getElementById() {
      return null;
    },
    querySelector() {
      return null;
    },
  };

  const mockWindow = {
    devicePixelRatio: dpr,
    requestAnimationFrame() {
      return 1;
    },
    cancelAnimationFrame() {},
    setTimeout() {
      return 1;
    },
    clearTimeout() {},
  };

  globalThis.window = mockWindow;
  globalThis.document = mockDocument;
  globalThis.CustomEvent = MockCustomEvent;

  const restore = () => {
    globalThis.window = prevWindow;
    globalThis.document = prevDocument;
    globalThis.CustomEvent = prevCustomEvent;
    globalThis.devicePixelRatio = prevDevicePixelRatio;
  };

  return { mockDocument, restore, MockNode };
}

function makeVisibilityDisplayList(background = 'canvas_bg') {
  return {
    width: 320,
    height: 200,
    theme: 'light',
    background,
    plot_clip_rect: null,
    world_x_range: [-2, 2],
    world_y_range: [-2, 2],
    items: [
      {
        kind: 'path',
        source: 'curve',
        clipped: false,
        commands: [
          { op: 'move_to', x: 10, y: 100 },
          { op: 'line_to', x: 200, y: 100 },
        ],
        stroke: { color: '#111111', width: 2, dash: 'solid', opacity: 1 },
      },
      {
        kind: 'path',
        source: 'nodeA',
        clipped: false,
        label_bound: true,
        commands: [
          { op: 'move_to', x: 50, y: 50 },
          { op: 'line_to', x: 80, y: 80 },
        ],
        stroke: { color: '#222222', width: 1.5, dash: 'solid', opacity: 1 },
      },
      {
        kind: 'arrow_head',
        source: null,
        tip: { x: 280, y: 100 },
        dir: [1, 0],
        size_px: 6,
        color: '#333333',
        label_bound: true,
      },
      {
        kind: 'math_label',
        source: null,
        box_rect: { x: 285, y: 92, width: 14, height: 14 },
        baseline_y: 104,
        anchor: { x: 280, y: 100 },
        latex: 'x',
        font_size: 13,
        color: '#444444',
        opacity: 0.9,
      },
      {
        kind: 'math_label',
        source: 'nodeA',
        box_rect: { x: 82, y: 70, width: 28, height: 16 },
        baseline_y: 82,
        anchor: { x: 80, y: 80 },
        latex: 'P',
        font_size: 14,
        color: '#555555',
        opacity: 0.75,
      },
    ],
  };
}

function createStoryboardElement() {
  const el = new FigraDiagramElement();
  el.children = [];
  el.appendChild = (child) => {
    el.children.push(child);
    child.parentElement = el;
    return child;
  };
  el.querySelectorAll = (selector) => {
    const cls = selector.startsWith('.') ? selector.slice(1) : null;
    const out = [];
    const walk = (node) => {
      for (const child of node.children ?? []) {
        if (cls && child.className.split(/\s+/).includes(cls)) {
          out.push(child);
        }
        walk(child);
      }
    };
    walk(el);
    return out;
  };
  return el;
}

test('shouldRenderLabel filters DOM labels and label_bound geometry identically across FigraView and storyboard panels for all, axes, and none', () => {
  const dom = installMockDom(1);
  try {
    const measurer = new KatexMeasurer();
    const scene = {
      viewport: { width: 320, height: 200, x_range: [-2, 2], y_range: [-2, 2] },
      nodes: [],
    };
    const dl = makeVisibilityDisplayList();

    for (const [mode, expectedLatex, expectedStrokes, expectedArrowFills] of [
      ['all', ['x', 'P'], 2, 1],
      ['axes', ['x'], 1, 1],
      ['none', [], 1, 0],
    ]) {
      // 1. FigraView
      const container = dom.mockDocument.createElement('div');
      const wasm = {
        createSession() {
          return {
            labels: [],
            session: {
              setMetrics() {},
              setViewport() {
                return [];
              },
              setTheme() {},
              hasTeachingSupport() {
                return false;
              },
              render() {
                return dl;
              },
              dispose() {},
            },
          };
        },
      };
      const view = new FigraView(container, { wasm, measurer, labels: mode });
      view.setScene(scene);
      const root = container.children[0];
      const canvas = root.children[0];
      const overlay = root.children[1];
      assert.deepEqual(
        overlay.children.map((n) => n.dataset.latex),
        expectedLatex,
        `FigraView DOM labels mismatch for labels=${mode}`,
      );
      assert.equal(
        canvas.canvasOps.filter((o) => o.op === 'stroke').length,
        expectedStrokes,
        `FigraView stroke count mismatch for labels=${mode}`,
      );
      assert.equal(
        canvas.canvasOps.filter((o) => o.op === 'fill').length,
        expectedArrowFills,
        `FigraView arrow fill count mismatch for labels=${mode}`,
      );
      view.dispose();

      // 2. Storyboard panel
      const sbEl = createStoryboardElement();
      sbEl.labels = mode;
      const sbWasm = {
        createSession() {
          return {
            labels: [],
            session: {
              setMetrics() {},
              setViewport() {
                return [];
              },
              hasTeachingSupport() {
                return true;
              },
              getTeachingState() {
                return {
                  active_step: null,
                  max_step: 1,
                  steps: [{ step: 1, title: 'Step One' }],
                  highlighted_ids: [],
                };
              },
              setActiveStep() {},
              render() {
                return dl;
              },
              dispose() {},
            },
          };
        },
      };
      sbEl.renderStoryboardGrid({ wasm: sbWasm, measurer }, scene, 'light');
      const stage = sbEl.querySelectorAll('.figra-storyboard-stage')[0];
      const sbCanvas = stage.children[0];
      const sbOverlay = stage.children[1];
      assert.deepEqual(
        sbOverlay.children.map((n) => n.dataset.latex),
        expectedLatex,
        `Storyboard DOM labels mismatch for labels=${mode}`,
      );
      assert.equal(
        sbCanvas.canvasOps.filter((o) => o.op === 'stroke').length,
        expectedStrokes,
        `Storyboard stroke count mismatch for labels=${mode}`,
      );
      assert.equal(
        sbCanvas.canvasOps.filter((o) => o.op === 'fill').length,
        expectedArrowFills,
        `Storyboard arrow fill count mismatch for labels=${mode}`,
      );
    }

    measurer.dispose();
  } finally {
    dom.restore();
  }
});

test('metric upload deduplicates at 10x font precision, batches in 512-item chunks, and enforces 2048-entry cap in FigraView', () => {
  const dom = installMockDom(1);
  try {
    const measurer = new KatexMeasurer();
    const scene = {
      viewport: { width: 320, height: 200, x_range: [-2, 2], y_range: [-2, 2] },
      nodes: [],
    };
    const dl = makeVisibilityDisplayList();

    // Storyboard: 12.0 vs 12.1 stay distinct (10x quantization), 12.01 vs 12.04 collapse, and 600 unique items split into [512, 88].
    const initialReqs = [
      { latex: 'a', font_size: 12.0 },
      { latex: 'a', font_size: 12.1 }, // distinct under 10x (120 vs 121), would collide under 4x (48 vs 48)
      { latex: 'b', font_size: 12.01 },
      { latex: 'b', font_size: 12.04 }, // collapses with 12.01 under 10x (both 120)
    ];
    const updatedReqs = [];
    for (let i = 0; i < 597; i += 1) {
      updatedReqs.push({ latex: `x_${i}`, font_size: 13 });
    }
    const sbBatchSizes = [];
    const sbUploaded = [];
    const sbWasm = {
      createSession() {
        return {
          labels: initialReqs,
          session: {
            setMetrics(batch) {
              sbBatchSizes.push(batch.length);
              sbUploaded.push(...batch);
            },
            setViewport() {
              return updatedReqs;
            },
            hasTeachingSupport() {
              return true;
            },
            getTeachingState() {
              return {
                active_step: null,
                max_step: 1,
                steps: [{ step: 1, title: 'Metrics' }],
                highlighted_ids: [],
              };
            },
            setActiveStep() {},
            render() {
              return dl;
            },
            dispose() {},
          },
        };
      },
    };

    const sbEl = createStoryboardElement();
    sbEl.renderStoryboardGrid({ wasm: sbWasm, measurer }, scene, 'light');
    assert.deepEqual(sbBatchSizes, [512, 88]);
    assert.equal(sbUploaded.filter((m) => m.latex === 'a').length, 2);
    assert.equal(sbUploaded.filter((m) => m.latex === 'b').length, 1);

    // FigraView: same 10x deduplication, 512-item batching, and 2048-entry bounded sent-key set
    const viewBatchSizes = [];
    const viewUploaded = [];
    let nextViewportReqs = [];
    const viewWasm = {
      createSession() {
        return {
          labels: [...initialReqs, ...updatedReqs],
          session: {
            setMetrics(batch) {
              viewBatchSizes.push(batch.length);
              viewUploaded.push(...batch);
            },
            setViewport() {
              return nextViewportReqs;
            },
            setTheme() {},
            hasTeachingSupport() {
              return false;
            },
            render() {
              return dl;
            },
            dispose() {},
          },
        };
      },
    };
    const container = dom.mockDocument.createElement('div');
    const view = new FigraView(container, { wasm: viewWasm, measurer });
    view.setScene(scene);
    assert.deepEqual(viewBatchSizes, [512, 88]);
    assert.equal(viewUploaded.filter((m) => m.latex === 'a').length, 2);
    assert.equal(viewUploaded.filter((m) => m.latex === 'b').length, 1);

    // Re-requesting already sent keys via setSize does not re-upload
    viewBatchSizes.length = 0;
    nextViewportReqs = [{ latex: 'a', font_size: 12.0 }];
    view.setSize(340, 200);
    assert.deepEqual(viewBatchSizes, []);

    // Push >2048 unique keys so the oldest key ('a' at 12.0) is evicted from sentMetricKeys
    const overflowReqs = [];
    for (let i = 0; i < 2050; i += 1) {
      overflowReqs.push({ latex: `evict_${i}`, font_size: 14 });
    }
    nextViewportReqs = overflowReqs;
    view.setSize(350, 200);
    assert.deepEqual(viewBatchSizes, [512, 512, 512, 512, 2]);

    // Now 'a' at 12.0 was evicted and must be uploaded again
    viewBatchSizes.length = 0;
    nextViewportReqs = [{ latex: 'a', font_size: 12.0 }];
    view.setSize(360, 200);
    assert.deepEqual(viewBatchSizes, [1]);

    view.dispose();
    measurer.dispose();
  } finally {
    dom.restore();
  }
});

test('storyboard panels match FigraView --figra-halo-rgb, DPR canvas sizing, and inline .figra-label defaults', () => {
  const dom = installMockDom(2);
  try {
    const measurer = new KatexMeasurer();
    const scene = {
      viewport: { width: 320, height: 200, x_range: [-2, 2], y_range: [-2, 2] },
      nodes: [],
    };
    const stepDls = [
      makeVisibilityDisplayList('#123456'),
      makeVisibilityDisplayList('#abc'),
      makeVisibilityDisplayList('rgb(10, 20, 30)'),
    ];
    let currentStep = 1;
    const sbWasm = {
      createSession() {
        return {
          labels: [],
          session: {
            setMetrics() {},
            setViewport() {
              return [];
            },
            hasTeachingSupport() {
              return true;
            },
            getTeachingState() {
              return {
                active_step: null,
                max_step: 3,
                steps: [
                  { step: 1, title: 'Hex6' },
                  { step: 2, title: 'Hex3' },
                  { step: 3, title: 'NonHex' },
                ],
                highlighted_ids: [],
              };
            },
            setActiveStep(step) {
              currentStep = step;
            },
            render() {
              return stepDls[currentStep - 1];
            },
            dispose() {},
          },
        };
      },
    };

    const sbEl = createStoryboardElement();
    sbEl.renderStoryboardGrid({ wasm: sbWasm, measurer }, scene, 'light');
    const stages = sbEl.querySelectorAll('.figra-storyboard-stage');
    assert.equal(stages.length, 3);

    // 1. Halo RGB parity across 6-digit hex, 3-digit hex, and non-hex backgrounds
    assert.equal(stages[0].style.getPropertyValue('--figra-halo-rgb'), '18, 52, 86');
    assert.equal(stages[1].style.getPropertyValue('--figra-halo-rgb'), '170, 187, 204');
    assert.equal(stages[2].style.getPropertyValue('--figra-halo-rgb'), '');
    assert.ok(stages[2].style.removedProps.includes('--figra-halo-rgb'));

    // 2. DPR canvas sizing
    const sbCanvas = stages[0].children[0];
    assert.equal(sbCanvas.width, 640);
    assert.equal(sbCanvas.height, 400);
    assert.equal(sbCanvas.style.width, '320px');
    assert.equal(sbCanvas.style.height, '200px');

    // 3. Inline .figra-label defaults match FigraView
    const viewContainer = dom.mockDocument.createElement('div');
    const viewWasm = {
      createSession() {
        return {
          labels: [],
          session: {
            setMetrics() {},
            setViewport() {
              return [];
            },
            setTheme() {},
            hasTeachingSupport() {
              return false;
            },
            render() {
              return stepDls[0];
            },
            dispose() {},
          },
        };
      },
    };
    const view = new FigraView(viewContainer, { wasm: viewWasm, measurer });
    view.setScene(scene);
    const viewRoot = viewContainer.children[0];
    assert.equal(viewRoot.style.getPropertyValue('--figra-halo-rgb'), '18, 52, 86');

    const sbLabel = stages[0].children[1].children[0];
    const viewLabel = viewRoot.children[1].children[0];
    for (const prop of [
      'position',
      'left',
      'top',
      'willChange',
      'fontSize',
      'lineHeight',
      'whiteSpace',
      'transform',
      'color',
      'opacity',
    ]) {
      assert.equal(
        sbLabel.style[prop],
        viewLabel.style[prop],
        `storyboard label style.${prop} should match FigraView`,
      );
    }
    assert.equal(sbLabel.dataset.latex, viewLabel.dataset.latex);

    view.dispose();
    measurer.dispose();
  } finally {
    dom.restore();
  }
});
