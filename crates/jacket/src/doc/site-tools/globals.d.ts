// What the site scripts hang on `window` for one another and for the page's inline scripts.
interface Window {
  jacketRestore: () => void;
  /** Colours Jai code as the examples are, as HTML. */
  jacketHighlight: (code: string) => string;
  jacketCaret: (area: HTMLTextAreaElement, pre: HTMLElement, signal?: AbortSignal) => void;
  jacketFollow: (area: HTMLTextAreaElement, pre: HTMLElement) => void;
  /** Opens the folds that fit and restores the reading position; `load` on a first load. */
  jacketPage: (load?: boolean) => void;
  /** Finishes the sidebar; `state` is what site.js saved from the page being replaced. */
  jacketSide: (state?: SideState | null) => void;
}

/** The sidebar as a reader left it: its list (`k`), scroll (`t`) and open groups (`o`). */
interface SideState {
  k: string | null;
  t: number;
  o?: string[];
}
