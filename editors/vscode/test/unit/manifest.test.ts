import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import * as path from "node:path";
import { describe, it } from "node:test";

const root = path.join(__dirname, "..", "..", "..");
const manifest = JSON.parse(readFileSync(path.join(root, "package.json"), "utf8"));
const id = `${manifest.publisher}.${manifest.name}`;

function idsIn(text: string): string[] {
  return [...text.matchAll(new RegExp(`${manifest.publisher}\\.[A-Za-z0-9-]+`, "g"))].map((m) => m[0]);
}

describe("extension ID", () => {
  it("is the one the manifest's default formatter names", () => {
    assert.equal(manifest.contributes.configurationDefaults["[jai]"]["editor.defaultFormatter"], id);
  });

  it("is the only one the sources name", () => {
    const src = path.join(root, "src");
    for (const file of readdirSync(src).filter((name) => name.endsWith(".ts"))) {
      for (const found of idsIn(readFileSync(path.join(src, file), "utf8"))) {
        assert.equal(found, id, `${file} names ${found}, not ${id}`);
      }
    }
  });
});

describe("workspace trust", () => {
  const capability = manifest.capabilities?.untrustedWorkspaces;
  const properties: Record<string, { type?: string; scope?: string }> = manifest.contributes.configuration.properties;

  it("is supported in a limited way, with a description", () => {
    assert.equal(capability?.supported, "limited");
    assert.ok(String(capability.description).length > 20);
  });

  it("restricts every setting that names a program, a directory it reads or compiler arguments", () => {
    const restricted: string[] = capability.restrictedConfigurations;
    for (const name of Object.keys(properties)) {
      const key = name.replace(/^(jai|jacket)\./, "");
      const executes = key.endsWith(".path") || ["stdlib.prelude", "run.arguments", "tests.arguments", "toolchain.autoDownload", "toolchain.preferDownloaded"].includes(key);
      assert.equal(restricted.includes(name), executes, name);
    }
    for (const name of restricted) assert.ok(name in properties, `${name} is not a setting`);
  });

  it("keeps every jai.* setting as a deprecated alias of its jacket.* setting", () => {
    const old = Object.keys(properties).filter((name) => name.startsWith("jai."));
    // Settings added after the rename have no old name.
    const added = ["jacket.comments.dimCode", "jacket.stdlib.readOnly", "jacket.codeLens.run", "jacket.compileTime.runInEditor"];
    const current = Object.keys(properties).filter((name) => name.startsWith("jacket.") && !added.includes(name));
    assert.equal(old.length, current.length);
    for (const name of old) {
      const replacement = name.replace(/^jai\./, "jacket.");
      assert.ok(replacement in properties, `${name} has no ${replacement}`);
      assert.ok(String((properties[name] as { markdownDeprecationMessage?: string }).markdownDeprecationMessage).includes(replacement), name);
    }
  });

  it("is passed to the language server and acted on when granted", () => {
    const source = readFileSync(path.join(root, "src", "extension.ts"), "utf8");
    assert.match(source, /trusted: vscode\.workspace\.isTrusted/);
    assert.match(source, /onDidGrantWorkspaceTrust/);
  });
});

describe("debugging", () => {
  it("contributes the jai debugger and breakpoints in Jai files", () => {
    assert.deepEqual(manifest.contributes.debuggers.map((d: { type: string }) => d.type), ["jai", "jai-compile-time"]);
    assert.deepEqual(manifest.contributes.breakpoints, [{ language: "jai" }]);
  });
});
