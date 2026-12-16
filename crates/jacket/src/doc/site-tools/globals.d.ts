// What the site scripts hang on `window` for one another and for the page's inline scripts.
interface Window {
  jacketRestore: () => void;
  /** Colours Jai code as the examples are, as HTML. */
  jacketHighlight: (code: string, roles?: Map<string, string>, hints?: Map<string, string>) => string;
  jacketCarried: (
    was: { text: string; roles: Map<string, string>; hints: Map<string, string> },
    text: string,
  ) => { text: string; roles: Map<string, string>; hints: Map<string, string> };
  jacketCaret: (area: HTMLTextAreaElement, pre: HTMLElement, signal?: AbortSignal) => void;
  jacketFollow: (area: HTMLTextAreaElement, pre: HTMLElement) => void;
  /** Where a code block draws the offsets of its text, wrapped and with its inlay hints. */
  jacketLayout: CodeLayout;
  /** Writes an example's line numbers beside the rows of their lines. */
  jacketNumbers: (figure: Element) => void;
  /** Opens the folds that fit and restores the reading position; `load` on a first load. */
  jacketPage: (load?: boolean) => void;
  /** Finishes the sidebar; `state` is what site.js saved from the page being replaced. */
  jacketSide: (state?: SideState | null) => void;
}

/** One row a stretch of code is drawn on, on the screen. */
interface CodeRow {
  left: number;
  right: number;
  top: number;
  height: number;
}

/** `window.jacketLayout` of site.js: offsets are into the text a code block shows. */
interface CodeLayout {
  /** Where the first row starts, scroll included, and the line height. */
  box: (pre: HTMLElement) => { left: number; top: number; height: number };
  /** The rows of the text from `from` to `to`, top to bottom. */
  rows: (pre: HTMLElement, from: number, to: number) => CodeRow[];
  /** Where a caret at `offset` is drawn. */
  spot: (pre: HTMLElement, offset: number) => { left: number; top: number; height: number };
  /** The rows of the line holding `offset`. */
  line: (pre: HTMLElement, offset: number) => { top: number; height: number };
  /** How many rows each of the first `count` lines takes. */
  counts: (pre: HTMLElement, count: number) => number[];
  /** The offset nearest a point, out of the first `length` characters. */
  near: (pre: HTMLElement, x: number, y: number, length: number) => number;
  /** The offset of the character under a point, or -1. */
  char: (pre: HTMLElement, x: number, y: number, length: number) => number;
}

/** The sidebar as a reader left it: its list (`k`), scroll (`t`) and open groups (`o`). */
interface SideState {
  k: string | null;
  t: number;
  o?: string[];
}
