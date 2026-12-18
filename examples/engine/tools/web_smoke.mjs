#!/usr/bin/env node
// Runs a site made by `jacket build --target web` in headless Chromium and checks what it can:
// the module loads and starts, the game draws frames, its output arrives, and keys reach it.
//
//   node tools/web_smoke.mjs --site target/out/web/debug [--frames 3] [--png frame.png] [--press Space] [--audio]
//
// Needs Playwright (`require('playwright')`; set NODE_PATH to a global install) and a Chromium with
// WebGPU. Headless Chromium has a software GPU only (SwiftShader), and cannot show or read back a
// WebGPU canvas, so the page's canvas texture is swapped for a texture of its own that is read back
// after a frame. Prints one JSON object and exits 1 when a check fails.
import { createRequire } from "node:module";
import { createServer } from "node:http";
import { readFile, writeFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({
  options: {
    site: { type: "string" },
    frames: { type: "string", default: "3" },
    png: { type: "string" },
    press: { type: "string", multiple: true, default: [] },
    expect: { type: "string", multiple: true, default: [] },
    audio: { type: "boolean", default: false },
    timeout: { type: "string", default: "120" },
  },
});
if (!options.site) { console.error("usage: web_smoke.mjs --site DIR [--frames N] [--png FILE] [--press Key]... [--expect TEXT]..."); process.exit(2); }

const { chromium } = createRequire(import.meta.url)("playwright");
const TYPES = { ".html": "text/html", ".mjs": "text/javascript", ".js": "text/javascript", ".wasm": "application/wasm", ".png": "image/png", ".wav": "audio/wav", ".json": "application/json" };

// A static server for the site (a page needs http for WebGPU and fetch).
const server = createServer(async (request, response) => {
  const asked = normalize(decodeURIComponent(new URL(request.url, "http://x").pathname)).replace(/^(\.\.[/\\])+/, "");
  const path = asked === "/" ? "/index.html" : asked;
  try {
    const body = await readFile(join(options.site, path));
    response.writeHead(200, { "content-type": TYPES[extname(path)] ?? "application/octet-stream" }).end(body);
  } catch { response.writeHead(404).end(); }
});
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));

// Runs before the page's own scripts. The canvas's texture cannot be read back here, so the program
// draws into a texture of its own, which `window.capture()` copies out.
function instrument() {
  const configure = GPUCanvasContext.prototype.configure;
  let config = null, target = null;
  GPUCanvasContext.prototype.configure = function (c) {
    config = { device: c.device, format: c.format, width: this.canvas.width, height: this.canvas.height };
    target = null;
    return configure.call(this, c);
  };
  window.drawn = 0;
  GPUCanvasContext.prototype.getCurrentTexture = function () {
    window.drawn++;
    target ??= config.device.createTexture({
      size: [config.width, config.height], format: config.format,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC | GPUTextureUsage.TEXTURE_BINDING,
    });
    return target;
  };
  window.capture = async () => {
    if (!target) return null;
    const { device } = config, { width, height } = target;
    const row = Math.ceil(width * 4 / 256) * 256;
    const buffer = device.createBuffer({ size: row * height, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
    const encoder = device.createCommandEncoder();
    encoder.copyTextureToBuffer({ texture: target }, { buffer, bytesPerRow: row }, [width, height]);
    device.queue.submit([encoder.finish()]);
    await device.queue.onSubmittedWorkDone();
    await buffer.mapAsync(GPUMapMode.READ);
    const data = new Uint8Array(buffer.getMappedRange());
    const flip = config.format.startsWith("bgra");
    const canvas = document.createElement("canvas");
    canvas.width = width; canvas.height = height;
    const context = canvas.getContext("2d"), image = context.createImageData(width, height);
    const colors = new Set();
    for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
      const i = y * row + x * 4, j = (y * width + x) * 4;
      image.data[j] = data[i + (flip ? 2 : 0)]; image.data[j + 1] = data[i + 1]; image.data[j + 2] = data[i + (flip ? 0 : 2)]; image.data[j + 3] = 255;
      if (x % 4 === 0 && y % 4 === 0) colors.add(image.data[j] << 16 | image.data[j + 1] << 8 | image.data[j + 2]);
    }
    context.putImageData(image, 0, 0);
    buffer.unmap(); buffer.destroy();
    return { width, height, colors: colors.size, png: canvas.toDataURL("image/png") };
  };
  // Counts the audio buffers the program scheduled.
  window.sounds = 0;
  const start = AudioBufferSourceNode.prototype.start;
  AudioBufferSourceNode.prototype.start = function (...args) { window.sounds++; return start.apply(this, args); };
  // Counts the frames the program asked the page for.
  window.frames = 0;
  const frame = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = callback => frame(time => { window.frames++; callback(time); });
}

const browser = await chromium.launch({
  args: ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=swiftshader", "--use-webgpu-adapter=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});
const result = { ok: false, checks: {} };
try {
  const page = await browser.newPage({ viewport: { width: 640, height: 360 } });
  const problems = [];
  page.on("pageerror", error => problems.push(String(error)));
  await page.addInitScript(instrument);
  await page.goto(`http://127.0.0.1:${server.address().port}/`);

  const settled = await page.waitForFunction(() => ["running", "failed", "exited"].includes(window.jacket?.state), null, { timeout: Number(options.timeout) * 1000 }).then(() => true, () => false);
  const state = await page.evaluate(() => ({ state: window.jacket?.state, error: window.jacket?.error }));
  result.state = state.state;
  if (state.error) result.error = state.error;
  result.checks.starts = settled && state.state === "running";

  if (result.checks.starts) {
    // The software GPU draws slowly, so wait for frames the program asked for, not for time.
    const wanted = Number(options.frames);
    result.checks.frames = await page.waitForFunction(wanted => window.frames >= wanted, wanted, { timeout: Number(options.timeout) * 1000 }).then(() => true, () => false);
    result.frames = await page.evaluate(() => window.frames);
    // A page asks for frames before the game has drawn one (it may be loading files): wait for a drawn one.
    await page.waitForFunction(() => window.drawn > 0, null, { timeout: Number(options.timeout) * 1000 }).catch(() => {});

    const before = await page.evaluate(() => window.capture());
    result.checks.draws = !!before && before.colors > 8;
    result.picture = before && { width: before.width, height: before.height, colors: before.colors };
    if (options.png && before) await writeFile(options.png, Buffer.from(before.png.split(",")[1], "base64"));

    if (options.press.length) {
      const seen = await page.evaluate(() => window.jacket.output.length);
      await page.focus("#screen");
      for (const key of options.press) {
        await page.keyboard.down(key);
        // A key event is read once a frame; hold it past the next one.
        const frames = await page.evaluate(() => window.frames);
        await page.waitForFunction(frames => window.frames >= frames + 2, frames, { timeout: Number(options.timeout) * 1000 }).catch(() => {});
        await page.keyboard.up(key);
      }
      await page.waitForFunction(seen => window.jacket.output.length > seen, seen, { timeout: 30000 }).catch(() => {});
      const lines = await page.evaluate(seen => window.jacket.output.slice(seen), seen);
      result.afterKeys = lines;
    }
  }

  if (options.audio) {
    result.sounds = await page.evaluate(() => window.sounds);
    result.checks.audio = result.sounds > 0;
  }
  result.output = await page.evaluate(() => window.jacket?.output ?? []);
  for (const text of options.expect) result.checks[`prints ${text}`] = [...result.output, ...(result.afterKeys ?? [])].some(line => line.includes(text));
  if (problems.length) { result.checks.noPageErrors = false; result.pageErrors = problems; }
  result.ok = Object.values(result.checks).every(Boolean);
} finally {
  await browser.close();
  server.close();
}
console.log(JSON.stringify(result, null, 2));
process.exit(result.ok ? 0 : 1);
