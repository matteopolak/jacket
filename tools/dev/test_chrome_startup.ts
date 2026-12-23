import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { EventEmitter, once } from 'node:events';
import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { PassThrough } from 'node:stream';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { stopChrome, waitForDevToolsPort } from './chrome_startup.ts';
import type { DevToolsChild } from './chrome_startup.ts';

function child(): DevToolsChild & { stderr: PassThrough } {
  return Object.assign(new EventEmitter(), {
    exitCode: null,
    signalCode: null,
    stderr: new PassThrough(),
  });
}

test('waits through empty and partial port records before using the complete port', async () => {
  const browser = child();
  const records = ['', '12', '12345\n/devtools/browser/test'];
  let reads = 0;
  const port = await waitForDevToolsPort(browser, '/test-profile', {
    readRecord: async () => records[reads++],
  });
  assert.equal(port, 12345);
  assert.equal(reads, 3);
  assert.equal(browser.listenerCount('error'), 0);
  assert.equal(browser.stderr.listenerCount('data'), 0);
});

test('missing file is pending but another read failure is reported immediately', async () => {
  const browser = child();
  let reads = 0;
  assert.equal(
    await waitForDevToolsPort(browser, '/test-profile', {
      readRecord: async () => {
        if (reads++ === 0) throw Object.assign(new Error('not written'), { code: 'ENOENT' });
        return '54321\n/devtools/browser/test';
      },
    }),
    54321,
  );
  await assert.rejects(
    waitForDevToolsPort(child(), '/denied-profile', {
      readRecord: async () => {
        throw Object.assign(new Error('permission denied'), { code: 'EACCES' });
      },
    }),
    /EACCES.*permission denied/,
  );
});

test('deadline reports the last invalid record, elapsed time, process and stderr', async () => {
  const browser = child();
  await assert.rejects(
    waitForDevToolsPort(browser, '/test-profile', {
      timeoutMs: 20,
      readRecord: async () => {
        browser.stderr.write('DevTools policy diagnostic\n');
        return '65536\n/devtools/browser/test';
      },
    }),
    (error: Error) => {
      assert.match(error.message, /after \d+ms/);
      assert.match(error.message, /last record: "65536\\n\/devtools\/browser\/test"/);
      assert.match(error.message, /exit=null, signal=null/);
      assert.match(error.message, /DevTools policy diagnostic/);
      return true;
    },
  );
});

test('spawn failure includes its cause and captured stderr', async () => {
  const browser = child();
  await assert.rejects(
    waitForDevToolsPort(browser, '/test-profile', {
      readRecord: async () => {
        browser.stderr.write('launcher diagnostic');
        browser.emit('error', Object.assign(new Error('missing executable'), { code: 'ENOENT' }));
        throw Object.assign(new Error('not written'), { code: 'ENOENT' });
      },
    }),
    /missing executable[\s\S]*launcher diagnostic/,
  );
});

test('exit during the read cannot publish a port from a dead browser', async () => {
  const browser = child();
  await assert.rejects(
    waitForDevToolsPort(browser, '/test-profile', {
      readRecord: async () => {
        browser.stderr.write('browser crash');
        browser.exitCode = 7;
        return '12345\n/devtools/browser/test';
      },
    }),
    /exit=7, signal=null[\s\S]*browser crash/,
  );
});

test('signal termination is diagnosed and helper listeners are released', async () => {
  const browser = child();
  await assert.rejects(
    waitForDevToolsPort(browser, '/test-profile', {
      readRecord: async () => {
        browser.signalCode = 'SIGTERM';
        return '';
      },
    }),
    /signal=SIGTERM/,
  );
  assert.equal(browser.listenerCount('error'), 0);
  assert.equal(browser.stderr.listenerCount('data'), 0);
});

test('a stalled record read cannot extend the startup deadline', { timeout: 1000 }, async () => {
  await assert.rejects(
    waitForDevToolsPort(child(), '/test-profile', {
      timeoutMs: 20,
      readRecord: () => new Promise(() => {}),
    }),
    /after \d+ms[\s\S]*last record: \(not read\)/,
  );
});

test(
  'stopping Chrome waits for the helper processes that outlive the browser process',
  { skip: process.platform === 'win32' },
  async () => {
    const directory = await mkdtemp(path.join(tmpdir(), 'jacket-stop-'));
    const ready = path.join(directory, 'ready');
    const done = path.join(directory, 'done');
    // A parent that dies at once on SIGTERM, and a helper that still writes afterwards.
    const script = `(trap 'sleep 0.3; : > "$2"; exit 0' TERM; : > "$1"; while :; do sleep 0.05; done) & wait`;
    const parent = spawn('sh', ['-c', script, 'sh', ready, done], {
      detached: true,
      stdio: 'ignore',
    });
    while (!existsSync(ready)) await delay(10);
    await stopChrome(parent);
    assert.ok(existsSync(done), 'the helper had not finished');
    await rm(directory, { recursive: true });
  },
);

test(
  'a helper that ignores SIGTERM fails the stop, which names it and leaves no process',
  { skip: process.platform === 'win32' },
  async () => {
    const directory = await mkdtemp(path.join(tmpdir(), 'jacket-stop-'));
    const ready = path.join(directory, 'ready');
    const script = `(trap '' TERM; : > "$1"; exec sleep 30) & wait`;
    const parent = spawn('sh', ['-c', script, 'sh', ready], { detached: true, stdio: 'ignore' });
    while (!existsSync(ready)) await delay(10);
    await assert.rejects(stopChrome(parent, { timeoutMs: 200 }), /still running.*sleep/s);
    // Killed, and gone once whatever adopted it has reaped it.
    const group = -(parent.pid as number);
    const deadline = performance.now() + 5000;
    while (performance.now() < deadline) {
      try {
        process.kill(group, 0);
      } catch (error) {
        // macOS answers EPERM until the killed processes are reaped.
        if ((error as NodeJS.ErrnoException).code !== 'EPERM') break;
      }
      await delay(20);
    }
    assert.throws(() => process.kill(group, 0), { code: 'ESRCH' });
    await rm(directory, { recursive: true });
  },
);

test(
  'interrupting a check stops its detached Chrome, which the terminal does not reach',
  { skip: process.platform === 'win32' },
  async () => {
    const helper = new URL('./chrome_startup.ts', import.meta.url).href;
    const check = `
      import { launchChrome } from ${JSON.stringify(helper)};
      const child = launchChrome('sh', ['-c', 'sleep 30 & wait']);
      console.log(child.pid);
    `;
    const script = spawn(process.execPath, ['--input-type=module', '-e', check], {
      stdio: ['ignore', 'pipe', 'inherit'],
    });
    const [line] = await once(script.stdout, 'data', { signal: AbortSignal.timeout(10_000) });
    const group = -Number(String(line));
    const ended = once(script, 'exit');
    script.kill('SIGINT');
    const [, signal] = await ended;
    assert.equal(signal, 'SIGINT');
    const deadline = performance.now() + 5000;
    while (performance.now() < deadline) {
      try {
        process.kill(group, 0);
      } catch (error) {
        // macOS answers EPERM until the killed processes are reaped.
        if ((error as NodeJS.ErrnoException).code !== 'EPERM') break;
      }
      await delay(20);
    }
    assert.throws(() => process.kill(group, 0), { code: 'ESRCH' });
  },
);

test(
  'a Chrome that does not stop leaves the error of the try block in place',
  { skip: process.platform === 'win32' },
  () => {
    const module = new URL('./chrome_startup.ts', import.meta.url).href;
    const script = `
      import { spawn } from 'node:child_process';
      import { once } from 'node:events';
      import { closeChrome } from ${JSON.stringify(module)};
      const stubborn = "trap '' TERM; echo ready; exec sleep 30";
      const stdio = ['ignore', 'pipe', 'ignore'];
      const child = spawn('sh', ['-c', stubborn], { detached: true, stdio });
      await once(child.stdout, 'data');
      try {
        throw new Error('the first failure');
      } finally {
        await closeChrome(child, { timeoutMs: 200 });
        console.log('cleaned up');
      }`;
    const run = spawnSync(process.execPath, ['--input-type=module', '-e', script], {
      encoding: 'utf8',
    });
    assert.equal(run.status, 1);
    assert.match(run.stdout, /cleaned up/);
    assert.match(run.stderr, /still running/);
    assert.match(run.stderr, /the first failure/);
  },
);
