// Running a build before a debug session. Pure of VS Code.
import { spawn } from "node:child_process";

/** How much of a failed build's output is shown: the end, where the errors are. */
const KEPT = 64 * 1024;

/** Runs the build; the end of the compiler's output when it fails, otherwise undefined. */
export function runBuild(compiler: string, args: readonly string[], env: Record<string, string>, cwd: string): Promise<string | undefined> {
  return new Promise((resolve) => {
    const child = spawn(compiler, args, { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] });
    // A build prints as much as its compile-time code likes: only its exit status fails it.
    // The streams arrive in no order between them, so each keeps its own end.
    const ends = [child.stdout, child.stderr].map((stream) => {
      const end = { text: "" };
      stream.setEncoding("utf8").on("data", (chunk: string) => (end.text = (end.text + chunk).slice(-KEPT)));
      return end;
    });
    child.on("error", (error) => resolve(error.message));
    child.on("close", (code, signal) => {
      const output = ends.map((end) => end.text).join("").trim();
      resolve(code === 0 ? undefined : output || `the build ended with ${code === null ? String(signal) : `exit status ${String(code)}`}`);
    });
  });
}
