// Canvas input in the browser: crates/jai-wasm/js/canvas_input.mjs turns DOM events into canvas
// events, the WebGPU host queues them, and stdlib/Input/wasm-events.jai reads them. The mapping is
// tested on its own; with a built browser bundle (JAI_WASM_DIR) and JSPI, the events also go
// through the real engine to stdlib/Input/tests/driven/canvas.jai.
//
//   node --test tools/bindings/test_canvas_input.ts
//   JAI_WASM_DIR=target/ci-wasm node --experimental-wasm-jspi tools/bindings/test_canvas_input.ts
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  attachCanvasInput,
  fitCanvas,
  CANVAS_FOCUS,
  CANVAS_KEY,
  CANVAS_POINTER,
  CANVAS_QUIT,
  CANVAS_RESIZE,
  CANVAS_TEXT,
  CANVAS_WHEEL,
  keyCode,
  modifiers,
  wheelUnits,
} from '../../crates/jai-wasm/js/canvas_input.mjs';
import { createEngine } from '../../crates/jai-wasm/js/engine.mjs';
import { createWebGPUHost } from '../../crates/jai-wasm/js/webgpu_host.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

type Listener = (event: Record<string, unknown>) => void;
type Sent = Record<string, unknown>;
type Resize = { type: number; x: number; y: number };

/** A canvas twice as many pixels wide as its CSS box, at the page's origin. */
function mockCanvas() {
  const listeners = new Map<string, Listener>();
  return {
    width: 200,
    height: 100,
    tabIndex: -1,
    listeners,
    focused: 0,
    addEventListener(type: string, handler: Listener) {
      listeners.set(type, handler);
    },
    removeEventListener(type: string) {
      listeners.delete(type);
    },
    getBoundingClientRect() {
      return { left: 0, top: 0, width: 100, height: 50 };
    },
    focus() {
      this.focused += 1;
    },
    fire(type: string, event: Record<string, unknown>) {
      const handler = listeners.get(type);
      assert(handler, `no ${type} listener`);
      handler({ preventDefault() {}, ...event });
    },
  };
}

test('keys map to Input key codes', () => {
  assert.equal(keyCode({ code: 'KeyW', key: 'w' }), 87);
  assert.equal(keyCode({ code: 'Digit7', key: '7' }), 55);
  assert.equal(keyCode({ code: 'Space', key: ' ' }), 32);
  assert.equal(keyCode({ code: 'ArrowLeft', key: 'ArrowLeft' }), 130);
  assert.equal(keyCode({ code: 'F12', key: 'F12' }), 154);
  assert.equal(keyCode({ code: 'ShiftRight', key: 'Shift' }), 141);
  assert.equal(keyCode({ code: 'Minus', key: '-' }), 45);
  assert.equal(keyCode({ code: 'IntlRo', key: 'ろ' }), 0);
  assert.equal(modifiers({ shiftKey: true, altKey: true }), 5);
});

test('wheel notches count away from the user', () => {
  assert.equal(wheelUnits({ deltaY: -100, deltaMode: 0 }), 120);
  assert.equal(wheelUnits({ deltaY: 3, deltaMode: 1 }), -120);
  assert.equal(wheelUnits({ deltaX: -100, deltaMode: 0 }, 'deltaX'), -120);
});

test('a canvas sends keys, text, pointer, buttons, wheel and focus', () => {
  const canvas = mockCanvas();
  const sent: Sent[] = [];
  const detach = attachCanvasInput(canvas as unknown as HTMLCanvasElement, (e: Sent) =>
    sent.push(e),
  );
  assert.equal(canvas.tabIndex, 0);

  canvas.fire('keydown', { code: 'KeyA', key: 'a', repeat: false });
  canvas.fire('pointermove', { clientX: 10, clientY: 5 });
  canvas.fire('pointerdown', { button: 2, clientX: 10, clientY: 5, pointerId: 1 });
  canvas.fire('wheel', { deltaY: 100, deltaMode: 0 });
  canvas.fire('blur', {});

  assert.deepEqual(
    sent.map((e) => e.type),
    [
      CANVAS_KEY,
      CANVAS_TEXT,
      CANVAS_POINTER,
      CANVAS_POINTER,
      CANVAS_KEY,
      CANVAS_WHEEL,
      CANVAS_FOCUS,
    ],
  );
  assert.equal(sent[1].utf32, 97);
  assert.deepEqual([sent[2].x, sent[2].y], [20, 10], 'CSS pixels become canvas pixels');
  assert.deepEqual([sent[4].key, sent[4].pressed], [170, true]);
  assert.equal(sent[5].y, -120);
  assert.equal(canvas.focused, 1, 'a click takes the keyboard focus');

  detach();
  assert.equal(canvas.listeners.size, 0);
});

// A browser sends `pointerdown` for the first button only: the others arrive as `pointermove` with
// that `button`, and so does a release while another button stays down.
test('a second mouse button is pressed and released while the first is held', () => {
  const canvas = mockCanvas();
  const sent: Sent[] = [];
  attachCanvasInput(canvas as unknown as HTMLCanvasElement, (e: Sent) => sent.push(e));
  const at = { clientX: 0, clientY: 0, pointerId: 1 };

  canvas.fire('pointerdown', { ...at, button: 0, buttons: 1 });
  canvas.fire('pointermove', { ...at, button: 2, buttons: 3 });
  canvas.fire('pointermove', { ...at, button: -1, buttons: 3 });
  canvas.fire('pointermove', { ...at, button: 0, buttons: 2 });
  canvas.fire('pointerup', { ...at, button: 2, buttons: 0 });

  assert.deepEqual(
    sent.filter((e) => e.type === CANVAS_KEY).map((e) => [e.key, e.pressed]),
    [
      [168, true],
      [170, true],
      [168, false],
      [170, false],
    ],
  );
});

test('a cancelled pointer releases the buttons it held', () => {
  const canvas = mockCanvas();
  const sent: Sent[] = [];
  attachCanvasInput(canvas as unknown as HTMLCanvasElement, (e: Sent) => sent.push(e));
  const at = { clientX: 0, clientY: 0, pointerId: 1 };

  canvas.fire('pointerdown', { ...at, button: 0, buttons: 1 });
  canvas.fire('pointercancel', { ...at, button: -1, buttons: 0 });
  canvas.fire('pointercancel', { ...at, button: -1, buttons: 0 });

  assert.deepEqual(
    sent.filter((e) => e.type === CANVAS_KEY).map((e) => [e.key, e.pressed]),
    [
      [168, true],
      [168, false],
    ],
  );
});

test('AltGr types its character, and a Ctrl shortcut types nothing', () => {
  const canvas = mockCanvas();
  const sent: Sent[] = [];
  attachCanvasInput(canvas as unknown as HTMLCanvasElement, (e: Sent) => sent.push(e));
  // AltGr is reported as Ctrl and Alt together on Windows.
  const altGr = { getModifierState: (name: string) => name === 'AltGraph' };

  canvas.fire('keydown', { code: 'KeyQ', key: '@', ctrlKey: true, altKey: true, ...altGr });
  canvas.fire('keydown', { code: 'KeyC', key: 'c', ctrlKey: true });

  assert.deepEqual(
    sent.filter((e) => e.type === CANVAS_TEXT).map((e) => e.utf32),
    [64],
  );
});

test('the event kinds agree between the page, the host and Input', async () => {
  const jai = await readFile(path.join(ROOT, 'stdlib/Input/wasm-events.jai'), 'utf8');
  const kinds = Object.fromEntries(
    [...jai.matchAll(/^(CANVAS_[A-Z]+) :: (\d+);/gm)].map((m) => [m[1], Number(m[2])]),
  );
  assert.deepEqual(kinds, {
    CANVAS_KEY,
    CANVAS_TEXT,
    CANVAS_FOCUS,
    CANVAS_WHEEL,
    CANVAS_QUIT,
    CANVAS_POINTER,
    CANVAS_RESIZE,
  });
  assert.equal(new Set(Object.values(kinds)).size, Object.keys(kinds).length, 'kinds are distinct');
  // The host reads these kinds by number; its copies must be the same.
  const host = await readFile(path.join(ROOT, 'crates/jai-wasm/js/webgpu_host.mjs'), 'utf8');
  for (const name of ['CANVAS_KEY', 'CANVAS_POINTER', 'CANVAS_RESIZE'] as const) {
    const copy = new RegExp(`^const ${name} = (\\d+);`, 'm').exec(host);
    assert.equal(Number(copy?.[1]), kinds[name], `${name} in webgpu_host.mjs`);
  }
});

test('a resized canvas tells the host once, in canvas pixels', () => {
  const canvas = { width: 200, height: 100, clientWidth: 150, clientHeight: 80 };
  const sent: Resize[] = [];
  globalThis.devicePixelRatio = 2;
  try {
    fitCanvas(canvas, (e: Resize) => sent.push(e));
    assert.deepEqual([canvas.width, canvas.height], [300, 160]);
    assert.deepEqual(sent, [{ type: CANVAS_RESIZE, x: 300, y: 160 }]);
    fitCanvas(canvas, (e: Resize) => sent.push(e));
    assert.equal(sent.length, 1, 'an unchanged size sends nothing');
    canvas.clientWidth = 0;
    fitCanvas(canvas);
    assert.deepEqual([canvas.width, canvas.height], [1, 160], 'a collapsed canvas keeps one pixel');
  } finally {
    delete (globalThis as { devicePixelRatio?: number }).devicePixelRatio;
  }
});

const bundle = process.env.JAI_WASM_DIR;
const jspi = typeof (WebAssembly as { Suspending?: unknown }).Suspending === 'function';
test(
  'a program reads queued canvas events through Input',
  {
    skip: !bundle
      ? 'JAI_WASM_DIR is not set'
      : !jspi
        ? 'no JSPI (node --experimental-wasm-jspi)'
        : false,
  },
  async () => {
    assert(bundle, 'the skip option covers a missing JAI_WASM_DIR');
    const bytes = await readFile(path.join(bundle, 'jai_wasm.wasm'));
    const host = (createWebGPUHost as (options: object) => { input(e: Sent): void })({
      gpu: undefined,
    });
    for (const e of [
      { type: CANVAS_KEY, key: 87, pressed: true },
      { type: CANVAS_TEXT, utf32: 119 },
      { type: CANVAS_POINTER, x: 10, y: 20 },
      { type: CANVAS_POINTER, x: 15, y: 18 },
      { type: CANVAS_KEY, key: 168, pressed: true },
      { type: CANVAS_WHEEL, y: 120 },
      { type: CANVAS_WHEEL, x: -120, y: 0 },
      { type: CANVAS_FOCUS, pressed: false },
      { type: CANVAS_RESIZE, x: 1280, y: 688 },
    ])
      host.input(e);

    const engine = await createEngine(bytes, { host });
    const source = await readFile(path.join(ROOT, 'stdlib/Input/tests/driven/canvas.jai'), 'utf8');
    const result = await engine.playAsync({ 'main.jai': source }, 'main.jai', {
      budget: 50_000_000,
    });
    assert.equal(result.exitCode, 0, result.stderr + JSON.stringify(result.diagnostics ?? []));
    assert.equal(
      result.stdout,
      [
        'key 87 1',
        'text 119',
        'key 168 1',
        'wheel 120',
        'wheel -120',
        'focus false',
        'key 87 0',
        'key 168 0',
        'wheel total 120 -120',
        'pointer 15 18 moved 5 -2',
        'resize 1280 688',
        'w down false',
        '',
      ].join('\n'),
    );
  },
);
