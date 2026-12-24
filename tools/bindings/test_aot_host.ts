// A program compiled to WebAssembly on a page: crates/jai-wasm/js/aot_host.mjs gives a module's imports the
// host functions of webgpu_host.mjs and its siblings, and wasi_host.mjs gives it WASI. The modules here are
// assembled by hand, so no compiler is needed; running one needs JSPI (`--experimental-wasm-jspi` before
// Node 25), and the test is skipped without it.
//
//   node --test tools/bindings/test_aot_host.ts
//   node --experimental-wasm-jspi tools/bindings/test_aot_host.ts
import assert from 'node:assert/strict';
import test from 'node:test';
import { instantiateProgram } from '../../crates/jai-wasm/js/aot_host.mjs';
import { lineOutput } from '../../crates/jai-wasm/js/wasi_host.mjs';
import { pointerSize, readImports } from '../../crates/jai-wasm/js/wasm_imports.mjs';

const I32 = 0x7f,
  I64 = 0x7e,
  F32 = 0x7d;

const leb = (n: number): number[] => {
  const out: number[] = [];
  do {
    let byte = n & 0x7f;
    n >>>= 7;
    if (n) byte |= 0x80;
    out.push(byte);
  } while (n);
  return out;
};
const text = (s: string) => [...leb(s.length), ...new TextEncoder().encode(s)];
const section = (id: number, body: number[]) => [id, ...leb(body.length), ...body];
const vec = (items: number[][]) => [...leb(items.length), ...items.flat()];

interface Import {
  module: string;
  name: string;
  params: number[];
  results: number[];
}

// A module importing `imports` (in order), with a 1-page memory and `_start`, whose body is `code`.
// `memory64` makes the memory a Memory64 one. The imports' type indices are their positions.
function assemble(imports: Import[], code: number[], memory64 = false): Uint8Array {
  const types = imports.map((i) => [
    0x60,
    ...vec(i.params.map((p) => [p])),
    ...vec(i.results.map((r) => [r])),
  ]);
  types.push([0x60, 0, 0]); // _start: () -> ()
  const start = imports.length;
  return Uint8Array.from([
    0,
    0x61,
    0x73,
    0x6d,
    1,
    0,
    0,
    0,
    ...section(1, vec(types)),
    ...section(2, vec(imports.map((i, n) => [...text(i.module), ...text(i.name), 0, ...leb(n)]))),
    ...section(3, vec([[...leb(start)]])),
    ...section(5, vec([memory64 ? [0x04, 1] : [0, 1]])),
    ...section(
      7,
      vec([
        [...text('memory'), 2, 0],
        [...text('_start'), 0, ...leb(imports.length)],
      ]),
    ),
    ...section(10, vec([[...leb(code.length + 2), 0, ...code, 0x0b]])),
  ]);
}

const jspi =
  typeof (WebAssembly as any).Suspending === 'function' &&
  typeof (WebAssembly as any).promising === 'function';
const call = (index: number) => [0x10, ...leb(index)];
// A signed LEB128 `i32.const`.
const i32 = (n: number) => {
  const out: number[] = [0x41];
  for (;;) {
    const byte = n & 0x7f;
    n >>= 7;
    if ((n === 0 && !(byte & 0x40)) || (n === -1 && byte & 0x40)) {
      out.push(byte);
      return out;
    }
    out.push(byte | 0x80);
  }
};

test("the import section is read with each function's real signature", () => {
  const module = assemble(
    [
      { module: 'env', name: 'jai_f', params: [I32, I64, F32], results: [I32] },
      { module: 'libwgpu_native', name: 'wgpuThing', params: [I64], results: [] },
    ],
    [],
  );
  assert.deepEqual(readImports(module), [
    {
      module: 'env',
      name: 'jai_f',
      kind: 'function',
      params: ['i32', 'i64', 'f32'],
      results: ['i32'],
    },
    { module: 'libwgpu_native', name: 'wgpuThing', kind: 'function', params: ['i64'], results: [] },
  ]);
});

test('a Memory64 module is read too', () => {
  const module = assemble([{ module: 'env', name: 'f', params: [], results: [] }], [], true);
  assert.equal(readImports(module).length, 1);
});

test("the width of a module's pointers is the width of its memory", () => {
  const imports = [{ module: 'env', name: 'f', params: [], results: [] }];
  assert.equal(pointerSize(assemble(imports, [])), 4);
  assert.equal(pointerSize(assemble(imports, [], true)), 8);
});

test(
  "a host function is told how wide the program's pointers are",
  { skip: !jspi && 'needs JSPI' },
  async () => {
    for (const [memory64, width] of [
      [false, 4],
      [true, 8],
    ] as const) {
      const module = assemble(
        [{ module: 'env', name: 'jai_f', params: [], results: [] }],
        [...call(0)],
        memory64,
      );
      let seen: number | undefined;
      const functions = {
        jai_f: (_slots: bigint[], memory: { pointerSize: number }) => {
          seen = memory.pointerSize;
        },
      };
      const program = await instantiateProgram(module, { host: { functions } } as any);
      await program.run();
      assert.equal(seen, width);
    }
  },
);

test(
  "a host function gets its arguments as 64-bit slots and its result becomes the import's type",
  { skip: !jspi && 'needs JSPI' },
  async () => {
    // _start: jai_f(5, -1) then proc_exit(that result)
    const module = assemble(
      [
        { module: 'env', name: 'jai_f', params: [I32, I32], results: [I32] },
        { module: 'wasi_snapshot_preview1', name: 'proc_exit', params: [I32], results: [] },
      ],
      [...i32(5), ...i32(-1), ...call(0), ...call(1)],
    );
    let seen: bigint[] = [];
    const functions = {
      jai_f: (slots: bigint[]) => {
        seen = slots;
        return slots[0] + 1n;
      },
    };
    const program = await instantiateProgram(module, {
      host: { functions },
      output: () => {},
    } as any);
    const result = await program.run();
    assert.deepEqual(seen, [5n, 0xffff_ffffn]); // an i32 slot holds the unsigned value
    assert.equal(result.exitCode, 6);
  },
);

test(
  'a host function the page lacks fails when called, naming the function',
  { skip: !jspi && 'needs JSPI' },
  async () => {
    const module = assemble(
      [{ module: 'env', name: 'jai_missing', params: [], results: [] }],
      [...call(0)],
    );
    const program = await instantiateProgram(module, { host: { functions: {} } } as any);
    await assert.rejects(program.run(), /jai_missing/);
  },
);

test(
  'a program that waits for the page does so without blocking it',
  { skip: !jspi && 'needs JSPI' },
  async () => {
    // jai_webgpu_wait suspends: the page's timers still fire while the program waits.
    const module = assemble(
      [
        { module: 'env', name: 'jai_webgpu_wait', params: [I64, I64, I64], results: [I32] },
        { module: 'wasi_snapshot_preview1', name: 'proc_exit', params: [I32], results: [] },
      ],
      [0x42, 0, 0x42, 0, 0x42, 0, ...call(0), ...call(1)],
    );
    let ticks = 0;
    const timer = setInterval(() => {
      ticks++;
    }, 1);
    const functions = {
      jai_webgpu_wait: () => new Promise((resolve) => setTimeout(() => resolve(3), 20)),
    };
    const program = await instantiateProgram(module, {
      host: { functions, suspending: ['jai_webgpu_wait'] },
    } as any);
    const result = await program.run();
    clearInterval(timer);
    assert.equal(result.exitCode, 3);
    assert.ok(ticks > 0, 'the page ran during the wait');
  },
);

test('output is passed on a line at a time, and flushing passes on what has no newline yet', () => {
  const lines: [string, string][] = [];
  const out = lineOutput((line: string, stream: string) => lines.push([stream, line]));
  out.write('a\nb', 'stdout');
  out.write('oops', 'stderr');
  out.write('c\n\nlast', 'stdout');
  assert.deepEqual(lines, [
    ['stdout', 'a'],
    ['stdout', 'bc'],
    ['stdout', ''],
  ]);
  out.flush();
  out.flush();
  assert.deepEqual(lines.slice(3), [
    ['stdout', 'last'],
    ['stderr', 'oops'],
  ]);
});
