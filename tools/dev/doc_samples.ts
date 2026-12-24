// The header links to the book's first page.
import assert from 'node:assert/strict';

/** Return the book's URL from the header, e.g. `/reference/learn`. */
export function bookPath(html: string) {
  const nav = html.match(/<nav\b[^>]*class="site-nav"[^>]*>([\s\S]*?)<\/nav>/)?.[1];
  const href = [...(nav || '').matchAll(/<a\b[^>]*href="([^"]+)"[^>]*>/g)]
    .map((match) => match[1])
    .find((path) => /(?:^|\/)learn$/.test(path));
  assert(href, 'No book in the site navigation');
  return href;
}

/** Check a page without leaving an unread body, e.g. `await pageStatus(base + 'learn/testing')`. */
export async function pageStatus(url: string | URL) {
  return (await fetch(url, { method: 'HEAD' })).status;
}

/** Wait for two browser frames, e.g. `await waitForFrames(expression => tab.evaluate(expression))`. */
export function waitForFrames<T>(evaluate: (expression: string) => T): T {
  return evaluate(
    'new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))',
  );
}
