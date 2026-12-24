// The Players tab of the general sidebar. In an orchestration the chat leads several players, chats
// that work at the same time, each with a context of its own. The tab lists them with what each is
// doing and how much of its context is in use, and shows the conversation of the one that is chosen,
// drawn the way a chat is. The user watches here and writes to the orchestrator: only it writes to the
// players. The tab opens by itself when the players are set to work, and is opened again from the tag
// over the box of the message.
(function () {
  'use strict';

  var sidebar = window.autumnSidebar;
  if (!sidebar) { return; }

  var style = document.createElement('style');
  style.textContent = `
    .pl-list { flex: 0 0 auto; max-height: 42%; overflow: auto; margin: 0; padding: 6px; border-bottom: 1px solid var(--line); scrollbar-width: thin; }
    .pl-row { display: grid; grid-template-columns: 7px minmax(0, 1fr) auto; align-items: center; column-gap: 10px; width: 100%;
      padding: 7px 9px; border: 0; border-radius: var(--r-s); background: none; color: var(--dim); font: inherit; font-size: 12px;
      line-height: 1.45; text-align: left; cursor: pointer; }
    .pl-row:hover { background: var(--hover); }
    .pl-row[aria-selected="true"] { background: var(--accent-soft); }
    .pl-row:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
    .pl-row > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .pl-row .pl-name { color: var(--text); font-size: 13px; font-weight: 600; }
    .pl-row .pl-role { grid-column: 2; grid-row: 2; }
    .pl-row .pl-does { grid-column: 3; text-align: right; }
    .pl-row .pl-used { grid-column: 3; grid-row: 2; text-align: right; font-variant-numeric: tabular-nums; }
    .pl-row.busy .pl-does { color: var(--accent); }
    body.silver .pl-row.busy .pl-does { color: var(--text); }
    .pl-row .sc-dot { margin: 0; padding: 0; }
    .pl-list { container-type: inline-size; }
    @container (max-width: 250px) {
      .pl-row { grid-template-columns: 7px minmax(0, 1fr); }
      .pl-row .pl-role { display: none; }
      .pl-row .pl-does, .pl-row .pl-used { grid-column: 2; text-align: left; }
      .pl-row .pl-does { grid-row: 2; }
      .pl-row .pl-used { grid-row: 3; }
    }
  `;
  document.head.appendChild(style);

  // The tab, and what is drawn in it.
  var view = null;
  var latest = null;
  // The players whose tab the user closed, or that were shown already: the tab opens by itself once.
  var opened = '';
  // The player the user pressed, until the state has it: the row answers at once.
  var wanted = '';

  function node(tag, cls, words) {
    var one = document.createElement(tag);
    if (cls) { one.className = cls; }
    if (words !== undefined) { one.textContent = words; }
    return one;
  }

  function say(one) {
    if (one.phase === 'working') { return one.doing || 'Working'; }
    if (one.phase === 'stopped') { return 'Stopped'; }
    return one.unread ? 'Wrote back' : 'Waiting';
  }

  function count(number) { return Number(number || 0).toLocaleString('en-US'); }

  function open() {
    var record = sidebar.add({
      label: 'Players', icon: 'players',
      onSelect: function () { if (view && latest) { draw(latest); } },
      onClose: function () { view = null; }
    });
    var page = node('div', 'sc');
    var list = node('div', 'pl-list');
    list.setAttribute('role', 'listbox');
    list.setAttribute('aria-label', 'Players');
    list.addEventListener('click', function (event) {
      var row = event.target.closest('.pl-row');
      if (row) { choose(row.dataset.player); }
    });
    list.addEventListener('keydown', function (event) {
      var step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
      var rows = Array.from(list.children);
      var next = step && rows[rows.indexOf(document.activeElement) + step];
      if (!next) { return; }
      event.preventDefault();
      next.focus();
      choose(next.dataset.player);
    });
    var head = node('div', 'sc-head');
    var line = node('div', 'sc-line');
    var state = node('span', 'sc-state');
    var read = node('button', 'sc-read', 'Its part');
    read.type = 'button';
    read.title = 'The role, the rules and the task the orchestrator gave this player';
    read.setAttribute('aria-expanded', 'false');
    line.append(state, read);
    var part = node('div', 'sc-task');
    head.append(line, part);
    var thread = node('div', 'thread sc-thread');
    var foot = node('div', 'sc-foot', 'The orchestrator writes to the players. Write to it in the chat to change their work.');
    page.append(list, head, thread, foot);
    record.pane.appendChild(page);
    view = { record: record, page: page, list: list, rows: {}, state: state, part: part, partKey: '', thread: thread, col: null, stick: true, shown: '' };
    var mine = view;
    read.addEventListener('click', function () {
      read.setAttribute('aria-expanded', String(page.classList.toggle('reading')));
    });
    thread.addEventListener('scroll', function () {
      mine.stick = thread.scrollHeight - (thread.scrollTop + thread.clientHeight) < 40;
    });
    sidebar.select(record.id);
  }

  function choose(id) {
    if (!latest || (latest.shown || {}).id === id) { return; }
    wanted = id;
    light();
    post('/api/player_show', { id: id });
  }

  function light() {
    var id = wanted || (latest.shown || {}).id;
    Object.keys(view.rows).forEach(function (key) {
      view.rows[key].row.setAttribute('aria-selected', String(key === id));
      view.rows[key].row.tabIndex = key === id ? 0 : -1;
    });
  }

  function put(at, words) { if (at.textContent !== words) { at.textContent = words; } }

  function drawList(players) {
    var there = {};
    players.list.forEach(function (one, at) {
      var held = view.rows[one.id];
      if (!held) {
        var row = node('button', 'pl-row');
        row.type = 'button';
        row.dataset.player = one.id;
        row.setAttribute('role', 'option');
        held = view.rows[one.id] = { row: row, dot: node('span', 'sc-dot'), name: node('span', 'pl-name'), role: node('span', 'pl-role'), does: node('span', 'pl-does'), used: node('span', 'pl-used') };
        row.append(held.dot, held.name, held.does, held.role, held.used);
      }
      there[one.id] = true;
      if (view.list.children[at] !== held.row) { view.list.insertBefore(held.row, view.list.children[at] || null); }
      held.row.classList.toggle('busy', one.phase === 'working');
      held.dot.className = 'sc-dot ' + (one.phase === 'working' ? 'work' : one.unread ? 'wait' : '');
      put(held.name, one.name);
      put(held.role, one.role || '');
      put(held.does, say(one));
      put(held.used, count(one.used) + ' of ' + count(players.size));
      held.row.title = one.role || one.name;
    });
    Object.keys(view.rows).forEach(function (id) {
      if (!there[id]) { view.rows[id].row.remove(); delete view.rows[id]; }
    });
    light();
  }

  function draw(players) {
    if (!view) { return; }
    if (sidebar.active() !== view.record) { return; }
    drawList(players);
    var shown = players.shown;
    if (!shown) { return; }
    var one = players.list.find(function (each) { return each.id === shown.id; }) || {};
    put(view.state, one.name || '');
    var key = [shown.id, shown.role, shown.rules, shown.shared, shown.context, shown.task].join('\u0000');
    if (view.partKey !== key) {
      view.partKey = key;
      view.part.textContent = '';
      [['Role', shown.role], ['Rules', shown.rules], ['What every player knows', shown.shared], ['What only this one knows', shown.context], ['First task', shown.task]].forEach(function (part) {
        if (!part[1]) { return; }
        view.part.appendChild(node('b', '', part[0]));
        view.part.appendChild(document.createTextNode(part[1]));
      });
    }
    // Every player has a column of its own, so nothing of the one before is taken for a message of this one.
    if (view.shown !== shown.id) {
      view.shown = shown.id;
      view.stick = true;
      view.col = node('div', 'col');
      view.thread.replaceChildren(view.col);
    }
    window.autumnSideThread(view, shown.state || {});
  }

  window.addEventListener('autumn-agentic-state', function (event) {
    var s = event.detail || {};
    latest = s.players || null;
    if (!latest) {
      if (view) { sidebar.close(view.record.id); }
      return;
    }
    if (wanted && ((latest.shown || {}).id === wanted || !latest.list.some(function (one) { return one.id === wanted; }))) { wanted = ''; }
    var key = latest.list[0].id;
    var working = latest.list.some(function (one) { return one.phase === 'working'; });
    // On a narrow window the side bar lies over the chat, so there it waits to be asked for.
    if (!view && working && opened !== key && !window.matchMedia('(max-width: 760px)').matches) { open(); }
    if (working) { opened = key; }
    draw(latest);
  });

  window.autumnPlayers = {
    show: function () {
      if (!latest) { return; }
      if (view) { sidebar.select(view.record.id); } else { open(); }
      draw(latest);
    }
  };
})();
