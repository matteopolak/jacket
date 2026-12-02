// Which diagnostics mark the place of another diagnostic's note. jailsp publishes each located
// note of an error or warning a second time, as a hint at the note's place with
// `data: { related: true }`; VS Code draws hints as faint dots, so the extension underlines them.

/** The parts of a diagnostic that tell a note's place apart from other diagnostics. */
export interface NoteCandidate<R> {
  readonly range: R;
  readonly severity: number;
  readonly source?: string;
  /** What the server attached; vscode-languageclient keeps it on the diagnostic it makes. */
  readonly data?: unknown;
}

/** The toolchain's diagnostic sources. */
const SOURCES = new Set(["jaic", "jailint", "jacket"]);

/**
 * The ranges of the hints in `diagnostics` that mark a note of another diagnostic. `hint` is the
 * hint severity's value.
 *
 * @example
 * relatedNoteRanges([{ range: "call", severity: 3, source: "jaic", data: { related: true } }], 3); // ["call"]
 */
export function relatedNoteRanges<R>(diagnostics: readonly NoteCandidate<R>[], hint: number): R[] {
  return diagnostics
    .filter((d) => d.severity === hint && d.source !== undefined && SOURCES.has(d.source) && isRelated(d.data))
    .map((d) => d.range);
}

function isRelated(data: unknown): boolean {
  return typeof data === "object" && data !== null && (data as { related?: unknown }).related === true;
}
