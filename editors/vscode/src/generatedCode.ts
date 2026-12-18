// The text an `#insert` generated, as the language server and the compile-time debugger name it.
// Both use one address, `jai-expansion:///FILE?LINE:COLUMN:HASH`, so the document the editor shows
// for an `#insert` is the document the debugger stops in, and a breakpoint set in it applies to the
// next build that makes the same text. Pure, so the unit tests can load it without the editor.

export const EXPANSION_SCHEME = "jai-expansion:";

/** Where a generated text was inserted: the `#insert`'s file, line and column (from 0), and a hash of the text. */
export interface GeneratedSite {
  file: string;
  line: number;
  character: number;
  hash?: string;
}

/** The site an address names, or undefined when it is not the address of generated text. */
export function parseGenerated(address: string): GeneratedSite | undefined {
  // VS Code drops the empty host (`jai-expansion:/app/x.jai`).
  if (!address.startsWith(EXPANSION_SCHEME)) return undefined;
  const path = address.slice(EXPANSION_SCHEME.length);
  const rest = decoded(path.startsWith("//") ? path.slice(2) : path);
  const mark = rest.lastIndexOf("?");
  if (mark < 0) return undefined;
  const [line, character, hash] = rest.slice(mark + 1).split(":");
  const site = { file: rest.slice(0, mark), line: Number(line), character: Number(character) };
  if (!Number.isInteger(site.line) || !Number.isInteger(site.character) || line === "" || character === "") return undefined;
  return hash ? { ...site, hash } : site;
}

/** The address as an editor may have percent-encoded it; as it is when it holds a stray `%`. */
function decoded(text: string): string {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

/** A stack frame as the debug adapter reports it. */
export interface DebugFrame {
  line: number;
  source?: { path?: string };
}

/** Where to show a frame that stopped in generated text: the `#insert` it came from, and the line of the text. */
export interface GeneratedStop {
  site: GeneratedSite;
  /** The document of the generated text. */
  document: string;
  /** The line of the generated text the frame stopped at, from 0. */
  line: number;
}

/** The generated text a frame is in, or undefined for a frame in a file. */
export function generatedStop(frame: DebugFrame): GeneratedStop | undefined {
  const path = frame.source?.path;
  const site = path === undefined ? undefined : parseGenerated(path);
  if (path === undefined || site === undefined) return undefined;
  return { site, document: path, line: Math.max(frame.line - 1, 0) };
}
