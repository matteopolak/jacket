// @ts-check
// What the playground keeps in the address and in storage, and the small text rules around it.
// Nothing here touches the page, so tools/browser/test_playground_state.ts runs it under Node.

/**
 * @typedef {{ limit: string, args: string, stdin: string, show: string, indent: string, braces: string }} Options
 * @typedef {{ files: Record<string, string>, active: string, example: string, folders?: string[], space?: string }} Workspace
 * @typedef {typeof import('./playground-link.mjs')} Coder
 * @typedef {{ kind: 'dir' | 'file', path: string, name: string, depth: number, open: boolean }} Row
 */

/** What each option is until a reader changes it. @type {Options} */
export const DEFAULTS = {
  limit: '200m',
  args: '',
  stdin: '',
  show: 'all',
  indent: '4',
  braces: 'same_line',
};

/** Interpreter steps for each step-limit choice. */
export const STEPS = { '20m': 20e6, '200m': 200e6, '2b': 2e9, '20b': 20e9 };

/** @param {string} text */
export function toBase64(text) {
  const bytes = new TextEncoder().encode(text);
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000)
    bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

/** @param {string} text */
export function fromBase64(text) {
  const bin = atob(text.replace(/-/g, '+').replace(/_/g, '/'));
  return new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
}

// Extensions/Storage saves ------------------------------------------------------------------------
// A program reads and writes the saves of the space the page gives it. A link holds someone
// else's code, so its space is made of its files and no link reaches another program's saves.

export const SCRATCH_SPACE = 'playground/scratch';
const LINK_SPACE = 'playground/link/';

/** The space of an example picked from the menu. @param {string} example */
export const exampleSpace = (example) =>
  example ? 'playground/example/' + example : SCRATCH_SPACE;

/** The files in an order that does not depend on how they were listed. @param {Record<string, string>} files */
const written = (files) => JSON.stringify(Object.entries(files).toSorted());

/**
 * The workspace an address holds, with its space. When it holds the files `before` has (the page's
 * own address, read again after a reload), it keeps `before`'s space.
 * @param {Workspace} read @param {Workspace} before @returns {Workspace}
 */
export function fromLink(read, before) {
  const same = before.space !== undefined && written(read.files) === written(before.files);
  return { ...read, space: same ? before.space : LINK_SPACE + written(read.files) };
}

/** The name the page gives the storage host for `work`. @param {Workspace} work */
export async function spaceOf(work) {
  const space = work.space ?? SCRATCH_SPACE;
  if (!space.startsWith(LINK_SPACE)) return space;
  const bytes = new TextEncoder().encode(space.slice(LINK_SPACE.length));
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  return LINK_SPACE + Array.from(digest, (b) => b.toString(16).padStart(2, '0')).join('');
}

/**
 * The address fragment for the code and the options that differ from the defaults. The code is
 * `j1=`, packed by `coder`. Without it, or when it is too large to pack, the code is `code=` for a
 * single `main.jai` (the form the docs' example links use) and `files=` for more files.
 * @param {Workspace} work @param {Options} options @param {Coder | null} coder
 */
export function encode(work, options, coder) {
  const names = Object.keys(work.files);
  /** @type {string[]} */
  const parts = [];
  const packed = coder?.packFiles(work);
  if (packed) parts.push('j1=' + packed);
  else if (names.length === 1 && names[0] === 'main.jai')
    parts.push('code=' + toBase64(work.files['main.jai']));
  else
    parts.push(
      'files=' + toBase64(JSON.stringify(work.files)),
      'file=' + encodeURIComponent(work.active),
    );
  if (work.example) parts.push('example=' + encodeURIComponent(work.example));
  for (const key of /** @type {(keyof Options)[]} */ (Object.keys(DEFAULTS)))
    if (options[key] !== DEFAULTS[key]) parts.push(key + '=' + encodeURIComponent(options[key]));
  return parts.join('&');
}

/** Whether a fragment holds packed code, which takes the coder to read. @param {string} hash */
export const isPacked = (hash) => /[#&]j1=/.test(hash);

/**
 * The options and code a fragment holds. `work` is null when it holds no code (or it is broken);
 * the options it names are still returned.
 * @param {string} hash @param {Options} from @param {Coder | null} [coder]
 * @returns {{ work: Workspace | null, options: Options }}
 */
export function decode(hash, from, coder) {
  /** @type {Record<string, string>} */
  const values = {};
  for (const part of hash.replace(/^#/, '').split('&')) {
    const at = part.indexOf('=');
    if (at > 0) values[part.slice(0, at)] = part.slice(at + 1);
  }
  const options = { ...from };
  try {
    for (const key of /** @type {(keyof Options)[]} */ (Object.keys(DEFAULTS)))
      if (key in values) options[key] = decodeURIComponent(values[key]);
    /** @type {Workspace | null} */
    let work = null;
    if (values.j1 !== undefined) {
      const read = coder?.unpackFiles(values.j1);
      if (!read) return { work: null, options: from };
      work = { ...read, example: '' };
    } else if (values.files) {
      const files = JSON.parse(fromBase64(values.files));
      if (files && typeof files === 'object' && Object.keys(files).length) {
        const wanted = values.file && decodeURIComponent(values.file);
        work = {
          files,
          active: wanted && wanted in files ? wanted : Object.keys(files)[0],
          example: '',
        };
      }
    } else if (values.code !== undefined) {
      work = { files: { 'main.jai': fromBase64(values.code) }, active: 'main.jai', example: '' };
    }
    if (work && values.example) work.example = decodeURIComponent(values.example);
    return { work, options };
  } catch {
    return { work: null, options: from };
  }
}

/** The words of an argument line, with quotes grouping. @param {string} line */
export function words(line) {
  return [...line.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map((m) => m[1] ?? m[2] ?? m[3]);
}

/** The `jacket.toml` Format runs with. @param {Options} options */
export function formatConfig(options) {
  const indent = [2, 4, 8].includes(Number(options.indent)) ? Number(options.indent) : 4;
  const braces = options.braces === 'preserve' ? 'preserve' : 'same_line';
  return `[format]\nindent-width = ${indent}\nbrace-style = "${braces}"\n`;
}

// The file tree --------------------------------------------------------------------------------
// A workspace holds a flat `files` record. Folders are the `/` in its paths, plus `folders` for
// the ones that have no file yet; a folder drops out of `folders` once something lands in it.

/** @param {string} path The folder a path sits in, or ''. */
export const parentOf = (path) => path.slice(0, Math.max(0, path.lastIndexOf('/')));

/** @param {string} path @param {string} folder Whether `path` is `folder` or inside it. */
const under = (path, folder) => path === folder || path.startsWith(folder + '/');

/** Every folder a workspace has, as the paths that name them. @param {string[]} paths @param {string[]} extra */
function folderSet(paths, extra) {
  const all = new Set();
  for (const path of [...paths.map(parentOf), ...extra])
    for (let at = path; at; at = parentOf(at)) all.add(at);
  return all;
}

/** @param {string} a @param {string} b */
const byName = (a, b) =>
  a.localeCompare(b, 'en', { numeric: true, sensitivity: 'base' }) || +(a > b) - +(a < b);

/**
 * The rows the file list shows: each folder before the files beside it, sorted, with the
 * contents of the folders in `closed` left out.
 * @param {Workspace} work @param {Set<string>} closed
 * @returns {Row[]}
 */
export function rows(work, closed) {
  const paths = Object.keys(work.files);
  const folders = folderSet(paths, work.folders ?? []);
  /** @type {Row[]} */
  const out = [];
  /** @param {string} dir @param {number} depth */
  const walk = (dir, depth) => {
    const prefix = dir ? dir + '/' : '';
    const direct = (/** @type {string} */ p) =>
      p.startsWith(prefix) && !p.slice(prefix.length).includes('/');
    for (const path of [...folders].filter(direct).toSorted(byName)) {
      const open = !closed.has(path);
      out.push({ kind: 'dir', path, name: path.slice(prefix.length), depth, open });
      if (open) walk(path, depth + 1);
    }
    for (const path of paths.filter(direct).toSorted(byName))
      out.push({ kind: 'file', path, name: path.slice(prefix.length), depth, open: false });
  };
  walk('', 0);
  return out;
}

/** Why `name` cannot be a file or folder path here, or '' when it can. @param {string} name */
export function pathProblem(name) {
  if (!name.trim()) return 'A file or folder name must be provided.';
  if (name.startsWith('/')) return 'A name cannot start with a slash.';
  if (name.endsWith('/')) return 'A name cannot end with a slash.';
  if (name.includes('\\')) return 'A name cannot contain a backslash.';
  for (const part of name.split('/')) {
    if (!part.trim()) return 'A name cannot have an empty part.';
    if (part === '.' || part === '..') return 'A name cannot contain "." or "..".';
  }
  return '';
}

/**
 * What stops `path` being added to `work`, or '' when it can be. A rename passes the path it moves
 * from: that path and anything under it do not count as taken, and a folder cannot move into itself.
 * @param {Workspace} work @param {string} path @param {string} [from]
 */
export function addProblem(work, path, from) {
  const bad = pathProblem(path);
  if (bad) return bad;
  if (from !== undefined && path === from) return '';
  if (from !== undefined && under(path, from) && isFolder(work, from))
    return 'A folder cannot move into itself.';
  const names = Object.keys(work.files).filter((n) => from === undefined || !under(n, from));
  const folders = folderSet(
    names,
    (work.folders ?? []).filter((f) => from === undefined || !under(f, from)),
  );
  if (names.includes(path) || folders.has(path)) return `"${path}" already exists.`;
  for (let at = parentOf(path); at; at = parentOf(at))
    if (names.includes(at)) return `"${at}" is a file, so nothing can go inside it.`;
  return '';
}

/** Whether `path` names a folder of the workspace. @param {Workspace} work @param {string} path */
export const isFolder = (work, path) =>
  folderSet(Object.keys(work.files), work.folders ?? []).has(path) && !(path in work.files);

/** The folders that still have nothing in them. @param {Record<string, string>} files @param {Iterable<string>} folders */
function bare(files, folders) {
  const list = [...new Set(folders)];
  const paths = Object.keys(files);
  return list.filter(
    (f) => !paths.some((p) => under(p, f)) && !list.some((o) => o !== f && o.startsWith(f + '/')),
  );
}

/**
 * The workspace with a new file, or a new empty folder, at `path`. A file brings its folders
 * into being; the folders it lands in are no longer empty.
 * @param {Workspace} work @param {string} path @param {boolean} folder @param {string} [text]
 * @returns {Workspace}
 */
export function added(work, path, folder, text = '') {
  const files = folder ? work.files : { ...work.files, [path]: text };
  const folders = bare(files, folder ? [...(work.folders ?? []), path] : (work.folders ?? []));
  return { ...work, files, folders, active: folder ? work.active : path };
}

/**
 * The workspace with the file or folder at `from` moved to `to`, every path under a folder
 * following it and the order of the files kept.
 * @param {Workspace} work @param {string} from @param {string} to
 * @returns {Workspace}
 */
export function moved(work, from, to) {
  /** @param {string} p */
  const go = (p) => (under(p, from) ? to + p.slice(from.length) : p);
  const files = Object.fromEntries(Object.entries(work.files).map(([n, t]) => [go(n), t]));
  return {
    ...work,
    files,
    folders: bare(files, (work.folders ?? []).map(go)),
    active: go(work.active),
  };
}

/**
 * The workspace without the file or folder at `path` (and everything in a folder). Its open
 * file becomes the first one left when that was removed.
 * @param {Workspace} work @param {string} path
 * @returns {Workspace}
 */
export function removed(work, path) {
  const files = Object.fromEntries(Object.entries(work.files).filter(([n]) => !under(n, path)));
  const names = Object.keys(files);
  return {
    ...work,
    files,
    folders: bare(
      files,
      (work.folders ?? []).filter((f) => !under(f, path)),
    ),
    active: work.active in files ? work.active : (names[0] ?? work.active),
  };
}

/** Whether removing `path` would leave no file. @param {Workspace} work @param {string} path */
export const removesAll = (work, path) => Object.keys(work.files).every((n) => under(n, path));

/** How many files lie under `path` and whether any has text. @param {Workspace} work @param {string} path */
export function holds(work, path) {
  const names = Object.keys(work.files).filter((n) => under(n, path));
  return { count: names.length, text: names.some((n) => work.files[n] !== '') };
}
