// Audio in the browser: crates/jai-wasm/js/audio_host.mjs turns the host calls of
// stdlib/Extensions/Audio (wasm.jai) into WebAudio. The host is tested with a fake
// AudioContext; with a built browser bundle (JAI_WASM_DIR) and JSPI, a Jai program also runs in the
// real engine against it. The bundle's own stdlib may predate the module, so the test hands the
// engine the Audio sources from the working tree as a workspace directory.
//
//   node --test tools/bindings/test_audio_host.ts
//   JAI_WASM_DIR=target/ci-wasm node --experimental-wasm-jspi tools/bindings/test_audio_host.ts
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { createAudioHost, GESTURE_EVENTS } from '../../crates/jai-wasm/js/audio_host.mjs';
import { createEngine } from '../../crates/jai-wasm/js/engine.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

type Fn = (args: bigint[], memory: { buffer: ArrayBuffer }) => number;
type Functions = Record<string, Fn>;

class FakeBuffer {
  data: Float32Array[];
  channels: number;
  length: number;
  sampleRate: number;
  constructor(channels: number, length: number, sampleRate: number) {
    this.channels = channels;
    this.length = length;
    this.sampleRate = sampleRate;
    this.data = Array.from({ length: channels }, () => new Float32Array(length));
  }
  getChannelData(c: number) { return this.data[c]; }
}

class FakeSource {
  buffer: FakeBuffer | null = null;
  startedAt: number | null = null;
  stopped = false;
  connect() {}
  disconnect() {}
  start(when: number) { this.startedAt = when; }
  stop() { this.stopped = true; }
}

/** A context whose clock the test moves; it starts suspended like a browser's. */
class FakeContext {
  static last: FakeContext;
  currentTime = 0;
  state = 'suspended';
  destination = {};
  resumes = 0;
  closed = false;
  sources: FakeSource[] = [];
  constructor() { FakeContext.last = this; }
  async resume() { this.resumes += 1; this.state = 'running'; }
  close() { this.closed = true; }
  createGain() { return { connect() {}, disconnect() {} }; }
  createBuffer(channels: number, length: number, rate: number) { return new FakeBuffer(channels, length, rate); }
  createBufferSource() { const source = new FakeSource(); this.sources.push(source); return source; }
  get live() { return this.sources.filter((s) => s.startedAt !== null && !s.stopped); }
}

function fakeEvents() {
  const listeners = new Map<string, () => void>();
  return {
    listeners,
    addEventListener(type: string, handler: () => void) { listeners.set(type, handler); },
    removeEventListener(type: string) { listeners.delete(type); },
  };
}

/** `frames` stereo frames of a ramp in a memory the host reads. */
function ramp(frames: number) {
  const buffer = new ArrayBuffer(frames * 4 + 8);
  const samples = new Int16Array(buffer, 8, frames * 2);
  for (let f = 0; f < frames; f++) { samples[f * 2] = f * 100; samples[f * 2 + 1] = -f * 100; }
  return { buffer };
}

function newHost() {
  const events = fakeEvents();
  const audio = createAudioHost({ AudioContext: FakeContext as never, events: events as never });
  return { audio, events, f: audio.functions as unknown as Functions };
}

test('frames queue, play out with the clock, and the queue reports what is left', () => {
  const { audio, f } = newHost();
  const handle = f.jai_audio_open([8000n, 2n], ramp(0)) as unknown as number;
  assert.ok(handle > 0);
  const memory = ramp(100);
  const h = BigInt(handle);

  assert.equal(f.jai_audio_put([h, 8n, 100n], memory), 1);
  assert.equal(f.jai_audio_queued([h], memory), 100);

  const [source] = FakeContext.last.live;
  assert.equal(source.buffer?.length, 100);
  assert.equal(source.buffer?.sampleRate, 8000);
  assert.equal(source.buffer?.getChannelData(0)[3], 300 / 32768);
  assert.equal(source.buffer?.getChannelData(1)[3], -300 / 32768);

  // A second put lands right after the first.
  f.jai_audio_put([h, 8n, 100n], memory);
  assert.equal(FakeContext.last.live[1].startedAt, 100 / 8000);
  assert.equal(f.jai_audio_queued([h], memory), 200);

  FakeContext.last.currentTime = 50 / 8000;
  assert.equal(f.jai_audio_queued([h], memory), 150);
  FakeContext.last.currentTime = 1;
  assert.equal(f.jai_audio_queued([h], memory), 0);

  // After an underrun the next frames start now, not in the past.
  f.jai_audio_put([h, 8n, 10n], memory);
  assert.equal(FakeContext.last.live.at(-1)?.startedAt, 1);
  audio.close();
});

test('pause keeps the unplayed frames, resume plays them, clear drops them', () => {
  const { audio, f } = newHost();
  const memory = ramp(100);
  const h = BigInt(f.jai_audio_open([8000n, 2n], memory));
  f.jai_audio_put([h, 8n, 100n], memory);
  FakeContext.last.currentTime = 40 / 8000;

  f.jai_audio_pause([h, 1n], memory);
  assert.equal(FakeContext.last.live.length, 0, 'paused sources are stopped');
  assert.equal(f.jai_audio_queued([h], memory), 60, 'the unplayed tail is kept');

  f.jai_audio_put([h, 8n, 20n], memory);
  assert.equal(FakeContext.last.live.length, 0, 'nothing is scheduled while paused');
  assert.equal(f.jai_audio_queued([h], memory), 80);

  FakeContext.last.currentTime = 1; // paused: the clock moves, the queue does not
  assert.equal(f.jai_audio_queued([h], memory), 80);

  f.jai_audio_pause([h, 0n], memory);
  const live = FakeContext.last.live;
  assert.deepEqual(live.map((s) => s.buffer?.length), [60, 20]);
  assert.equal(live[0].startedAt, 1);
  // The tail is the ramp from frame 40 on.
  assert.equal(live[0].buffer?.getChannelData(0)[0], 4000 / 32768);

  f.jai_audio_clear([h], memory);
  assert.equal(FakeContext.last.live.length, 0);
  assert.equal(f.jai_audio_queued([h], memory), 0);

  f.jai_audio_put([h, 8n, 5n], memory);
  assert.equal(f.jai_audio_queued([h], memory), 5, 'a cleared stream plays again');

  f.jai_audio_close([h], memory);
  assert.equal(f.jai_audio_put([h, 8n, 5n], memory), 0, 'a closed stream takes nothing');
  assert.equal(f.jai_audio_queued([h], memory), 0);
  audio.close();
});

test('the context resumes at the first gesture, and the listeners go afterwards', async () => {
  const { audio, events, f } = newHost();
  assert.equal(events.listeners.size, 0, 'no context until a stream opens');
  f.jai_audio_open([8000n, 1n], ramp(0));
  const context = FakeContext.last;
  await Promise.resolve();
  assert.equal(context.resumes, 1, 'an open tries to resume at once');

  context.state = 'suspended'; // the browser refused: no user gesture yet
  assert.deepEqual([...events.listeners.keys()].toSorted(), [...GESTURE_EVENTS].toSorted());
  events.listeners.get('pointerdown')?.();
  await Promise.resolve();
  assert.equal(context.resumes, 2);
  assert.equal(events.listeners.size, 0, 'listeners are removed once running');
  audio.close();
  assert.ok(context.closed);
});

test('a page without WebAudio refuses to open', () => {
  const audio = createAudioHost({ AudioContext: undefined as never, events: fakeEvents() as never });
  assert.equal(audio.functions.jai_audio_open([8000n, 2n], undefined), 0);
});

const bundle = process.env.JAI_WASM_DIR;
const jspi = typeof (WebAssembly as { Suspending?: unknown }).Suspending === 'function';
const skip = !bundle ? 'JAI_WASM_DIR is not set' : !jspi ? 'no JSPI (node --experimental-wasm-jspi)' : false;

/**
 * The program, with Extensions/Audio imported from the working tree as a workspace directory: the
 * bundle's compiled-in stdlib wins over a workspace file of the same name, and may predate this
 * module. Only the files a wasm build loads are copied.
 */
async function workspace() {
  const files: Record<string, string> = {};
  for (const name of ['module.jai', 'output.jai', 'stream.jai', 'device.jai', 'wasm.jai']) files[`Audio_src/${name}`] = await readFile(path.join(ROOT, 'stdlib/Extensions/Audio', name), 'utf8');
  const program = await readFile(path.join(ROOT, 'stdlib/Extensions/Audio/tests/driven/web.jai'), 'utf8');
  assert(program.includes('#import "Extensions/Audio";'));
  files['main.jai'] = program.replace('#import "Extensions/Audio";', '#import,dir "Audio_src";');
  return files;
}

test('a program plays, pauses, seeks and closes through the engine', { skip }, async () => {
  assert(bundle);
  const bytes = await readFile(path.join(bundle, 'jai_wasm.wasm'));
  const audio = createAudioHost({ AudioContext: FakeContext as never, events: fakeEvents() as never });
  const lines: string[] = [];
  const queuedAt: number[] = [];
  const functions = audio.functions as unknown as Functions;
  // Watch the queue the program sees, from the host's side.
  const wrapped: Functions = { ...functions };
  wrapped.jai_audio_put = (args, memory) => {
    const result = functions.jai_audio_put(args, memory);
    queuedAt.push(Number(args[2]));
    return result;
  };
  const engine = await createEngine(bytes, { host: { functions: wrapped, output: (text: string) => lines.push(text) } as never });
  const result = await engine.playAsync(await workspace(), 'main.jai', { budget: 100_000_000 });
  assert.equal(result.exitCode, 0, result.stderr + JSON.stringify(result.diagnostics ?? []));
  assert.equal(
    result.stdout,
    ['queued 100', 'paused queued 100', 'resumed queued 100', 'cleared queued 0', 'closed', ''].join('\n'),
  );
  assert.deepEqual(queuedAt, [80, 20], 'the ramp reaches the page in the output\'s 10 ms chunks');
  assert.ok(FakeContext.last.sources.some((s) => s.buffer?.length === 80));
  audio.close();
});

test('a page with no audio host makes open_device fail cleanly', { skip }, async () => {
  assert(bundle);
  const bytes = await readFile(path.join(bundle, 'jai_wasm.wasm'));
  const engine = await createEngine(bytes, {});
  const result = await engine.playAsync(await workspace(), 'main.jai', { budget: 100_000_000 });
  assert.equal(result.exitCode, 0, result.stderr + JSON.stringify(result.diagnostics ?? []));
  assert.equal(result.stdout, 'open failed: this page provides no audio host\n');
});
