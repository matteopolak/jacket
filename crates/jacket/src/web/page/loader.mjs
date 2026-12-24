// Runs the compiled game (`jacket build --target web`) on this page's canvas. The page gives the
// program WebGPU, its keyboard and mouse, sound, WebSocket, storage, HTTP and the files of `assets/`
// (fetched when the game loads them). It reports where it is in `window.jacket`: `state` is "loading",
// "running", "exited" (with `exitCode`) or "failed" (with `error`).
import { instantiateProgram } from "./aot_host.mjs";
import { createWebGPUHost } from "./webgpu_host.mjs";
import { attachCanvasInput, fitCanvas } from "./canvas_input.mjs";
import { pointerSize } from "./wasm_imports.mjs";
import { createAudioHost } from "./audio_host.mjs";
import { createWebSocketHost } from "./websocket_host.mjs";

const canvas = document.getElementById("screen");
const status = document.getElementById("status");
const state = window.jacket = { state: "loading", output: [] };

function say(text) { status.textContent = text; }
function stop(error) {
  console.error(error);
  state.state = "failed";
  state.error = String(error?.message ?? error);
  say(state.error);
}

// Keep the canvas's pixels matching its size on screen. Once the program has its host, each new
// size goes to it too (`jai_canvas_size`, and a resize event for Input).
let host;
fitCanvas(canvas);
new ResizeObserver(() => fitCanvas(canvas, event => host?.input(event))).observe(canvas);

async function run() {
  if (!navigator.gpu) throw new Error("This browser has no WebGPU.");
  if (typeof WebAssembly.Suspending !== "function") throw new Error("This browser lacks WebAssembly JSPI.");

  const file = document.body.dataset.wasm;
  const bytes = await (await fetch(file)).arrayBuffer();
  // What the program prints, a line at a time, goes to the console and the status bar.
  let line = "";
  const output = (text, stream) => {
    line += text;
    const parts = line.split("\n");
    line = parts.pop();
    for (const part of parts) {
      (stream === "stderr" ? console.error : console.log)(part);
      state.output.push(part);
      say(part);
    }
  };

  // The program's pointers are 4 bytes in a wasm32 build and 8 in a wasm64 one; the host lays out structs to match.
  const pointerBytes = pointerSize(new Uint8Array(bytes));
  host = createWebGPUHost({ canvas, output, pointerBytes, onSurface: surface => { if (surface) { state.state = "running"; say("Running"); } } });
  attachCanvasInput(canvas, event => host.input(event));
  // Sound starts at the first click or key. Multiplayer goes over WebSocket: a browser has no UDP.
  Object.assign(host.functions, createAudioHost().functions, createWebSocketHost().functions);
  canvas.focus();

  // Extensions/Storage saves in this origin's IndexedDB, under the program's NAME. Extensions/Http
  // requests carry no cookies or HTTP authentication; other servers must allow the origin (CORS).
  const program = await instantiateProgram(bytes, { host, output, assets: { base: "./" }, storage: { space: "web" }, http: { credentials: "omit" }, args: [file] });
  const { exitCode } = await program.run();

  state.state = "exited";
  state.exitCode = exitCode;
  say(exitCode === 0 ? "Finished." : `Stopped (${exitCode}).`);
}

run().catch(stop);
