// Shared readiness observation for the documentation checks; each caller owns its child/profile.
import { spawn, spawnSync } from 'node:child_process';
import type { ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import type { EventEmitter } from 'node:events';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import type { Readable } from 'node:stream';
import { setTimeout as delay } from 'node:timers/promises';

/** The parts of a spawned Chrome this module observes (a `ChildProcess` with a piped stderr). */
export interface DevToolsChild extends EventEmitter {
  exitCode: number | null;
  signalCode: NodeJS.Signals | null;
  stderr: Readable;
}

/** Wait for Chrome's complete port line, preserving the 10s startup deadline and diagnostics.
 *
 *   const port = await waitForDevToolsPort(child, profile);
 *
 * readRecord is injectable so tests can expose partial writes without timing-dependent sleeps.
 * Callers must stop/reap the child and remove its profile in their existing finally block.
 */
export async function waitForDevToolsPort(
  child: DevToolsChild,
  profile: string,
  {
    timeoutMs = 10_000,
    readRecord = (signal: AbortSignal) =>
      readFile(path.join(profile, 'DevToolsActivePort'), { encoding: 'utf8', signal }),
  }: { timeoutMs?: number; readRecord?: (signal: AbortSignal) => Promise<string> } = {},
): Promise<number> {
  const started = performance.now();
  let launchError: Error | undefined,
    stderr = '',
    lastRecord: string | undefined;
  const onError = (error: Error) => {
    launchError = error;
  };
  const onStderr = (data: Buffer | string) => {
    stderr = (stderr + data).slice(-8000);
  };
  child.on('error', onError);
  child.stderr.on('data', onStderr);
  const fail = (reason: string) =>
    new Error(
      `${reason} after ${Math.round(performance.now() - started)}ms: ` +
        `profile=${profile}, exit=${child.exitCode}, signal=${child.signalCode}; ` +
        `last record: ${lastRecord === undefined ? '(not read)' : JSON.stringify(lastRecord)}\n${stderr}`,
    );
  const controller = new AbortController();
  let timeoutError: Error | undefined, timer: NodeJS.Timeout | undefined;
  const deadline = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      timeoutError = fail('Chrome did not publish a valid DevTools port');
      reject(timeoutError);
      controller.abort();
    }, timeoutMs);
  });
  const checkChild = () => {
    if (launchError) throw fail(`Chrome launch failed: ${launchError}`);
    if (child.exitCode !== null || child.signalCode !== null)
      throw fail('Chrome exited before readiness');
  };
  try {
    while (true) {
      checkChild();
      try {
        lastRecord = (await Promise.race([readRecord(controller.signal), deadline])).slice(0, 1024);
      } catch (error) {
        if (timeoutError) throw timeoutError;
        const failure = error as NodeJS.ErrnoException;
        if (failure.code !== 'ENOENT')
          throw fail(`Cannot read DevToolsActivePort: ${failure.code}: ${failure.message}`);
      }
      // readFile yields: a child that died during that read cannot publish a usable port.
      checkChild();
      const remaining = timeoutMs - (performance.now() - started);
      if (remaining <= 0) throw fail('Chrome did not publish a valid DevTools port');
      // File creation is not readiness. The numeric line itself may still be being written.
      const line = /^(\d+)\r?\n/.exec(lastRecord ?? '');
      const port = line ? Number(line[1]) : 0;
      if (port >= 1 && port <= 65535) return port;
      await delay(Math.min(50, remaining));
    }
  } finally {
    clearTimeout(timer);
    controller.abort();
    child.off('error', onError);
    child.stderr.off('data', onStderr);
  }
}

/** Start Chrome in a process group of its own, which is what `stopChrome` waits for.
 *
 *   const child = launchChrome(chrome, ['--headless=new', `--user-data-dir=${profile}`]);
 *
 * A terminal's Ctrl-C does not reach that group, so an interrupt of the caller is passed on to it.
 */
export function launchChrome(chrome: string, args: string[]) {
  const grouped = process.platform !== 'win32';
  const child = spawn(chrome, args, { detached: grouped, stdio: ['ignore', 'ignore', 'pipe'] });
  if (grouped && child.pid !== undefined) {
    const group = -child.pid;
    const interrupted = (signal: NodeJS.Signals) => {
      try {
        process.kill(group, 'SIGKILL');
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'ESRCH') throw error;
      }
      // The listener is gone, so this ends the caller as the signal would have.
      process.kill(process.pid, signal);
    };
    process.once('SIGINT', interrupted);
    process.once('SIGTERM', interrupted);
    child.once('exit', () => {
      process.off('SIGINT', interrupted);
      process.off('SIGTERM', interrupted);
    });
  }
  return child;
}

/** Stop a Chrome that `launchChrome` started and wait until none of its processes is left.
 *
 *   await stopChrome(child);
 *   await rm(profile, { recursive: true, force: true });
 *
 * The browser process exits before helpers it started have finished writing the profile, so removing
 * the profile at its exit can fail with ENOTEMPTY. A process still there after `timeoutMs` is named in
 * the error that fails the caller, and is then killed so that it does not outlive the run. Windows has
 * no process groups: only the browser process is waited for there.
 */
export async function stopChrome(
  child: ChildProcess,
  { timeoutMs = 10_000 }: { timeoutMs?: number } = {},
): Promise<void> {
  const running = child.exitCode === null && child.signalCode === null;
  const exited = running ? once(child, 'exit') : Promise.resolve();
  if (process.platform === 'win32' || child.pid === undefined) {
    child.kill();
    const late = delay(timeoutMs, 'late', { ref: false });
    if ((await Promise.race([exited, late])) === 'late')
      throw new Error(`Chrome is still running ${timeoutMs}ms after it was told to stop`);
    return;
  }
  const group = child.pid;
  /** Whether a process of the group is left, after `signal` reached it. */
  const signalled = (signal: NodeJS.Signals | 0) => {
    try {
      return process.kill(-group, signal);
    } catch (error) {
      const { code } = error as NodeJS.ErrnoException;
      if (code === 'ESRCH') return false;
      // macOS answers this for a group of which only unreaped processes are left.
      if (code === 'EPERM') return true;
      throw error;
    }
  };
  const deadline = performance.now() + timeoutMs;
  signalled('SIGTERM');
  while (signalled(0)) {
    if (performance.now() >= deadline) {
      const left = processesOfGroup(group);
      signalled('SIGKILL');
      throw new Error(`Chrome processes still running ${timeoutMs}ms after SIGTERM:\n${left}`);
    }
    await delay(20);
  }
  await exited;
}

/** `stopChrome` for a `finally` block.
 *
 *   } finally {
 *     await closeChrome(child);
 *     await rm(profile, { recursive: true, force: true });
 *   }
 *
 * A Chrome that does not stop fails the script through `process.exitCode`. It is printed, not thrown:
 * thrown, it would replace the error that ended the `try` block and skip the rest of the clean-up.
 */
export async function closeChrome(
  child: ChildProcess,
  options?: { timeoutMs?: number },
): Promise<void> {
  try {
    await stopChrome(child, options);
  } catch (error) {
    console.error(error);
    process.exitCode = 1;
  }
}

/** The id and name of each process of a group, one a line. */
function processesOfGroup(group: number): string {
  const listed = spawnSync('ps', ['-A', '-o', 'pid=,pgid=,comm='], { encoding: 'utf8' });
  if (listed.status !== 0) return `(ps failed: ${listed.error?.message ?? listed.stderr})`;
  return listed.stdout
    .split('\n')
    .map((line) => /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(line))
    .filter((match) => match !== null && Number(match[2]) === group)
    .map((match) => `  ${match?.[1]} ${match?.[3]}`)
    .join('\n');
}
