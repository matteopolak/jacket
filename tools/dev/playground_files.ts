#!/usr/bin/env node
// Drives the playground's file explorer in headless Chrome: new file and folder, nested paths,
// rename of a file and of a folder, delete (with and without the confirmation), the name checks,
// the context menu and keyboard, and the saved workspace after a reload.
//
//   node tools/dev/playground_files.ts http://127.0.0.1:8000/
//
// Serve a site made by `jacket doc` like GitHub Pages (tools/dev/doc_serve.py). The page needs no
// compiler bundle: everything here happens in the file list. No npm install: Node's built-in
// WebSocket speaks the Chrome DevTools Protocol (CHROME_PATH overrides discovery).
import assert from 'node:assert/strict';
import { waitForDevToolsPort } from './chrome_startup.ts';
import { Connection } from './cdp.ts';
import { spawn, spawnSync } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const row = (p: string) => `#pg-files [data-path="${p}"]`;
const settle = () => delay(80);
const base = new URL(process.argv[2] || 'http://127.0.0.1:8000/');
const chrome =
  process.env.CHROME_PATH ||
  (process.platform === 'darwin'
    ? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
    : ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser'].find(
        (p) => spawnSync('which', [p]).status === 0,
      ));
assert(chrome, 'Install Chrome or set CHROME_PATH');
const profile = await mkdtemp(path.join(tmpdir(), 'jacket-files-'));
const child = spawn(
  chrome,
  [
    '--headless=new',
    '--no-sandbox',
    '--disable-gpu',
    '--no-first-run',
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    'about:blank',
  ],
  { stdio: ['ignore', 'ignore', 'pipe'] },
);
let devtools: Connection | undefined;
let failed = false;
try {
  const port = await waitForDevToolsPort(child, profile);
  const targets: { type: string; webSocketDebuggerUrl: string }[] = await (
    await fetch(`http://127.0.0.1:${port}/json/list`)
  ).json();
  const target = targets.find((t) => t.type === 'page');
  assert(target, 'Chrome opened no page target');
  const connection = await new Connection(target.webSocketDebuggerUrl).open();
  devtools = connection;
  const cdp = <T = unknown>(method: string, params?: Record<string, unknown>) =>
    connection.cdp<T>(method, params);
  const evaluate = <T = unknown>(expression: string) => connection.evaluate<T>(expression);
  const errors: string[] = [];
  connection.listeners.push((message) => {
    if (message.method === 'Runtime.exceptionThrown')
      errors.push(JSON.stringify(message.params?.exceptionDetails?.exception?.description));
  });
  await cdp('Page.enable');
  await cdp('Runtime.enable');
  await cdp('Emulation.setDeviceMetricsOverride', {
    width: 1280,
    height: 900,
    deviceScaleFactor: 1,
    mobile: false,
  });
  const url = new URL('playground', base).href;

  async function load() {
    await delay(450);
    await cdp('Page.navigate', { url });
    for (let i = 0; i < 100; i++) {
      if (await evaluate(`!!document.querySelector('#pg-files .pg-row')`)) return;
      await delay(50);
    }
    throw new Error('the playground did not draw its file list');
  }

  /** The visible rows as `depth:name`, folders marked with a trailing slash. */
  const tree = () =>
    evaluate<string[]>(
      `[...document.querySelectorAll('#pg-files [data-path]')].map(
        (b) => b.getAttribute('aria-level') + ':' + b.dataset.path + (b.dataset.dir !== undefined ? '/' : ''))`,
    );
  const names = () =>
    evaluate<string[]>(
      `[...document.querySelectorAll('#pg-files [data-path]')].map((b) => b.dataset.path)`,
    );
  const tabs = () =>
    evaluate<string[]>(
      `[...document.querySelectorAll('.pg-edit .pg-tabs [data-file]')].map((b) => b.dataset.file)`,
    );
  const active = () =>
    evaluate<string>(`document.querySelector('#pg-files [aria-current]')?.dataset.file ?? ''`);
  const editor = () => evaluate<string>(`document.querySelector('#pg-code').value`);
  // The page saves 300 ms after a change.
  const saved = async () => {
    await delay(450);
    return evaluate<{ files: Record<string, string>; folders?: string[]; active: string }>(
      `JSON.parse(localStorage.getItem('jacket-playground')).work`,
    );
  };
  const click = (selector: string) =>
    evaluate(
      `(() => { const e = document.querySelector(${JSON.stringify(selector)}); e.focus(); e.click(); })()`,
    );
  const key = async (k: string, extra: Record<string, unknown> = {}) => {
    const code = k.length === 1 ? 'Key' + k.toUpperCase() : k;
    await cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code, ...extra });
    await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code, ...extra });
  };
  const type = async (text: string) => {
    await cdp('Input.insertText', { text });
  };
  const field = async () =>
    (await evaluate<string>(`document.activeElement?.className ?? ''`)).startsWith('pg-name')
      ? 'pg-name'
      : '';
  const errorText = () =>
    evaluate<string>(
      `document.querySelector('#pg-files .pg-name-error:not([hidden])')?.textContent ?? ''`,
    );
  async function rightClick(selector: string | null) {
    const at = await evaluate<{ x: number; y: number }>(
      selector
        ? `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.left + 20, y: r.top + r.height / 2 }; })()`
        : `(() => { const r = document.querySelector('#pg-files').getBoundingClientRect(); return { x: r.left + 20, y: r.bottom - 6 }; })()`,
    );
    await cdp('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x: at.x,
      y: at.y,
      button: 'right',
      clickCount: 1,
      buttons: 2,
    });
    await cdp('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x: at.x,
      y: at.y,
      button: 'right',
      clickCount: 1,
    });
    await settle();
  }
  const menuItems = () =>
    evaluate<string[]>(
      `[...document.querySelectorAll('.pg-ctx [role=menuitem]')].map((b) => b.textContent)`,
    );
  const choose = async (name: string) => {
    await click(`.pg-ctx [data-item="${name}"]`);
    await settle();
  };
  async function newFile(name: string) {
    await click('[data-files="new-file"]');
    await settle();
    assert.equal(await field(), 'pg-name', 'the name field takes focus');
    await type(name);
    await key('Enter');
    await settle();
  }

  const steps: [string, () => Promise<void>][] = [
    [
      'the toolbar has labelled New File, New Folder and Collapse All buttons',
      async () => {
        const labels = await evaluate<string[]>(
          `[...document.querySelectorAll('.pg-head-tools button')].map((b) => b.title + '|' + b.getAttribute('aria-label'))`,
        );
        assert.deepEqual(labels, [
          'New File|New File',
          'New Folder|New Folder',
          'Collapse All|Collapse All',
        ]);
      },
    ],
    [
      'a new file opens in the editor and is saved',
      async () => {
        await newFile('util.jai');
        assert.deepEqual(
          await names(),
          ['util.jai', 'main.jai'].toSorted((a, b) => a.localeCompare(b)),
        );
        assert.equal(await active(), 'util.jai');
        assert.equal(await editor(), '');
        assert.deepEqual((await tabs()).toSorted(), ['main.jai', 'util.jai']);
        assert.deepEqual(Object.keys((await saved()).files).toSorted(), ['main.jai', 'util.jai']);
      },
    ],
    [
      'a nested path makes its folders, shown as a tree',
      async () => {
        await newFile('src/deep/part.jai');
        assert.deepEqual(await tree(), [
          '1:src/',
          '2:src/deep/',
          '3:src/deep/part.jai',
          '1:main.jai',
          '1:util.jai',
        ]);
        assert.equal(await active(), 'src/deep/part.jai');
        assert.equal(
          await evaluate<string>(`document.activeElement?.tagName ?? ''`),
          'TEXTAREA',
          'a new file takes the keyboard focus to the editor',
        );
      },
    ],
    [
      'a folder collapses and opens again, and a reload keeps it collapsed',
      async () => {
        await click(row('src'));
        assert.deepEqual(await names(), ['src', 'main.jai', 'util.jai']);
        await load();
        assert.deepEqual(
          await names(),
          ['src', 'main.jai', 'util.jai'],
          'collapse state is kept in the session',
        );
        await click(row('src'));
        assert.deepEqual(await names(), [
          'src',
          'src/deep',
          'src/deep/part.jai',
          'main.jai',
          'util.jai',
        ]);
      },
    ],
    [
      'a new folder is empty, shown, saved with the workspace, and dropped once a file lands in it',
      async () => {
        await click(row('src'));
        await click('[data-files="new-folder"]');
        await settle();
        await type('lib');
        await key('Enter');
        await settle();
        assert.ok((await names()).includes('src/lib'), 'created inside the selected folder');
        assert.deepEqual((await saved()).folders, ['src/lib']);
        await load();
        assert.ok((await names()).includes('src/lib'), 'an empty folder survives a reload');
        assert.equal(await active(), 'src/deep/part.jai', 'so does the open file');
        await click(row('src/lib'));
        await newFile('a.jai');
        assert.ok(
          (await names()).includes('src/lib/a.jai'),
          'a file made while a folder is selected goes inside it',
        );
        assert.deepEqual((await saved()).folders ?? [], []);
      },
    ],
    [
      'names are checked inline, under the field',
      async () => {
        await click(row('main.jai'));
        await click('[data-files="new-file"]');
        await settle();
        await type('main.jai');
        assert.match(await errorText(), /already exists/);
        await key('Enter');
        assert.equal(await field(), 'pg-name', 'Enter on a bad name keeps the field');
        assert.match(await errorText(), /already exists/);
        for (const [text, problem] of [
          ['../x.jai', /"\.\."/],
          ['/x.jai', /slash/],
          ['a//b.jai', /empty part/],
          ['main.jai/x', /is a file/],
        ] as const) {
          await evaluate(`document.activeElement.select()`);
          await type(text);
          assert.match(await errorText(), problem, text);
        }
        await evaluate(`document.activeElement.select()`);
        await evaluate(`document.execCommand('delete')`);
        assert.match(await errorText(), /must be provided/);
        await key('Escape');
        await settle();
        assert.equal(
          await evaluate(`!!document.querySelector('#pg-files input')`),
          false,
          'Escape cancels',
        );
        assert.equal((await tree()).length, 8 - 1 + 0, 'nothing was added');
      },
    ],
    [
      'a blank field cancels when it loses focus',
      async () => {
        const before = await names();
        await click('[data-files="new-file"]');
        await settle();
        await evaluate(`document.activeElement.blur()`);
        await settle();
        assert.deepEqual(await names(), before);
      },
    ],
    [
      'rename a file inline, from the context menu',
      async () => {
        await rightClick(row('util.jai'));
        assert.deepEqual(await menuItems(), ['New File', 'New Folder', 'Rename', 'Delete']);
        await choose('Rename');
        assert.equal(await field(), 'pg-name');
        assert.equal(await evaluate(`document.activeElement.value`), 'util.jai');
        assert.equal(
          await evaluate(`document.activeElement.selectionEnd`),
          'util'.length,
          'the stem is selected',
        );
        await type('tools');
        await key('Enter');
        await settle();
        const found = await names();
        assert.ok(found.includes('tools.jai') && !found.includes('util.jai'));
        assert.ok(!(await tabs()).includes('util.jai'));
        assert.ok('tools.jai' in (await saved()).files);
      },
    ],
    [
      'rename a folder: every path under it follows',
      async () => {
        await click(row('src/deep/part.jai'));
        await key('F2', { windowsVirtualKeyCode: 113 });
        await settle();
        assert.equal(await field(), 'pg-name', 'F2 on a file renames it');
        await key('Escape');
        await settle();
        await click(row('src'));
        await key('F2', { windowsVirtualKeyCode: 113 });
        await settle();
        await evaluate(`document.activeElement.select()`);
        await type('code');
        await key('Enter');
        await settle();
        const files = Object.keys((await saved()).files);
        assert.ok(files.includes('code/deep/part.jai') && files.includes('code/lib/a.jai'));
        await click(row('code'));
        assert.ok(
          (await names()).includes('code/deep/part.jai'),
          'a renamed folder stays collapsed or open as it was',
        );
        assert.ok(!files.some((f) => f.startsWith('src/')));
        assert.equal(
          (await saved()).active,
          'code/deep/part.jai',
          'the open file keeps its text and follows the folder',
        );
      },
    ],
    [
      'renaming onto a name in use is refused',
      async () => {
        await click(row('tools.jai'));
        await key('F2', { windowsVirtualKeyCode: 113 });
        await settle();
        await evaluate(`document.activeElement.select()`);
        await type('main.jai');
        assert.match(await errorText(), /already exists/);
        await key('Escape');
        await settle();
        assert.ok((await names()).includes('tools.jai'));
      },
    ],
    [
      'the context menu on empty space and on a folder, and it closes on Escape and outside clicks',
      async () => {
        await rightClick(null);
        assert.deepEqual(await menuItems(), ['New File', 'New Folder']);
        assert.equal(
          await evaluate(`document.activeElement.textContent`),
          'New File',
          'the menu takes focus',
        );
        await key('ArrowDown');
        assert.equal(await evaluate(`document.activeElement.textContent`), 'New Folder');
        await key('Escape');
        assert.equal(await evaluate(`!!document.querySelector('.pg-ctx')`), false);
        await rightClick(row('code'));
        assert.deepEqual(await menuItems(), ['New File', 'New Folder', 'Rename', 'Delete']);
        await cdp('Input.dispatchMouseEvent', {
          type: 'mousePressed',
          x: 700,
          y: 400,
          button: 'left',
          clickCount: 1,
        });
        await cdp('Input.dispatchMouseEvent', {
          type: 'mouseReleased',
          x: 700,
          y: 400,
          button: 'left',
          clickCount: 1,
        });
        assert.equal(
          await evaluate(`!!document.querySelector('.pg-ctx')`),
          false,
          'an outside click closes it',
        );
      },
    ],
    [
      'New File from the menu of a folder goes inside that folder',
      async () => {
        await rightClick(row('code/deep'));
        await choose('New File');
        await type('more.jai');
        await key('Enter');
        await settle();
        assert.ok((await names()).includes('code/deep/more.jai'));
      },
    ],
    [
      'deleting a file with text asks first, and Cancel keeps it',
      async () => {
        await click(row('main.jai'));
        await key('Delete', { windowsVirtualKeyCode: 46 });
        await settle();
        assert.equal(await evaluate(`document.querySelector('.pg-modal-delete').open`), true);
        assert.match(
          await evaluate<string>(
            `document.querySelector('.pg-modal-delete [data-text]').textContent`,
          ),
          /"main.jai"/,
        );
        await click('.pg-modal-delete [value="cancel"]');
        await settle();
        assert.ok((await names()).includes('main.jai'));
      },
    ],
    [
      'deleting an empty file does not ask, and the editor moves to another file',
      async () => {
        assert.equal(await active(), 'main.jai');
        await click(row('code/deep/more.jai'));
        assert.equal(await active(), 'code/deep/more.jai');
        await rightClick(row('code/deep/more.jai'));
        await choose('Delete');
        assert.equal(await evaluate(`document.querySelector('.pg-modal-delete').open`), false);
        assert.ok(!(await names()).includes('code/deep/more.jai'));
        assert.notEqual(await active(), 'code/deep/more.jai');
        assert.ok(Object.keys((await saved()).files).length > 0);
      },
    ],
    [
      'deleting a folder removes its files after confirming',
      async () => {
        await click(row('code/lib/a.jai'));
        await evaluate(
          `(() => { const a = document.querySelector('#pg-code'); a.value = 'x :: 1;'; a.dispatchEvent(new Event('input', { bubbles: true })); })()`,
        );
        await rightClick(row('code'));
        await choose('Delete');
        assert.equal(await evaluate(`document.querySelector('.pg-modal-delete').open`), true);
        await click('.pg-modal-delete [value="ok"]');
        await settle();
        const files = Object.keys((await saved()).files);
        assert.ok(!files.some((f) => f.startsWith('code/')));
        assert.ok(!(await names()).some((n) => n.startsWith('code')));
      },
    ],
    [
      'the last file cannot be deleted',
      async () => {
        await click(row('tools.jai'));
        await key('Delete', { windowsVirtualKeyCode: 46 });
        await settle();
        await click('.pg-modal-delete [value="ok"]').catch(() => {});
        await settle();
        assert.deepEqual(await names(), ['main.jai']);
        await click(row('main.jai'));
        await key('Delete', { windowsVirtualKeyCode: 46 });
        await settle();
        assert.equal(await evaluate(`document.querySelector('.pg-modal-delete').open`), false);
        assert.deepEqual(await names(), ['main.jai']);
        assert.match(
          await evaluate<string>(`document.querySelector('.pg-toast').textContent`),
          /at least one file/,
        );
      },
    ],
    [
      'the explorer is drawn in light and dark',
      async () => {
        for (const scheme of ['light', 'dark']) {
          await cdp('Emulation.setEmulatedMedia', {
            features: [{ name: 'prefers-color-scheme', value: scheme }],
          });
          await evaluate(`document.documentElement.dataset.theme = ${JSON.stringify(scheme)}`);
          await rightClick(row('main.jai'));
          const colours = await evaluate<{ menu: string; page: string; tool: string }>(
            `({ menu: getComputedStyle(document.querySelector('.pg-ctx')).backgroundColor,
              page: getComputedStyle(document.body).backgroundColor,
              tool: getComputedStyle(document.querySelector('.pg-head-tools button')).color })`,
          );
          assert.notEqual(colours.menu, 'rgba(0, 0, 0, 0)');
          assert.notEqual(
            colours.tool,
            colours.menu,
            `${scheme}: the toolbar icons contrast with the menu`,
          );
          await key('Escape');
        }
      },
    ],
  ];

  await load();
  // Start from the hello program whatever an earlier run left in storage.
  await evaluate(`localStorage.clear(); sessionStorage.clear()`);
  await load();
  assert.deepEqual(await names(), ['main.jai']);
  let n = 0;
  for (const [name, run] of steps) {
    n++;
    try {
      await run();
      console.log(`ok ${n} - ${name}`);
    } catch (error) {
      failed = true;
      console.log(`not ok ${n} - ${name}\n${error instanceof Error ? error.message : error}`);
      break;
    }
  }
  if (errors.length) {
    failed = true;
    console.log('script errors:\n' + errors.join('\n'));
  }
} finally {
  devtools?.close();
  child.kill();
  await rm(profile, { recursive: true, force: true }).catch(() => {});
}
process.exit(failed ? 1 : 0);
