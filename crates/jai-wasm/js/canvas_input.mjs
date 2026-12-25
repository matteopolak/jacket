// Canvas input for programs that read `Input` in the browser (stdlib/Input/wasm-events.jai).
//
// attachCanvasInput(canvas, send) listens to a page canvas and calls send(event) with plain
// objects in the shape the WebGPU host's `host.input(event)` queues: { type, key, pressed,
// modifiers, x, y, utf32, repeat }. Pass `event => host.input(event)` when the program runs on the
// page, or `event => worker.postMessage({ input: event })` when it runs in a worker that owns an
// OffscreenCanvas. It returns a function that removes the listeners.
//
//   import { attachCanvasInput } from "./canvas_input.mjs";
//   const detach = attachCanvasInput(canvas, event => host.input(event));

// Event kinds; keep in step with the CANVAS_ constants in stdlib/Input/wasm-events.jai.
export const CANVAS_KEY = 1;
export const CANVAS_TEXT = 2;
export const CANVAS_FOCUS = 3;
export const CANVAS_WHEEL = 4;
export const CANVAS_QUIT = 5;
export const CANVAS_POINTER = 6;
export const CANVAS_RESIZE = 7;

// One notch of a wheel, as Input counts it (`WHEEL_DELTA`).
const WHEEL_DELTA = 120;

// DOM `KeyboardEvent.code` values that are not letters, digits or function keys, as `Key_Code`s.
const NAMED_KEYS = {
  Backspace: 8, Tab: 9, Enter: 13, NumpadEnter: 13, Escape: 27, Space: 32, Delete: 127,
  ArrowUp: 128, ArrowDown: 129, ArrowLeft: 130, ArrowRight: 131,
  PageUp: 132, PageDown: 133, Home: 134, End: 135, Insert: 136, Pause: 137, ScrollLock: 138,
  AltLeft: 139, AltRight: 139, ControlLeft: 140, ControlRight: 140, ShiftLeft: 141, ShiftRight: 141,
  MetaLeft: 142, MetaRight: 142, PrintScreen: 167,
};

// DOM `MouseEvent.button` to `Key_Code`: left, middle, right, back, forward.
const MOUSE_BUTTONS = [168, 169, 170, 173, 174];
// The bit of `MouseEvent.buttons` for each of those `button` numbers.
const BUTTON_BITS = [1, 4, 2, 8, 16];

// The `Key_Code` of a keyboard event, or 0 for a key Input has no code for.
export function keyCode(event) {
  const code = event.code ?? "";
  if (code in NAMED_KEYS) return NAMED_KEYS[code];
  if (/^Key[A-Z]$/.test(code)) return code.charCodeAt(3);
  if (/^(Digit|Numpad)[0-9]$/.test(code)) return code.charCodeAt(code.length - 1);
  const f = /^F([0-9]{1,2})$/.exec(code);
  if (f && Number(f[1]) >= 1 && Number(f[1]) <= 24) return 142 + Number(f[1]);
  // Punctuation: the character the key types, when it is plain ASCII.
  const key = event.key ?? "";
  if (key.length === 1 && key.charCodeAt(0) > 32 && key.charCodeAt(0) < 127) return key.toUpperCase().charCodeAt(0);
  return 0;
}

// The modifier bits Input reads: 1 shift, 2 ctrl, 4 alt, 8 meta.
export function modifiers(event) {
  return (event.shiftKey ? 1 : 0) | (event.ctrlKey ? 2 : 0) | (event.altKey ? 4 : 0) | (event.metaKey ? 8 : 0);
}

// A pointer position in the canvas's own pixels, which differ from CSS pixels when the canvas is
// scaled or the display is high-density.
function canvasPoint(canvas, event) {
  const rect = canvas.getBoundingClientRect();
  const sx = rect.width > 0 ? canvas.width / rect.width : 1;
  const sy = rect.height > 0 ? canvas.height / rect.height : 1;
  return { x: Math.round((event.clientX - rect.left) * sx), y: Math.round((event.clientY - rect.top) * sy) };
}

// A wheel event's turn along one axis in `WHEEL_DELTA` units: `deltaY` counts positive away from the user
// and `deltaX` positive to the right (DOM deltaY is positive towards the user).
export function wheelUnits(event, axis = "deltaY") {
  const scale = event.deltaMode === 1 ? WHEEL_DELTA / 3 : event.deltaMode === 2 ? WHEEL_DELTA * 10 : WHEEL_DELTA / 100;
  const turn = (event[axis] ?? 0) * (axis === "deltaY" ? -scale : scale);
  return Math.round(turn) || 0;
}

// Makes the canvas's pixels match its size on screen (CSS size times the display's pixel ratio) and,
// when that changed them, calls send({ type: CANVAS_RESIZE, x: width, y: height }). Run it from a
// ResizeObserver on the canvas, with `event => host.input(event)` as `send`; the host then reports
// the new size to the program (`jai_canvas_size`) and Input records it for `get_window_resizes`.
//
//   new ResizeObserver(() => fitCanvas(canvas, event => host.input(event))).observe(canvas);
export function fitCanvas(canvas, send) {
  const scale = globalThis.devicePixelRatio || 1;
  const width = Math.max(1, Math.round(canvas.clientWidth * scale));
  const height = Math.max(1, Math.round(canvas.clientHeight * scale));
  if (width === canvas.width && height === canvas.height) return;
  canvas.width = width;
  canvas.height = height;
  send?.({ type: CANVAS_RESIZE, x: width, y: height });
}

export function attachCanvasInput(canvas, send) {
  if (canvas.tabIndex < 0) canvas.tabIndex = 0; // so the canvas can take the keyboard focus

  const listeners = [];
  const on = (target, type, handler, options) => {
    target.addEventListener(type, handler, options);
    listeners.push(() => target.removeEventListener(type, handler, options));
  };

  const key = pressed => event => {
    const code = keyCode(event);
    if (code) send({ type: CANVAS_KEY, key: code, pressed, modifiers: modifiers(event), repeat: event.repeat });
    // AltGr types characters, though Windows reports it as Ctrl and Alt.
    const shortcut = (event.ctrlKey || event.metaKey) && !event.getModifierState?.("AltGraph");
    if (pressed && event.key?.length === 1 && !shortcut) {
      send({ type: CANVAS_TEXT, utf32: event.key.codePointAt(0), modifiers: modifiers(event) });
    }
    // Keep the page from scrolling or tabbing away while the program has the keyboard.
    if (code) event.preventDefault();
  };
  on(canvas, "keydown", key(true));
  on(canvas, "keyup", key(false));

  // The `button` numbers that are down, so a cancelled pointer can let them go.
  const held = new Set();
  const button = (number, pressed, event) => {
    const code = MOUSE_BUTTONS[number];
    if (!code) return;
    if (pressed) held.add(number);
    else held.delete(number);
    send({ type: CANVAS_KEY, key: code, pressed, modifiers: modifiers(event), ...canvasPoint(canvas, event) });
  };
  const pointer = event => send({ type: CANVAS_POINTER, ...canvasPoint(canvas, event) });
  on(canvas, "pointerdown", event => {
    canvas.setPointerCapture?.(event.pointerId);
    canvas.focus();
    pointer(event);
    button(event.button, true, event);
  });
  on(canvas, "pointerup", event => { pointer(event); button(event.button, false, event); });
  on(canvas, "pointermove", event => {
    pointer(event);
    // While one button is down, another's press and release arrive as moves that name it.
    if (event.button >= 0) button(event.button, (event.buttons & BUTTON_BITS[event.button]) !== 0, event);
  });
  on(canvas, "pointercancel", event => { for (const number of [...held]) button(number, false, event); });
  on(canvas, "contextmenu", event => event.preventDefault());
  on(canvas, "wheel", event => {
    event.preventDefault();
    send({ type: CANVAS_WHEEL, x: wheelUnits(event, "deltaX"), y: wheelUnits(event), modifiers: modifiers(event) });
  }, { passive: false });
  on(canvas, "focus", () => send({ type: CANVAS_FOCUS, pressed: true }));
  on(canvas, "blur", () => send({ type: CANVAS_FOCUS, pressed: false }));
  if (typeof window !== "undefined") on(window, "pagehide", () => send({ type: CANVAS_QUIT }));

  return () => { for (const remove of listeners.splice(0)) remove(); };
}
