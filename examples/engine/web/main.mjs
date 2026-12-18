// Loads the staged game (files.json: every source it needs, and which file is `main`), compiles it
// with the jaic engine and runs it on this page's canvas. Input goes to the program through
// canvas_input.mjs, sound through audio_host.mjs and multiplayer through websocket_host.mjs; output lines show in the status bar and the console.
import { createEngine } from "./engine.mjs";
import { createWebGPUHost } from "./webgpu_host.mjs";
import { attachCanvasInput } from "./canvas_input.mjs";
import { createAudioHost } from "./audio_host.mjs";
import { createWebSocketHost } from "./websocket_host.mjs";

const canvas = document.getElementById("screen");
const status = document.getElementById("status");
const say = text => { status.textContent = text; };

// Keep the canvas's pixels matching its size on screen.
function fit() {
  const scale = window.devicePixelRatio || 1;
  canvas.width = Math.max(1, Math.round(canvas.clientWidth * scale));
  canvas.height = Math.max(1, Math.round(canvas.clientHeight * scale));
}
fit();
new ResizeObserver(fit).observe(canvas);

async function run() {
  if (!navigator.gpu) return say("This browser has no WebGPU.");
  if (typeof WebAssembly.Suspending !== "function") return say("This browser lacks WebAssembly JSPI.");

  const game = new URLSearchParams(location.search).get("game") || "files.json";
  const [bytes, staged] = await Promise.all([
    fetch("jai_wasm.wasm").then(r => r.arrayBuffer()),
    fetch(game).then(r => r.json()),
  ]);

  let line = "";
  const output = text => {
    line += text;
    const parts = line.split("\n");
    line = parts.pop();
    for (const part of parts) { console.log(part); say(part); }
  };

  // The program configures the canvas once it is compiled and running.
  const host = createWebGPUHost({ canvas, output, onSurface: surface => { if (surface) say(`Running ${staged.main}`); } });
  attachCanvasInput(canvas, event => host.input(event));
  // Sound: the audio host's functions join the WebGPU host's. Its context starts suspended and resumes
  // at the first key or click on the page.
  const audio = createAudioHost();
  Object.assign(host.functions, audio.functions);
  // Networking: the browser has no UDP, so Net joins servers over WebSocket (`ws://host:port/net`).
  Object.assign(host.functions, createWebSocketHost().functions);
  canvas.focus();

  say(`Compiling ${staged.main}...`);
  const engine = await createEngine(bytes, { host });
  const result = await engine.playAsync(staged.files, staged.main, { args: staged.args ?? [] });
  if (result.exitCode !== 0) {
    console.error(result.stderr, result.diagnostics);
    say(`Stopped (${result.exitCode}): ${(result.stderr || JSON.stringify(result.diagnostics ?? [])).slice(0, 300)}`);
  } else {
    say("Finished.");
  }
  window.engineResult = result;
}

run().catch(error => { console.error(error); say(String(error)); });
