// Finds the Jai code blocks inside comments, so the editor can dim them. The server colours their
// tokens; the dimming is a decoration so it works with whatever colours the theme gives them.

/** A stretch of one line: characters `start` up to `end`. */
export interface LineSpan {
  line: number;
  start: number;
  end: number;
}

const FENCE = /^(`{3,}|~{3,})[ \t]*(.*)$/;
const JAI = /^(?:jai(?:[ \t]*,.*)?)?$/;
const CLOSE = /^(`{3,}|~{3,})[`~]*[ \t]*$/;

/**
 * The text of each line of fenced blocks (` ```jai `, or ` ``` ` with no language) in `//` and
 * `/* *\/` comments, without the comment markers, the fences and the block comment's leading `*`.
 *
 * @example
 * docCodeSpans(["/// ```jai", "/// x := 1;", "/// ```"]); // [{ line: 1, start: 4, end: 11 }]
 */
export function docCodeSpans(lines: readonly string[]): LineSpan[] {
  const spans: LineSpan[] = [];
  let depth = 0;
  let fence: string | undefined;
  let jai = false;
  lines.forEach((text, line) => {
    const wasInBlock = depth > 0;
    const body = commentBody(text, wasInBlock);
    depth = blockDepth(text, depth);
    if (body === undefined) {
      fence = undefined;
      return;
    }
    const content = text.slice(body).trimEnd();
    if (fence !== undefined) {
      const close = CLOSE.exec(content.trim());
      if (close && close[1].startsWith(fence) && close[1][0] === fence[0]) {
        fence = undefined;
      } else if (wasInBlock && depth === 0 && content.includes("*/")) {
        fence = undefined;
      } else if (jai && content.trim() !== "") {
        const start = body + (content.length - content.trimStart().length);
        spans.push({ line, start, end: body + content.length });
      }
      return;
    }
    const open = FENCE.exec(content.trim());
    if (open) {
      fence = open[1];
      jai = JAI.test(open[2].trim());
    }
  });
  return spans;
}

/** Where the comment text starts on a line, or undefined when the line is not in a comment. */
function commentBody(text: string, inBlock: boolean): number | undefined {
  if (inBlock) {
    const star = /^\s*\*(?!\/)[ ]?/.exec(text);
    return star ? star[0].length : /^\s*/.exec(text)![0].length;
  }
  const line = /^\s*\/\/[/!]?[ ]?/.exec(text);
  if (line) return line[0].length;
  const start = /^\s*\/\*+[ ]?/.exec(text);
  return start ? start[0].length : undefined;
}

/** The depth of nested `/* *\/` comments after `text`. Jai block comments nest. */
function blockDepth(text: string, depth: number): number {
  let d = depth;
  let string = false;
  for (let i = 0; i < text.length - 1; i++) {
    const pair = text[i] + text[i + 1];
    // Outside a comment, a `/*` in a string is only text.
    if (d === 0 && (string || text[i] === '"')) {
      if (string && text[i] === "\\") i++;
      else if (text[i] === '"') string = !string;
      continue;
    }
    if (d === 0 && pair === "//") break;
    if (pair === "/*") {
      d++;
      i++;
    } else if (pair === "*/" && d > 0) {
      d--;
      i++;
    }
  }
  return d;
}
