// The downloadable toolchain: which release archive fits this machine, verifying it, and the
// versioned folders it is installed into. Nothing here imports `vscode`, so the unit tests run
// it under plain node with a fake `fetch`.
import { createHash, randomBytes } from "node:crypto";
import { execFile } from "node:child_process";
import { existsSync, promises as fs, readFileSync } from "node:fs";
import * as path from "node:path";

export const REPOSITORY = "matteopolak/jacket";
export const RELEASES_URL = `https://github.com/${REPOSITORY}/releases`;
export const TOOLS = ["jaic", "jailsp", "jailint", "jaifmt", "jacket"] as const;
export type Tool = (typeof TOOLS)[number];

/**
 * The release archive per `${process.platform}-${process.arch}`. A platform without a row has no
 * prebuilt toolchain: add a row here when release.yml starts building it.
 */
export const RELEASE_ASSETS: Readonly<Record<string, string>> = {
  "darwin-arm64": "jacket-macos-arm64.tar.gz",
  "darwin-x64": "jacket-macos-x64.tar.gz",
  "linux-x64": "jacket-linux-x64.tar.gz",
  "linux-arm64": "jacket-linux-arm64.tar.gz",
  "win32-x64": "jacket-windows-x64.zip",
  "win32-arm64": "jacket-windows-arm64.zip",
};

/** The release archive for a platform, or `undefined` when no release is built for it. */
export function assetFor(platform: NodeJS.Platform, arch: string): string | undefined {
  return RELEASE_ASSETS[`${platform}-${arch}`];
}

/** Why there is no download for a platform, and what to do instead. */
export function unsupportedMessage(platform: NodeJS.Platform, arch: string): string {
  return (
    `There is no prebuilt Jacket toolchain for ${platformName(platform, arch)}. Build jaic, jailsp and jailint from source ` +
    `(https://github.com/${REPOSITORY}#install) and put them on PATH, or set jacket.server.path and jacket.compiler.path.`
  );
}

/** A human name for the platform, for messages. */
export function platformName(platform: NodeJS.Platform, arch: string): string {
  const os = { darwin: "macOS", linux: "Linux", win32: "Windows" }[platform as string] ?? platform;
  return `${os} ${arch}`;
}

/** The folder the archive unpacks to: `jacket-linux-x64.tar.gz` holds `jacket-linux-x64/`. */
export function archiveRoot(asset: string): string {
  return asset.replace(/\.(tar\.gz|zip)$/, "");
}

export function executableName(tool: Tool, platform: NodeJS.Platform): string {
  return platform === "win32" ? `${tool}.exe` : tool;
}

export function downloadUrl(version: string, asset: string): string {
  return `https://github.com/${REPOSITORY}/releases/download/v${version}/${asset}`;
}

/** The file naming a release's archives and their checksums (`tools/ci/toolchain_manifest.py`). */
export const MANIFEST_FILE = "toolchain-manifest.json";

export interface ToolchainManifest {
  version: string;
  sha256: Record<string, string>;
}

/** Parses `toolchain-manifest.json`; `undefined` unless it has the expected shape. */
export function parseManifest(text: string): ToolchainManifest | undefined {
  try {
    const value = JSON.parse(text) as Partial<ToolchainManifest>;
    if (typeof value?.version !== "string" || typeof value.sha256 !== "object" || value.sha256 === null) return undefined;
    const hashes: Record<string, string> = {};
    for (const [name, hash] of Object.entries(value.sha256)) {
      if (typeof hash === "string" && /^[0-9a-fA-F]{64}$/.test(hash)) hashes[name] = hash.toLowerCase();
    }
    return { version: value.version, sha256: hashes };
  } catch {
    return undefined;
  }
}

/** The toolchain version of the checkout an unreleased extension is in, from the workspace's `Cargo.toml`. */
export function checkoutVersion(cargoToml: string): string | undefined {
  const table = /^\[workspace\.package\]\r?\n((?:(?!\[).*\r?\n?)*)/m.exec(cargoToml)?.[1];
  return /^version\s*=\s*"([^"]+)"/m.exec(table ?? "")?.[1];
}

export function sha256(data: Uint8Array): string {
  return createHash("sha256").update(data).digest("hex");
}

export class ToolchainError extends Error {
  constructor(
    message: string,
    /** `offline`: the network failed; `missing`: no such release asset; `integrity`: bad checksum. */
    readonly kind: "offline" | "missing" | "integrity" | "unsupported" | "extract" | "cancelled",
  ) {
    super(message);
  }
}

/** Throws unless `data` has the expected checksum. */
export function verifyChecksum(asset: string, data: Uint8Array, expected: string | undefined): string {
  if (!expected) {
    throw new ToolchainError(`no SHA-256 checksum is known for ${asset}, so it was not installed`, "integrity");
  }
  const actual = sha256(data);
  if (actual !== expected.toLowerCase()) {
    throw new ToolchainError(
      `${asset} does not match its checksum (expected ${expected}, got ${actual}); it was not installed`,
      "integrity",
    );
  }
  return actual;
}

export type Fetch = (url: string, init?: { signal?: AbortSignal }) => Promise<Response>;

function describeNetworkError(error: unknown): string {
  const cause = (error as { cause?: { code?: string; message?: string } })?.cause;
  return cause?.code ?? cause?.message ?? (error as Error)?.message ?? String(error);
}

async function get(fetcher: Fetch, url: string, signal?: AbortSignal): Promise<Response> {
  let response: Response;
  try {
    response = await fetcher(url, { signal });
  } catch (error) {
    if (signal?.aborted) throw new ToolchainError("the download was cancelled", "cancelled");
    throw new ToolchainError(
      `could not reach github.com (${describeNetworkError(error)}); check the connection, or install the toolchain by hand from ${RELEASES_URL}`,
      "offline",
    );
  }
  if (response.status === 404) {
    throw new ToolchainError(`${url} does not exist`, "missing");
  }
  if (!response.ok) {
    throw new ToolchainError(`${url} answered ${response.status} ${response.statusText}`, "offline");
  }
  return response;
}

/** Downloads `url` into memory, reporting `(received, total)` as it goes. */
export async function download(
  fetcher: Fetch,
  url: string,
  progress?: (received: number, total: number | undefined) => void,
  signal?: AbortSignal,
): Promise<Uint8Array> {
  const response = await get(fetcher, url, signal);
  const total = Number(response.headers.get("content-length")) || undefined;
  if (!response.body) return new Uint8Array(await response.arrayBuffer());
  const chunks: Uint8Array[] = [];
  let received = 0;
  const reader = response.body.getReader();
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      chunks.push(value);
      received += value.length;
      progress?.(received, total);
    }
  } catch (error) {
    if (signal?.aborted) throw new ToolchainError("the download was cancelled", "cancelled");
    throw new ToolchainError(`the download of ${url} failed (${describeNetworkError(error)})`, "offline");
  }
  const data = new Uint8Array(received);
  let offset = 0;
  for (const chunk of chunks) {
    data.set(chunk, offset);
    offset += chunk.length;
  }
  return data;
}

/**
 * The checksum to hold `asset` to: the one in the manifest shipped with the extension when it was
 * packaged for this version, else (a development build) the release's own manifest.
 */
export async function expectedChecksum(
  fetcher: Fetch,
  version: string,
  asset: string,
  pinned: ToolchainManifest | undefined,
  log: (line: string) => void,
  signal?: AbortSignal,
): Promise<string | undefined> {
  if (pinned && pinned.version === version) {
    const sum = pinned.sha256[asset];
    if (!sum) {
      throw new ToolchainError(`Jacket ${version} has no ${asset} release archive`, "unsupported");
    }
    return sum;
  }
  log(`no checksums are pinned for ${version} in this build of the extension; using the release's ${MANIFEST_FILE}`);
  const text = new TextDecoder().decode(await download(fetcher, downloadUrl(version, MANIFEST_FILE), undefined, signal));
  const manifest = parseManifest(text);
  if (manifest?.version !== version) {
    throw new ToolchainError(`the release's ${MANIFEST_FILE} is not for ${version}`, "integrity");
  }
  return manifest.sha256[asset];
}

/** The folders under the extension's storage: `<storage>/toolchain/<version>/<archive root>/`. */
export class ToolchainStore {
  constructor(
    readonly storage: string,
    readonly platform: NodeJS.Platform = process.platform,
  ) {}

  get root(): string {
    return path.join(this.storage, "toolchain");
  }

  versionDir(version: string): string {
    return path.join(this.root, version);
  }

  /** Where `tool` lives in an installed version, if that version is installed. */
  binDir(version: string, asset: string): string {
    return path.join(this.versionDir(version), archiveRoot(asset));
  }

  isInstalled(version: string, asset: string, expectedSha256?: string): boolean {
    const markerPath = path.join(this.versionDir(version), INSTALLED_MARKER);
    if (!existsSync(markerPath) || !existsSync(this.toolPath(version, asset, "jailsp"))) return false;
    if (!expectedSha256) return true;
    try {
      const marker = JSON.parse(readFileSync(markerPath, "utf8")) as { version?: string; asset?: string; sha256?: string };
      return marker.version === version && marker.asset === asset && marker.sha256?.toLowerCase() === expectedSha256.toLowerCase();
    } catch {
      return false;
    }
  }

  toolPath(version: string, asset: string, tool: Tool): string {
    return path.join(this.binDir(version, asset), executableName(tool, this.platform));
  }

  /** Installed versions, newest first (by semantic version). */
  async installedVersions(): Promise<string[]> {
    let entries: string[];
    try {
      entries = await fs.readdir(this.root);
    } catch {
      return [];
    }
    const versions = entries.filter((e) => /^\d+\.\d+\.\d+/.test(e) && existsSync(path.join(this.versionDir(e), INSTALLED_MARKER)));
    return versions.toSorted((a, b) => compareVersions(b, a));
  }

  /**
   * Removes every version but `keep`, and leftovers of interrupted downloads. A folder that
   * cannot be removed, such as one whose server is still running on Windows, is left for the
   * next time and named to `kept`.
   */
  async removeAllBut(keep: string, kept: (entry: string, error: unknown) => void = () => {}, remove = fs.rm): Promise<string[]> {
    let entries: string[];
    try {
      entries = await fs.readdir(this.root);
    } catch {
      return [];
    }
    const removed: string[] = [];
    for (const entry of entries) {
      if (entry === keep) continue;
      try {
        await remove(path.join(this.root, entry), { recursive: true, force: true });
        removed.push(entry);
      } catch (error) {
        kept(entry, error);
      }
    }
    return removed;
  }

  /** A fresh staging folder in the same file system, so the final move is a rename. */
  async stagingDir(version: string): Promise<string> {
    await fs.mkdir(this.root, { recursive: true });
    const dir = path.join(this.root, `.staging-${version}-${randomBytes(4).toString("hex")}`);
    await fs.mkdir(dir);
    return dir;
  }
}

export const INSTALLED_MARKER = "installed.json";

function versionParts(v: string): (number | string)[] {
  return v.split(/[.-]/).map((p) => (/^\d+$/.test(p) ? Number(p) : p));
}

export function compareVersions(a: string, b: string): number {
  const x = versionParts(a);
  const y = versionParts(b);
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    if (x[i] === y[i]) continue;
    if (x[i] === undefined) return -1;
    if (y[i] === undefined) return 1;
    if (typeof x[i] === "number" && typeof y[i] === "number") return (x[i] as number) - (y[i] as number);
    return String(x[i]) < String(y[i]) ? -1 : 1;
  }
  return 0;
}

/** Unpacks an archive with the system `tar` (bsdtar reads zip files too; Windows 10+ ships it). */
export function extract(archive: string, into: string, platform: NodeJS.Platform = process.platform): Promise<void> {
  const tar =
    platform === "win32" ? path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe") : "tar";
  const args = archive.endsWith(".zip") ? ["-xf", archive, "-C", into] : ["-xzf", archive, "-C", into];
  return new Promise((resolve, reject) => {
    execFile(tar, args, { windowsHide: true }, (error, _stdout, stderr) => {
      if (error) reject(new ToolchainError(`could not unpack ${path.basename(archive)}: ${stderr || error.message}`, "extract"));
      else resolve();
    });
  });
}

export interface InstallOptions {
  version: string;
  asset: string;
  store: ToolchainStore;
  fetcher: Fetch;
  pinned?: ToolchainManifest;
  log: (line: string) => void;
  progress?: (received: number, total: number | undefined) => void;
  signal?: AbortSignal;
  /** Replaceable in tests. */
  unpack?: (archive: string, into: string) => Promise<void>;
}

/**
 * Downloads, verifies and unpacks the toolchain into `<storage>/toolchain/<version>`, then
 * removes older versions. Returns the folder holding the executables. A version already
 * installed from the same archive, with every tool there, is kept as it is: its files may be
 * in use (Windows does not delete a running jailsp).
 */
export async function install(options: InstallOptions): Promise<string> {
  const { version, asset, store, fetcher, log, signal } = options;
  const expected = await expectedChecksum(fetcher, version, asset, options.pinned, log, signal);
  if (!expected) {
    throw new ToolchainError(`the release's ${MANIFEST_FILE} does not list ${asset}`, "integrity");
  }
  if (store.isInstalled(version, asset, expected) && TOOLS.every((tool) => existsSync(store.toolPath(version, asset, tool)))) {
    log(`Jacket ${version} is already installed`);
    await removeOld(store, version, log);
    return store.binDir(version, asset);
  }
  const url = downloadUrl(version, asset);
  log(`downloading ${url}`);
  const data = await download(fetcher, url, options.progress, signal);
  const actual = verifyChecksum(asset, data, expected);
  log(`${asset}: ${data.length} bytes, SHA-256 ${actual} (verified)`);

  const staging = await store.stagingDir(version);
  try {
    const archive = path.join(staging, asset);
    await fs.writeFile(archive, data);
    const unpacked = path.join(staging, version);
    await fs.mkdir(unpacked);
    await (options.unpack ?? ((a, i) => extract(a, i, store.platform)))(archive, unpacked);
    const bin = path.join(unpacked, archiveRoot(asset));
    for (const tool of TOOLS) {
      const file = path.join(bin, executableName(tool, store.platform));
      if (!existsSync(file)) {
        throw new ToolchainError(`${asset} has no ${path.basename(file)}`, "extract");
      }
      if (store.platform !== "win32") await fs.chmod(file, 0o755);
    }
    const marker = { version, asset, sha256: actual, installed: new Date().toISOString() };
    await fs.writeFile(path.join(unpacked, INSTALLED_MARKER), JSON.stringify(marker, null, 2));
    await replace(unpacked, store.versionDir(version), path.join(staging, "replaced"));
  } finally {
    await fs.rm(staging, { recursive: true, force: true });
  }
  await removeOld(store, version, log);
  return store.binDir(version, asset);
}

async function removeOld(store: ToolchainStore, keep: string, log: (line: string) => void): Promise<void> {
  const removed = await store.removeAllBut(keep, (entry, error) => log(`could not remove the old toolchain folder ${entry}: ${String(error)}`));
  if (removed.length) log(`removed older toolchain folders: ${removed.join(", ")}`);
}

/**
 * Moves the folder `unpacked` to `target`. A folder already there is moved to `aside` in one
 * step first, so one that is in use stays whole.
 */
async function replace(unpacked: string, target: string, aside: string): Promise<void> {
  if (existsSync(target)) {
    try {
      await fs.rename(target, aside);
    } catch (error) {
      throw new ToolchainError(
        `could not replace ${target} (${(error as Error).message}); close the other VS Code windows that use this toolchain and try again`,
        "extract",
      );
    }
  }
  try {
    await fs.rename(unpacked, target);
  } catch (error) {
    // `aside` is in the staging folder, which is deleted: put the old toolchain back first.
    if (existsSync(aside)) await fs.rename(aside, target);
    throw new ToolchainError(`could not install into ${target} (${(error as Error).message}); try again`, "extract");
  }
}
