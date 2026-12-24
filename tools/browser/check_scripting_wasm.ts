#!/usr/bin/env node
// Execute the actual wasm module; a native-only test cannot satisfy this gate.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createEngine } from '../../crates/jai-wasm/js/engine.mjs';
import { checkScriptingIo } from './scripting_io_wasm.ts';
import { checkSourceExamples } from './examples_wasm.ts';
import type { Engine, PlayFiles } from './play_types.ts';
const path = process.argv[2];
if (!path) throw new Error('usage: node tools/browser/check_scripting_wasm.ts <jai_wasm.wasm>');
const engine: Engine = await createEngine(await readFile(path));
const fixtures: [string, PlayFiles, number, string?][] = [
  ['integer entry', { 'main.jai': '#import "Basic"; main :: () { exit(42); }' }, 42],
  ['negative result', { 'main.jai': '#import "Basic"; main :: () { exit(-7); }' }, -7],
  [
    'runtime phase and compile-time source run',
    {
      'main.jai':
        '#import "Basic"; seed :: #run answer(); answer :: () -> int { if #compile_time return 40; return 900; } main :: () { if #compile_time exit(700); exit(cast(s32) seed + 2); }',
    },
    42,
  ],
  [
    'wasm target',
    { 'main.jai': '#import "Basic"; main :: () { if OS == .WASM exit(42); exit(1); }' },
    42,
  ],
  [
    'source bundle',
    {
      'main.jai': '#import "Basic"; #load "helper.jai"; main :: () { exit(answer); }',
      'helper.jai': 'answer :: 42;',
    },
    42,
  ],
  [
    'nested source import',
    {
      'main.jai': '#import "Basic"; #load "lib/one.jai"; main :: () { exit(answer); }',
      'lib/one.jai': '#load "../two.jai"; answer :: result;',
      'two.jai': 'result :: 42;',
    },
    42,
  ],
  [
    'isolated globals',
    {
      'main.jai':
        '#import "Basic"; counter: int = 41; main :: () { counter += 1; exit(cast(s32) counter); }',
    },
    42,
  ],
  ['void entry', { 'main.jai': 'main :: () {}' }, 0],
  [
    "the page's wall clock",
    {
      'main.jai':
        '#import "Basic"; main :: () { print("%\\n", to_calendar(current_time_consensus(), .UTC).year); }',
    },
    0,
    `${new Date().getUTCFullYear()}\n`,
  ],
  [
    'standard library output',
    { 'main.jai': '#import "Basic"; main :: () { print("hi %\\n", 42); }' },
    0,
    'hi 42\n',
  ],
];
for (const [name, files, expected, stdout] of fixtures) {
  for (const label of [name, `${name}, repeat run`]) {
    const result = engine.play(files, 'main.jai');
    assert.deepEqual(result.diagnostics, [], label);
    assert.equal(result.exitCode, expected, label);
    if (stdout !== undefined) assert.equal(result.stdout, stdout, label);
  }
}
const missing = engine.play({ 'main.jai': 'main :: () { x := missing; }' }, 'main.jai');
assert.equal(missing.exitCode, null);
assert(
  missing.diagnostics.some((item) => /missing/.test(item.message)),
  'Unknown names are reported as diagnostics',
);
// Recursion ends where the interpreter's own limits are, in `main` and at compile time, and the
// engine goes on: the JavaScript stack, which is much smaller, is no limit.
const deep = 'deep :: (n: int) -> int { return ifx n then 1 + deep(n - 1) else 0; }';
const recursion = (body: string) =>
  engine.play({ 'main.jai': `#import "Basic"; ${deep} ${body}` }, 'main.jai');
const returned = recursion('N :: #run deep(3000); main :: () { print("% %\\n", N, deep(3000)); }');
assert.deepEqual(returned.diagnostics, []);
assert.equal(returned.stdout, '3000 3000\n');
for (const body of [
  'main :: () { print("%\\n", deep(1_000_000)); }',
  'N :: #run deep(1_000_000); main :: () { print("%\\n", N); }',
]) {
  const { diagnostics } = recursion(body);
  assert(
    diagnostics.some((item) => /stack overflow/.test(item.message)),
    JSON.stringify(diagnostics),
  );
}
assert.equal(recursion('main :: () { print("%\\n", deep(3000)); }').stdout, '3000\n');
// The bundled example workspaces (examples/<name>) run within the playground's budget.
const examples = await checkSourceExamples(engine);
console.log(
  `PASS: real WebAssembly compiler (${fixtures.length} fixtures, repeated runs and diagnostics; examples: ${examples.join(', ')})`,
);

// Keep supported C bridge I/O checks independently runnable from graphical examples.
await checkScriptingIo(engine, async (options) => createEngine(await readFile(path), options));

// The language server in the same module: metaprogram expansions, inlay hints, format strings.
const lsp = engine.lsp?.bind(engine);
assert(lsp, 'the module exports the language server');
let nextId = 0;
const request = <T>(method: string, params: unknown): T => {
  const id = ++nextId;
  const reply = lsp({ jsonrpc: '2.0', id, method, params }).find((message) => message.id === id);
  assert(reply && !reply.error, `${method}: ${JSON.stringify(reply)}`);
  return reply.result as T;
};
const legend = request<{
  capabilities: {
    semanticTokensProvider: { legend: { tokenTypes: string[]; tokenModifiers: string[] } };
  };
}>('initialize', {
  capabilities: { textDocument: { hover: { contentFormat: ['markdown', 'plaintext'] } } },
}).capabilities.semanticTokensProvider.legend;
assert(legend.tokenTypes.includes('formatSpecifier') && legend.tokenModifiers.includes('macro'));
const uri = 'file:///jai-script/main.jai';
const source = [
  '#import "Basic";',
  'LIMIT :: #run 6 * 7;',
  'main :: () {',
  '    count := 3;',
  '    #insert "twice := count * 2;";',
  '    print("% and %\\n", count, twice);',
  '}',
  '',
].join('\n');
lsp({
  jsonrpc: '2.0',
  method: 'textDocument/didOpen',
  params: { textDocument: { uri, languageId: 'jai', version: 1, text: source } },
});
// Too few arguments is the compiler's warning.
const published = lsp({
  jsonrpc: '2.0',
  method: 'textDocument/didOpen',
  params: {
    textDocument: {
      uri: 'file:///jai-script/bad.jai',
      languageId: 'jai',
      version: 1,
      text: '#import "Basic";\nmain :: () { print("% %\\n", 1); }\n',
    },
  },
});
assert(
  published.some((m) =>
    m.params?.diagnostics?.some((d) => d.message.includes('incorrect number of arguments')),
  ),
  'format argument mismatch is diagnosed',
);
const textDocument = { uri };
const hints = request<{ label: string; kind: number }[]>('textDocument/inlayHint', {
  textDocument,
  range: { start: { line: 0, character: 0 }, end: { line: 7, character: 0 } },
});
assert(
  hints.some((h) => h.label === ': s64' && h.kind === 1),
  JSON.stringify(hints),
);
const expansion = request<{ uri: string; text: string }>('jai/expansion', {
  textDocument,
  position: { line: 4, character: 6 },
});
assert(
  expansion.uri.startsWith('jai-expansion:') && expansion.text.includes('twice := count * 2;'),
  JSON.stringify(expansion),
);
assert.equal(request<string>('jai/source', { uri: expansion.uri }), expansion.text);
const actions = request<
  {
    title: string;
    edit: {
      changes: Record<
        string,
        { newText: string; range: { start: { character: number }; end: { character: number } } }[]
      >;
    };
  }[]
>('textDocument/codeAction', {
  textDocument,
  range: { start: { line: 4, character: 6 }, end: { line: 4, character: 6 } },
  context: { diagnostics: [] },
});
// The edits replace only the text that changes: applied to line 4, they leave the inserted text.
const inline = actions.find((a) => a.title === 'Inline #insert');
let inlined = source.split('\n')[4];
for (const e of (inline?.edit.changes[uri] ?? []).toSorted(
  (a, b) => b.range.start.character - a.range.start.character,
)) {
  inlined =
    inlined.slice(0, e.range.start.character) + e.newText + inlined.slice(e.range.end.character);
}
assert.equal(inlined, '    twice := count * 2;', JSON.stringify(actions));
const hover = request<{ contents: { kind: string; value: string } }>('textDocument/hover', {
  textDocument,
  position: { line: 5, character: 12 },
});
assert(
  hover.contents.kind === 'markdown' &&
    hover.contents.value.includes('`count: s64`') &&
    hover.contents.value.includes('`twice: s64`'),
  JSON.stringify(hover),
);
const runHover = request<{ contents: { value: string } }>('textDocument/hover', {
  textDocument,
  position: { line: 1, character: 10 },
});
assert(runHover.contents.value.startsWith('```jai\n#run = 42: s64\n```'), JSON.stringify(runHover));
const tokens = request<{ data: number[] }>('textDocument/semanticTokens/full', {
  textDocument,
}).data;
const kinds = new Set();
for (let i = 3; i < tokens.length; i += 5) kinds.add(legend.tokenTypes[tokens[i]]);
assert(kinds.has('formatSpecifier'), [...kinds].join(','));
const stdlibBasic = 'file:///stdlib/Basic/module.jai';
assert.deepEqual(
  request<{ uri: string }[]>('textDocument/definition', {
    textDocument,
    position: { line: 0, character: 10 },
  }).map((l) => l.uri),
  [stdlibBasic],
);
assert(
  request<{ target: string }[]>('textDocument/documentLink', { textDocument }).some(
    (l) => l.target === stdlibBasic,
  ),
  '#import strings are links',
);
assert(
  typeof request<unknown>('jai/source', { uri: stdlibBasic }) === 'string',
  'bundled stdlib files are readable',
);
console.log(
  'PASS: real WebAssembly language server (expansions, inlay hints, code actions, format strings, import links)',
);

// The interpreter's calls use the JavaScript stack: recursion deeper than it allows either is
// reported by the compiler or leaves the instance unusable, which the error has to say.
const deep = await createEngine(await readFile(path));
try {
  const result = deep.play(
    {
      'main.jai':
        'deep :: (n: int) -> int { if n == 0 return 0; return deep(n - 1) + 1; } main :: () { deep(100000); }',
    },
    'main.jai',
  );
  assert.match(result.diagnostics[0]?.message ?? '', /stack overflow/);
} catch (error) {
  assert.equal((error as { compilerCrashed?: boolean }).compilerCrashed, true, String(error));
}
