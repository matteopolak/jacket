// @ts-check
// The playground's file explorer: the folder tree in the Files panel, its toolbar, the inline name
// field and the context menu. The tree rules (what a name may be, what a rename moves) are in
// playground-state.mjs; this file draws them and reads the keyboard and pointer.

import {
  addProblem,
  added,
  holds,
  isFolder,
  moved,
  parentOf,
  removed,
  removesAll,
  rows,
} from './playground-state.mjs';

/** @typedef {import('./playground-state.mjs').Workspace} Workspace */

/**
 * @typedef {object} Host What the explorer needs from the page.
 * @property {() => Workspace} work the workspace as it is now
 * @property {() => string} current the file open in the editor, or '' while a library file is
 * @property {() => void} flush stores the editor's text in the workspace before the tree changes
 * @property {(next: Workspace) => void} apply makes `next` the workspace and shows it
 * @property {() => void} edit moves the keyboard focus to the editor
 * @property {(name: string) => Element} icon the icon for a file's kind
 * @property {(text: string, ok: string) => Promise<boolean>} confirm asks before a file's text is deleted
 * @property {(text: string, anchor: Element | null) => void} notice says why something was refused
 */

const CLOSED = 'jacket-playground-closed';

/** @param {string} d @param {string} [cls] */
function glyph(d, cls = 'pg-ico') {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  for (const [k, v] of Object.entries({
    viewBox: '0 0 24 24',
    width: '14',
    height: '14',
    fill: 'none',
    stroke: 'currentColor',
    'stroke-width': '2',
    'stroke-linecap': 'round',
    'stroke-linejoin': 'round',
    'aria-hidden': 'true',
    class: cls,
  }))
    svg.setAttribute(k, v);
  svg.innerHTML = d;
  return svg;
}

const FOLDER =
  '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>';
const FOLDER_OPEN =
  '<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>';

/** @param {string} path @param {string} name */
const join = (path, name) => (path ? path + '/' + name : name);

/** The tree row an event came from, if any. @param {Event} e */
const rowOf = (e) =>
  /** @type {HTMLElement | null} */ (
    /** @type {HTMLElement} */ (e.target).closest?.('[data-path]')
  );

/** What a draft row is for: a new file or folder in `dir`, or the rename of `from`. @typedef {{ kind: 'file' | 'folder' | 'rename', dir: string, from?: string, value: string, error: string }} Draft */

/**
 * @param {{ side: HTMLElement, list: HTMLElement, page: HTMLElement, host: Host }} parts
 */
export function createExplorer({ side, list, page, host }) {
  /** Folders the reader has collapsed, kept for the session. @type {Set<string>} */
  let closed = new Set();
  try {
    closed = new Set(JSON.parse(sessionStorage.getItem(CLOSED) ?? '[]'));
  } catch {
    // Without storage every folder starts open.
  }
  /** The folder or file last clicked; new items go in its folder. @type {string | null} */
  let selected = null;
  /** The inline name field being shown. @type {Draft | null} */
  let draft = null;
  /** @type {HTMLElement | null} */
  let menuEl = null;
  /** The control that had focus before the menu opened. @type {HTMLElement | null} */
  let menuFrom = null;

  const remember = () => {
    try {
      sessionStorage.setItem(CLOSED, JSON.stringify([...closed]));
    } catch {
      // Private windows refuse storage; the folders just reopen next visit.
    }
  };

  /** The folder a new item goes in: the selected folder, a selected file's folder, else the root. */
  function target() {
    const work = host.work();
    if (selected !== null && isFolder(work, selected)) return selected;
    if (selected !== null && selected in work.files) return parentOf(selected);
    return '';
  }

  // Drawing -----------------------------------------------------------------------------------

  function render() {
    const work = host.work();
    if (selected !== null && !(selected in work.files) && !isFolder(work, selected))
      selected = null;
    const hadFocus = list.contains(document.activeElement);
    const focused = /** @type {HTMLElement | null} */ (document.activeElement)?.dataset?.path;
    list.textContent = '';
    list.setAttribute('role', 'tree');
    list.setAttribute('aria-label', 'Files');
    const visible = rows(work, closed);
    /** @param {string} dir Whether a new item's field goes at the head of this folder. */
    const newIn = (dir) => draft !== null && draft.kind !== 'rename' && draft.dir === dir;
    if (newIn('')) list.append(draftRow(0, null));
    for (const row of visible) {
      const item = document.createElement('li');
      item.setAttribute('role', 'none');
      item.append(
        draft?.kind === 'rename' && draft.from === row.path
          ? draftRow(row.depth, row)
          : rowButton(row),
      );
      list.append(item);
      if (row.kind === 'dir' && row.open && newIn(row.path))
        list.append(draftRow(row.depth + 1, null));
    }
    const roving =
      list.querySelector('[aria-current="true"], [data-sel]') ?? list.querySelector('[data-path]');
    for (const b of list.querySelectorAll('[data-path]'))
      b.setAttribute('tabindex', b === roving ? '0' : '-1');
    if (draft) {
      const input = list.querySelector('input');
      input?.focus();
      if (input && !input.dataset.placed) {
        input.dataset.placed = '1';
        const dot =
          draft.kind === 'rename' && !isFolder(work, draft.from ?? '')
            ? input.value.lastIndexOf('.')
            : -1;
        input.setSelectionRange(0, dot > 0 ? dot : input.value.length);
      }
    } else if (hadFocus) {
      const again =
        focused &&
        [...list.querySelectorAll('[data-path]')].find(
          (b) => /** @type {HTMLElement} */ (b).dataset.path === focused,
        );
      /** @type {HTMLElement | null} */ (again ?? roving)?.focus();
    }
  }

  /** @param {import('./playground-state.mjs').Row} row */
  function rowButton(row) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'pg-row';
    button.dataset.path = row.path;
    button.setAttribute('role', 'treeitem');
    button.setAttribute('aria-level', String(row.depth + 1));
    button.style.paddingLeft = 10 + row.depth * 16 + 'px';
    const label = document.createElement('span');
    label.textContent = row.name;
    if (row.kind === 'dir') {
      button.dataset.dir = row.path;
      button.setAttribute('aria-expanded', String(row.open));
      button.append(
        glyph('<path d="m9 6 6 6-6 6"/>', 'pg-chev'),
        glyph(row.open ? FOLDER_OPEN : FOLDER, 'pg-ico pg-ico-dir'),
        label,
      );
    } else {
      button.dataset.file = row.path;
      button.title = row.path;
      button.append(host.icon(row.path), label);
      if (row.path === host.current()) button.setAttribute('aria-current', 'true');
    }
    if (row.path === selected) button.dataset.sel = '';
    return button;
  }

  /**
   * The row holding the name field. @param {number} depth
   * @param {import('./playground-state.mjs').Row | null} row the row a rename replaces
   */
  function draftRow(depth, row) {
    const d = /** @type {Draft} */ (draft);
    const item = document.createElement('li');
    item.setAttribute('role', 'none');
    item.className = 'pg-draft';
    const line = document.createElement('div');
    line.className = 'pg-row pg-edit-row';
    line.style.paddingLeft = 10 + depth * 16 + 'px';
    const isDir = d.kind === 'folder' || row?.kind === 'dir';
    line.append(
      isDir ? glyph('<path d="m9 6 6 6-6 6"/>', 'pg-chev') : '',
      isDir ? glyph(FOLDER, 'pg-ico pg-ico-dir') : host.icon(d.value || d.from || 'file'),
    );
    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'pg-name';
    input.value = d.value;
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.setAttribute(
      'aria-label',
      d.kind === 'rename' ? 'New name' : d.kind === 'folder' ? 'Folder name' : 'File name',
    );
    input.setAttribute('aria-invalid', String(Boolean(d.error)));
    const error = document.createElement('div');
    error.className = 'pg-name-error';
    error.setAttribute('role', 'alert');
    error.hidden = !d.error;
    error.textContent = d.error;
    input.addEventListener('input', () => {
      d.value = input.value;
      d.error = problem(d);
      error.hidden = !d.error;
      error.textContent = d.error;
      input.setAttribute('aria-invalid', String(Boolean(d.error)));
      input.classList.toggle('bad', Boolean(d.error));
    });
    input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') {
        e.preventDefault();
        if (!d.value.trim()) return;
        d.error = problem(d);
        error.hidden = !d.error;
        error.textContent = d.error;
        if (!d.error) finish(true);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        finish(false);
      }
    });
    input.addEventListener('blur', () => {
      if (draft !== d) return;
      // Leaving the field keeps a name that is fine and drops anything else.
      finish(Boolean(d.value.trim()) && !problem(d));
    });
    input.classList.toggle('bad', Boolean(d.error));
    line.append(input);
    item.append(line, error);
    return item;
  }

  /** What is wrong with the name in a draft, or ''. @param {Draft} d */
  function problem(d) {
    const name = d.value.trim();
    if (!name) return 'A file or folder name must be provided.';
    const work = host.work();
    return addProblem(
      work,
      d.kind === 'rename' ? join(parentOf(d.from ?? ''), name) : join(d.dir, name),
      d.from,
    );
  }

  // Changing the tree -------------------------------------------------------------------------

  /** Starts a new file or folder in the target folder. @param {'file' | 'folder'} kind */
  function create(kind) {
    host.flush();
    const dir = target();
    for (let at = dir; at; at = parentOf(at)) closed.delete(at);
    remember();
    draft = { kind, dir, value: '', error: '' };
    render();
  }

  /** Starts renaming `path`. @param {string} path */
  function rename(path) {
    host.flush();
    draft = {
      kind: 'rename',
      dir: parentOf(path),
      from: path,
      value: path.slice(path.lastIndexOf('/') + 1),
      error: '',
    };
    render();
  }

  /** Ends the draft, making the change when `keep`. @param {boolean} keep */
  function finish(keep) {
    const d = draft;
    if (!d) return;
    draft = null;
    const hadFocus = list.contains(document.activeElement);
    let created = false;
    if (keep) {
      const name = d.value.trim();
      const work = host.work();
      if (d.kind === 'rename') {
        const to = join(parentOf(d.from ?? ''), name);
        if (to !== d.from) {
          const next = moved(work, d.from ?? '', to);
          if (selected === d.from) selected = to;
          else if (selected?.startsWith((d.from ?? '') + '/'))
            selected = to + selected.slice((d.from ?? '').length);
          if (closed.delete(d.from ?? '')) closed.add(to);
          host.apply(next);
        }
      } else {
        const path = join(d.dir, name);
        const next = added(work, path, d.kind === 'folder');
        for (let at = parentOf(path); at; at = parentOf(at)) closed.delete(at);
        selected = path;
        created = d.kind === 'file';
        host.apply(next);
      }
      remember();
    }
    render();
    // A new file opens in the editor, ready to type in, as in VS Code.
    if (created) host.edit();
    else if (hadFocus && !list.contains(document.activeElement)) {
      const at = selected ?? host.work().active;
      /** @type {HTMLElement | undefined} */ (
        [...list.querySelectorAll('[data-path]')].find(
          (b) => /** @type {HTMLElement} */ (b).dataset.path === at,
        )
      )?.focus();
    }
  }

  /** Deletes `path` after asking when it holds text. @param {string} path */
  async function remove(path) {
    host.flush();
    const work = host.work();
    const anchor = list.querySelector(`[data-path="${CSS.escape(path)}"]`);
    if (removesAll(work, path))
      return host.notice('The playground needs at least one file.', anchor);
    const { count, text } = holds(work, path);
    if (text) {
      const what = isFolder(work, path)
        ? `the folder "${path}" and its ${count} ${count === 1 ? 'file' : 'files'}`
        : `"${path}"`;
      if (!(await host.confirm(`Delete ${what}? Its text is lost.`, 'Delete'))) return;
    }
    if (selected === path || selected?.startsWith(path + '/')) selected = null;
    host.apply(removed(host.work(), path));
    render();
  }

  // Context menu ------------------------------------------------------------------------------

  function closeMenu(restore = false) {
    if (!menuEl) return;
    menuEl.remove();
    menuEl = null;
    if (restore) menuFrom?.focus();
    menuFrom = null;
  }

  /**
   * @param {number} x @param {number} y @param {string | null} path the item it was opened on
   */
  function openMenu(x, y, path) {
    closeMenu();
    menuFrom = /** @type {HTMLElement | null} */ (document.activeElement);
    selected = path;
    syncSelection();
    const menu = document.createElement('div');
    menu.className = 'pg-ctx';
    menu.setAttribute('role', 'menu');
    menu.setAttribute('aria-label', 'File actions');
    /** @type {[string, () => void][]} */
    const items = [
      ['New File', () => create('file')],
      ['New Folder', () => create('folder')],
    ];
    if (path !== null) {
      items.push(['Rename', () => rename(path)], ['Delete', () => void remove(path)]);
    }
    for (const [name, act] of items) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'pg-item';
      b.setAttribute('role', 'menuitem');
      b.textContent = name;
      b.dataset.item = name;
      b.addEventListener('click', () => {
        closeMenu();
        act();
      });
      menu.append(b);
    }
    menu.addEventListener('keydown', (e) => {
      const all = [...menu.querySelectorAll('button')];
      const at = all.indexOf(/** @type {HTMLButtonElement} */ (document.activeElement));
      const go = (/** @type {number} */ n) => all[(n + all.length) % all.length].focus();
      if (e.key === 'ArrowDown') go(at + 1);
      else if (e.key === 'ArrowUp') go(at - 1);
      else if (e.key === 'Home') go(0);
      else if (e.key === 'End') go(all.length - 1);
      else if (e.key === 'Escape') closeMenu(true);
      else if (e.key === 'Tab') closeMenu(true);
      else return;
      e.preventDefault();
      e.stopPropagation();
    });
    page.append(menu);
    menuEl = menu;
    const box = menu.getBoundingClientRect();
    menu.style.left = Math.max(4, Math.min(x, innerWidth - box.width - 4)) + 'px';
    menu.style.top = Math.max(4, Math.min(y, innerHeight - box.height - 4)) + 'px';
    menu.querySelector('button')?.focus();
  }

  const away = (/** @type {Event} */ e) => {
    if (menuEl && !menuEl.contains(/** @type {Node} */ (e.target))) closeMenu();
  };
  const dismiss = () => closeMenu();
  document.addEventListener('pointerdown', away, true);
  document.addEventListener('scroll', dismiss, true);
  window.addEventListener('blur', dismiss);
  window.addEventListener('resize', dismiss);

  // Pointer and keyboard ----------------------------------------------------------------------

  function syncSelection() {
    for (const b of list.querySelectorAll('[data-path]')) {
      const el = /** @type {HTMLElement} */ (b);
      if (el.dataset.path === selected) el.dataset.sel = '';
      else delete el.dataset.sel;
    }
  }

  list.addEventListener('click', (e) => {
    const row = rowOf(e);
    if (!row) return;
    selected = row.dataset.path ?? null;
    if (row.dataset.dir !== undefined) {
      const path = row.dataset.dir;
      if (closed.has(path)) closed.delete(path);
      else closed.add(path);
      remember();
      render();
      /** @type {HTMLElement | undefined} */ (
        [...list.querySelectorAll('[data-path]')].find(
          (b) => /** @type {HTMLElement} */ (b).dataset.path === path,
        )
      )?.focus();
    } else syncSelection();
  });

  side.addEventListener('contextmenu', (e) => {
    if (/** @type {HTMLElement} */ (e.target).closest('.pg-name, .pg-ctx')) return;
    e.preventDefault();
    openMenu(e.clientX, e.clientY, rowOf(e)?.dataset.path ?? null);
  });

  list.addEventListener('keydown', (e) => {
    const row = rowOf(e);
    if (!row || e.target instanceof HTMLInputElement) return;
    const path = row.dataset.path ?? '';
    const all = [...list.querySelectorAll('[data-path]')];
    const at = all.indexOf(row);
    const go = (/** @type {number} */ n) =>
      /** @type {HTMLElement | undefined} */ (
        all[Math.max(0, Math.min(all.length - 1, n))]
      )?.focus();
    const dir = row.dataset.dir !== undefined;
    if (e.key === 'F2') rename(path);
    else if (e.key === 'Delete' || (e.key === 'Backspace' && e.metaKey)) void remove(path);
    else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      const r = row.getBoundingClientRect();
      openMenu(r.left + 24, r.bottom, path);
    } else if (e.key === 'ArrowDown') go(at + 1);
    else if (e.key === 'ArrowUp') go(at - 1);
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(all.length - 1);
    else if (e.key === 'ArrowRight' && dir) {
      if (closed.has(path)) {
        closed.delete(path);
        remember();
        render();
      } else go(at + 1);
    } else if (e.key === 'ArrowLeft') {
      if (dir && !closed.has(path)) {
        closed.add(path);
        remember();
        render();
      } else {
        const up = parentOf(path);
        const parent = all.find((b) => /** @type {HTMLElement} */ (b).dataset.path === up);
        /** @type {HTMLElement | undefined} */ (parent)?.focus();
      }
    } else return;
    e.preventDefault();
  });

  side.addEventListener('click', (e) => {
    const button = /** @type {HTMLElement} */ (e.target).closest('[data-files]');
    if (!(button instanceof HTMLElement)) {
      // A click on the empty part of the panel selects the root.
      if (e.target === list || e.target === side) {
        selected = null;
        syncSelection();
      }
      return;
    }
    const act = button.dataset.files;
    if (act === 'new-file') create('file');
    else if (act === 'new-folder') create('folder');
    else if (act === 'collapse') {
      closed = new Set(
        rows(host.work(), new Set())
          .filter((r) => r.kind === 'dir')
          .map((r) => r.path),
      );
      remember();
      render();
    }
  });

  /** Stops listening to the page. */
  function destroy() {
    closeMenu();
    document.removeEventListener('pointerdown', away, true);
    document.removeEventListener('scroll', dismiss, true);
    window.removeEventListener('blur', dismiss);
    window.removeEventListener('resize', dismiss);
  }

  return { render, destroy, create, rename, remove };
}
