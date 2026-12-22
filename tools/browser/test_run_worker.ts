// The playground's worker (crates/jacket/src/doc/site/assets/run-worker.js): a program that waits
// for the page runs to its end, and the compiler it leaves suspended is not entered meanwhile.
import assert from 'node:assert/strict';
import test from 'node:test';

type Reply = { id: number; result?: unknown; error?: string };

/** The page the worker talks to: what it sends and what the worker answers. */
const page = {
  listener: (_: { data: unknown }) => {},
  replies: [] as Reply[],
  answered: () => {},
};

test('a run that waits for the page is answered before the next request starts', async () => {
  const scope = {
    addEventListener: (_: string, f: typeof page.listener) => (page.listener = f),
    postMessage: (reply: Reply) => {
      page.replies.push(reply);
      page.answered();
    },
  };
  Object.assign(globalThis, { self: scope });
  const realFetch = globalThis.fetch;
  globalThis.fetch = async () => new Response(new Uint8Array());
  // A compiler whose first run suspends until the test lets it go on.
  const engine = `
    export async function createEngine() {
      let inside = false;
      return {
        play() { throw new Error('a program that waits needs playAsync'); },
        async playAsync(files) {
          if (inside) throw new Error('entered while suspended');
          inside = true;
          await new Promise((resolve) => setTimeout(resolve, files['main.jai'] === 'slow' ? 50 : 0));
          inside = false;
          return files['main.jai'];
        },
      };
    }`;
  try {
    await import('../../crates/jacket/src/doc/site/assets/run-worker.js' as string);
    const url = 'data:text/javascript,' + encodeURIComponent(engine);
    const both = new Promise<void>(
      (resolve) => (page.answered = () => page.replies.length === 2 && resolve()),
    );
    page.listener({ data: { id: 1, engine: url, wasm: 'w', program: 'slow' } });
    page.listener({ data: { id: 2, engine: url, wasm: 'w', program: 'quick' } });
    await both;
    assert.deepEqual(
      page.replies.map((r) => [r.id, r.error ?? r.result]),
      [
        [1, 'slow'],
        [2, 'quick'],
      ],
    );
  } finally {
    globalThis.fetch = realFetch;
  }
});

test('the language server is given the library files programs import', async () => {
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (url) =>
    String(url) === 'm'
      ? Response.json({ 'modules/Shapes/module.jai': 'A :: 1;' })
      : new Response();
  const engine = `
    export async function createEngine(bytes, { library }) {
      return { lsp: (message) => [{ message, library }] };
    }`;
  page.replies = [];
  try {
    const url = 'data:text/javascript,' + encodeURIComponent(engine);
    const answered = new Promise<void>((resolve) => (page.answered = resolve));
    page.listener({ data: { id: 3, engine: url, wasm: 'w', modules: 'm', lsp: 'open' } });
    await answered;
    assert.deepEqual(page.replies, [
      {
        id: 3,
        lsp: [{ message: 'open', library: { 'modules/Shapes/module.jai': 'A :: 1;' } }],
      },
    ]);
  } finally {
    globalThis.fetch = realFetch;
  }
});
