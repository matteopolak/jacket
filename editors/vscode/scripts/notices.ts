// The license texts of the npm packages bundled into dist/extension.cjs, for THIRD_PARTY_NPM.txt.
//
// The bundle holds the production dependencies of the extension, so the notices cover exactly those:
// `pnpm ls --prod` names each installed package folder, and the license files in it are written once per
// distinct text. A package with neither a license file nor a declared license is an error.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

export type Notice = { name: string; version: string; declared?: string; texts: string[] };

const LICENSE_FILE = /^(licen[sc]e|copying|unlicen[sc]e|notice)([-_. ].*)?$/i;

type Listed = { name?: string; version?: string; path?: string; dependencies?: Record<string, Listed> };

/** The distinct installed production packages of the project in `folder`, with their folders. */
export function productionPackages(folder: string): { name: string; version: string; path: string }[] {
  const out = execFileSync("pnpm", ["ls", "--prod", "--depth", "Infinity", "--json"], {
    cwd: folder,
    encoding: "utf8",
    shell: process.platform === "win32",
  });
  const found = new Map<string, { name: string; version: string; path: string }>();
  const walk = (dependencies: Record<string, Listed> | undefined) => {
    for (const [name, info] of Object.entries(dependencies ?? {})) {
      if (info.path && info.version) found.set(`${name}@${info.version}`, { name, version: info.version, path: info.path });
      walk(info.dependencies);
    }
  };
  for (const project of JSON.parse(out) as Listed[]) walk(project.dependencies);
  return [...found.values()].toSorted((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
}

/** The notice of the package installed in `path`. */
export function readNotice(name: string, version: string, path: string): Notice {
  const manifest = JSON.parse(readFileSync(join(path, "package.json"), "utf8"));
  const declared: unknown = manifest.license ?? manifest.licenses;
  return {
    name,
    version,
    declared: typeof declared === "string" ? declared : declared ? JSON.stringify(declared) : undefined,
    texts: readdirSync(path)
      .filter((file) => LICENSE_FILE.test(file))
      .toSorted()
      .map((file) => readFileSync(join(path, file), "utf8")),
  };
}

/**
 * The notices text for `notices`, each distinct license text once with the packages that carry it.
 * Throws when a package has no license file and declares no license.
 */
export function renderNotices(notices: Notice[]): string {
  const missing = notices.filter((n) => n.texts.length === 0 && !n.declared);
  if (missing.length > 0) throw new Error("no license: " + missing.map((n) => `${n.name}@${n.version}`).join(", "));
  const groups = new Map<string, { text: string; users: string[] }>();
  const bare: Notice[] = [];
  for (const n of notices) {
    if (n.texts.length === 0) bare.push(n);
    for (const raw of n.texts) {
      const text = raw.trim();
      const key = createHash("sha256").update(text).digest("hex");
      const group = groups.get(key) ?? { text, users: [] };
      group.users.push(`${n.name} ${n.version}`);
      groups.set(key, group);
    }
  }
  const rule = "=".repeat(78);
  const out = ["npm packages bundled into the jacket VS Code extension, and their licenses.", ""];
  for (const { text, users } of [...groups.values()].toSorted((a, b) => a.users[0].localeCompare(b.users[0]))) {
    out.push(rule, "Used by: " + users.join(", "), rule, text, "");
  }
  if (bare.length > 0) {
    out.push(rule, "Packages that carry no license file; the license is the one they declare:", rule);
    for (const n of bare) out.push(`${n.name} ${n.version}: ${n.declared}`);
    out.push("");
  }
  return out.join("\n");
}

/** THIRD_PARTY_NPM.txt for the production dependencies installed under `folder`. */
export function noticesFor(folder: string): string {
  return renderNotices(productionPackages(folder).map((p) => readNotice(p.name, p.version, p.path)));
}
