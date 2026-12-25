import assert from 'node:assert/strict';
import test from 'node:test';

import { FigraView, KatexMeasurer } from '../dist/index.js';

function installMockDom() {
  const prevWindow = globalThis.window;
  const prevDocument = globalThis.document;
  const prevCustomEvent = globalThis.CustomEvent;
  const prevDevicePixelRatio = globalThis.devicePixelRatio;

  let nextRafId = 1;
  const rafQueue = new Map();
  const ops = [];

  class MockNode {
    constructor(tagName) {
      this.tagName = tagName;
      this.children = [];
      this.style = {
        setProperty() {},
        removeProperty() {},
      };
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
      if (this.tagName === 'div' && this.style.contain === 'layout style') {
        ops.push('write:clear-host');
      }
    }
    appendChild(child) {
      if (child.tagName === '#fragment') {
        for (const grand of child.children) {
          this.children.push(grand);
          grand.parentElement = this;
        }
        ops.push(`write:append-fragment:${child.children.length}`);
        child.children = [];
        return child;
      }
      this.children.push(child);
      child.parentElement = this;
      if (this.tagName === 'div' && this.style.contain === 'layout style') {
        ops.push('write:append-host');
      }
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
    setPointerCapture() {}
    releasePointerCapture() {}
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
      for (const fn of list) {
        fn(ev);
      }
      return true;
    }
    querySelectorAll() {
      return [];
    }
    getContext() {
      return null;
    }
    getBoundingClientRect() {
      ops.push(`read:rect:${this.tagName}`);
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
    devicePixelRatio: 1,
    requestAnimationFrame(cb) {
      const id = nextRafId++;
      rafQueue.set(id, cb);
      return id;
    },
    cancelAnimationFrame(id) {
      rafQueue.delete(id);
    },
    setTimeout() {
      return 1;
    },
    clearTimeout() {},
  };

  globalThis.window = mockWindow;
  globalThis.document = mockDocument;
  globalThis.CustomEvent = MockCustomEvent;

  const flushRaf = () => {
    const entries = [...rafQueue.entries()];
    rafQueue.clear();
    for (const [, cb] of entries) {
      cb(16);
    }
  };

  const restore = () => {
    globalThis.window = prevWindow;
    globalThis.document = prevDocument;
    globalThis.CustomEvent = prevCustomEvent;
    globalThis.devicePixelRatio = prevDevicePixelRatio;
  };

  return { ops, mockDocument, rafQueue, flushRaf, restore, MockNode };
}

test('KatexMeasurer batches DOM writes before reads, deduplicates misses, skips warm reads, and enforces LRU cap', () => {
  const dom = installMockDom();
  try {
    const measurer = new KatexMeasurer({ maxCacheEntries: 3 });

    // 1. Cold batch with duplicate uncached keys: writes all finish before first read.
    dom.ops.length = 0;
    const res = measurer.measureAll([
      { latex: 'a', font_size: 14 },
      { latex: 'b', font_size: 14 },
      { latex: 'a', font_size: 14 },
    ]);
    assert.equal(res.length, 3);
    assert.deepEqual(res[0], res[2]);

    const appendFrag = dom.ops.filter((o) => o.startsWith('write:append-fragment:'));
    assert.deepEqual(appendFrag, ['write:append-fragment:2'], 'duplicate key must build only 1 wrapper');
    const firstReadIdx = dom.ops.findIndex((o) => o.startsWith('read:rect:'));
    const lastAppendIdx = dom.ops.findLastIndex((o) => o.startsWith('write:append-'));
    assert.ok(firstReadIdx > lastAppendIdx && lastAppendIdx >= 0, `ops order invalid: ${dom.ops.join(',')}`);

    // 2. Warm batch performs zero DOM mutations and zero getBoundingClientRect calls.
    // Query 'b' then 'a' so 'a' is most-recently-used and 'b' is evicted when adding 'c' and 'd'.
    dom.ops.length = 0;
    const warm = measurer.measureAll([
      { latex: 'b', font_size: 14 },
      { latex: 'a', font_size: 14 },
    ]);
    assert.equal(warm.length, 2);
    assert.deepEqual(dom.ops, []);

    // 3. HTML cache reuses rendered KaTeX markup and LRU evicts least recently used entries.
    const htmlA = measurer.renderHtml('a');
    assert.equal(measurer.renderHtml('a'), htmlA);
    measurer.measureAll([
      { latex: 'c', font_size: 14 },
      { latex: 'd', font_size: 14 },
    ]);
    // 'a' was promoted by warm hit above; 'b' should be evicted when adding 'c' and 'd' (cap=3).
    dom.ops.length = 0;
    measurer.measureAll([{ latex: 'a', font_size: 14 }]);
    assert.deepEqual(dom.ops, [], "'a' should still be resident after LRU promotion");
    dom.ops.length = 0;
    measurer.measureAll([{ latex: 'b', font_size: 14 }]);
    assert.ok(dom.ops.some((o) => o.startsWith('read:rect:')), "'b' should have been evicted");

    measurer.dispose();
  } finally {
    dom.restore();
  }
});

test('KatexMeasurer returns all batch results when misses exceed maxCacheEntries', () => {
  const dom = installMockDom();
  try {
    const measurer = new KatexMeasurer({ maxCacheEntries: 1 });
    const res = measurer.measureAll([
      { latex: 'a', font_size: 14 },
      { latex: 'b', font_size: 14 },
      { latex: 'a', font_size: 14 },
    ]);
    assert.equal(res.length, 3);
    assert.equal(res[0]?.latex, 'a');
    assert.equal(res[1]?.latex, 'b');
    assert.equal(res[2]?.latex, 'a');
    assert.deepEqual(res[0], res[2]);
    measurer.dispose();
  } finally {
    dom.restore();
  }
});

function createMockWasmSession(scene) {
  let xRange = [...(scene.viewport.x_range ?? [-4, 4])];
  let yRange = [...(scene.viewport.y_range ?? [-3, 3])];
  let camera = scene.camera3d
    ? {
        yaw_deg: scene.camera3d.yaw_deg ?? -55,
        pitch_deg: scene.camera3d.pitch_deg ?? 24,
        zoom: scene.camera3d.zoom ?? 1.0,
        target: scene.camera3d.target,
      }
    : undefined;
  const counts = { renders: 0, hitTests: 0, setViewport: 0, setCamera3D: 0 };

  const session = {
    setMetrics() {},
    setViewport(vp) {
      counts.setViewport += 1;
      xRange = [...vp.x_range];
      yRange = [...vp.y_range];
      return [];
    },
    setCamera3D(_yaw, _pitch, zoom) {
      counts.setCamera3D += 1;
      if (camera) camera = { ...camera, zoom };
    },
    setTheme() {},
    setParam() {},
    setFreePoint() {},
    hasTeachingSupport() {
      return false;
    },
    render() {
      counts.renders += 1;
      return {
        width: scene.viewport.width,
        height: scene.viewport.height,
        theme: 'light',
        background: 'canvas_bg',
        plot_clip_rect: { x: 40, y: 20, width: 360, height: 240 },
        world_x_range: [...xRange],
        world_y_range: [...yRange],
        resolved_camera3d: camera ? { ...camera } : undefined,
        items: [],
      };
    },
    hitTest() {
      counts.hitTests += 1;
      return null;
    },
    dispose() {},
  };

  const wasm = {
    createSession() {
      return { session, labels: [] };
    },
  };
  return { wasm, counts };
}

function makeWheelEvent(deltaY, clientX = 220, clientY = 140) {
  let prevented = false;
  return {
    type: 'wheel',
    deltaY,
    clientX,
    clientY,
    ctrlKey: true,
    metaKey: false,
    preventDefault() {
      prevented = true;
    },
    get defaultPrevented() {
      return prevented;
    },
  };
}

test('FigraView coalesces 2D (linear and log10) and 3D wheel bursts to 1 render per frame and cancels cleanly', () => {
  const dom = installMockDom();
  try {
    // 2D linear wheel burst
    const scene2d = {
      viewport: { width: 440, height: 280, x_range: [-4, 4], y_range: [-3, 3] },
      nodes: [],
    };
    const mock2d = createMockWasmSession(scene2d);
    const measurer = new KatexMeasurer();
    const container = dom.mockDocument.createElement('div');
    const view = new FigraView(container, { wasm: mock2d.wasm, measurer, interactive: true });
    view.setScene(scene2d);
    const root = container.children[0];
    const canvas = root.children[0];

    const interactions = [];
    root.addEventListener('figra-interaction', (ev) => interactions.push(ev.detail));

    // Reset counts after initial render
    mock2d.counts.renders = 0;
    const expectedFactor = (1 / 1.12) ** 10;
    for (let i = 0; i < 10; i += 1) {
      const ev = makeWheelEvent(-100);
      canvas.dispatchEvent(ev);
      assert.equal(ev.defaultPrevented, true);
    }
    assert.equal(mock2d.counts.renders, 0, 'wheel burst should wait for rAF');
    dom.flushRaf();
    assert.equal(mock2d.counts.renders, 1);
    assert.equal(interactions.length, 1);
    assert.equal(interactions[0].committed, true);
    assert.ok(Math.abs(interactions[0].world_x_range[0] - -4 * expectedFactor) < 1e-9);
    assert.ok(Math.abs(interactions[0].world_x_range[1] - 4 * expectedFactor) < 1e-9);

    // resetViewport cancels pending wheel frame
    mock2d.counts.renders = 0;
    canvas.dispatchEvent(makeWheelEvent(100));
    view.resetViewport();
    mock2d.counts.renders = 0;
    dom.flushRaf();
    assert.equal(mock2d.counts.renders, 0, 'resetViewport must cancel pending wheel render');

    // log10 wheel burst preserves logarithmic zoom math
    const sceneLog = {
      viewport: { width: 440, height: 280, x_range: [1, 100], y_range: [1, 1000] },
      axes: { x_scale: 'log10', y_scale: 'log10' },
      nodes: [],
    };
    const mockLog = createMockWasmSession(sceneLog);
    const containerLog = dom.mockDocument.createElement('div');
    const viewLog = new FigraView(containerLog, { wasm: mockLog.wasm, measurer, interactive: true });
    viewLog.setScene(sceneLog);
    const logRoot = containerLog.children[0];
    const logCanvas = logRoot.children[0];
    const logEvents = [];
    logRoot.addEventListener('figra-interaction', (ev) => logEvents.push(ev.detail));
    mockLog.counts.renders = 0;
    for (let i = 0; i < 4; i += 1) {
      logCanvas.dispatchEvent(makeWheelEvent(-100));
    }
    dom.flushRaf();
    assert.equal(mockLog.counts.renders, 1);
    assert.equal(logEvents.length, 1);
    // Center of plot_clip_rect (40 + 180 = 220) stays at geometric mean 10 on log10 x_range [1, 100]
    assert.ok(
      Math.abs(Math.sqrt(logEvents[0].world_x_range[0] * logEvents[0].world_x_range[1]) - 10) < 1e-9,
    );

    // setScene and dispose cancel pending wheel frames
    logCanvas.dispatchEvent(makeWheelEvent(100));
    viewLog.setScene(sceneLog);
    mockLog.counts.renders = 0;
    dom.flushRaf();
    assert.equal(mockLog.counts.renders, 0, 'setScene must cancel pending wheel render');
    logCanvas.dispatchEvent(makeWheelEvent(100));
    viewLog.dispose();
    dom.flushRaf();
    assert.equal(mockLog.counts.renders, 0, 'dispose must cancel pending wheel render');

    // 3D wheel burst
    const scene3d = {
      viewport: { width: 440, height: 280, x_range: [-2, 2], y_range: [-2, 2] },
      camera3d: { yaw_deg: -55, pitch_deg: 24, zoom: 1.0 },
      nodes: [],
    };
    const mock3d = createMockWasmSession(scene3d);
    const container3d = dom.mockDocument.createElement('div');
    const view3d = new FigraView(container3d, { wasm: mock3d.wasm, measurer, interactive: true });
    view3d.setScene(scene3d);
    const root3d = container3d.children[0];
    const canvas3d = root3d.children[0];
    const events3d = [];
    root3d.addEventListener('figra-interaction', (ev) => events3d.push(ev.detail));
    mock3d.counts.renders = 0;
    for (let i = 0; i < 10; i += 1) {
      canvas3d.dispatchEvent(makeWheelEvent(-100));
    }
    assert.equal(mock3d.counts.renders, 0);
    dom.flushRaf();
    assert.equal(mock3d.counts.renders, 1);
    assert.equal(events3d.length, 1);
    assert.ok(Math.abs(events3d[0].zoom - 1.08 ** 10) < 1e-9);

    view.dispose();
    view3d.dispose();
    measurer.dispose();
  } finally {
    dom.restore();
  }
});

test('FigraView skips hover hitTest when no interactive nodes exist and coalesces hover bursts otherwise', () => {
  const dom = installMockDom();
  try {
    const measurer = new KatexMeasurer();

    const staticScene = {
      viewport: { width: 440, height: 280, x_range: [-4, 4], y_range: [-3, 3] },
      nodes: [{ id: 'f', kind: 'function_plot', expr: 'x^2', interactive: false }],
    };
    const mockStatic = createMockWasmSession(staticScene);
    const c1 = dom.mockDocument.createElement('div');
    const v1 = new FigraView(c1, { wasm: mockStatic.wasm, measurer, interactive: true });
    v1.setScene(staticScene);
    const canvas1 = c1.children[0].children[0];
    for (let i = 0; i < 10; i += 1) {
      canvas1.dispatchEvent({ type: 'pointermove', clientX: 50 + i, clientY: 60 });
    }
    dom.flushRaf();
    assert.equal(mockStatic.counts.hitTests, 0);

    const interactiveScene = {
      viewport: { width: 440, height: 280, x_range: [-4, 4], y_range: [-3, 3] },
      nodes: [{ id: 'P', kind: 'point', interactive: true }],
    };
    const mockInt = createMockWasmSession(interactiveScene);
    const c2 = dom.mockDocument.createElement('div');
    const v2 = new FigraView(c2, { wasm: mockInt.wasm, measurer, interactive: true });
    v2.setScene(interactiveScene);
    const canvas2 = c2.children[0].children[0];
    for (let i = 0; i < 10; i += 1) {
      canvas2.dispatchEvent({ type: 'pointermove', clientX: 50 + i, clientY: 60 });
    }
    assert.equal(mockInt.counts.hitTests, 0, 'hover burst should wait for rAF');
    dom.flushRaf();
    assert.equal(mockInt.counts.hitTests, 1);

    v1.dispose();
    v2.dispose();
    measurer.dispose();
  } finally {
    dom.restore();
  }
});
