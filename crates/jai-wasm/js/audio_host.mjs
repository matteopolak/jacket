// Audio output for programs that use stdlib/Extensions/Audio_Device in the browser.
//
// createAudioHost(options) returns `{ functions, close }`. `functions` holds the host procedures
// the Jai side declares in stdlib/Extensions/Audio_Device/wasm.jai; merge them into a host's
// `functions` (the WebGPU host's, for instance) before creating the engine. All of them answer
// synchronously. The program pushes interleaved signed 16-bit frames; each push becomes an
// AudioBuffer scheduled one after the other on one shared AudioContext, so the context's clock says
// how many frames are still queued. Pausing a stream keeps the frames it has not played and
// reschedules them on resume; clearing drops them.
//
// Browsers start an AudioContext suspended until the user acts on the page, so the context is
// resumed at the first pointer, key or touch event on `events` (the document by default). Frames
// queue until then, and the program's own pacing stops at the queue's limit.
//
//   import { createAudioHost } from "./audio_host.mjs";
//   const audio = createAudioHost();
//   const host = createWebGPUHost({ canvas, output });
//   Object.assign(host.functions, audio.functions);
//
// Options (both for tests and unusual pages):
//   AudioContext: a constructor (`new AudioContext()`), default `globalThis.AudioContext`.
//   events: an EventTarget for the gesture listeners, default `document`, else `window`.

// Events that count as a user gesture for resuming the context.
export const GESTURE_EVENTS = ["pointerdown", "keydown", "touchend", "mousedown"];

// Host procedures the Jai side asks for with `jai_host_provides`.
export const AUDIO_FUNCTIONS = ["jai_audio_open", "jai_audio_put", "jai_audio_queued", "jai_audio_clear", "jai_audio_pause", "jai_audio_close"];

export function createAudioHost({ AudioContext = globalThis.AudioContext ?? globalThis.webkitAudioContext, events = globalThis.document ?? globalThis.window } = {}) {
  let context = null;
  let removeListeners = () => {};
  let nextHandle = 1;
  const streams = new Map();

  // The shared context, created on the first open, or null when the page has none.
  function ensureContext() {
    if (context) return context;
    if (typeof AudioContext !== "function") return null;
    try { context = new AudioContext(); } catch { return null; }
    const resume = () => {
      if (context.state === "running") return;
      Promise.resolve(context.resume?.()).catch(() => {});
    };
    resume(); // allowed when the page was already activated
    if (events?.addEventListener) {
      const listener = () => {
        resume();
        if (context.state === "running") removeListeners();
      };
      for (const type of GESTURE_EVENTS) events.addEventListener(type, listener, { passive: true });
      removeListeners = () => { for (const type of GESTURE_EVENTS) events.removeEventListener(type, listener); };
    }
    return context;
  }

  // Frames of `chunk` not played yet, given that it started at `chunk.start` (context seconds).
  function remaining(stream, chunk) {
    if (!chunk.source) return chunk.buffer.length;
    const played = Math.floor((context.currentTime - chunk.start) * stream.rate);
    return Math.max(0, Math.min(chunk.buffer.length, chunk.buffer.length - Math.max(0, played)));
  }

  // Drops chunks that finished playing.
  function prune(stream) {
    stream.chunks = stream.chunks.filter(chunk => !chunk.source || remaining(stream, chunk) > 0);
  }

  // Schedules every unscheduled chunk after what is already queued.
  function schedule(stream) {
    if (stream.paused) return;
    for (const chunk of stream.chunks) {
      if (chunk.source) continue;
      const source = context.createBufferSource();
      source.buffer = chunk.buffer;
      source.connect(stream.output ?? context.destination);
      chunk.start = Math.max(stream.next, context.currentTime);
      stream.next = chunk.start + chunk.buffer.length / stream.rate;
      source.start(chunk.start);
      chunk.source = source;
    }
  }

  // Stops the sources; unplayed frames of a scheduled chunk survive when `keep`.
  function stop(stream, keep) {
    const kept = [];
    for (const chunk of stream.chunks) {
      if (!chunk.source) { kept.push(chunk); continue; }
      const left = remaining(stream, chunk);
      try { chunk.source.stop(); } catch { /* already ended */ }
      chunk.source.disconnect?.();
      if (!keep || left === 0) continue;
      const offset = chunk.buffer.length - left;
      const buffer = context.createBuffer(stream.channels, left, stream.rate);
      for (let c = 0; c < stream.channels; c++) buffer.getChannelData(c).set(chunk.buffer.getChannelData(c).subarray(offset));
      kept.push({ buffer, source: null, start: 0 });
    }
    stream.chunks = kept;
    stream.next = context.currentTime;
  }

  const get = handle => streams.get(Number(handle));

  const functions = {
    jai_audio_open([rate, channels]) {
      const ctx = ensureContext();
      rate = Number(rate);
      channels = Number(channels);
      if (!ctx || rate <= 0 || channels <= 0 || channels > 32) return 0;
      let gain = null;
      try { gain = ctx.createGain?.() ?? null; gain?.connect(ctx.destination); } catch { return 0; }
      const handle = nextHandle++;
      streams.set(handle, { rate, channels, chunks: [], next: 0, paused: false, output: gain });
      return handle;
    },
    jai_audio_put([handle, data, frames], memory) {
      const stream = get(handle);
      if (!stream) return 0;
      frames = Number(frames);
      if (frames === 0) return 1;
      const count = frames * stream.channels;
      const samples = new Int16Array(memory.buffer, Number(data), count);
      const buffer = context.createBuffer(stream.channels, frames, stream.rate);
      for (let c = 0; c < stream.channels; c++) {
        const out = buffer.getChannelData(c);
        for (let f = 0; f < frames; f++) out[f] = samples[f * stream.channels + c] / 32768;
      }
      prune(stream);
      stream.chunks.push({ buffer, source: null, start: 0 });
      schedule(stream);
      return 1;
    },
    jai_audio_queued([handle]) {
      const stream = get(handle);
      if (!stream) return 0;
      prune(stream);
      let total = 0;
      for (const chunk of stream.chunks) total += remaining(stream, chunk);
      return total;
    },
    jai_audio_clear([handle]) {
      const stream = get(handle);
      if (stream) stop(stream, false);
    },
    jai_audio_pause([handle, paused]) {
      const stream = get(handle);
      if (!stream) return;
      const pause = Number(paused) !== 0;
      if (pause === stream.paused) return;
      if (pause) stop(stream, true);
      stream.paused = pause;
      if (!pause) schedule(stream);
    },
    jai_audio_close([handle]) {
      const stream = get(handle);
      if (!stream) return;
      stop(stream, false);
      stream.output?.disconnect?.();
      streams.delete(Number(handle));
    },
  };

  return {
    functions,
    // The context, or null before the first open; for pages that show its state.
    get context() { return context; },
    // Stops every stream, removes the gesture listeners and closes the context.
    close() {
      for (const handle of [...streams.keys()]) functions.jai_audio_close([BigInt(handle)]);
      removeListeners();
      removeListeners = () => {};
      context?.close?.();
      context = null;
    },
  };
}
