// @ts-check
// Jacket API docs. The pages read fine without this; it adds the theme button, search, the
// version menu, Copy, and Run (which compiles the example in your browser).
(function () {
  'use strict';
  /**
   * @typedef {{ l: Element, b: Element, u: HTMLElement, user: boolean | null, seen: boolean, open: boolean,
   *   y: number, h: number }} Group
   * An outline list that folds, with its toggle button, and where its guide-line mark runs.
   */
  /**
   * @typedef {{ a: HTMLAnchorElement, h: HTMLElement, g?: Group | null, item?: boolean }} Mark
   * An outline entry and the heading it points at.
   */
  /** @typedef {[string[], string[]]} Shape A signature as parameter types and return types. */
  /** @typedef {[number, string, string, string, string, Shape[], number, string?]} Row One item of search-index.json. */
  /**
   * @typedef {{
   *   module: string, title: string, name: string, kind: string, summary: string, sig: string,
   *   shapes: Shape[], experimental: boolean, native: boolean, generated: boolean, cat: number, folder?: string,
   *   lname: string, lpath: string, lsum: string,
   * }} Item  A search-index entry with the lowercase forms the search matches against.
   */
  /** @typedef {{ head: string, middle: string, tail: string, wrapped?: boolean, pad?: boolean }} Template */
  /**
   * @typedef {{ texts: string[], at: [number, number, number, number][] }} Hovers
   * The language server's hover text for each name of a program when the site was built.
   * @typedef {{ run: Template, open?: Template, playground: string, program?: string, hovers?: Hovers }} Parts
   * An example's program: the text around it, or for a block showing part of a program, that
   * program, whose lines around the part shown are the text around it.
   */
  /**
   * @typedef {{ result: { stdout?: string, stderr?: string, exitCode: number | null,
   *   diagnostics?: { severity: string }[], rendered?: string }, ms: number }} Ran
   * What the compile worker answers.
   */

  var root = document.documentElement;
  var base = document.body.getAttribute('data-base') || '/';
  var still = window.matchMedia('(prefers-reduced-motion: reduce)');
  // Opens a page of the site. Once the page swapper is set up it moves there in place.
  /** @type {(href: string) => void} */
  var navigate = location.assign.bind(location);

  // Pages have no trailing slash. An old link that has one lands on the 404 page, which sends it on.
  if (document.body.getAttribute('data-page') === '404.html') {
    var old = location.pathname;
    if (old.length > base.length && old.slice(-1) === '/' && old.indexOf(base) === 0) {
      location.replace(old.slice(0, -1) + location.search + location.hash);
      return;
    }
  }

  // Theme: system, light or dark, remembered in this browser.
  var KEY = 'jacket-docs-theme';
  var ORDER = ['system', 'light', 'dark'];
  var themeButton = document.getElementById('theme-toggle');
  function theme() {
    return root.getAttribute('data-theme') || 'system';
  }
  function labelTheme() {
    if (!themeButton) return;
    var text = 'Theme: ' + theme() + ' (click to change)';
    themeButton.setAttribute('aria-label', text);
    themeButton.title = text;
    var icon = document.querySelector('#theme-icon use');
    if (icon)
      icon.setAttribute(
        'href',
        /** @type {string} */ (icon.getAttribute('href')).split('#')[0] + '#' + theme(),
      );
  }
  if (themeButton) {
    labelTheme();
    themeButton.addEventListener('click', function () {
      var next = ORDER[(ORDER.indexOf(theme()) + 1) % ORDER.length];
      root.setAttribute('data-theme', next);
      try {
        if (next === 'system') localStorage.removeItem(KEY);
        else localStorage.setItem(KEY, next);
      } catch {
        /* private window or blocked storage: the choice lasts for this page only */
      }
      labelTheme();
    });
  }

  // Markup sets the viewport state before parsing the navigation; the blocking script after
  // it restores groups and scroll. Keep later reader changes when this deferred script arrives.
  var side = /** @type {HTMLDialogElement} */ (document.querySelector('dialog.side'));
  if (side) {
    window.addEventListener('pagehide', function () {
      try {
        var nav = side.querySelector('nav');
        var open = /** @type {string[]} */ (
          Array.prototype.map.call(side.querySelectorAll('details.nav-cat[open]'), function (d) {
            return d.getAttribute('data-key');
          })
        );
        sessionStorage.setItem(
          'jacket-docs-side',
          JSON.stringify({ k: nav && nav.getAttribute('data-nav'), t: side.scrollTop, o: open }),
        );
      } catch {
        /* storage is blocked: the sidebar starts fresh */
      }
    });
    setupDrawer(side);
  }

  // Beside the page the sidebar is a plain open dialog. On a phone it is a drawer: the header's
  // button opens it as a modal dialog, which traps focus, makes the page inert and closes on
  // Escape by itself. Choosing a link, a click outside it or the button again also close it.
  /** @param {HTMLDialogElement} drawer */
  function setupDrawer(drawer) {
    var button = document.getElementById('modules-btn');
    var wideQuery = matchMedia('(min-width: 900px)');
    var modal = function () {
      return drawer.matches(':modal');
    };
    /** @param {boolean} on */
    var lock = function (on) {
      root.classList.toggle('drawer-open', on);
      if (button) button.setAttribute('aria-expanded', String(on));
    };
    var open = function () {
      if (modal() || wideQuery.matches) return;
      if (drawer.open) drawer.close();
      drawer.showModal();
      lock(true);
      var here = /** @type {HTMLElement | null} */ (
        drawer.querySelector('[aria-current="page"]') || drawer.querySelector('a')
      );
      if (!here) return;
      var group = here.closest('details.nav-cat');
      if (group) /** @type {HTMLDetailsElement} */ (group).open = true;
      here.focus({ preventScroll: true });
      here.scrollIntoView({ block: 'center', behavior: 'instant' });
    };
    // The sheet slides away before the dialog closes; under reduced motion there is no animation
    // and it closes at once. `now` skips the slide where nothing is on screen to watch it.
    /** @param {boolean} [now] */
    var close = function (now) {
      lock(false);
      if (!modal() || (!now && drawer.classList.contains('closing'))) return;
      var finish = function () {
        drawer.classList.remove('closing');
        if (modal()) drawer.close();
      };
      if (now) return finish();
      drawer.classList.add('closing');
      Promise.all(
        drawer.getAnimations({ subtree: true }).map(function (a) {
          return a.finished;
        }),
      ).then(finish, finish);
    };
    // Escape slides it away too, instead of the browser's instant close.
    drawer.addEventListener('cancel', function (e) {
      e.preventDefault();
      close();
    });
    if (button)
      button.addEventListener('click', function () {
        if (modal()) close();
        else open();
      });
    // Escape and every other way the browser closes it.
    drawer.addEventListener('close', function () {
      drawer.classList.remove('closing');
      lock(false);
      if (button && !wideQuery.matches) button.focus();
    });
    // The page behind a modal dialog is inert, so a click outside the drawer is reported on the
    // document or, in some browsers, on the dialog itself when it lands on the backdrop.
    document.addEventListener('click', function (e) {
      if (!modal()) return;
      var target = /** @type {Node | null} */ (e.target);
      if (target === button || (button && target && button.contains(target))) return;
      if (target === drawer) {
        var r = drawer.getBoundingClientRect();
        if (
          e.clientX >= r.left &&
          e.clientX <= r.right &&
          e.clientY >= r.top &&
          e.clientY <= r.bottom
        )
          return;
        close();
      } else if (!target || !drawer.contains(target)) {
        close();
      } else if (ancestor(e, 'a[href]')) {
        // The link's own navigation follows; the page must already be free to scroll.
        close();
      }
    });
    // Beside the page the sidebar is always open, where nothing could open it again.
    wideQuery.addEventListener('change', function (e) {
      if (e.matches) {
        close(true);
        if (!drawer.open) drawer.show();
      } else if (drawer.open) {
        drawer.close();
      }
    });
  }

  function sideGroups() {
    Array.prototype.forEach.call(document.querySelectorAll('.nav-cat'), function (d, i) {
      var summary = d.querySelector('summary'),
        list = d.querySelector('.nav-list');
      list.id = 'nav-group-' + i;
      summary.setAttribute('aria-controls', list.id);
      function state() {
        summary.setAttribute('aria-expanded', String(d.open));
      }
      d.addEventListener('toggle', state);
      state();
    });
  }
  sideGroups();

  // The outline on the right marks every item on screen. Its item lists fold like the
  // sidebar's groups: lists with a section on screen are open, the rest closed, and a list
  // the reader opened stays open. Without JS every list is open. `signal` ends its listeners
  // when another page is swapped in.
  // Places a list's guide-line mark at its current span.
  /** @param {Group} g */
  function bar(g) {
    g.u.style.setProperty('--bar-y', g.y + 'px');
    g.u.style.setProperty('--bar-h', String(g.h));
  }

  /** @param {AbortSignal} signal */
  function outline(signal) {
    var toc = document.querySelectorAll('.toc a[href^="#"]');
    if (toc.length) {
      var marks = /** @type {Mark[]} */ (
        Array.prototype.map.call(toc, function (/** @type {HTMLAnchorElement} */ a) {
          return {
            a: a,
            h: /** @type {HTMLElement} */ (
              document.getElementById(/** @type {string} */ (a.getAttribute('href')).slice(1))
            ),
          };
        })
      ).filter(function (m) {
        return m.h;
      });
      // Each mark knows its group, so a scroll touches only what is on screen, never the whole
      // outline: big modules have thousands of entries.
      /** @type {Group[]} */
      var groups = [];
      /** @param {Group} g */
      var setOpen = function (g) {
        var open = g.user === null ? g.seen : g.user;
        if (open === g.open) return;
        g.open = open;
        g.l.classList.toggle('open', open);
        g.b.setAttribute('aria-expanded', String(open));
        moved = true;
      };
      /** @type {Map<Element, Group>} */
      var groupOf = new Map();
      Array.prototype.forEach.call(document.querySelectorAll('.toc li.items'), function (l) {
        var head = l.previousElementSibling;
        if (!head || head.classList.contains('items')) return;
        var list = l.querySelector('ul');
        // early.js added the button and opened the lists on screen.
        var b = head.querySelector('.tog');
        if (!b) return;
        var open = l.classList.contains('open');
        /** @type {Group} */
        var g = { l: l, b: b, u: list, user: null, seen: open, open: open, y: 0, h: 0 };
        b.addEventListener('click', function () {
          g.user = !g.open;
          setOpen(g);
        });
        groupOf.set(head, g);
        Array.prototype.forEach.call(list.children, function (li) {
          groupOf.set(li, g);
        });
        groups.push(g);
      });
      marks.forEach(function (m) {
        var li = /** @type {HTMLLIElement} */ (m.a.closest('li'));
        m.g = groupOf.get(li) || null;
        // A heading with no list under it (a guide's outline) is an item too; a heading with a
        // list only opens it.
        m.item = !m.g || /** @type {Node} */ (li.parentNode).parentNode === m.g.l;
      });
      var rail = /** @type {HTMLElement} */ (document.querySelector('.toc'));
      var from = -1,
        to = -1,
        first = true,
        moved = false;
      var pending = false;
      /** Lists whose guide line is marked. @type {Group[]} */
      var lit = [];
      // The first mark whose heading is below y (marks follow the page order).
      /** @param {number} y */
      var below = function (y) {
        var lo = 0,
          hi = marks.length;
        while (lo < hi) {
          var mid = (lo + hi) >> 1;
          if (marks[mid].h.getBoundingClientRect().top > y) hi = mid;
          else lo = mid + 1;
        }
        return lo;
      };
      // The rail scroll that puts entries a..b in its middle.
      /** @param {number} a @param {number} b */
      var centre = function (a, b) {
        var top = marks[a].a.getBoundingClientRect().top,
          end = marks[b].a.getBoundingClientRect().bottom;
        var r = rail.getBoundingClientRect();
        return Math.round(rail.scrollTop + (top + end) / 2 - (r.top + r.bottom) / 2);
      };
      // Keep the marked entries in the middle of the rail, gliding there as the page scrolls.
      /** @param {number} want */
      var glide = function (want) {
        if (Math.abs(want - rail.scrollTop) > 1)
          rail.scrollTo({ top: want, behavior: first || still.matches ? 'instant' : 'smooth' });
        first = false;
      };
      var mark = function () {
        pending = false;
        if (!marks.length) return;
        // Every section with some part on screen is marked. A section runs from its heading to
        // the next one in the outline; the sticky header covers the top 70px.
        var a = Math.max(0, below(70) - 1);
        var b = Math.max(a, below(window.innerHeight - 1) - 1);
        if (a === from && b === to) return;
        // Read where the rail should scroll before changing any class. Marking an entry never
        // moves the others, so these positions stay right, and the frame lays out only once.
        var want = centre(a, b);
        // Where each list's mark should run: from its first marked item to its last.
        /** @type {Map<Group, number[]>} */
        var spans = new Map();
        for (var k = a; k <= b; k++) {
          var mg = marks[k].g;
          if (!mg || !marks[k].item) continue;
          var top = marks[k].a.offsetTop,
            end = top + marks[k].a.offsetHeight;
          var span = spans.get(mg);
          if (span) span[1] = end;
          else spans.set(mg, [top, end]);
        }
        moved = false;
        /** @type {Group[]} */
        var seen = [];
        var i;
        for (i = from; i >= 0 && i <= to; i++) {
          if (i < a || i > b) {
            marks[i].a.classList.remove('active');
            var gone = marks[i].g;
            if (gone) gone.seen = false;
          }
        }
        if (from >= 0) marks[from].a.removeAttribute('aria-current');
        for (i = a; i <= b; i++) {
          // Only item names are coloured; headings just open their lists.
          if (marks[i].item) marks[i].a.classList.add('active');
          var shown = marks[i].g;
          if (shown) {
            shown.seen = true;
            seen.push(shown);
          }
        }
        marks[a].a.setAttribute('aria-current', 'location');
        for (i = from; i >= 0 && i <= to; i++) {
          var g = marks[i].g;
          // A list the reader closed opens again once they have moved on and come back.
          if (g && !g.seen && g.user === false) g.user = null;
          if (g) setOpen(g);
        }
        seen.forEach(setOpen);
        // A mark grows and shrinks toward the items it gains or loses. A list the page left
        // behind shrinks to the edge the reading moved past.
        var down = a > from;
        lit.forEach(function (left) {
          if (spans.has(left)) return;
          if (down) left.y += left.h;
          left.h = 0;
          bar(left);
        });
        lit = [];
        spans.forEach(function (range, listed) {
          listed.y = range[0];
          listed.h = range[1] - range[0];
          bar(listed);
          lit.push(listed);
        });
        from = a;
        to = b;
        // Animate folding only after the first layout, so a page load doesn't show lists closing.
        if (!rail.classList.contains('ready'))
          requestAnimationFrame(function () {
            rail.classList.add('ready');
          });
        // A list opening or closing does move entries, so then the rail is placed a frame later.
        if (moved)
          requestAnimationFrame(function () {
            glide(centre(from, to));
          });
        else glide(want);
      };
      window.addEventListener(
        'scroll',
        function () {
          if (!pending) {
            pending = true;
            requestAnimationFrame(mark);
          }
        },
        { passive: true, signal: signal },
      );
      mark();
    }
  }

  // Search.
  var input = /** @type {HTMLInputElement} */ (document.getElementById('search-q'));
  var box = /** @type {HTMLElement} */ (document.getElementById('search-results'));
  var spot = /** @type {HTMLDialogElement | null} */ (document.getElementById('search-dialog'));
  var ghost = spot && spot.querySelector('.spot-ghost');
  // The icon sprite, from the search icon the header already uses.
  var sprite = (function () {
    var use = document.querySelector('#search-open use');
    return use ? /** @type {string} */ (use.getAttribute('href')).split('#')[0] : '';
  })();
  /** @param {string} id @param {string} cls */
  function spriteIcon(id, cls) {
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('class', cls);
    svg.setAttribute('aria-hidden', 'true');
    var use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
    use.setAttribute('href', sprite + '#' + id);
    svg.appendChild(use);
    return svg;
  }
  /** What a hit is called where the query can complete it: `Module.name` once the query has a dot. @param {Item} it @param {string} q */
  function completes(it, q) {
    var full = it.kind === 'module' ? it.title : it.title + '.' + it.name;
    var name = q.indexOf('.') >= 0 || it.kind === 'module' ? full : it.name;
    return name.toLowerCase().indexOf(q.toLowerCase()) === 0 ? name : '';
  }
  // The rest of the picked hit's name, grey behind what was typed, like a system search bar. It
  // sits in the field's own text layer, so typing more never moves it.
  function paintGhost() {
    if (!ghost) return;
    ghost.textContent = '';
    var q = input.value;
    var it = picked >= 0 ? hits[picked] : null;
    var name = it && q && !/\s|->/.test(q) ? completes(it, q) : '';
    if (!it || !name || input.scrollWidth > input.clientWidth) return;
    ghost.appendChild(el('span', 'typed', q));
    ghost.appendChild(el('span', 'rest', name.slice(q.length)));
    ghost.appendChild(el('span', 'where', ' — ' + (it.kind === 'module' ? 'module' : it.title)));
  }
  var searchOpener = document.getElementById('search-open');
  /** @type {Item[] | null} */
  var items = null;
  /** @type {string[][]} */
  var cats = [];
  /** @type {Promise<Item[]> | null} */
  var loading = null;
  /** @type {Item[]} */
  var hits = [];
  var picked = -1;
  // Which search is current; a lookup that finishes after the box closed or the text changed is stale.
  var current = 0;
  /** @type {Record<string, boolean>} */
  var BUILTIN = {};
  'int float float32 float64 bool string void Type Any s8 s16 s32 s64 u8 u16 u32 u64 s128 u128 code Code'
    .split(' ')
    .forEach(function (n) {
      BUILTIN[n] = true;
    });

  /** @param {string} cls @param {string} label */
  function dot(cls, label) {
    var d = el('span', 'dot ' + cls, '');
    d.title = label;
    d.setAttribute('role', 'img');
    d.setAttribute('aria-label', label);
    d.appendChild(el('span', 'sr', label));
    return d;
  }
  /** @param {Item} it */
  function hrefOf(it) {
    if (it.kind === 'module') return base + 'api/' + it.module;
    if (it.folder) return base + 'api/' + it.module + '/' + it.folder;
    return (
      base +
      'api/' +
      it.module +
      '/' +
      it.name.replace(/[^A-Za-z0-9_]/g, function (c) {
        return '-' + ('0' + c.charCodeAt(0).toString(16)).slice(-2);
      })
    );
  }
  function load() {
    if (!loading) {
      loading = fetch(base + 'search-index.json')
        .then(function (r) {
          return r.json();
        })
        .then(function (/** @type {{ cats?: string[][], modules: string[], items: Row[] }} */ d) {
          cats = d.cats || [];
          items = d.items.map(function (/** @type {Row} */ r) {
            var module = d.modules[r[0]];
            var title = /** @type {string} */ (module.split('/').pop());
            return {
              module: module,
              title: title,
              name: r[1],
              kind: r[2],
              summary: r[3],
              sig: r[4],
              shapes: r[5],
              experimental: (r[6] & 1) === 1,
              native: (r[6] & 2) === 2,
              generated: (r[6] & 4) === 4,
              cat: (r[6] >> 3) - 1,
              folder: r[7],
              // A module's row has no name; it is found by its own, the last part of its path.
              lname: (r[1] || title).toLowerCase(),
              lpath: (title + '.' + r[1]).toLowerCase(),
              lsum: r[3].toLowerCase(),
            };
          });
          return /** @type {Item[]} */ (items);
        });
    }
    return loading;
  }
  /** @param {string} type */
  function norm(type) {
    return type
      .replace(/^[a-z_][a-z0-9_]*\s*:\s*/i, '')
      .replace(/\s+/g, '')
      .toLowerCase();
  }
  /** @param {string} text */
  function typesOf(text) {
    text = text.trim().replace(/^\(/, '').replace(/\)$/, '');
    if (!text) return [];
    return text.split(',').map(norm).filter(Boolean);
  }
  /** @param {string[]} have @param {string[]} wanted */
  function contains(have, wanted) {
    var rest = have.slice();
    return wanted.every(function (w) {
      var at = rest.indexOf(w);
      if (at < 0) return false;
      rest.splice(at, 1);
      return true;
    });
  }
  /** @param {string} query */
  function bySignature(query) {
    var cut = query.indexOf('->');
    var want = typesOf(query.slice(0, cut));
    var ret = typesOf(query.slice(cut + 2));
    /** @type {{ it: Item, score: number }[]} */
    var out = [];
    /** @type {Item[]} */ (items).forEach(function (it) {
      if (it.kind !== 'proc') return;
      var best = -1;
      it.shapes.forEach(function (s) {
        if (!contains(s[0], want) || !contains(s[1], ret)) return;
        var exact =
          (want.length === 0 || s[0].length === want.length ? 1 : 0) +
          (ret.length === 0 || s[1].length === ret.length ? 1 : 0);
        best = Math.max(best, exact);
      });
      if (best >= 0) out.push({ it: it, score: best });
    });
    out.sort(function (a, b) {
      return (
        (a.it.native ? 1 : 0) - (b.it.native ? 1 : 0) ||
        b.score - a.score ||
        a.it.name.length - b.it.name.length ||
        (a.it.lpath < b.it.lpath ? -1 : 1)
      );
    });
    return out.map(function (o) {
      return o.it;
    });
  }
  /** @param {string} query */
  function byName(query) {
    var terms = query.toLowerCase().split(/\s+/).filter(Boolean);
    /** @type {{ it: Item, score: number }[]} */
    var out = [];
    /** @type {Item[]} */ (items).forEach(function (it) {
      var score = 0;
      for (var i = 0; i < terms.length; i++) {
        var t = terms[i];
        var s = 0;
        var at = it.lname.indexOf(t);
        var after = it.lname.charAt(at + t.length);
        // A whole word of the name (`time` in `time_of_day`) beats letters it shares (`timeval32`).
        if (it.lname === t) s = 1000;
        else if (at === 0) s = after === '_' ? 900 : 800;
        else if (at > 0) s = it.lname.indexOf('_' + t) >= 0 ? 700 : 600;
        else if (it.lpath.indexOf(t) >= 0) s = 400;
        else if (it.lsum.indexOf(t) >= 0) s = 100;
        if (!s) return;
        // Items of the module the term names come before other modules' matches of the same kind.
        if (it.title.toLowerCase() === t) s += 50;
        score += s;
      }
      if (it.kind === 'module') score += 50;
      // Native bindings come after the library's own API that matches as well.
      if (it.native) score = Math.floor(score / 4);
      out.push({ it: it, score: score });
    });
    out.sort(function (a, b) {
      return (
        b.score - a.score ||
        a.it.name.length - b.it.name.length ||
        (a.it.lpath < b.it.lpath ? -1 : 1)
      );
    });
    return out.map(function (o) {
      return o.it;
    });
  }
  /**
   * The nearest element at or above an event's target that matches `selector`.
   * @param {Event} e
   * @param {string} selector
   */
  function ancestor(e, selector) {
    return e.target instanceof Element ? e.target.closest(selector) : null;
  }
  /**
   * @template {keyof HTMLElementTagNameMap} K
   * @param {K} tag
   * @param {string} [cls]
   * @param {string} [text]
   * @returns {HTMLElementTagNameMap[K]}
   */
  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }
  // A procedure's signature coloured like the one on its page: parameter names, builtin types,
  // and the library's types as links to the declarations the compiler resolved them to. The index
  // writes a link as \u0001Module/item\u0002Name\u0003.
  /** @param {Item} it */
  function sigNodes(it) {
    var out = document.createDocumentFragment();
    var text = it.sig;
    if (it.kind !== 'proc') {
      out.appendChild(document.createTextNode(text));
      return out;
    }
    // oxlint-disable no-control-regex -- the index marks a link with U+0001, U+0002 and U+0003
    var re =
      /\u0001([^\u0002]*)\u0002([^\u0003]*)\u0003|"(?:[^"\\]|\\.)*"|[A-Za-z_][A-Za-z0-9_]*|\s+|[\s\S]/g;
    // oxlint-enable no-control-regex
    // Polymorphic names (`$T`) are types wherever they appear in the signature.
    /** @type {Record<string, boolean>} */
    var poly = {};
    text.replace(/\$([A-Za-z_][A-Za-z0-9_]*)/g, function (_, /** @type {string} */ n) {
      poly[n] = true;
      return _;
    });
    var m,
      prev = '',
      plain = '';
    function flush() {
      if (plain) {
        out.appendChild(document.createTextNode(plain));
        plain = '';
      }
    }
    while ((m = re.exec(text))) {
      var t = m[0];
      if (m[1] !== undefined) {
        flush();
        var a = el('span', 'ty', m[2]);
        out.appendChild(a);
        prev = m[2];
        continue;
      }
      if (/^[A-Za-z_]/.test(t) && prev !== '.') {
        var named =
          /^\s*:/.test(text.slice(re.lastIndex)) && (prev === '(' || prev === ',' || prev === '$');
        var cls = named ? 'pname' : BUILTIN[t] || poly[t] ? 'ty' : '';
        if (cls) {
          flush();
          out.appendChild(el('span', cls, t));
        } else plain += t;
      } else {
        plain += t;
      }
      if (!/^\s+$/.test(t)) prev = t;
    }
    flush();
    return out;
  }
  function show() {
    box.textContent = '';
    if (!hits.length) {
      box.appendChild(el('div', 'empty', 'No matches.')).setAttribute('role', 'presentation');
    }
    hits.forEach(function (it, i) {
      var a = el('div', 'hit');
      a.id = 'hit-' + i;
      a.dataset.key = it.kind + ':' + it.title + '.' + it.name;
      a.setAttribute('role', 'option');
      a.setAttribute('aria-selected', i === picked ? 'true' : 'false');
      var name = el('span', 'path', it.kind === 'module' ? it.title : it.title + '.' + it.name);
      a.setAttribute(
        'aria-label',
        (it.kind === 'module' ? it.title : it.title + '.' + it.name) + ': ' + it.summary,
      );
      a.appendChild(spriteIcon('k-' + it.kind, 'kind k-' + it.kind));
      a.appendChild(el('code', '', '')).appendChild(name);
      // Flags are dots here, coloured like the badges on the pages; the word is the tooltip.
      if (it.native) a.appendChild(dot('foreign', 'Foreign: a binding to a native library'));
      if (it.generated)
        a.appendChild(dot('generated', 'Generated: declared by the text an #insert produced'));
      if (it.cat >= 0 && cats[it.cat]) a.appendChild(dot('cat-' + it.cat, cats[it.cat][1]));
      if (it.experimental) a.appendChild(dot('exp', 'Experimental: may change or go away'));
      // The signature column already says what procedures, types and constants are.
      if (it.kind === 'module') a.appendChild(el('span', 'what', 'module'));
      var sig = el('span', 'hit-sig');
      sig.appendChild(sigNodes(it));
      a.appendChild(sig);
      if (i === picked) a.appendChild(spriteIcon('enter', 'go'));
      box.appendChild(a);
    });
    var tips = el('div', 'tips');
    ['↑↓ to move', '↵ to open', 'tab to complete', 'type -> bool to search by return type'].forEach(
      function (t) {
        tips.appendChild(el('span', '', t));
      },
    );
    tips.setAttribute('role', 'presentation');
    box.appendChild(tips);
    box.hidden = false;
    input.setAttribute('aria-expanded', 'true');
    if (picked >= 0) input.setAttribute('aria-activedescendant', 'hit-' + picked);
    else input.removeAttribute('aria-activedescendant');
    paintGhost();
  }
  /** Where each row sits before a redraw, by its key, and how tall the list is. */
  function measure() {
    /** @type {Record<string, number>} */
    var tops = {};
    box.querySelectorAll('.hit').forEach(function (h) {
      if (h instanceof HTMLElement) tops[h.dataset.key || ''] = h.offsetTop;
    });
    return { tops: tops, height: box.hidden ? 0 : box.offsetHeight };
  }
  // After a new query: rows that stay glide to their new places, new ones fade in a beat apart,
  // and the list grows or shrinks to its new height.
  /** @param {{ tops: Record<string, number>, height: number }} before */
  function settle(before) {
    if (still.matches) return;
    var ease = 'cubic-bezier(0.2, 0, 0, 1)';
    var height = box.offsetHeight;
    if (before.height !== height) {
      // No scrollbar while the list grows past rows it is about to fit.
      box.style.overflowY = 'hidden';
      box
        .animate([{ height: before.height + 'px' }, { height: height + 'px' }], {
          duration: 200,
          easing: ease,
        })
        .finished.then(
          function () {
            box.style.overflowY = '';
          },
          function () {
            box.style.overflowY = '';
          },
        );
    }
    box.querySelectorAll('.hit').forEach(function (h, i) {
      if (!(h instanceof HTMLElement)) return;
      var was = before.tops[h.dataset.key || ''];
      if (was === undefined) {
        h.animate(
          [
            { opacity: 0, transform: 'translateY(6px)' },
            { opacity: 1, transform: 'none' },
          ],
          { duration: 200, delay: Math.min(i, 8) * 15, easing: ease, fill: 'backwards' },
        );
      } else if (was !== h.offsetTop) {
        h.animate(
          [{ transform: 'translateY(' + (was - h.offsetTop) + 'px)' }, { transform: 'none' }],
          {
            duration: 200,
            easing: ease,
          },
        );
      }
    });
  }
  function hide() {
    current++;
    box.hidden = true;
    if (ghost) ghost.textContent = '';
    input.setAttribute('aria-expanded', 'false');
    input.removeAttribute('aria-activedescendant');
  }
  function update() {
    var q = input.value.trim();
    var mine = ++current;
    if (!q) {
      hits = [];
      picked = -1;
      hide();
      return;
    }
    load().then(function () {
      if (mine !== current) return;
      hits = (q.indexOf('->') >= 0 ? bySignature(q) : byName(q)).slice(0, 12);
      picked = hits.length ? 0 : -1;
      var before = measure();
      show();
      settle(before);
    });
  }
  // Search is a modal dialog over the dimmed page, opened from the header's button or a shortcut.
  // It fades away before closing, like the drawer, unless motion is reduced.
  function openSearch() {
    if (!spot) return;
    if (!spot.open) {
      spot.classList.remove('closing');
      spot.showModal();
      load();
    }
    input.focus();
    input.select();
  }
  // The dialog fades out while the page moves to the chosen hit.
  /** @param {Item} it */
  function openHit(it) {
    closeSearch();
    navigate(hrefOf(it));
  }
  function closeSearch() {
    if (!spot || !spot.open || spot.classList.contains('closing')) return;
    var dialog = spot;
    var finish = function () {
      dialog.classList.remove('closing');
      if (dialog.open) dialog.close();
    };
    dialog.classList.add('closing');
    Promise.all(
      dialog.getAnimations({ subtree: true }).map(function (a) {
        return a.finished;
      }),
    ).then(finish, finish);
  }
  if (input && box && spot) {
    var dialog = spot;
    if (searchOpener) searchOpener.addEventListener('click', openSearch);
    dialog.addEventListener('cancel', function (e) {
      e.preventDefault();
      closeSearch();
    });
    dialog.addEventListener('close', function () {
      dialog.classList.remove('closing');
    });
    // A click on the backdrop lands on the dialog itself, outside its box.
    dialog.addEventListener('click', function (e) {
      if (e.target !== dialog) return;
      var r = dialog.getBoundingClientRect();
      if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)
        closeSearch();
    });
    input.addEventListener('focus', load);
    input.addEventListener('input', update);
    input.addEventListener('keydown', function (e) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        if (!hits.length) return;
        e.preventDefault();
        picked = (picked + (e.key === 'ArrowDown' ? 1 : hits.length - 1)) % hits.length;
        show();
      } else if (
        (e.key === 'Tab' && !e.shiftKey) ||
        (e.key === 'ArrowRight' && input.selectionStart === input.value.length)
      ) {
        // Take the grey completion.
        var name = picked >= 0 && hits[picked] ? completes(hits[picked], input.value) : '';
        if (!name || name === input.value) return;
        e.preventDefault();
        input.value = name;
        update();
      } else if (e.key === 'Enter') {
        if (picked >= 0 && hits[picked]) {
          e.preventDefault();
          openHit(hits[picked]);
        }
      }
    });
    box.addEventListener('click', function (e) {
      var row = ancestor(e, '.hit');
      if (row && !ancestor(e, 'a') && hits[+row.id.slice(4)]) openHit(hits[+row.id.slice(4)]);
    });
    document.addEventListener('keydown', function (e) {
      // Ctrl K or ⌘K works anywhere, even while typing elsewhere; / only outside text fields.
      var chord = (e.key === 'k' || e.key === 'K') && (e.ctrlKey || e.metaKey) && !e.altKey;
      var slash = e.key === '/' && !e.ctrlKey && !e.metaKey && !e.altKey;
      if (!chord && !slash) return;
      var t = /** @type {HTMLElement | null} */ (e.target);
      if (
        slash &&
        t &&
        (t.tagName === 'INPUT' ||
          t.tagName === 'TEXTAREA' ||
          t.tagName === 'SELECT' ||
          t.isContentEditable)
      )
        return;
      e.preventDefault();
      openSearch();
    });
  }

  // Copy and Run.
  /** @type {Worker | null} */
  var worker = null;
  /** @type {Promise<{ engine: string, wasm: string, modules?: string }> | null} */
  var runtime = null;
  /** @type {Record<string, Promise<Parts>>} */
  var texts = {};
  // What an editable example holds, by its figure.
  /** @type {WeakMap<Element, () => string>} */
  var editors = new WeakMap();
  // What shows more of an example's program, up or down, by its figure.
  /** @type {WeakMap<Element, (up: boolean) => void>} */
  var more = new WeakMap();
  // What draws an example's text in the language server's colours and inlay hints, by its figure.
  /** @type {WeakMap<Element, (text: string, roles: Map<string, string>, hints: Map<string, string>) => void>} */
  var recolours = new WeakMap();
  /**
   * The language server's colours for names and its inlay hints, by `line:character` of `text`.
   * @typedef {{ text: string, roles: Map<string, string>, hints: Map<string, string> }} Colours
   */
  /**
   * The colours and hints drawn in a block's code as built, by the lines it shows.
   * @param {Element} code @param {string} text
   * @returns {Colours}
   */
  function coloursIn(code, text) {
    /** @type {Colours} */
    var out = { text: text, roles: new Map(), hints: new Map() };
    var line = 0;
    var column = 0;
    /** @param {Node} node */
    var walk = function (node) {
      for (var c = node.firstChild; c; c = c.nextSibling) {
        if (c instanceof Text) {
          for (var i = 0; i < c.data.length; i++)
            if (c.data.charAt(i) === '\n') {
              line++;
              column = 0;
            } else column++;
        } else if (c instanceof HTMLElement && !c.hidden) {
          if (c.classList.contains('ih')) out.hints.set(line + ':' + column, c.dataset.ih || '');
          else {
            if (/^[vftpem]$/.test(c.className)) out.roles.set(line + ':' + column, c.className);
            walk(c);
          }
        }
      }
    };
    walk(code);
    return out;
  }
  /** The line, from zero, of an offset into a text. @param {string} text @param {number} at */
  function lineOf(text, at) {
    return text.slice(0, at).split('\n').length - 1;
  }
  /**
   * Carries colours and hints over an edit to `text`: those of the lines it left alone stay, moved
   * with their lines, and those of the lines it touched go until the server colours them again.
   * @param {Colours} was @param {string} text
   * @returns {Colours}
   */
  function carried(was, text) {
    var before = was.text;
    var n = Math.min(before.length, text.length);
    var head = 0;
    while (head < n && before.charCodeAt(head) === text.charCodeAt(head)) head++;
    var tail = 0;
    while (
      tail < n - head &&
      before.charCodeAt(before.length - 1 - tail) === text.charCodeAt(text.length - 1 - tail)
    )
      tail++;
    var first = lineOf(before, head);
    var last = lineOf(before, before.length - tail);
    var shift = lineOf(text, text.length - tail) - last;
    /** @param {Map<string, string>} map */
    var move = function (map) {
      /** @type {Map<string, string>} */
      var out = new Map();
      map.forEach(function (value, key) {
        var at = key.indexOf(':');
        var l = +key.slice(0, at);
        if (l < first) out.set(key, value);
        else if (l > last) out.set(l + shift + key.slice(at), value);
      });
      return out;
    };
    return { text: text, roles: move(was.roles), hints: move(was.hints) };
  }
  function runtimeUrls() {
    if (!runtime) {
      runtime = fetch(base + 'runtime.json')
        .then(function (r) {
          return r.json();
        })
        .then(function (c) {
          return {
            engine: new URL(c.engine, new URL(base, location.href).href).href,
            wasm: new URL(c.wasm, new URL(base, location.href).href).href,
            modules: c.modules && new URL(c.modules, new URL(base, location.href).href).href,
          };
        });
    }
    return runtime;
  }
  // An example's program is stored as the parts around its text (examples/<id>.json), so the
  // text a reader edited can be put back in. `fill` is `Template::fill` of doctest.rs.
  /** @param {string} id */
  function parts(id) {
    if (!texts[id])
      texts[id] = fetch(base + 'examples/' + id + '.json').then(function (r) {
        return r.json();
      });
    return texts[id];
  }
  /** @param {Template} t @param {string} code */
  function fill(t, code) {
    var lines = code.replace(/\r/g, '').split('\n');
    if (lines[lines.length - 1] === '') lines.pop();
    var out = t.head;
    if (t.wrapped) {
      /** @type {string[]} */
      var body = [];
      lines.forEach(function (l) {
        if (/^\s*#(import|load)/.test(l)) out += l.replace(/^\s+/, '') + '\n';
        else body.push(l);
      });
      out += t.middle;
      body.forEach(function (l) {
        out += (l !== '' || t.pad ? '    ' : '') + l + '\n';
      });
    } else {
      lines.forEach(function (l) {
        out += l + '\n';
      });
      out += t.middle;
    }
    return out + t.tail;
  }
  // A block showing part of a program holds all of it, one `.ln` span a line, and hides the
  // lines outside the part shown. Which part that is, by figure, read from the page before a
  // reader's edit replaces the code: the edited text is never the text as built.
  /** @typedef {{ lines: string[], from: number, to: number, part: boolean }} Window */
  /** @type {WeakMap<Element, Window>} */
  var windows = new WeakMap();
  /**
   * The lines of its program an example shows: the program's lines (each with its line break)
   * and the part shown, `from` to `to` (not included), from zero. `part` is false for a block
   * that is its whole program.
   * @param {Element} figure
   * @returns {Window}
   */
  function windowOf(figure) {
    var known = windows.get(figure);
    if (known) return known;
    var spans = figure.querySelectorAll('pre.code > code > .ln');
    var text = /** @type {Element} */ (figure.querySelector('pre.code')).textContent || '';
    var all = text.split('\n');
    /** @type {Window} */
    var w = {
      lines: all.map(function (l, i) {
        return i < all.length - 1 ? l + '\n' : l;
      }),
      from: 0,
      to: all.length,
      part: false,
    };
    if (spans.length) {
      /** @type {string[]} */
      var lines = [];
      spans.forEach(function (l) {
        lines.push(l.textContent || '');
      });
      var from = 0;
      while (from < spans.length && spans[from].hasAttribute('hidden')) from++;
      var to = from;
      while (to < spans.length && !spans[to].hasAttribute('hidden')) to++;
      w = { lines: lines, from: from, to: to, part: true };
    }
    windows.set(figure, w);
    return w;
  }
  /** The text an example shows as built. @param {Element} figure */
  function shownText(figure) {
    var w = windowOf(figure);
    return w.lines.slice(w.from, w.to).join('').replace(/\n$/, '');
  }
  /**
   * The text around what an example shows: as built, or for part of a program, the program's
   * lines around the part shown now.
   * @param {Element} figure @param {Parts} p
   * @returns {Template}
   */
  function templateOf(figure, p) {
    var w = windowOf(figure);
    if (!w.part || p.program === undefined) return p.run;
    var lines = p.program.replace(/\n$/, '').split('\n');
    var head = lines.slice(0, w.from).join('\n');
    var tail = lines.slice(w.to).join('\n');
    return { head: head && head + '\n', middle: '', tail: tail && tail + '\n' };
  }
  /** @param {string} text */
  function base64url(text) {
    var bytes = new TextEncoder().encode(text),
      bin = '';
    for (var i = 0; i < bytes.length; i += 0x8000)
      bin += String.fromCharCode.apply(null, Array.from(bytes.subarray(i, i + 0x8000)));
    return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }

  // Editable examples: a textarea sits over the highlighted code and shows through it. The code
  // is coloured again as you type, by the same rules as highlight.rs (minus the links).
  /** @type {Record<string, string>} */
  var KW = {};
  /** @type {Record<string, string>} */
  var TY = {};
  'if else then for while return defer using struct enum enum_flags union cast xx inline break continue case remove true false null ifx push_context context operator interface'
    .split(' ')
    .forEach(function (w) {
      KW[w] = 'k';
    });
  'int float float32 float64 bool string void Type Any s8 s16 s32 s64 u8 u16 u32 u64 u128 s128 assert'
    .split(' ')
    .forEach(function (w) {
      TY[w] = 't';
    });
  /** @param {string} s */
  function escapeHtml(s) {
    return s
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }
  /**
   * `code` as HTML. `roles` gives the class of a name the language server knows, by its
   * `line:character` from zero; other names get the class `role` finds. `hints` are the server's
   * inlay hints by the same place, drawn as `.ih` spans before the text there.
   * @param {string} code @param {Map<string, string>} [roles] @param {Map<string, string>} [hints]
   */
  function highlight(code, roles, hints) {
    /** The offset where each line starts. */
    var starts = [0];
    if (roles || hints)
      for (var i = 0; i < code.length; i++) if (code[i] === '\n') starts.push(i + 1);
    /** The `line:character` of an offset. @param {number} at */
    var place = function (at) {
      var lo = 0;
      var hi = starts.length - 1;
      while (lo < hi) {
        var mid = (lo + hi + 1) >> 1;
        if (starts[mid] <= at) lo = mid;
        else hi = mid - 1;
      }
      return lo + ':' + (at - starts[lo]);
    };
    /** @param {number} at */
    var known = function (at) {
      return (roles && roles.get(place(at))) || '';
    };
    var re =
      /\/\/[^\n]*|"(?:[^"\\]|\\[\s\S])*"?|[#@][A-Za-z_][A-Za-z0-9_]*|\d(?:[A-Za-z0-9_]|\.(?!\.))*|[A-Za-z_][A-Za-z0-9_]*|[\s\S]/g;
    // For each open brace, the class of the names declared directly in it (`p` in a struct or
    // union body, `e` in an enum's), as `highlight.rs` tracks it; `body` is the next brace's.
    /** @type {string[]} */
    var bodies = [];
    var body = '';
    // The next brace opens an `#if` or `else` block, which declares what the brace around it does.
    var conditional = false;
    var parens = 0;
    /** The class of a name the body around it declares. @param {number} at @param {string} m */
    var member = function (at, m) {
      var inside = bodies.length ? bodies[bodies.length - 1] : '';
      if (!inside || parens) return '';
      var after = code.slice(at + m.length).replace(/^[ \t]+/, '');
      if (after.charAt(0) === ':') return inside;
      var alone = /[{;]\s*$/.test(code.slice(Math.max(0, at - 200), at)) && /^[;}]/.test(after);
      return inside === 'e' && alone ? 'e' : '';
    };
    return code.replace(re, function (m, at) {
      var first = m.charAt(0);
      if (m === 'struct' || m === 'union') body = 'p';
      else if (m === 'enum' || m === 'enum_flags') body = 'e';
      else if (m === 'else' || /^#(if|else)/.test(m)) conditional = true;
      else if (m === '{') {
        bodies.push(body || (conditional && bodies.length ? bodies[bodies.length - 1] : ''));
        conditional = false;
      } else if (m === '}') bodies.pop();
      else if (m === '(') parens++;
      else if (m === ')') parens = Math.max(0, parens - 1);
      if (m === '{' || m === ';') body = '';
      if (m === ';') conditional = false;
      var cls =
        first === '/' && m.charAt(1) === '/'
          ? 'c'
          : first === '"'
            ? 's'
            : first === '#' && m.length > 1
              ? 'd'
              : first === '@' && m.length > 1
                ? 'a'
                : /^\d/.test(m)
                  ? 'n'
                  : KW[m] ||
                    TY[m] ||
                    (/^[A-Za-z_]/.test(m) &&
                      (known(at) ||
                        member(at, m) ||
                        role(m, code.slice(at + m.length, at + m.length + 200))));
      var hint = hints && hints.get(place(at));
      var before = hint ? '<span class="ih" data-ih="' + escapeHtml(hint) + '"></span>' : '';
      return (
        before + (cls ? '<span class="' + cls + '">' + escapeHtml(m) + '</span>' : escapeHtml(m))
      );
    });
  }
  // The class of a name from what follows it, as the build-time highlighter gives it: `f` for a
  // procedure declared or called, `t` for a struct, enum or union declared or a polymorphic type
  // instantiated (`Box(T)`), `v` for any other name declared or assigned to, and none for a plain
  // use.
  /** @param {string} name @param {string} after */
  function role(name, after) {
    if (after.charAt(0) === '(') return /^[A-Z]/.test(name) ? 't' : 'f';
    var rest = after.replace(/^[ \t]+/, '');
    var assigns = /^(?:=(?![=>])|(?:[-+*/%|&^]|<<|>>)=)/;
    var list = /^(?:\s*,\s*[A-Za-z_][A-Za-z0-9_]*)+\s*([:=+\-*/%|&^<>][\s\S]*)$/.exec(rest);
    if (list && (list[1].charAt(0) === ':' || assigns.test(list[1]))) rest = list[1];
    if (rest.slice(0, 2) !== '::') return rest.charAt(0) === ':' || assigns.test(rest) ? 'v' : '';
    var value = rest.slice(2).replace(/^[ \t]+/, '');
    var word = (/^[A-Za-z0-9_]*/.exec(value) || [''])[0];
    if (word === 'struct' || word === 'enum' || word === 'enum_flags' || word === 'union')
      return 't';
    return word === 'inline' || word === 'no_inline' || value.charAt(0) === '(' ? 'f' : 'v';
  }
  window.jacketHighlight = highlight;
  window.jacketCarried = carried;
  // Where a code block draws its text, measured from the page's own layout so it holds at any
  // width, with long lines wrapped and inlay hints (`.ih`) drawn between the characters. The text
  // is the block's text nodes in order, less those in hidden elements (lines a block leaves out)
  // and in hints, so offsets into it are offsets into the editor's text.
  /**
   * @typedef {{ nodes: Text[], starts: number[], text: string }} TextMap
   * @typedef {{ map: TextMap | null, seen: MutationObserver }} Layout
   */
  /** @type {WeakMap<HTMLElement, Layout>} */
  var layouts = new WeakMap();
  /** The text of a code block and where each of its text nodes starts. @param {HTMLElement} pre */
  function textMap(pre) {
    var known = layouts.get(pre);
    if (!known) {
      known = { map: null, seen: new MutationObserver(function () {}) };
      known.seen.observe(pre, {
        childList: true,
        subtree: true,
        characterData: true,
        attributes: true,
        attributeFilter: ['hidden'],
      });
      layouts.set(pre, known);
    }
    // The records are taken at once, so a change made in this task is seen before it is measured.
    if (known.seen.takeRecords().length) known.map = null;
    if (!known.map) {
      /** @type {TextMap} */
      var map = { nodes: [], starts: [], text: '' };
      var pieces = /** @type {string[]} */ ([]);
      var at = 0;
      /** @param {Node} node */
      var walk = function (node) {
        for (var c = node.firstChild; c; c = c.nextSibling) {
          if (c instanceof Text) {
            map.nodes.push(c);
            map.starts.push(at);
            pieces.push(c.data);
            at += c.data.length;
          } else if (c instanceof HTMLElement && !c.hidden && !c.classList.contains('ih')) walk(c);
        }
      };
      walk(pre);
      map.text = pieces.join('');
      known.map = map;
    }
    return known.map;
  }
  /**
   * The text node and offset in it of an offset into the text: the node it starts, or for the end
   * of a range (`end`), the node it ends.
   * @param {TextMap} map @param {number} offset @param {boolean} end
   * @returns {[Text, number]}
   */
  function nodeAt(map, offset, end) {
    var lo = 0;
    var hi = map.nodes.length - 1;
    while (lo < hi) {
      var mid = (lo + hi + 1) >> 1;
      if (end ? map.starts[mid] < offset : map.starts[mid] <= offset) lo = mid;
      else hi = mid - 1;
    }
    var node = map.nodes[lo];
    return [node, Math.max(0, Math.min(node.data.length, offset - map.starts[lo]))];
  }
  /**
   * Where a block's first row starts on the screen, scroll included, and its line height.
   * @param {HTMLElement} pre
   */
  function contentBox(pre) {
    var style = getComputedStyle(pre);
    var frame = pre.getBoundingClientRect();
    return {
      left: frame.left + pre.clientLeft + parseFloat(style.paddingLeft) - pre.scrollLeft,
      top: frame.top + pre.clientTop + parseFloat(style.paddingTop) - pre.scrollTop,
      height: parseFloat(style.lineHeight) || (parseFloat(style.fontSize) || 13) * 1.6,
    };
  }
  /**
   * The rows of the block's text from `from` to `to`, on the screen and top to bottom: one per row
   * the text is drawn on. A row's top and height are its line box's.
   * @param {HTMLElement} pre @param {number} from @param {number} to
   * @returns {CodeRow[]}
   */
  function rowsOf(pre, from, to) {
    var map = textMap(pre);
    /** @type {CodeRow[]} */
    var out = [];
    if (!map.nodes.length || to <= from) return out;
    var start = nodeAt(map, from, false);
    var end = nodeAt(map, to, true);
    var range = document.createRange();
    range.setStart(start[0], start[1]);
    range.setEnd(end[0], end[1]);
    var c = contentBox(pre);
    var rects = range.getClientRects();
    for (var i = 0; i < rects.length; i++) {
      var r = rects[i];
      if (!r.width) continue;
      // Rows are a line height apart, so a rect's row is the one its middle falls in.
      var top =
        c.top + Math.round((r.top + r.height / 2 - c.top - c.height / 2) / c.height) * c.height;
      var row = null;
      for (var j = 0; j < out.length; j++) if (out[j].top === top) row = out[j];
      if (row) {
        row.left = Math.min(row.left, r.left);
        row.right = Math.max(row.right, r.right);
      } else out.push({ left: r.left, right: r.right, top: top, height: c.height });
    }
    out.sort(function (a, b) {
      return a.top - b.top;
    });
    return out;
  }
  /**
   * Where a caret at `offset` is drawn, on the screen: the left of the character after it, on that
   * character's row, else the right of the one before it. An empty line has no characters, so its
   * row is counted down from the last character above it.
   * @param {HTMLElement} pre @param {number} offset
   */
  function spotAt(pre, offset) {
    var text = textMap(pre).text;
    var c = contentBox(pre);
    var next = text.charAt(offset);
    var rows = next && next !== '\n' ? rowsOf(pre, offset, offset + 1) : [];
    if (rows.length) return { left: rows[0].left, top: rows[0].top, height: c.height };
    if (offset > 0 && text.charAt(offset - 1) !== '\n') {
      rows = rowsOf(pre, offset - 1, offset);
      var last = rows[rows.length - 1];
      if (last) return { left: last.right, top: last.top, height: c.height };
    }
    var p = Math.min(offset, text.length) - 1;
    var below = 0;
    while (p >= 0 && text.charAt(p) === '\n') {
      p--;
      below++;
    }
    rows = p >= 0 ? rowsOf(pre, p, p + 1) : [];
    var top = rows.length ? rows[rows.length - 1].top + below * c.height : c.top + below * c.height;
    return { left: c.left, top: top, height: c.height };
  }
  /**
   * The rows of the line holding `offset`: the top of its first, and the height of all of them.
   * @param {HTMLElement} pre @param {number} offset
   */
  function lineBoxAt(pre, offset) {
    var text = textMap(pre).text;
    var start = text.lastIndexOf('\n', offset - 1) + 1;
    var end = text.indexOf('\n', offset);
    var first = spotAt(pre, start);
    var last = spotAt(pre, end < 0 ? text.length : end);
    return { top: first.top, height: last.top + last.height - first.top };
  }
  /**
   * How many rows each of the block's first `count` lines takes: more than one where it wraps.
   * @param {HTMLElement} pre @param {number} count
   */
  function rowCounts(pre, count) {
    var text = textMap(pre).text;
    var c = contentBox(pre);
    /** @type {number[]} */
    var out = [];
    // A block drawn in as many rows as it has lines wraps none, and needs no line measured.
    var end = spotAt(pre, text.length);
    if (Math.round((end.top - c.top) / c.height) + 1 <= count) {
      for (var n = 0; n < count; n++) out.push(1);
      return out;
    }
    var at = 0;
    var top = c.top;
    for (var i = 0; i < count; i++) {
      var stop = text.indexOf('\n', at);
      if (stop < 0 || i === count - 1) {
        var last = spotAt(pre, stop < 0 ? text.length : stop);
        out.push(Math.max(1, Math.round((last.top - top) / c.height) + 1));
        break;
      }
      var next = spotAt(pre, stop + 1).top;
      out.push(Math.max(1, Math.round((next - top) / c.height)));
      top = next;
      at = stop + 1;
    }
    while (out.length < count) out.push(1);
    return out;
  }
  /**
   * The offset nearest a point on the screen, out of the block's first `length` characters: on
   * the row the point is on (or the nearest), the nearest gap between characters.
   * @param {HTMLElement} pre @param {number} x @param {number} y @param {number} length
   */
  function offsetNear(pre, x, y, length) {
    var n = Math.min(length, textMap(pre).text.length);
    // Carets are in reading order: by row, then left to right in a row.
    var lo = 0;
    var hi = n;
    while (lo < hi) {
      var mid = (lo + hi + 1) >> 1;
      if (spotAt(pre, mid).top <= y) lo = mid;
      else hi = mid - 1;
    }
    var top = spotAt(pre, lo).top;
    var first = 0;
    var b = lo;
    while (first < b) {
      var m = (first + b) >> 1;
      if (spotAt(pre, m).top >= top) b = m;
      else first = m + 1;
    }
    // The first caret of the row at or right of the point, or the one before it if that is nearer.
    var a = first;
    b = lo;
    while (a < b) {
      var k = (a + b) >> 1;
      if (spotAt(pre, k).left >= x) b = k;
      else a = k + 1;
    }
    if (a > first && x - spotAt(pre, a - 1).left < spotAt(pre, a).left - x) a--;
    return a;
  }
  /**
   * The offset of the character drawn under a point, or -1 off the text and on an inlay hint.
   * @param {HTMLElement} pre @param {number} x @param {number} y @param {number} length
   */
  function charAt(pre, x, y, length) {
    var near = offsetNear(pre, x, y, length);
    for (var at = Math.max(0, near - 1); at <= near && at < length; at++) {
      var rows = rowsOf(pre, at, at + 1);
      for (var i = 0; i < rows.length; i++) {
        var r = rows[i];
        if (x >= r.left && x < r.right && y >= r.top && y < r.top + r.height) return at;
      }
    }
    return -1;
  }
  window.jacketLayout = {
    box: contentBox,
    rows: rowsOf,
    spot: spotAt,
    line: lineBoxAt,
    counts: rowCounts,
    near: offsetNear,
    char: charAt,
  };
  /** @type {typeof import('./brackets.mjs').matchBracket | null} */
  var matchBracket = null;
  /** @type {Promise<void> | null} */
  var bracketModule = null;
  // The editors' bracket matching (brackets.mjs), loaded when a caret is first drawn.
  function brackets() {
    if (!bracketModule)
      bracketModule = import('./brackets.mjs').then(function (m) {
        matchBracket = m.matchBracket;
      });
    return bracketModule;
  }
  // A textarea's native caret is one pixel wide and no CSS widens it, so the editors draw their
  // own over the coloured code: a bar where the code draws the caret's offset (`spotAt`). The
  // selection and the boxes around a bracket beside the caret and its partner are drawn from the
  // code too, and a click into code with inlay hints is placed from
  // it: the hints are drawn in the code but are not in the textarea, which lays its text out
  // without them.
  /**
   * @param {HTMLTextAreaElement} area
   * @param {HTMLElement} pre
   * @param {AbortSignal} [signal]
   * @param {boolean} [lineBar] also tint the caret's line, all its rows, under the code
   */
  function drawCaret(area, pre, signal, lineBar) {
    var mark = el('span', 'caret');
    mark.setAttribute('aria-hidden', 'true');
    mark.hidden = true;
    (pre.parentElement || pre).appendChild(mark);
    var lineMark = lineBar ? el('span', 'caret-line') : null;
    if (lineMark) {
      lineMark.setAttribute('aria-hidden', 'true');
      lineMark.hidden = true;
      pre.before(lineMark);
    }
    var chosen = el('span', 'caret-sel');
    chosen.setAttribute('aria-hidden', 'true');
    pre.before(chosen);
    var paired = el('span', 'caret-pair');
    paired.setAttribute('aria-hidden', 'true');
    pre.before(paired);
    area.classList.add('drawn-caret');
    var frame = 0;
    /** Boxes the bracket beside the caret and the one it pairs with, when there is one. */
    function pair() {
      paired.textContent = '';
      var at = area.selectionStart;
      var parent = paired.offsetParent;
      if (document.activeElement !== area || at !== area.selectionEnd || !parent) return;
      if (!matchBracket) {
        brackets().then(later);
        return;
      }
      var both = matchBracket(area.value, at);
      if (!both) return;
      var origin = parent.getBoundingClientRect();
      both.forEach(function (offset) {
        var r = rowsOf(pre, offset, offset + 1)[0];
        if (!r) return;
        var ring = el('span');
        ring.style.transform =
          'translate(' + (r.left - origin.left) + 'px,' + (r.top - origin.top) + 'px)';
        ring.style.width = r.right - r.left + 'px';
        ring.style.height = r.height + 'px';
        paired.appendChild(ring);
      });
    }
    /** Tints the selected text, row by row, and the line breaks it takes in. */
    function select() {
      var from = area.selectionStart;
      var to = area.selectionEnd;
      chosen.textContent = '';
      var parent = chosen.offsetParent;
      if (document.activeElement !== area || from === to || !parent) return;
      var origin = parent.getBoundingClientRect();
      var rows = rowsOf(pre, from, to);
      var text = area.value;
      // A line break shows as one character's width, as a native selection draws it.
      var cell = -1;
      for (var at = text.indexOf('\n', from); at >= 0 && at < to; at = text.indexOf('\n', at + 1)) {
        if (cell < 0) {
          var one = rowsOf(pre, text.search(/[^\n]/), text.search(/[^\n]/) + 1)[0];
          cell = one ? one.right - one.left : contentBox(pre).height / 2;
        }
        var gap = spotAt(pre, at);
        rows.push({ left: gap.left, right: gap.left + cell, top: gap.top, height: gap.height });
      }
      rows.forEach(function (r) {
        var piece = el('span');
        piece.style.transform =
          'translate(' + (r.left - origin.left) + 'px,' + (r.top - origin.top) + 'px)';
        piece.style.width = r.right - r.left + 'px';
        piece.style.height = r.height + 'px';
        chosen.appendChild(piece);
      });
    }
    function place() {
      frame = 0;
      select();
      pair();
      var start = area.selectionStart;
      if (document.activeElement !== area || start !== area.selectionEnd) {
        mark.hidden = true;
        if (lineMark) lineMark.hidden = true;
        return;
      }
      // A hidden mark has no offset parent, so it is shown before it is measured.
      mark.hidden = false;
      var parent = mark.offsetParent;
      if (!parent) {
        mark.hidden = true;
        return;
      }
      var origin = parent.getBoundingClientRect();
      var bounds = pre.getBoundingClientRect();
      var left = contentBox(pre).left + pre.scrollLeft;
      var at = spotAt(pre, start);
      var shown =
        at.top >= bounds.top - 1 && at.top + at.height <= bounds.top + pre.clientHeight + 1;
      mark.hidden = !shown || at.left < left - 1 || at.left > bounds.left + pre.clientWidth;
      mark.style.height = at.height + 'px';
      if (lineMark) {
        var line = lineBoxAt(pre, start);
        lineMark.hidden = !shown;
        lineMark.style.height = line.height + 'px';
        // The tint starts where the text does, leaving the padding beside the line numbers bare.
        lineMark.style.width = bounds.left + pre.clientWidth - left + 'px';
        lineMark.style.transform =
          'translate(' + (left - origin.left) + 'px,' + (line.top - origin.top) + 'px)';
      }
      // The bar is centred on the caret's position, but never starts left of the code's box: an
      // editor without left padding clips what overflows it, which would halve the bar at column 0.
      mark.style.transform =
        'translate(' +
        (Math.max(at.left - 1, bounds.left) - origin.left) +
        'px,' +
        (at.top - origin.top) +
        'px)';
      // The mark stays lit while the caret moves, as a native caret does.
      mark.classList.remove('blink');
      void mark.offsetWidth;
      mark.classList.add('blink');
    }
    function later() {
      if (!frame) frame = requestAnimationFrame(place);
    }
    /** Selects from `anchor` to `head`, whichever comes first. @param {number} anchor @param {number} head */
    function selectTo(anchor, head) {
      if (head < anchor) area.setSelectionRange(head, anchor, 'backward');
      else area.setSelectionRange(anchor, head, 'forward');
    }
    /**
     * Places a click into code with inlay hints, and the drag after it: a double click takes a
     * word, a triple click the line, and Shift extends the selection.
     * @param {MouseEvent} e
     */
    function pressed(e) {
      if (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey || !pre.querySelector('.ih')) return;
      e.preventDefault();
      area.focus({ preventScroll: true });
      var text = area.value;
      var at = offsetNear(pre, e.clientX, e.clientY, text.length);
      var from = at;
      var to = at;
      if (e.detail === 2) {
        while (from > 0 && /\w/.test(text.charAt(from - 1))) from--;
        while (to < text.length && /\w/.test(text.charAt(to))) to++;
        if (from === to && to < text.length) to++;
      } else if (e.detail >= 3) {
        from = text.lastIndexOf('\n', at - 1) + 1;
        to = text.indexOf('\n', at);
        to = to < 0 ? text.length : to + 1;
      }
      var anchor = from;
      if (e.shiftKey)
        anchor = area.selectionDirection === 'backward' ? area.selectionEnd : area.selectionStart;
      if (e.shiftKey) selectTo(anchor, at);
      else area.setSelectionRange(from, to);
      /** @param {MouseEvent} m */
      var dragged = function (m) {
        if (!(m.buttons & 1)) return released();
        selectTo(anchor, offsetNear(pre, m.clientX, m.clientY, area.value.length));
      };
      var released = function () {
        document.removeEventListener('mousemove', dragged);
        document.removeEventListener('mouseup', released);
      };
      document.addEventListener('mousemove', dragged);
      document.addEventListener('mouseup', released);
    }
    var options = signal ? { signal: signal } : undefined;
    area.addEventListener('mousedown', pressed, options);
    ['input', 'scroll', 'focus', 'blur', 'keydown', 'pointerdown'].forEach(function (type) {
      area.addEventListener(type, later, options);
    });
    document.addEventListener('selectionchange', later, options);
    // The code is laid out again when its box changes or its text does (new colours, new hints).
    var sized = new ResizeObserver(later);
    sized.observe(pre);
    var changed = new MutationObserver(later);
    changed.observe(pre, { childList: true, subtree: true, characterData: true });
    if (signal)
      signal.addEventListener('abort', function () {
        sized.disconnect();
        changed.disconnect();
        mark.remove();
        chosen.remove();
        paired.remove();
        if (lineMark) lineMark.remove();
        area.classList.remove('drawn-caret');
      });
    later();
  }
  window.jacketCaret = drawCaret;
  /**
   * Scrolls the coloured code under an editor's textarea to where the textarea is scrolled. On
   * phones the textarea is drawn scaled by --k (site.css), so its scroll offsets are in larger
   * pixels than the code's: `followScroll(area, pre)` in the textarea's scroll handler.
   * @param {HTMLTextAreaElement} area
   * @param {HTMLElement} pre
   */
  function followScroll(area, pre) {
    var k = parseFloat(getComputedStyle(area).getPropertyValue('--k')) || 1;
    pre.scrollLeft = area.scrollLeft * k;
    pre.scrollTop = area.scrollTop * k;
  }
  window.jacketFollow = followScroll;
  // A page can hold many examples, so each one's editor is made when a reader reaches for it:
  // the pointer coming over it (before a click lands, so the caret goes where they click), a
  // touch, or focus. Until then the code is a focusable block that becomes the editor on focus.
  /** @param {AbortSignal} signal */
  function lazyEditors(signal) {
    Array.prototype.forEach.call(document.querySelectorAll('figure.ex'), function (figure) {
      var wrap = figure.querySelector('.ed');
      var pre = /** @type {HTMLElement | null} */ (wrap && wrap.querySelector('pre.code'));
      if (!wrap || !pre || !figure.querySelector('button[data-act="run"][data-program]')) return;
      var block = pre;
      block.tabIndex = 0;
      block.setAttribute('aria-label', 'Example code, editable');
      /** @param {Event} e */
      function start(e) {
        if (wrap.querySelector('textarea')) return;
        editable(figure);
        block.removeAttribute('aria-label');
        block.removeAttribute('tabindex');
        var area = /** @type {HTMLTextAreaElement | null} */ (wrap.querySelector('textarea'));
        if (area && e.type === 'focus') area.focus();
        // A press that began before the textarea existed lands on the code under it (a tap on a
        // phone always does), so the click that ends it puts the caret where it landed.
        if (area && e.type !== 'focus') {
          var field = area;
          wrap.addEventListener(
            'click',
            function (/** @type {MouseEvent} */ click) {
              if (document.activeElement === field) return;
              var at = offsetNear(block, click.clientX, click.clientY, field.value.length);
              field.focus();
              field.setSelectionRange(at, at);
            },
            { signal: signal, once: true },
          );
        }
      }
      ['pointerover', 'pointerdown'].forEach(function (type) {
        wrap.addEventListener(type, start, { signal: signal, once: true });
      });
      block.addEventListener('focus', start, { signal: signal, once: true });
    });
  }
  /** @type {Promise<typeof import('./doc-lsp.mjs')> | null} */
  var docModule = null;
  // The code of the editors' language-server messages (doc-lsp.mjs), loaded when a page has
  // messages to draw or a reader reaches for an editor.
  function docLsp() {
    if (!docModule)
      docModule = import('./doc-lsp.mjs').then(function (m) {
        m.setup({
          available: function () {
            return runtimeUrls().then(
              function (c) {
                // The server would not see the modules a library site supplies to its programs.
                return !c.modules;
              },
              function () {
                return false;
              },
            );
          },
          ask: function (request, limit) {
            return runtimeUrls().then(function (c) {
              return ask(Object.assign({ engine: c.engine, wasm: c.wasm }, request), limit);
            });
          },
          program: function (figure, text) {
            return parts(programId(figure)).then(function (p) {
              return fill(templateOf(figure, p), text);
            });
          },
          hovers: function (figure) {
            return parts(programId(figure)).then(function (p) {
              return p.hovers || null;
            });
          },
          shown: function (figure) {
            var w = windowOf(figure);
            return { text: shownText(figure), from: w.from };
          },
          recolour: function (figure, text, roles, hints) {
            var area = /** @type {HTMLTextAreaElement | null} */ (figure.querySelector('textarea'));
            var draw = recolours.get(figure);
            if (area && draw && area.value === text && text !== shownText(figure))
              draw(text, roles, hints);
          },
          busy: function () {
            return running > 0;
          },
          highlight: highlight,
          onLost: function (hook) {
            lostHooks.push(hook);
          },
        });
        return m;
      });
    return docModule;
  }
  /** The id of an example's program files. @param {Element} figure */
  function programId(figure) {
    return /** @type {string} */ (
      /** @type {Element} */ (
        figure.querySelector('button[data-act="run"][data-program]')
      ).getAttribute('data-program')
    );
  }
  /** Draws what the page carries of the language server's messages on its examples. */
  function docMarks() {
    if (!document.querySelector('figure.ex[data-marks]')) return;
    docLsp().then(
      function (m) {
        m.mark(document);
      },
      function () {},
    );
  }
  /** @param {Element} figure */
  function editable(figure) {
    var runButton = /** @type {HTMLButtonElement} */ (
      figure.querySelector('button[data-act="run"][data-program]')
    );
    var pre = /** @type {HTMLElement} */ (figure.querySelector('pre.code'));
    var wrap = /** @type {HTMLElement} */ (pre && pre.parentElement);
    if (
      !runButton ||
      !pre ||
      !wrap ||
      !wrap.classList.contains('ed') ||
      wrap.querySelector('textarea')
    )
      return;
    var code = /** @type {HTMLElement} */ (pre.querySelector('code'));
    var original = shownText(figure);
    // The code as built, which shows again while the text is the built text.
    var pristine = /** @type {HTMLElement} */ (code.cloneNode(true));
    // The colours and hints of the text drawn now, which an edit keeps on the lines it leaves.
    var colours = coloursIn(pristine, original);
    var reset = /** @type {HTMLButtonElement | null} */ (
      figure.querySelector('button[data-act="reset"]')
    );
    var open = /** @type {HTMLAnchorElement | null} */ (figure.querySelector('a.btn[href]'));
    var openHref = open && open.getAttribute('href');
    var area = el('textarea', wrap.classList.contains('num') ? 'col' : undefined);
    area.value = original;
    area.spellcheck = false;
    area.setAttribute('autocapitalize', 'off');
    area.setAttribute('autocomplete', 'off');
    area.setAttribute('aria-label', 'Example code, editable');
    wrap.appendChild(area);
    var escaped = false;
    /** @param {boolean} [reframed] the text took in more of the program, which is the same */
    function changed(reframed) {
      var text = area.value;
      var edited = text !== original;
      colours = edited ? carried(colours, text) : coloursIn(pristine, original);
      code.innerHTML = edited
        ? highlight(text, colours.roles, colours.hints) + (text.endsWith('\n') ? ' ' : '')
        : pristine.innerHTML;
      if (reset) reset.hidden = !edited;
      numberRows(figure);
      if (marks && reframed) marks.reframed();
      else if (marks) marks.edited();
      if (open) {
        var link = open;
        if (!edited) link.setAttribute('href', /** @type {string} */ (openHref));
        else
          parts(/** @type {string} */ (runButton.getAttribute('data-program'))).then(function (p) {
            if (p.open && area.value === text)
              link.setAttribute(
                'href',
                p.playground +
                  '#code=' +
                  base64url(fill(p.program === undefined ? p.open : templateOf(figure, p), text)),
              );
          });
      }
    }
    /** @param {string} text */
    function insert(text) {
      area.focus();
      if (!document.execCommand || !document.execCommand('insertText', false, text)) {
        area.setRangeText(text, area.selectionStart, area.selectionEnd, 'end');
        changed();
      }
    }
    area.addEventListener('input', function () {
      changed();
    });
    area.addEventListener('scroll', function () {
      followScroll(area, pre);
    });
    drawCaret(area, pre, undefined, true);
    // The language server's messages, once their code is in; it asks the server only when the
    // reader edits or rests the pointer on a name.
    /** @type {{ edited: () => void, reframed: () => void } | null} */
    var marks = null;
    docLsp().then(
      function (m) {
        marks = m.attach(figure, area);
        if (marks && area.value !== original) marks.edited();
      },
      function () {},
    );
    area.addEventListener('keydown', function (e) {
      var plain = !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey;
      if (e.key === 'Tab' && plain && !escaped) {
        e.preventDefault();
        insert('    ');
      } else if (e.key === 'Enter' && plain) {
        // Keep the indentation of the line you were on.
        var before = area.value.slice(0, area.selectionStart);
        var indent = /** @type {RegExpExecArray} */ (
          /^[ \t]*/.exec(before.slice(before.lastIndexOf('\n') + 1))
        )[0];
        e.preventDefault();
        insert('\n' + indent);
      } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        if (!runButton.disabled) run(runButton);
      }
      // Escape lets the next Tab leave the box, so the keyboard is never stuck in it.
      escaped = e.key === 'Escape';
    });
    area.addEventListener('blur', function () {
      escaped = false;
    });
    if (reset)
      reset.addEventListener('click', function () {
        area.value = original;
        changed();
        area.focus();
      });
    recolours.set(figure, function (text, roles, hints) {
      colours = { text: text, roles: roles, hints: hints };
      code.innerHTML = highlight(text, roles, hints) + (text.endsWith('\n') ? ' ' : '');
    });
    editors.set(figure, function () {
      return area.value;
    });
    more.set(figure, function (/** @type {boolean} */ up) {
      var w = windowOf(figure);
      if (!w.part) return;
      var step = 20;
      var from = up ? Math.max(0, w.from - step) : w.from;
      var to = up ? w.to : Math.min(w.lines.length, w.to + step);
      var before = w.lines.slice(from, w.from).join('');
      var after = w.lines.slice(w.to, to).join('');
      var spans = pristine.querySelectorAll(':scope > .ln');
      for (var i = from; i < to; i++) spans[i].removeAttribute('hidden');
      var text = area.value;
      var edited = text !== original;
      w.from = from;
      w.to = to;
      original = shownText(figure);
      // The program's lines around an edited part go around the reader's text.
      if (!edited) area.value = original;
      else {
        var below = after.replace(/\n$/, '');
        area.value = before + text + (below ? (text.endsWith('\n') ? '' : '\n') + below : '');
      }
      moreButtons(figure, from, w.lines.length - to);
      changed(true);
    });
  }
  /**
   * Writes an example's line numbers, from the program's line it starts on, each beside the first
   * row of its line: a line that wraps leaves the rows below its number blank.
   * @param {Element} figure
   */
  function numberRows(figure) {
    var gut = figure.querySelector('.ed.num > .gut');
    var pre = /** @type {HTMLElement | null} */ (figure.querySelector('.ed.num > pre.code'));
    var number = gut && gut.firstChild;
    if (!pre || !(number instanceof Text)) return;
    var area = /** @type {HTMLTextAreaElement | null} */ (figure.querySelector('textarea'));
    var from = windowOf(figure).from;
    var count = (area ? area.value : shownText(figure)).split('\n').length;
    // One line has no numbers; the gutter shows once the code has a second line.
    /** @type {HTMLElement} */ (gut).hidden = count < 2;
    var rows = rowCounts(pre, count);
    var out = [];
    for (var n = 0; n < count; n++) out.push(from + n + 1 + '\n'.repeat(rows[n] - 1));
    var text = out.join('\n');
    if (number.data !== text) number.data = text;
  }
  window.jacketNumbers = numberRows;
  /**
   * Keeps the line numbers of the page's examples beside their lines as the code wraps anew: when
   * a block's box changes and when the page's fonts are in.
   * @param {AbortSignal} signal
   */
  function gutters(signal) {
    var pres = document.querySelectorAll('figure.ex .ed.num > pre.code');
    if (!pres.length) return;
    var seen = new ResizeObserver(function (entries) {
      entries.forEach(function (entry) {
        var figure = entry.target.closest('figure.ex');
        if (figure) numberRows(figure);
      });
    });
    pres.forEach(function (pre) {
      seen.observe(pre);
    });
    signal.addEventListener('abort', function () {
      seen.disconnect();
    });
    if (document.fonts)
      document.fonts.ready.then(function () {
        if (signal.aborted) return;
        pres.forEach(function (pre) {
          var figure = pre.closest('figure.ex');
          if (figure) numberRows(figure);
        });
      });
  }
  /**
   * The buttons that show more of a program: how many lines are left above and below, or gone.
   * @param {Element} figure @param {number} above @param {number} below
   */
  function moreButtons(figure, above, below) {
    [
      ['more-up', above, 'above'],
      ['more-down', below, 'below'],
    ].forEach(function (b) {
      var button = /** @type {HTMLButtonElement | null} */ (
        figure.querySelector('button[data-act="' + b[0] + '"]')
      );
      if (!button) return;
      button.hidden = !b[1];
      button.textContent = b[1] + ' more ' + b[2];
    });
  }
  /**
   * One request of the compile worker: a program to run or messages for the language server,
   * with where the compiler is.
   * @param {Record<string, unknown>} request
   * @param {number} limit Milliseconds before the worker is stopped.
   * @returns {Promise<Ran & { lsp?: import('./editor-lsp.mjs').LspMessage[] }>}
   */
  function ask(request, limit) {
    return new Promise(function (resolve, reject) {
      if (!worker) worker = new Worker(base + 'assets/run-worker.js', { type: 'module' });
      var w = worker;
      var id = ++asked;
      var timer = setTimeout(function () {
        done();
        w.terminate();
        if (worker === w) lose();
        reject(new Error('Stopped after ' + limit / 1000 + ' seconds.'));
      }, limit);
      function done() {
        clearTimeout(timer);
        w.removeEventListener('message', onMessage);
        w.removeEventListener('error', onError);
      }
      /** @param {MessageEvent} e */
      function onMessage(e) {
        if (e.data.id !== id) return;
        done();
        if (e.data.error) {
          if (e.data.crashed && worker === w) {
            w.terminate();
            lose();
          }
          reject(new Error(e.data.error));
        } else {
          resolve(e.data);
        }
      }
      /** @param {ErrorEvent} e */
      function onError(e) {
        done();
        if (worker === w) lose();
        reject(new Error(e.message || 'The compiler could not start in this browser.'));
      }
      w.addEventListener('message', onMessage);
      w.addEventListener('error', onError);
      w.postMessage(Object.assign({ id: id }, request));
    });
  }
  // The worker is gone (stopped, or the compiler crashed in it), and so is the language server
  // that ran in it.
  /** @type {(() => void)[]} */
  var lostHooks = [];
  function lose() {
    worker = null;
    lostHooks.forEach(function (hook) {
      hook();
    });
  }
  var asked = 0;
  // How many runs are waiting for the worker; the language server leaves it alone meanwhile.
  var running = 0;
  /** @type {Promise<typeof import('./output.mjs')> | null} */
  var panes = null;
  function paneModule() {
    if (!panes) panes = import('./output.mjs');
    return panes;
  }
  /**
   * Puts `inner` in the pane and grows or shrinks the pane from its height now to its new one.
   * @param {HTMLElement} out @param {string} cls @param {string} inner
   */
  function swapPane(out, cls, inner) {
    var from = out.hidden ? 0 : out.getBoundingClientRect().height;
    out.hidden = false;
    out.style.transition = 'none';
    out.style.height = '';
    out.className = cls;
    out.innerHTML = inner;
    var to = out.getBoundingClientRect().height;
    if (from === to || matchMedia('(prefers-reduced-motion: reduce)').matches) {
      out.style.transition = '';
      return;
    }
    out.style.height = from + 'px';
    void out.offsetHeight;
    out.style.transition = 'height 180ms ease-out';
    out.style.height = to + 'px';
    var finish = function () {
      out.style.transition = '';
      out.style.height = '';
      out.removeEventListener('transitionend', finish);
    };
    out.addEventListener('transitionend', finish);
    setTimeout(finish, 260);
  }
  /**
   * A run is under way: the last output stays, dimmed, at its height with a spinner in the
   * corner. With none yet, the pane opens with `message`.
   * @param {HTMLElement} out @param {string} message
   */
  function busyPane(out, message) {
    paneModule().then(function (m) {
      var st = out.hidden ? null : out.querySelector('.ex-st');
      if (!st) {
        var note = '<span class="ex-none">' + message + '</span>';
        swapPane(out, m.paneClass('busy'), m.statusHtml(message) + note);
        return;
      }
      out.style.height = out.getBoundingClientRect().height + 'px';
      out.classList.add('busy');
      out.classList.remove('bad');
      st.setAttribute('aria-label', message);
      st.setAttribute('title', message);
    });
  }
  /**
   * The result of a run, in the markup the site build prints (`ExampleOutput` in examples.jai).
   * @param {HTMLElement} out @param {boolean} failed @param {string} label @param {string} text
   */
  function resultPane(out, failed, label, text) {
    return paneModule().then(function (m) {
      var html = failed ? m.diagnosticHtml(text, highlight) : m.escapeHtml(text);
      swapPane(out, m.paneClass(failed ? 'bad' : 'ok'), m.paneHtml(label, html));
    });
  }
  /**
   * The code in an example as it is now, with any edits.
   * @param {Element} figure
   */
  function exampleText(figure) {
    var edited = editors.get(figure);
    return edited ? edited() : shownText(figure);
  }
  /** @param {HTMLButtonElement} button */
  function run(button) {
    var figure = /** @type {HTMLElement} */ (button.closest('figure'));
    var out = /** @type {HTMLElement} */ (figure.querySelector('.ex-out'));
    var id = /** @type {string} */ (button.getAttribute('data-program'));
    button.disabled = true;
    running++;
    busyPane(
      out,
      worker ? 'Compiling...' : 'Loading the compiler (the first run takes a moment)...',
    );
    var text = exampleText(figure);
    Promise.all([parts(id), runtimeUrls()])
      .then(function (got) {
        return ask(
          {
            program: fill(templateOf(figure, got[0]), text),
            storage: 'docs/' + location.pathname + '#' + id,
            engine: got[1].engine,
            wasm: got[1].wasm,
            modules: got[1].modules,
          },
          60000,
        );
      })
      .then(function (done) {
        var r = done.result;
        var ms = Math.max(1, Math.round(done.ms));
        var printed = (r.stdout || '') + (r.stderr || '');
        if (
          r.exitCode === 0 &&
          !(r.diagnostics || []).some(function (d) {
            return d.severity === 'error';
          })
        ) {
          return resultPane(out, false, 'Ran in ' + ms + ' ms', printed.trimEnd());
        } else {
          var why =
            r.rendered ||
            printed ||
            (r.exitCode !== null
              ? 'The example exited with status ' + r.exitCode + '.'
              : 'The example did not compile.');
          return resultPane(out, true, 'Failed', why.trimEnd());
        }
      })
      .catch(function (error) {
        return resultPane(out, true, 'Failed', String(error.message || error));
      })
      .then(enable, enable);
    function enable() {
      running--;
      button.disabled = false;
    }
  }
  /** @param {HTMLButtonElement} button */
  function copy(button) {
    var figure = /** @type {HTMLElement} */ (button.closest('figure'));
    var text = exampleText(figure);
    // The icon turns into a check for a moment and a screen reader hears "Copied".
    var done = function () {
      var live = figure.querySelector('.ex-live');
      button.classList.add('done');
      button.title = 'Copied';
      if (live) live.textContent = 'Copied';
      setTimeout(function () {
        button.classList.remove('done');
        button.title = 'Copy';
        if (live) live.textContent = '';
      }, 1500);
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(done, function () {});
    } else {
      var area = document.createElement('textarea');
      area.value = text;
      document.body.appendChild(area);
      area.select();
      try {
        document.execCommand('copy');
        done();
      } catch {
        /* nothing more to try */
      }
      document.body.removeChild(area);
    }
  }
  document.addEventListener('click', function (e) {
    var button = /** @type {HTMLButtonElement | null} */ (ancestor(e, 'button[data-act]'));
    if (!button || button.disabled) return;
    var act = button.getAttribute('data-act');
    if (act === 'more-up' || act === 'more-down') {
      var figure = /** @type {Element} */ (button.closest('figure'));
      editable(figure);
      var grow = more.get(figure);
      if (grow) grow(act === 'more-up');
    } else if (act === 'run') run(button);
    else if (button.getAttribute('data-act') === 'copy') copy(button);
  });

  // Clicking anywhere on an item card opens the item, except on links, buttons, examples and when selecting text.
  /** @param {MouseEvent} e */
  function cardLink(e) {
    var t = e.target;
    if (!(t instanceof Element) || t.closest('a, button, summary, input, textarea, .ex'))
      return null;
    var row = t.closest('.row');
    var name = /** @type {HTMLAnchorElement | null} */ (
      row && row.querySelector('.row-head a.name')
    );
    if (!row || !name) return null;
    var sel = window.getSelection && window.getSelection();
    if (sel && !sel.isCollapsed && row.contains(sel.anchorNode)) return null;
    return name;
  }
  document.addEventListener('click', function (e) {
    if (e.button !== 0) return;
    var name = cardLink(e);
    if (!name) return;
    if (e.metaKey || e.ctrlKey || e.shiftKey) window.open(name.href, '_blank');
    else name.click();
  });
  document.addEventListener('auxclick', function (e) {
    var name = e.button === 1 && cardLink(e);
    if (name) window.open(name.href, '_blank');
  });

  // Clicking a field's line in a declaration links to it.
  document.addEventListener('click', function (e) {
    var line = ancestor(e, '.decl .fl');
    if (!line || ancestor(e, 'a') || String(getSelection()) || location.hash === '#' + line.id)
      return;
    location.hash = line.id;
  });

  // A link into folded members opens them and scrolls there.
  function openTarget() {
    var id = decodeURIComponent(location.hash.slice(1));
    var target = id ? document.getElementById(id) : null;
    if (id && !target) {
      // A section split into pages keeps its old `#heading` links: the overview lists each page.
      var page = /** @type {HTMLAnchorElement | null} */ (
        document.querySelector('main a[href$="/' + id.replace(/["\\]/g, '') + '"]')
      );
      if (page && page.closest('li')) {
        location.replace(page.href);
        return;
      }
    }
    if (!target) return;
    var opened = false;
    /** @type {HTMLElement | null} */
    var node;
    for (node = target; node; node = node.parentElement) {
      if (node instanceof HTMLDetailsElement && !node.open) {
        node.open = true;
        opened = true;
      }
      if (node.classList.contains('fold') && !node.classList.contains('open')) {
        node.classList.add('open');
        if (node.nextElementSibling && node.nextElementSibling.classList.contains('fold-btn'))
          node.nextElementSibling.remove();
        opened = true;
      }
    }
    if (opened)
      target.scrollIntoView({
        behavior: matchMedia('(prefers-reduced-motion: no-preference)').matches
          ? 'smooth'
          : 'instant',
      });
  }
  window.addEventListener('hashchange', openTarget);

  // Version menu. versions.json is [{"version": "0.31.0", "url": "../0.31.0/"}, ...]; a relative url is read from versions.json's folder.
  (function () {
    var btn = /** @type {HTMLButtonElement} */ (document.getElementById('ver-button')),
      menu = /** @type {HTMLElement} */ (document.getElementById('ver-menu'));
    if (!btn || !menu) return;
    var listUrl = new URL(base + 'versions.json', location.href);
    fetch(listUrl)
      .then(function (r) {
        return r.ok ? r.json() : [];
      })
      .then(function (list) {
        if (!Array.isArray(list) || list.length < 2) return;
        var shown = btn.textContent.trim();
        list.forEach(function (v) {
          var a = document.createElement('a');
          a.href = new URL(v.url, listUrl).href;
          a.textContent = v.version;
          a.setAttribute('role', 'menuitem');
          a.tabIndex = -1;
          if (v.version === shown) a.setAttribute('aria-current', 'true');
          menu.appendChild(a);
        });
        btn.disabled = false;
      })
      .catch(function () {});
    /** @param {boolean} open */
    function set(open) {
      menu.hidden = !open;
      btn.setAttribute('aria-expanded', open ? 'true' : 'false');
    }
    /** @param {boolean} last */
    function openAt(last) {
      set(true);
      var links = menu.querySelectorAll('a');
      if (links.length) links[last ? links.length - 1 : 0].focus();
    }
    btn.addEventListener('click', function (e) {
      e.stopPropagation();
      if (menu.hidden) openAt(false);
      else set(false);
    });
    btn.addEventListener('keydown', function (e) {
      if (['ArrowDown', 'ArrowUp', 'Enter', ' '].indexOf(e.key) < 0) return;
      e.preventDefault();
      openAt(e.key === 'ArrowUp');
    });
    menu.addEventListener('keydown', function (e) {
      if (e.key === ' ') {
        e.preventDefault();
        /** @type {HTMLElement} */ (document.activeElement).click();
        return;
      }
      var links = Array.prototype.slice.call(menu.querySelectorAll('a'));
      var i = links.indexOf(document.activeElement);
      if (e.key === 'Tab') {
        set(false);
        btn.focus();
        return;
      }
      if (['ArrowDown', 'ArrowUp', 'Home', 'End'].indexOf(e.key) < 0) return;
      e.preventDefault();
      var n =
        e.key === 'Home'
          ? 0
          : e.key === 'End'
            ? links.length - 1
            : (i + (e.key === 'ArrowUp' ? -1 : 1) + links.length) % links.length;
      links[n].focus();
    });
    document.addEventListener('click', function (e) {
      if (!menu.contains(/** @type {Node | null} */ (e.target))) set(false);
    });
    document.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && !menu.hidden) {
        set(false);
        btn.focus();
      }
    });
  })();

  // Content wider than its column scrolls on its own; give each overflowing region a tab
  // stop so the keyboard can scroll code, tables and field lists too.
  // All widths are read before any tab stop changes, so this lays the page out once.
  /** @type {ArrayLike<HTMLElement>} */
  var scrollRegions = [];
  var sizing = false;
  function scrollable() {
    sizing = false;
    var wide = Array.prototype.map.call(scrollRegions, function (region) {
      return region.scrollWidth > region.clientWidth;
    });
    Array.prototype.forEach.call(scrollRegions, function (region, i) {
      if (wide[i]) region.tabIndex = 0;
      else region.removeAttribute('tabindex');
    });
  }
  window.addEventListener('resize', function () {
    if (!sizing) {
      sizing = true;
      requestAnimationFrame(scrollable);
    }
  });

  // A long block shows its top and a Show more button. early.js has already opened the blocks
  // that fit; the button is in the HTML, so nothing moves when this runs. Focus inside a block,
  // from Tab or a search result, opens it too, so a focused link is never hidden.
  function folds() {
    Array.prototype.forEach.call(document.querySelectorAll('main .fold'), function (fold, i) {
      var btn = fold.nextElementSibling;
      if (!btn || !btn.classList.contains('fold-btn')) return;
      if (fold.classList.contains('open')) {
        btn.remove();
        return;
      }
      if (!fold.id) fold.id = 'fold-' + i;
      btn.setAttribute('aria-controls', fold.id);
      function open() {
        fold.classList.add('open');
        btn.remove();
      }
      btn.addEventListener('click', function () {
        // Keep keyboard focus in place of the removed button.
        fold.tabIndex = -1;
        open();
        fold.focus({ preventScroll: true });
      });
      fold.addEventListener('focusin', function () {
        if (!fold.classList.contains('open')) open();
      });
    });
  }

  // What each page sets up for its own content. It runs again when another page is swapped in.
  /** @type {AbortController | null} */
  var page = null;
  function setupPage() {
    if (page) page.abort();
    page = new AbortController();
    outline(page.signal);
    lazyEditors(page.signal);
    gutters(page.signal);
    docMarks();
    scrollRegions = /** @type {NodeListOf<HTMLElement>} */ (
      document.querySelectorAll('main pre:not(.ed > pre), main table, main .defs')
    );
    scrollable();
    folds();
    openTarget();
  }

  setupPage();

  // Moving between pages of the site fetches the next page and swaps in its content, so the
  // header and sidebar stay where they are. A link is fetched once the pointer rests on it, so
  // most clicks find the page ready. Anything unexpected falls back to a normal page load.
  /** @type {Map<string, Promise<Document>>} */
  var pages = new Map();
  /** @param {number} y */
  function jump(y) {
    window.scrollTo({ top: y, behavior: 'instant' });
  }
  var siteRoot = new URL(base, location.href);
  function remember() {
    try {
      history.replaceState({ y: window.scrollY }, '');
    } catch {
      /* too many calls: skip one */
    }
  }
  /** @param {string} href */
  function bare(href) {
    var u = new URL(href, location.href);
    u.hash = '';
    return u.href;
  }
  /** @param {HTMLAnchorElement | null} a */
  function inSite(a) {
    if (!a || !a.href || (a.target && a.target !== '_self') || a.hasAttribute('download'))
      return null;
    var u = new URL(a.href, location.href);
    if (u.origin !== siteRoot.origin || u.pathname.indexOf(siteRoot.pathname) !== 0) return null;
    if (!/(\/|\.html|\/[^/.]*)$/.test(u.pathname) || /\/(assets|runtime)\//.test(u.pathname))
      return null;
    return u;
  }
  /** @param {string} href */
  function fetchPage(href) {
    var key = bare(href);
    var got = pages.get(key);
    if (!got) {
      got = fetch(key)
        .then(function (r) {
          if (!r.ok || !/html/.test(r.headers.get('content-type') || ''))
            throw new Error('not a page');
          return r.text();
        })
        .then(function (text) {
          return new DOMParser().parseFromString(text, 'text/html');
        });
      got.catch(function () {
        pages.delete(key);
      });
      pages.set(key, got);
      // Keep the few most recent pages.
      if (pages.size > 40) pages.delete(/** @type {string} */ (pages.keys().next().value));
    }
    return got;
  }
  if (typeof window.fetch === 'function' && window.DOMParser && history.pushState) {
    history.scrollRestoration = 'manual';
    /** @type {number | undefined} */
    var rest;
    /** @param {Event} e */
    var hover = function (e) {
      var u = inSite(/** @type {HTMLAnchorElement | null} */ (ancestor(e, 'a[href]')));
      if (!u || bare(u.href) === bare(location.href)) return;
      var href = u.href;
      clearTimeout(rest);
      rest = setTimeout(
        function () {
          fetchPage(href);
        },
        e.type === 'pointerover' ? 65 : 0,
      );
    };
    document.addEventListener('pointerover', hover, { passive: true });
    document.addEventListener(
      'pointerout',
      function () {
        clearTimeout(rest);
      },
      { passive: true },
    );
    document.addEventListener('touchstart', hover, { passive: true });
    document.addEventListener('focusin', hover);

    /** @type {number | undefined} */
    var saving;
    window.addEventListener(
      'scroll',
      function () {
        clearTimeout(saving);
        saving = setTimeout(remember, 150);
      },
      { passive: true },
    );
    window.addEventListener('pagehide', remember);

    var going = 0;
    /** @param {string} href @param {boolean} push @param {boolean} keyboard */
    var go = function (href, push, keyboard) {
      var n = ++going;
      var slow = setTimeout(function () {
        root.classList.add('loading');
      }, 150);
      fetchPage(href)
        .then(function (doc) {
          if (doc.body.getAttribute('data-base') !== document.body.getAttribute('data-base'))
            throw new Error('another site');
          return prepare(doc).then(function () {
            return doc;
          });
        })
        .then(function (doc) {
          if (n !== going) return;
          if (push) {
            remember();
            history.pushState({ y: 0 }, '', href);
          }
          var land = function () {
            swap(doc);
            var id = decodeURIComponent(new URL(href).hash.slice(1));
            var target = id && document.getElementById(id);
            // A new page starts where it should be, without the smooth scroll the page has.
            if (!push && history.state) jump(history.state.y || 0);
            else if (target) target.scrollIntoView({ behavior: 'instant' });
            else jump(0);
            if (keyboard)
              /** @type {HTMLElement} */ (document.getElementById('main-content')).focus({
                preventScroll: true,
              });
          };
          // The new content fades in as on a full page load (the `main` view transition in
          // site.css); the header and sidebar stay put.
          if (document.startViewTransition && !still.matches) document.startViewTransition(land);
          else land();
        })
        .catch(function () {
          if (n === going) location.assign(href);
        })
        .then(function () {
          clearTimeout(slow);
          if (n === going) root.classList.remove('loading');
        });
    };
    document.addEventListener('click', function (e) {
      if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey)
        return;
      var u = inSite(/** @type {HTMLAnchorElement | null} */ (ancestor(e, 'a[href]')));
      if (!u) return;
      if (bare(u.href) === bare(location.href)) {
        // The page that is already open: a heading link scrolls as usual, the page itself goes
        // back to the top without loading again.
        if (u.hash) return;
        e.preventDefault();
        // The sidebar's row for the open page leaves the reading position alone.
        if (ancestor(e, 'dialog.side')) return;
        if (u.href !== location.href) history.pushState({ y: 0 }, '', u.href);
        window.scrollTo(0, 0);
        return;
      }
      e.preventDefault();
      go(u.href, true, e.detail === 0);
    });
    navigate = function (href) {
      go(new URL(href, location.href).href, true, false);
    };
    window.addEventListener('popstate', function () {
      // Back or forward within the page that is shown: only the scroll changes.
      if (document.body.getAttribute('data-shown') === bare(location.href)) {
        if (history.state) jump(history.state.y || 0);
        return;
      }
      go(location.href, false, false);
    });
    document.body.setAttribute('data-shown', bare(location.href));
  }

  // Loads what `doc`'s content needs before it is shown: the stylesheets it links (the
  // playground's), which would otherwise apply a moment after the content appears, and its module
  // script, so `swap` mounts it before the first frame. A sheet that fails to load is shown without.
  /** @param {Document} doc @returns {Promise<unknown>} */
  function prepare(doc) {
    var main = doc.getElementById('main-content');
    if (!main) return Promise.resolve();
    var loaded = Array.prototype.map.call(document.styleSheets, function (sheet) {
      return sheet.href;
    });
    var waits = Array.prototype.map.call(
      main.querySelectorAll('link[rel="stylesheet"][href]'),
      /** @param {HTMLLinkElement} link */
      function (link) {
        var href = new URL(/** @type {string} */ (link.getAttribute('href')), location.href).href;
        if (loaded.indexOf(href) >= 0) return null;
        return new Promise(function (done) {
          var early = document.createElement('link');
          early.rel = 'stylesheet';
          early.href = href;
          early.setAttribute('data-page-sheet', '');
          early.addEventListener('load', done);
          early.addEventListener('error', done);
          document.head.appendChild(early);
        });
      },
    );
    var script = main.querySelector('script[type="module"][src]');
    if (script) {
      var src = new URL(/** @type {string} */ (script.getAttribute('src')), location.href).href;
      waits.push(
        import(src).then(
          function (m) {
            modules[src] = m;
          },
          function () {},
        ),
      );
    }
    return Promise.all(waits);
  }
  /** The module scripts `prepare` loaded, by address, for `swap` to mount at once. @type {Record<string, any>} */
  var modules = {};

  // Puts `doc`'s page in place of this one, keeping the header and, where it is the same list,
  // the sidebar.
  /** @param {Document} doc */
  function swap(doc) {
    document.title = doc.title;
    ['meta[name="description"]', 'link[rel="canonical"]'].forEach(function (sel) {
      var mine = document.head.querySelector(sel),
        next = doc.head.querySelector(sel);
      if (mine && next) mine.replaceWith(document.importNode(next, true));
    });
    document.body.setAttribute('data-page', doc.body.getAttribute('data-page') || '');
    document.body.setAttribute('data-shown', bare(location.href));
    // The header's links stay; only which one is current changes.
    var here = doc.querySelectorAll('.site-nav > a');
    Array.prototype.forEach.call(document.querySelectorAll('.site-nav > a'), function (a, i) {
      var mark = here[i] && here[i].getAttribute('aria-current');
      if (mark) a.setAttribute('aria-current', mark);
      else a.removeAttribute('aria-current');
    });
    swapSide(doc);
    var main = /** @type {HTMLElement} */ (document.getElementById('main-content')),
      next = /** @type {HTMLElement} */ (doc.getElementById('main-content'));
    main.replaceWith(document.importNode(next, true));
    // A sheet `prepare` loaded early stays only while the page that links it is shown.
    var linked = Array.prototype.map.call(
      next.querySelectorAll('link[rel="stylesheet"][href]'),
      /** @param {HTMLLinkElement} link */
      function (link) {
        return new URL(/** @type {string} */ (link.getAttribute('href')), location.href).href;
      },
    );
    Array.prototype.forEach.call(
      document.head.querySelectorAll('link[data-page-sheet]'),
      /** @param {HTMLLinkElement} link */
      function (link) {
        if (linked.indexOf(link.href) < 0) link.remove();
      },
    );
    var wrap = document.querySelector('body > .wrap'),
      nextWrap = doc.querySelector('body > .wrap');
    if (wrap && nextWrap) {
      wrap.toggleAttribute('data-toc', nextWrap.hasAttribute('data-toc'));
      wrap.classList.toggle('wide', nextWrap.classList.contains('wide'));
    }
    var toc = document.querySelector('body > .wrap > .toc'),
      nextToc = doc.querySelector('body > .wrap > .toc');
    if (toc) toc.remove();
    if (nextToc)
      /** @type {HTMLElement} */ (document.getElementById('main-content')).after(
        document.importNode(nextToc, true),
      );
    // Inline scripts in the new content don't run; this does their work.
    window.jacketPage(false);
    setupPage();
    // A page's module script does not run when it is swapped in; this starts it.
    var script = document.querySelector('#main-content script[type="module"][src]');
    if (script) {
      var src = new URL(/** @type {string} */ (script.getAttribute('src')), location.href).href;
      var ready = modules[src];
      // Mounted in this frame when `prepare` has the module, so the page never shows its defaults.
      if (ready) {
        if (ready.mount) ready.mount();
      } else
        import(src)
          .then(function (m) {
            if (m.mount) m.mount();
          })
          .catch(function () {});
    }
  }

  // The next page's sidebar replaces this one in the same frame, keeping the groups the reader
  // opened and its scroll. A long group this one already has in full is moved across, so it never
  // shrinks back to the rows around the current link.
  /** @param {Document} doc */
  function swapSide(doc) {
    var rail = /** @type {HTMLDialogElement | null} */ (document.querySelector('dialog.side')),
      nav = rail && rail.querySelector('nav');
    var next = doc.querySelector('dialog.side nav');
    if (!rail || !nav || !next) return;
    var loaded = nav;
    var open = /** @type {string[]} */ (
      Array.prototype.map.call(nav.querySelectorAll('details.nav-cat[open]'), function (d) {
        return d.getAttribute('data-key');
      })
    );
    var state = { k: nav.getAttribute('data-nav'), t: rail.scrollTop, o: open };
    next = document.importNode(next, true);
    Array.prototype.forEach.call(next.querySelectorAll('[data-source]'), function (list) {
      var source = list.getAttribute('data-source');
      var full = loaded.querySelector('[data-loaded="' + source + '"]');
      if (!full) return;
      var href = bare(location.href);
      Array.prototype.forEach.call(full.querySelectorAll('a'), function (a) {
        if (bare(a.href) === href) a.setAttribute('aria-current', 'page');
        else a.removeAttribute('aria-current');
      });
      list.replaceWith(full);
    });
    var label = doc.querySelector('dialog.side');
    var words = label && label.getAttribute('aria-label');
    if (label && words) {
      rail.setAttribute('aria-label', words);
      rail.setAttribute('data-title', label.getAttribute('data-title') || words);
      var button = document.getElementById('modules-btn');
      var text = button && button.querySelector('.modules-label');
      if (button) button.setAttribute('aria-label', words);
      if (text) text.textContent = rail.getAttribute('data-title');
    }
    nav.replaceWith(next);
    if (window.jacketSide) window.jacketSide(state);
    sideGroups();
  }
})();
