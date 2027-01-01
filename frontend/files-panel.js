// The files of the folder of a chat in the general sidebar: the New tab page, which finds a file
// or opens an address; the view of one file, with where it is, what changed in it, finding in it
// and the ways of opening it; and the tree of the folder beside it, which also has a tab of its
// own for a whole folder, as a repository. A link to a file in an answer is opened here too. The
// tabs themselves belong to the sidebar, in agentic-browser.js.
//
// The folder a file is in is named by its place: the id of a chat, `repo:` with the id of a
// repository, or `dir:` with the full path of any other folder.
(function () {
  'use strict';

  var sidebar = window.autumnSidebar;
  if (!sidebar) { return; }
  var native = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;

  var style = document.createElement('style');
  style.textContent = `
    .fp-new { flex: 1 1 auto; display: flex; flex-direction: column; justify-content: center; align-items: center;
      gap: 10px; min-height: 0; padding: 24px; }
    .fp-search, .fp-filter { display: flex; align-items: center; gap: 9px; border: 1px solid var(--line);
      background: var(--surface-2); color: var(--dim); }
    .fp-search { width: min(580px, 100%); height: 48px; padding: 0 17px; border-radius: 999px; flex: 0 0 auto; }
    .fp-search input, .fp-filter input, .fp-find input { flex: 1 1 auto; min-width: 0; border: 0; outline: none;
      background: none; color: var(--text); font: inherit; font-size: 13px; }
    .fp-search input:focus-visible, .fp-filter input:focus-visible, .fp-find input:focus-visible { outline: none; }
    .fp-ways { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
    .fp-results { width: min(580px, 100%); max-height: 45%; margin: 0; padding: 0; overflow: auto; list-style: none; }
    .fp-results:empty { display: none; }
    .fp-results button { display: flex; align-items: baseline; gap: 10px; width: 100%; padding: 6px 12px;
      border: 0; border-radius: 8px; background: none; color: var(--text); font-size: 13px; text-align: left; }
    .fp-results button.on, .fp-results button:hover { background: var(--hover); color: var(--ink); }
    .fp-results .fp-where { min-width: 0; flex: 1 1 auto; overflow: hidden; text-overflow: ellipsis;
      white-space: nowrap; color: var(--faint); font-size: 11.5px; }
    .fp-note { color: var(--dim); font-size: 12.5px; text-align: center; }
    .fp-svg, .fp-search svg, .fp-filter svg, .fp-row svg { width: 14px; height: 14px; flex: 0 0 auto; fill: none;
      stroke: currentColor; stroke-width: 1.4; stroke-linecap: round; stroke-linejoin: round; }

    .fp-file { flex: 1 1 auto; display: flex; flex-direction: column; min-width: 0; min-height: 0; }
    .fp-bar { flex: 0 0 auto; display: flex; align-items: center; gap: 4px; padding: 6px 8px;
      border-bottom: 1px solid var(--line); }
    .fp-crumbs { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; height: 32px; padding: 0 12px;
      overflow: hidden; border-radius: 999px; background: var(--surface-2); color: var(--dim);
      font-size: 12.5px; white-space: nowrap; }
    .fp-crumbs button { flex: 0 0 auto; min-width: 0; max-width: 180px; overflow: hidden; text-overflow: ellipsis;
      white-space: nowrap; padding: 0; border: 0; background: none; color: inherit; font-size: inherit; }
    .fp-crumbs button:hover { color: var(--ink); }
    .fp-crumbs button.fp-last { max-width: none; color: var(--ink); }
    .fp-crumbs span { flex: 0 0 auto; padding: 0 6px; color: var(--faint); }
    .fp-act { flex: 0 0 auto; display: inline-flex; align-items: center; justify-content: center; gap: 6px;
      min-width: 32px; height: 32px; border: 0; border-radius: 999px; background: var(--surface-2);
      color: var(--text-2); font-size: 12.5px; }
    .fp-act:hover { background: var(--hover); color: var(--ink); }
    .fp-act.on { background: var(--accent-soft); color: var(--accent); }
    .fp-open { position: relative; flex: 0 0 auto; }
    .fp-open > .fp-act { padding: 0 11px; }
    .fp-menu { position: absolute; top: calc(100% + 5px); right: 0; z-index: 30; min-width: 200px; padding: 4px;
      background: var(--surface-2); border: 1px solid var(--line-strong); border-radius: 10px; box-shadow: var(--shadow); }
    .fp-menu button { display: block; width: 100%; padding: 6px 9px; border: 0; border-radius: 7px; background: none;
      color: var(--text); font-size: 12.5px; text-align: left; white-space: nowrap; }
    .fp-menu button:hover { background: var(--hover); color: var(--ink); }
    .fp-find { flex: 0 0 auto; display: flex; align-items: center; gap: 6px; padding: 5px 12px;
      border-bottom: 1px solid var(--line); color: var(--dim); font-size: 12px; }
    .fp-find button { border: 0; background: none; color: var(--text-2); padding: 2px 7px; border-radius: 6px; }
    .fp-find button:hover { background: var(--hover); color: var(--ink); }
    .fp-find[hidden], .fp-menu[hidden] { display: none; }
    .fp-code .t-c { color: var(--t-com); font-style: italic; }
    .fp-code .t-k { color: var(--t-key); font-weight: 600; }
    .fp-code .t-s { color: var(--t-str); }
    .fp-code .t-n { color: var(--t-num); font-weight: 600; }
    .fp-code .t-f { color: var(--t-name); font-weight: 600; }
    .fp-code .t-v { color: var(--t-var); font-weight: 600; }
    .fp-code .t-p { color: var(--t-pun); }
    .fp-file mark { background: var(--accent-soft); color: inherit; border-radius: 2px; }
    .fp-file mark.now { background: var(--accent); color: var(--on-accent); }
    .fp-body { position: relative; flex: 1 1 auto; display: flex; min-height: 0; }
    .fp-code { flex: 1 1 auto; min-width: 0; overflow: auto; padding: 6px 0 24px; }
    .fp-line { display: flex; align-items: flex-start; font: 12px/1.75 ui-monospace, "JetBrains Mono", monospace; }
    .fp-num { flex: 0 0 auto; min-width: calc(var(--digits, 3) * 1ch + 24px); padding: 0 12px; color: var(--faint);
      text-align: right; user-select: none; -webkit-user-select: none; }
    .fp-text { flex: 1 1 auto; min-width: 0; padding-right: 12px; white-space: pre-wrap; overflow-wrap: anywhere;
      tab-size: 4; }
    .fp-line.add { background: rgba(60, 180, 90, .13); }
    .fp-line.cut { background: rgba(220, 80, 70, .15); }
    .fp-line.gap { justify-content: center; color: var(--faint); background: var(--surface-2); }
    .fp-sign { flex: 0 0 2ch; user-select: none; -webkit-user-select: none; color: var(--dim); }
    .fp-code > .fp-note { padding: 24px; }
    .fp-code img { display: block; max-width: calc(100% - 24px); margin: 12px; }
    .fp-line.at { background: var(--accent-soft); }
    .fp-code.whole { display: flex; flex-direction: column; padding: 0; }
    .fp-code.whole iframe { flex: 1 1 auto; width: 100%; min-height: 0; border: 0; background: #fff; }
    .fp-code.whole video { flex: 1 1 auto; width: 100%; min-height: 0; background: #000; }
    .fp-code audio { display: block; width: calc(100% - 24px); margin: 24px 12px; }
    .fp-code .look-md { padding: 6px 18px 18px; font-size: 13.5px; line-height: 1.6; }
    .fp-outside { display: flex; flex-direction: column; align-items: center; gap: 14px; padding: 36px 24px; }
    .fp-outside > div:last-child { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
    .fp-outside .fp-act { padding: 0 14px; }
    .fp-code.whole .fp-outside { flex: 0 0 auto; padding: 12px 24px; }
    .fp-folder .fp-code { display: none; }
    .fp-folder .fp-tree { flex: 1 1 auto; border-left: 0; }
    .fp-tree { flex: 0 0 min(250px, 42%); display: flex; flex-direction: column; min-width: 0; min-height: 0;
      border-left: 1px solid var(--line); }
    .fp-tree.hidden { display: none; }
    .fp-tree-head { flex: 0 0 auto; display: flex; align-items: center; gap: 6px; padding: 8px 8px 4px; }
    .fp-filter { flex: 1 1 auto; min-width: 0; height: 28px; padding: 0 11px; border-radius: 999px;
      background: none; }
    .fp-list { flex: 1 1 auto; overflow: auto; padding: 4px; }
    .fp-row { display: flex; align-items: center; gap: 7px; width: 100%; height: 28px; padding: 0 8px; border: 0;
      border-radius: 8px; background: none; color: var(--text); font-size: 12.5px; text-align: left; }
    .fp-row:hover { background: var(--hover); }
    .fp-row.on { background: var(--surface-2); color: var(--ink); }
    .fp-row.asked { background: var(--hover); box-shadow: inset 0 0 0 1px var(--line); }
    .fp-menu.fp-context { position: fixed; top: 0; left: 0; right: auto; z-index: 9000; max-width: min(320px, calc(100vw - 12px)); }
    .fp-menu button:focus-visible { background: var(--hover); color: var(--ink); outline: none; }
    .fp-menu hr { height: 1px; margin: 4px 6px; border: 0; background: var(--line); }
    .fp-tree > .fp-note { flex: 0 0 auto; padding: 8px 12px; border-top: 1px solid var(--line); overflow-wrap: anywhere; }
    .fp-row .fp-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .fp-row .fp-chevron { transition: transform 120ms; color: var(--dim); }
    .fp-row.open .fp-chevron { transform: rotate(90deg); }
  `;
  document.head.appendChild(style);

  var PATHS = {
    search: 'M7 2.8a4.2 4.2 0 1 0 0 8.4 4.2 4.2 0 0 0 0-8.4zM10.1 10.1l3.1 3.1',
    file: 'M4 2.2h5l3 3v8.6H4zM9 2.2v3h3',
    chevron: 'M6 4l4 4-4 4',
    diff: 'M3 2.8h10v10.4H3zM8 5v3.4M6.3 6.7h3.4M6.3 10.8h3.4',
    find: 'M7.5 13.8H4V2.2h5l3 3v2M10.4 8.6a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4zM12 12.4l1.8 1.8',
    tree: 'M2.5 5.5h4l1 1.2h4v6.5h-9zM5 5.5V3h4l1 1.2h3.5v6.3h-2',
    open: 'M9 3h4v4M13 3 7.5 8.5M11.5 9.5v3.5H3V4.5h3.5',
    page: 'M2.2 3h11.6v10H2.2zM2.2 5.8h11.6M6.6 7.6L5 9.3l1.6 1.7M9.4 7.6L11 9.3l-1.6 1.7',
    down: 'M4 6.4 8 10.4 12 6.4',
    again: 'M12.8 8a4.8 4.8 0 1 1-1.5-3.5M12.8 2.6v2.6h-2.6'
  };
  function icon(name, more) {
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('class', 'fp-svg' + (more ? ' ' + more : ''));
    var path = document.createElementNS(svg.namespaceURI, 'path');
    path.setAttribute('d', PATHS[name]);
    svg.appendChild(path);
    return svg;
  }
  function el(tag, cls, words) {
    var node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (words !== undefined) { node.textContent = words; }
    return node;
  }
  function press(cls, label, name, doing) {
    var button = el('button', cls);
    button.type = 'button';
    if (label) { button.title = label; button.setAttribute('aria-label', label); }
    if (name) { button.appendChild(icon(name)); }
    if (doing) { button.addEventListener('click', doing); }
    return button;
  }
  function note(words) { return el('div', 'fp-note', words); }
  function baseName(path) { return path.split('/').pop(); }
  function parentsOf(path) {
    var parts = path.split('/');
    return parts.slice(0, -1).map(function (_, n) { return parts.slice(0, n + 1).join('/'); });
  }

  // ------------------------------------------------------------ the program
  var chat = '';
  var repository = '';
  var repositoryName = '';
  var generating = false;

  // One question about the folder of a chat. A failure comes back as an answer too.
  function ask(what, ofChat, path) {
    var asked = native
      ? native('workspace', { what: what, chat: ofChat, path: path || '' })
      : window.fetch('/api/workspace?what=' + what + '&chat=' + encodeURIComponent(ofChat)
          + '&path=' + encodeURIComponent(path || ''), { cache: 'no-store' })
        .then(function (answer) { return answer.json(); });
    return asked.then(function (answer) { return answer || { ok: false, status: 'No answer' }; },
      function (problem) { return { ok: false, status: String(problem) }; });
  }

  // ------------------------------------------------------------ handing out
  // Put a file, or a folder as an archive, into the Downloads folder. A page on another computer
  // leaves that to its browser, which also shows how far it has come. `say` takes the words for
  // the user: what is going on, and then what came of it.
  function download(ofChat, path, dir, say) {
    if (!native) {
      var link = el('a');
      link.href = '/api/workspace_file?chat=' + encodeURIComponent(ofChat) + '&path=' + encodeURIComponent(path);
      // The name the program sends goes before this one.
      link.download = '';
      document.body.appendChild(link);
      link.click();
      link.remove();
      return;
    }
    say(dir ? 'The folder is being zipped…' : 'The file is being saved…', true);
    native('workspace_save', { chat: ofChat, path: path }).then(function (made) {
      say('Saved to ' + made.path + (made.left ? '. ' + made.left + (made.left === 1 ? ' item' : ' items')
        + ' could not be included; a list is in the archive' : ''));
    }, function (problem) { say(String(problem)); });
  }

  function copyText(words, say) {
    var done = navigator.clipboard && navigator.clipboard.writeText
      ? navigator.clipboard.writeText(words) : Promise.reject();
    done.catch(function () { say('The path could not be copied: ' + words); });
  }

  // The menu of the right button of the mouse. One is open at a time.
  var shutContext = function () {};
  function contextMenu(event, lines, owner) {
    event.preventDefault();
    event.stopPropagation();
    shutContext();
    var box = el('div', 'fp-menu fp-context');
    box.setAttribute('role', 'menu');
    lines.forEach(function (line) {
      if (!line) { box.appendChild(el('hr')); return; }
      var button = press('', '', null, function () { shutContext(true); line[1](); });
      button.textContent = line[0];
      button.setAttribute('role', 'menuitem');
      box.appendChild(button);
    });
    box.addEventListener('contextmenu', function (again) { again.preventDefault(); });
    document.body.appendChild(box);
    if (owner) { owner.classList.add('asked'); }
    // The menu key has no place of its own, so the menu opens at the row.
    var x = event.clientX;
    var y = event.clientY;
    if (!x && !y && owner) {
      var at = owner.getBoundingClientRect();
      x = at.left + 24;
      y = at.bottom;
    }
    box.style.left = Math.max(6, Math.min(x, window.innerWidth - box.offsetWidth - 6)) + 'px';
    box.style.top = Math.max(6, y + box.offsetHeight + 6 > window.innerHeight ? y - box.offsetHeight : y) + 'px';
    var buttons = Array.from(box.querySelectorAll('button'));
    buttons[0].focus({ preventScroll: true });

    function outside(happened) { if (!box.contains(happened.target)) { shutContext(); } }
    function key(pressed) {
      var step = { ArrowDown: 1, ArrowUp: -1 }[pressed.key];
      if (step) {
        buttons[(buttons.indexOf(document.activeElement) + step + buttons.length) % buttons.length].focus();
      } else if (pressed.key === 'Escape' || pressed.key === 'Tab') {
        shutContext(true);
      } else { return; }
      pressed.preventDefault();
      pressed.stopPropagation();
    }
    function away() { shutContext(); }
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('wheel', outside, true);
    document.addEventListener('keydown', key, true);
    window.addEventListener('resize', away);
    window.addEventListener('blur', away);
    shutContext = function (back) {
      shutContext = function () {};
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('wheel', outside, true);
      document.removeEventListener('keydown', key, true);
      window.removeEventListener('resize', away);
      window.removeEventListener('blur', away);
      box.remove();
      if (owner) { owner.classList.remove('asked'); }
      if (back && owner && owner.isConnected) { owner.focus({ preventScroll: true }); }
    };
  }

  // What can be done with a file or a folder. `first` is the line that opens it here, and an empty
  // path is the whole folder.
  function linesFor(ofChat, path, dir, first, say) {
    function openWith(way) {
      native('workspace_open', { chat: ofChat, path: path, with: way }).catch(function (problem) { say(String(problem)); });
    }
    var lines = first ? [first] : [];
    if (native) {
      if (!dir) { lines.push(['Open with the default program', function () { openWith('default'); }]); }
      lines.push([dir ? 'Open in the file manager' : 'Open the containing folder', function () { openWith('folder'); }]);
    }
    lines.push(['Copy the path', function () {
      ask('list', ofChat, '').then(function (answer) {
        if (!answer.root) { say(answer.status || 'The folder is not there'); return; }
        var parts = answer.root.indexOf('\\') >= 0 ? '\\' : '/';
        copyText(path ? answer.root.replace(/[\\/]$/, '') + parts + path.split('/').join(parts) : answer.root, say);
      });
    }], null, [dir ? 'Download folder as ZIP' : 'Download file', function () { download(ofChat, path, dir, say); }]);
    return lines;
  }

  // ------------------------------------------------------------ the New tab page
  var ADDRESS = /^(https?:\/\/\S+|(www\.)?[a-z0-9-]+(\.[a-z0-9-]+)*\.(com|org|net|io|dev|ai|app|edu|gov|uk|de)(\/\S*)?)$/i;

  function addressOf(words) {
    var text = words.trim();
    if (!ADDRESS.test(text)) { return ''; }
    return /^https?:\/\//i.test(text) ? text : 'https://' + text;
  }

  function newTab() {
    var there = sidebar.find(function (one) { return one.fresh; });
    if (there) { sidebar.select(there.id); there.input.focus(); return; }
    var page = el('div', 'fp-new');
    var box = el('div', 'fp-search');
    var input = el('input');
    input.type = 'text';
    input.spellcheck = false;
    input.placeholder = 'Search files or enter a URL';
    input.setAttribute('aria-label', input.placeholder);
    box.append(icon('search'), input);
    var results = el('ul', 'fp-results');
    var said = el('div', 'fp-note');
    var tasks = press('fp-act', '', null, function () {
      if (window.autumnTasks) { window.autumnTasks.open(record.id); }
    });
    tasks.textContent = 'Terminal tasks';
    tasks.style.padding = '0 14px';
    var designs = press('fp-act', '', null, function () {
      if (window.autumnMockups) { window.autumnMockups.open(record.id); }
    });
    designs.textContent = 'Designs';
    designs.style.padding = '0 14px';
    var ways = el('div', 'fp-ways');
    var copy = press('fp-act', '', null, function () {
      if (window.autumnSafeCopy) { window.autumnSafeCopy.open(record.id); }
    });
    copy.textContent = 'Safe copy';
    copy.style.padding = '0 14px';
    var board = press('fp-act', '', null, function () {
      if (window.autumnBoard) { window.autumnBoard.open(record.id); }
    });
    board.textContent = 'Board';
    board.style.padding = '0 14px';
    ways.append(tasks, designs, board, copy);
    page.append(box, results, said, ways);
    var record = sidebar.add({ label: 'New tab', icon: '', fresh: true, closable: false, input: input });
    record.pane.appendChild(page);
    var at = 0;
    var turn = 0;
    var timer = 0;

    function rows() { return Array.from(results.querySelectorAll('button')); }
    function mark() {
      rows().forEach(function (row, n) { row.classList.toggle('on', n === at); });
      var now = rows()[at];
      if (now) { now.scrollIntoView({ block: 'nearest' }); }
    }
    function line(name, where, chosen, path) {
      var item = el('li');
      var row = press('', '', null, chosen);
      if (path) {
        row.addEventListener('contextmenu', function (event) {
          contextMenu(event, linesFor(chat, path, false, ['Open', chosen], function (words) { said.textContent = words; }), row);
        });
      }
      row.append(el('span', '', name), el('span', 'fp-where', where));
      item.appendChild(row);
      results.appendChild(item);
    }
    function look() {
      var words = input.value.trim();
      var mine = ++turn;
      var url = addressOf(words);
      if (!words) { results.replaceChildren(); said.textContent = ''; return; }
      ask('search', chat, words).then(function (answer) {
        if (mine !== turn) { return; }
        results.replaceChildren();
        at = 0;
        if (url) {
          line('Open ' + url, 'in the browser', function () {
            sidebar.close(record.id);
            sidebar.browse(url);
          });
        }
        (answer.files || []).forEach(function (path) {
          line(baseName(path), path, function () { openFile(path, { inPlaceOf: record.id }); }, path);
        });
        said.textContent = answer.ok === false ? answer.status
          : (rows().length ? '' : 'No file has that name');
        mark();
      });
    }
    input.addEventListener('input', function () {
      window.clearTimeout(timer);
      timer = window.setTimeout(look, 120);
    });
    input.addEventListener('keydown', function (event) {
      var count = rows().length;
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        if (count) { at = (at + (event.key === 'ArrowDown' ? 1 : count - 1)) % count; mark(); }
      } else if (event.key === 'Enter') {
        event.preventDefault();
        var url = addressOf(input.value);
        if (url && /^(https?:\/\/|www\.)/i.test(input.value.trim())) {
          sidebar.close(record.id);
          sidebar.browse(url);
        } else if (rows()[at]) {
          rows()[at].click();
        }
      } else if (event.key === 'Escape' && input.value) {
        event.preventDefault();
        input.value = '';
        look();
      }
    });
    sidebar.select(record.id);
    input.focus();
  }

  // ------------------------------------------------------------ the tree
  var treeShown = true;
  var tree = el('div', 'fp-tree');
  var treeHead = el('div', 'fp-tree-head');
  var filterBox = el('div', 'fp-filter');
  var filter = el('input');
  filter.type = 'text';
  filter.spellcheck = false;
  filter.placeholder = 'Filter files…';
  filter.setAttribute('aria-label', 'Filter files');
  filterBox.append(icon('search'), filter);
  var again = press('gs-icon', 'Read the folder again', 'again', function () { drawTree(); reload(); });
  treeHead.append(filterBox, again);
  var list = el('div', 'fp-list');
  list.setAttribute('role', 'tree');
  tree.append(treeHead, list);
  // The folders left open, for each chat, and the file shown.
  var opened = new Map();
  var treeChat = '';
  var shownPath = '';
  var treeTurn = 0;

  // Words under the tree. Those of work that goes on stay until it is over.
  var treeSaid = null;
  var treeSaidTimer = 0;
  function sayUnder(words, stays) {
    window.clearTimeout(treeSaidTimer);
    if (!treeSaid) { treeSaid = note(''); treeSaid.setAttribute('role', 'status'); }
    treeSaid.textContent = words;
    tree.appendChild(treeSaid);
    if (!stays) { treeSaidTimer = window.setTimeout(function () { treeSaid.remove(); }, 8000); }
  }
  // Beside the rows, the menu is that of the whole folder.
  list.addEventListener('contextmenu', function (event) {
    contextMenu(event, linesFor(treeChat, '', true, null, sayUnder), null);
  });

  function openFolders() {
    if (!opened.has(treeChat)) { opened.set(treeChat, new Set()); }
    return opened.get(treeChat);
  }

  function treeRow(path, name, dir, depth) {
    var row = press('fp-row', '', null);
    row.setAttribute('role', 'treeitem');
    row.dataset.path = path;
    row.style.paddingLeft = (8 + depth * 14) + 'px';
    row.title = path;
    row.append(dir ? icon('chevron', 'fp-chevron') : icon('file'), el('span', 'fp-name', name));
    row.classList.toggle('on', path === shownPath);
    if (dir) {
      var open = openFolders().has(path);
      row.classList.toggle('open', open);
      row.setAttribute('aria-expanded', String(open));
      row.addEventListener('click', function () {
        if (openFolders().has(path)) { openFolders().delete(path); } else { openFolders().add(path); }
        drawTree();
      });
    } else {
      // One press looks at a file; a second keeps its tab.
      row.addEventListener('click', function () { openFile(path, { preview: true, chat: treeChat }); });
      row.addEventListener('dblclick', function () { openFile(path, { chat: treeChat }); });
    }
    row.addEventListener('contextmenu', function (event) {
      var first = dir ? [openFolders().has(path) ? 'Close' : 'Open', function () { row.click(); }]
        : ['Open', function () { openFile(path, { chat: treeChat }); }];
      contextMenu(event, linesFor(treeChat, path, dir, first, sayUnder), row);
    });
    return row;
  }

  // The rows of one folder and of the open folders in it, in the order they are shown.
  function branch(path, depth, mine) {
    return ask('list', treeChat, path).then(function (answer) {
      if (mine !== treeTurn) { return []; }
      if (!answer.ok) { return depth ? [] : [note(answer.status)]; }
      var parts = (answer.entries || []).map(function (entry) {
        var child = path ? path + '/' + entry.name : entry.name;
        var row = treeRow(child, entry.name, entry.dir, depth);
        if (!entry.dir || !openFolders().has(child)) { return Promise.resolve([row]); }
        return branch(child, depth + 1, mine).then(function (under) { return [row].concat(under); });
      });
      return Promise.all(parts).then(function (made) {
        var rows = [].concat.apply([], made);
        if (!rows.length && !depth) { rows.push(note('The folder is empty')); }
        if (answer.more) { rows.push(note('More files than are listed')); }
        return rows;
      });
    });
  }

  function drawTree() {
    var mine = ++treeTurn;
    var words = filter.value.trim();
    var made = words
      ? ask('search', treeChat, words).then(function (answer) {
          var found = (answer.files || []).map(function (path) {
            var row = treeRow(path, path, false, 0);
            return row;
          });
          return found.length ? found : [note(answer.ok === false ? answer.status : 'No file has that name')];
        })
      : branch('', 0, mine);
    return made.then(function (rows) {
      if (mine !== treeTurn) { return; }
      var top = list.scrollTop;
      list.replaceChildren.apply(list, rows);
      list.scrollTop = top;
    });
  }
  var filterTimer = 0;
  filter.addEventListener('input', function () {
    window.clearTimeout(filterTimer);
    filterTimer = window.setTimeout(drawTree, 120);
  });
  filter.addEventListener('keydown', function (event) {
    if (event.key === 'Escape' && filter.value) { event.preventDefault(); filter.value = ''; drawTree(); }
  });

  // Open the folders a file is in, and bring its row into sight.
  function reveal(path) {
    shownPath = path;
    filter.value = '';
    parentsOf(path).forEach(function (folder) { openFolders().add(folder); });
    drawTree().then(function () {
      var row = Array.from(list.querySelectorAll('.fp-row')).find(function (one) {
        return one.dataset.path === path;
      });
      if (row) { row.scrollIntoView({ block: 'nearest' }); }
    });
  }

  // ------------------------------------------------------------ one file
  function openFile(path, how) {
    how = how || {};
    var ofChat = how.chat !== undefined ? how.chat : chat;
    var there = sidebar.find(function (one) { return one.path === path && one.chat === ofChat; });
    if (there) {
      if (!how.preview) { there.pin(); }
      if (how.inPlaceOf) { sidebar.close(how.inPlaceOf, there.id); }
      if (how.line) { there.view.goTo(how.line); }
      sidebar.select(there.id);
      return;
    }
    // A file only looked at gives its tab to the next one looked at.
    var instead = how.inPlaceOf;
    if (how.preview && !instead) {
      var held = sidebar.find(function (one) { return one.path !== undefined && one.preview; });
      if (held) { instead = held.id; }
    }
    var view = fileView(path, ofChat, how);
    var record = sidebar.add({ label: baseName(path), title: path, icon: 'file', preview: !!how.preview,
      path: path, chat: ofChat, view: view, onSelect: function () { view.show(); }, onClose: view.letGo }, instead);
    view.record = record;
    record.pane.appendChild(view.node);
    sidebar.select(record.id);
  }

  // A whole folder in a tab of its own. `within` is a folder in it to unfold and bring into sight.
  // A folder has one tab, whatever was asked for in it.
  function openFolder(place, name, within) {
    var there = sidebar.find(function (one) { return one.folder === place; });
    if (!there) {
      var view = fileView('', place, { folder: true });
      there = sidebar.add({ label: name || 'Folder', icon: 'folder', folder: place, view: view,
        onSelect: function () { view.show(); } });
      view.record = there;
      there.pane.appendChild(view.node);
    }
    if (within) { there.view.within = within; }
    sidebar.select(there.id);
  }

  // Follow a link of an answer. The program says where it leads, and a link that leads nowhere says
  // so in a tab, which the next link takes over.
  function follow(address) {
    ask('follow', chat, address).then(function (answer) {
      var lost = sidebar.find(function (one) { return one.lost; });
      if (answer.ok && answer.dir) {
        // The folder of a repository is one tab, whichever chat it was opened from. That of a chat
        // with no repository is called by the id of the chat, which says nothing to the user.
        var place = answer.place === chat && repository ? 'repo:' + repository : answer.place;
        var name = answer.root.split(/[\\/]/).filter(Boolean).pop() || answer.root;
        openFolder(place, place === chat ? 'Working folder' : place === 'repo:' + repository ? repositoryName
          : name.replace('_' + place.slice(5), ''), answer.path);
        if (lost) { sidebar.close(lost.id); }
      } else if (answer.ok) {
        openFile(answer.path, { chat: answer.place, line: answer.line || 0, shown: true, inPlaceOf: lost && lost.id });
      } else {
        var record = sidebar.add({ label: baseName(address) || address, title: address, icon: 'file', lost: true }, lost && lost.id);
        var page = el('div', 'fp-new');
        page.appendChild(note(answer.status || 'The file could not be opened'));
        record.pane.appendChild(page);
        sidebar.select(record.id);
      }
    });
  }
  document.addEventListener('click', function (event) {
    var link = event.target.closest && event.target.closest('a.link.file');
    if (!link) { return; }
    event.preventDefault();
    follow(link.dataset.file);
  });
  document.addEventListener('keydown', function (event) {
    if (event.key === 'Enter' && event.target.matches && event.target.matches('a.link.file')) {
      event.preventDefault();
      follow(event.target.dataset.file);
    }
  });

  function reload() {
    var record = sidebar.active();
    if (record && record.view) { record.view.load(); }
  }

  // The kinds of text that also make a page of their own, by the ending of the file.
  function madeKind(path) {
    var ending = (/\.([^./]+)$/.exec(path) || ['', ''])[1].toLowerCase();
    if (/^(md|markdown|mdx)$/.test(ending)) { return 'marks'; }
    if (/^x?html?$/.test(ending)) { return 'page'; }
    return ending === 'svg' ? 'drawing' : '';
  }

  // How a file is first shown: `how.line` at that line, `how.shown` as what it makes where it makes
  // something, and otherwise as its text. With `how.folder` there is no file, and the tree is all.
  function fileView(path, ofChat, how) {
    how = how || {};
    var view = { record: null, within: '' };
    var node = view.node = el('div', 'fp-file' + (how.folder ? ' fp-folder' : ''));
    var kind = madeKind(path);
    var made = !!(kind && how.shown && !how.line);
    var line = how.line || 0;
    var bar = el('div', 'fp-bar');
    var crumbs = el('div', 'fp-crumbs');
    var changes = false;
    // Which of the three the file is shown as: its text, what changed in it, or what it makes.
    function showAs(asChanges, asMade) {
      changes = asChanges;
      made = asMade;
      diffButton.classList.toggle('on', changes);
      diffButton.title = changes ? 'Show the file' : 'Show changes';
      diffButton.setAttribute('aria-label', diffButton.title);
      madeButton.classList.toggle('on', made);
      madeButton.title = made ? 'Show the text of the file' : 'Show what the file makes';
      madeButton.setAttribute('aria-label', madeButton.title);
    }
    var madeButton = press('fp-act', 'Show what the file makes', 'page', function () { showAs(false, !made); view.load(); });
    var diffButton = press('fp-act', 'Show changes', 'diff', function () { showAs(!changes, false); view.load(); });
    var findButton = press('fp-act', 'Find in this file', 'find', function () { findShow(findRow.hidden); });
    var opener = el('div', 'fp-open');
    var openButton = press('fp-act', how.folder ? 'Ways to open this folder' : 'Ways to open this file', 'open', function () {
      if (menu.hidden) { fillMenu(); } else { menu.hidden = true; }
    });
    openButton.append(el('span', '', 'Open'), icon('down'));
    var menu = el('div', 'fp-menu');
    menu.hidden = true;
    opener.append(openButton, menu);
    var treeButton = press('fp-act', 'Show or hide the files', 'tree', function () {
      treeShown = !treeShown;
      place();
    });
    madeButton.hidden = !kind;
    showAs(false, made);
    bar.append(crumbs);
    if (!how.folder) { bar.append(madeButton, diffButton, findButton); }
    bar.append(opener);
    if (!how.folder) { bar.append(treeButton); }

    var findRow = el('div', 'fp-find');
    var findInput = el('input');
    findInput.type = 'text';
    findInput.spellcheck = false;
    findInput.placeholder = 'Find in this file';
    findInput.setAttribute('aria-label', findInput.placeholder);
    var findCount = el('span');
    var findPrev = press('', 'Previous', null, function () { step(-1); });
    findPrev.textContent = '↑';
    var findNext = press('', 'Next', null, function () { step(1); });
    findNext.textContent = '↓';
    var findShut = press('', 'Close', null, function () { findShow(false); });
    findShut.textContent = '×';
    findRow.append(findInput, findCount, findPrev, findNext, findShut);
    findRow.hidden = true;

    var body = el('div', 'fp-body');
    var code = el('div', 'fp-code');
    code.tabIndex = 0;
    body.appendChild(code);
    node.append(bar, findRow, body);

    var full = path;
    var marks = [];
    var current = 0;
    var turn = 0;
    var held = '';
    // The address the bytes of a film are held at, given back when they are shown no more.
    var bytesAt = '';
    view.letGo = function () {
      if (bytesAt) { URL.revokeObjectURL(bytesAt); }
      bytesAt = '';
    };

    function place() {
      treeButton.classList.toggle('on', treeShown);
      tree.classList.toggle('hidden', !treeShown && !how.folder);
      if (tree.parentNode !== body) { body.appendChild(tree); }
    }

    // The path in parts, with the first parts given up until what is left has room.
    function drawCrumbs() {
      var parts = full.split(/[\\/]/).filter(Boolean);
      var inFolder = path ? path.split('/').length : 0;
      var skipped = 0;
      function draw() {
        crumbs.replaceChildren();
        if (skipped) { crumbs.append(el('span', '', '… /')); }
        parts.slice(skipped).forEach(function (part, n) {
          var index = n + skipped;
          if (n) { crumbs.append(el('span', '', '/')); }
          var button = press(index === parts.length - 1 ? 'fp-last' : '', '', null);
          button.textContent = part;
          button.title = part;
          // A part inside the folder of the chat opens the tree at it.
          var within = index - (parts.length - inFolder);
          if (within >= 0) {
            button.addEventListener('click', function () {
              treeShown = true;
              place();
              var to = path.split('/').slice(0, within + 1).join('/');
              if (index < parts.length - 1) { openFolders().add(to); }
              reveal(path);
            });
          }
          crumbs.appendChild(button);
        });
      }
      draw();
      while (crumbs.clientWidth && crumbs.scrollWidth > crumbs.clientWidth && skipped < parts.length - 1) {
        skipped++;
        draw();
      }
      // A name too long even on its own is cut short.
      if (crumbs.scrollWidth > crumbs.clientWidth && crumbs.lastChild) { crumbs.lastChild.style.flexShrink = '1'; }
    }

    function rowOf(number, cls) {
      var row = el('div', 'fp-line' + (cls ? ' ' + cls : ''));
      row.appendChild(el('span', 'fp-num', number));
      return row;
    }

    function endingOf() {
      var name = baseName(path);
      return name.indexOf('.') >= 0 ? name.split('.').pop() : name;
    }

    // The text a line at a time, with the colours of its type of code carried across lines.
    function drawText(text, more) {
      var kind = typeof codeKind === 'function' ? codeKind(endingOf()) : '';
      var runs = kind && text.length < 400000 && (typeof chatting !== 'object' || chatting.highlight !== false)
        ? codeRuns(text, kind) : [['', text]];
      var lines = [[]];
      runs.forEach(function (run) {
        run[1].split('\n').forEach(function (piece, n) {
          if (n) { lines.push([]); }
          if (piece) { lines[lines.length - 1].push([run[0], piece]); }
        });
      });
      if (lines.length > 1 && !lines[lines.length - 1].length) { lines.pop(); }
      var shown = lines.slice(0, 20000);
      code.style.setProperty('--digits', String(shown.length).length);
      var made = document.createDocumentFragment();
      shown.forEach(function (pieces, n) {
        var row = rowOf(String(n + 1));
        var words = el('span', 'fp-text');
        pieces.forEach(function (piece) {
          words.appendChild(piece[0] ? el('span', 't-' + piece[0], piece[1])
            : document.createTextNode(piece[1]));
        });
        if (!pieces.length) { words.textContent = ' '; }
        row.appendChild(words);
        made.appendChild(row);
      });
      if (more || lines.length > shown.length) { made.appendChild(note('Only the start of the file is shown')); }
      code.appendChild(made);
    }

    function drawChanges(answer) {
      if (!answer.git) { code.appendChild(note('This file is not in a git repository')); return; }
      if (!answer.lines.length) { code.appendChild(note('No changes since the last commit')); return; }
      code.style.setProperty('--digits', 4);
      var made = document.createDocumentFragment();
      answer.lines.forEach(function (line) {
        var kind = line[0];
        if (kind === '@') { made.appendChild(el('div', 'fp-line gap', '⋯')); return; }
        var row = rowOf(String(line[2] || line[1]), kind === '+' ? 'add' : (kind === '-' ? 'cut' : ''));
        row.append(el('span', 'fp-sign', kind), el('span', 'fp-text', line[3] || ' '));
        made.appendChild(row);
      });
      code.appendChild(made);
    }

    // What stands in the place of a file that cannot be shown: why, and the ways out of here. A page
    // on another computer cannot start a program on this one, so it is given the file.
    function outside(why) {
      var box = el('div', 'fp-outside');
      var row = el('div');
      function way(label, doing) {
        var button = press('fp-act', '', null, doing);
        button.textContent = label;
        row.appendChild(button);
      }
      if (native) {
        way('Open with the default program', function () { openWith('default'); });
        way('Open the containing folder', function () { openWith('folder'); });
      } else {
        way('Download the file', function () { download(ofChat, path, false, say); });
      }
      box.append(note(why), row);
      return box;
    }

    // A film, a sound or a document of pages, whose bytes are asked for by themselves.
    function drawMedia(answer, stamp) {
      code.appendChild(note('The file is being read…'));
      ask('bytes', ofChat, path).then(function (got) {
        // Something else is shown by now.
        if (stamp !== held) { return; }
        code.replaceChildren();
        if (!got.ok) { code.appendChild(outside(got.status)); return; }
        view.letGo();
        bytesAt = videoBlobUrl(got.data);
        code.classList.toggle('whole', answer.media !== 'audio');
        if (answer.media === 'document') {
          var frame = el('iframe');
          frame.title = baseName(path);
          frame.src = bytesAt || got.data;
          code.append(frame, outside('If no page stands above, this computer shows such a document in another program.'));
          return;
        }
        var player = el(answer.media);
        player.controls = true;
        player.src = bytesAt || got.data;
        function failed() {
          if (!player.isConnected) { return; }
          code.classList.remove('whole');
          code.replaceChildren(outside('This file cannot be played here'));
        }
        player.addEventListener('error', failed);
        // The web view of the window may lack what plays a file and say nothing of it.
        window.setTimeout(function () { if (player.networkState === player.NETWORK_NO_SOURCE) { failed(); } }, 3000);
        code.appendChild(player);
      });
    }

    // What the text of a file makes: the page of markdown, the page of html, or the drawing. The page
    // of html is in a frame that reaches neither this page nor the program.
    function drawMade(text) {
      if (kind === 'marks') {
        var held = el('div', 'look-md');
        blocks(text).forEach(function (one) { held.appendChild(blockNode(one)); });
        code.appendChild(held);
      } else if (kind === 'page') {
        code.classList.add('whole');
        var frame = el('iframe');
        frame.setAttribute('sandbox', 'allow-scripts');
        frame.title = baseName(path);
        frame.srcdoc = withStorage(withLocalLinks(text));
        code.appendChild(frame);
      } else {
        var picture = el('img');
        picture.alt = baseName(path);
        picture.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(text);
        code.appendChild(picture);
      }
    }

    // Bring a line into sight, now or when the file has been read.
    function atLine() {
      if (!line || changes || made) { return; }
      var row = code.querySelectorAll('.fp-line')[line - 1];
      line = 0;
      code.querySelectorAll('.fp-line.at').forEach(function (one) { one.classList.remove('at'); });
      if (!row) { return; }
      row.classList.add('at');
      row.scrollIntoView({ block: 'center' });
    }
    view.goTo = function (number) {
      line = number;
      showAs(false, false);
    };

    view.load = function () {
      if (how.folder) {
        return ask('list', ofChat, '').then(function (answer) {
          if (answer.root && answer.root !== full) { full = answer.root; drawCrumbs(); }
        });
      }
      var mine = ++turn;
      var wanted = changes ? 'diff' : 'read';
      return ask(wanted, ofChat, path).then(function (answer) {
        if (mine !== turn) { return; }
        var stamp = wanted + made + JSON.stringify(answer);
        if (answer.full && answer.full !== full) { full = answer.full; drawCrumbs(); }
        // A file that reads as it did keeps its place and what is selected in it.
        if (stamp === held) { atLine(); return; }
        held = stamp;
        var top = code.scrollTop;
        code.replaceChildren();
        code.classList.remove('whole');
        marks = [];
        if (!answer.ok) { code.appendChild(note(answer.status)); }
        else if (changes) { drawChanges(answer); }
        else if (answer.image) {
          var picture = el('img');
          picture.alt = baseName(path);
          picture.src = answer.image;
          code.appendChild(picture);
        }
        else if (answer.media) { drawMedia(answer, stamp); }
        else if (answer.binary) { code.appendChild(outside('This file cannot be shown here')); }
        else if (made) { drawMade(answer.text || ''); }
        else { drawText(answer.text || '', answer.more); }
        code.scrollTop = top;
        if (!findRow.hidden) { findIn(); }
        atLine();
      });
    };

    view.show = function () {
      menu.hidden = true;
      place();
      if (treeChat !== ofChat) { treeChat = ofChat; }
      if (how.folder && view.within) { openFolders().add(view.within); }
      reveal(how.folder ? view.within : path);
      view.within = '';
      drawCrumbs();
      view.load();
    };

    // ---- finding
    function clearMarks() {
      code.querySelectorAll('mark').forEach(function (one) {
        var home = one.parentNode;
        one.replaceWith(document.createTextNode(one.textContent));
        home.normalize();
      });
      marks = [];
    }

    // Mark what is found in one line, where it may run across pieces of different colours. A
    // found part is a list of the marks it was made of.
    function markLine(words, wanted) {
      var low = words.textContent.toLowerCase();
      var spans = [];
      for (var from = low.indexOf(wanted); from >= 0; from = low.indexOf(wanted, from + wanted.length)) {
        spans.push([from, from + wanted.length]);
      }
      if (!spans.length) { return; }
      var walker = document.createTreeWalker(words, NodeFilter.SHOW_TEXT);
      var texts = [];
      var start = 0;
      while (walker.nextNode()) {
        texts.push([walker.currentNode, start]);
        start += walker.currentNode.length;
      }
      var found = spans.map(function () { return []; });
      // From the end, so the places still to be marked do not move.
      for (var t = texts.length - 1; t >= 0; t--) {
        var textNode = texts[t][0];
        var begin = texts[t][1];
        var end = begin + textNode.length;
        for (var n = spans.length - 1; n >= 0; n--) {
          var a = Math.max(spans[n][0], begin);
          var b = Math.min(spans[n][1], end);
          if (a >= b) { continue; }
          var range = document.createRange();
          range.setStart(textNode, a - begin);
          range.setEnd(textNode, b - begin);
          var mark = el('mark');
          range.surroundContents(mark);
          found[n].unshift(mark);
        }
      }
      found.forEach(function (one) { if (marks.length < 2000) { marks.push(one); } });
    }

    function findIn() {
      clearMarks();
      var wanted = findInput.value.toLowerCase();
      if (wanted) {
        code.querySelectorAll('.fp-text').forEach(function (words) {
          if (marks.length < 2000) { markLine(words, wanted); }
        });
      }
      current = 0;
      step(0);
    }

    function step(by) {
      if (marks[current]) { marks[current].forEach(function (one) { one.classList.remove('now'); }); }
      if (!marks.length) { findCount.textContent = findInput.value ? 'Not found' : ''; return; }
      current = (current + by + marks.length) % marks.length;
      marks[current].forEach(function (one) { one.classList.add('now'); });
      marks[current][0].scrollIntoView({ block: 'center' });
      findCount.textContent = (current + 1) + ' of ' + marks.length;
    }

    function findShow(on) {
      findRow.hidden = !on;
      findButton.classList.toggle('on', on);
      // Only the text of the file is searched, so that is shown.
      if (on && made) { showAs(false, false); view.load(); }
      if (on) { findInput.focus(); findInput.select(); findIn(); } else { clearMarks(); findCount.textContent = ''; }
    }
    findInput.addEventListener('input', findIn);
    findInput.addEventListener('keydown', function (event) {
      if (event.key === 'Enter') { event.preventDefault(); step(event.shiftKey ? -1 : 1); }
      if (event.key === 'Escape') { event.preventDefault(); findShow(false); code.focus(); }
    });
    node.addEventListener('keydown', function (event) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        findShow(true);
      } else if (event.key === 'Escape' && !menu.hidden) {
        event.preventDefault();
        menu.hidden = true;
      }
    });

    // ---- opening
    var saidLine = null;
    var saidTimer = 0;
    function say(words, stays) {
      findCount.textContent = '';
      window.clearTimeout(saidTimer);
      if (!saidLine) { saidLine = note(''); saidLine.setAttribute('role', 'status'); }
      saidLine.textContent = words;
      node.insertBefore(saidLine, body);
      if (!stays) { saidTimer = window.setTimeout(function () { saidLine.remove(); }, 8000); }
    }
    function openWith(way) {
      native('workspace_open', { chat: ofChat, path: path, with: way })
        .catch(function (problem) { say(String(problem)); });
    }
    function copy() { copyText(full, say); }
    function fillMenu() {
      function line(label, doing) {
        var button = press('', '', null, function () { menu.hidden = true; doing(); });
        button.textContent = label;
        menu.appendChild(button);
      }
      var editors = native ? native('workspace_editors').catch(function () { return []; }) : Promise.resolve([]);
      editors.then(function (found) {
        menu.replaceChildren();
        // A page on another computer has no way of starting a program on this one.
        if (native) {
          if (how.folder) {
            line('Open in the file manager', function () { openWith('folder'); });
          } else {
            line('Open with the default program', function () { openWith('default'); });
            line('Open the containing folder', function () { openWith('folder'); });
          }
          (found || []).forEach(function (editor) {
            line('Open in ' + editor.label, function () { openWith(editor.id); });
          });
        }
        line('Copy the path', copy);
        line(how.folder ? 'Download folder as ZIP' : 'Download file', function () { download(ofChat, path, !!how.folder, say); });
        menu.hidden = false;
      });
    }
    document.addEventListener('pointerdown', function (event) {
      if (!menu.hidden && !opener.contains(event.target)) { menu.hidden = true; }
    });
    if (window.ResizeObserver) { new ResizeObserver(drawCrumbs).observe(crumbs); }

    return view;
  }

  // ------------------------------------------------------------ keeping up
  window.addEventListener('autumn-agentic-state', function (event) {
    var state = event.detail;
    if (!state) { return; }
    var nowChat = (state.chat && state.chat.id) || '';
    var nowRepository = (state.repository && state.repository.id) || '';
    var finished = generating && !state.generating;
    var moved = nowChat !== chat || nowRepository !== repository;
    chat = nowChat;
    repository = nowRepository;
    repositoryName = (state.repository && state.repository.name) || '';
    generating = !!state.generating;
    if (!sidebar.isOpen()) { return; }
    // What the model wrote is read again when its answer is over.
    var record = sidebar.active();
    if (moved && record && record.fresh) { treeChat = chat; }
    if (finished && record && record.view) { drawTree(); record.view.load(); }
  });

  window.autumnFiles = {
    newTab: newTab,
    open: function (path) { openFile(path, {}); },
    openFolder: openFolder,
    follow: follow
  };
})();
