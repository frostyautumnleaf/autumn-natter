// The Terminal tasks tab of the general sidebar: the terminal calls of the chat that is open,
// the ones running first and the finished ones under them, newest first. A command that went to the
// background runs on after its call, and its result came with a message of its own. The tab is opened from the New
// tab page, and the tab itself belongs to the sidebar, in agentic-browser.js.
(function () {
  'use strict';

  var sidebar = window.autumnSidebar;
  if (!sidebar) { return; }
  var native = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;

  var style = document.createElement('style');
  style.textContent = `
    .bt { flex: 1 1 auto; min-height: 0; overflow: auto; padding: 10px 8px 18px; }
    .bt-head { display: flex; align-items: center; gap: 6px; margin: 6px 2px 8px; padding: 0; border: 0;
      background: none; color: var(--dim); font-size: 12.5px; }
    .bt-head[hidden] { display: none; }
    button.bt-head { cursor: pointer; }
    button.bt-head:hover { color: var(--ink); }
    .bt-head .bt-count { color: var(--faint); }
    .bt-list { display: flex; flex-direction: column; gap: 6px; margin-bottom: 18px; }
    .bt-list[hidden] { display: none; }
    .bt-task { flex: 0 0 auto; border-radius: 10px; background: var(--surface-2); overflow: hidden; }
    .bt-top { display: flex; align-items: center; gap: 8px; padding: 0 10px; }
    .bt-title { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; gap: 8px; padding: 10px 0;
      border: 0; background: none; color: var(--text); font-size: 13px; text-align: left; cursor: pointer; }
    .bt-title span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .bt-title svg { width: 11px; height: 11px; flex: 0 0 auto; fill: none; stroke: var(--dim);
      stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; transition: transform 120ms; }
    .bt-task.open .bt-title svg { transform: rotate(90deg); }
    .bt-side { flex: 0 0 auto; color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; }
    .bt-side.bad { color: var(--ink-fail); }
    .bt-stop { flex: 0 0 auto; width: 22px; height: 22px; padding: 0; border: 0; border-radius: 6px;
      background: none; cursor: pointer; }
    .bt-stop::before { content: ''; display: block; width: 9px; height: 9px; margin: auto; border-radius: 2px;
      background: var(--text); }
    .bt-stop:hover { background: var(--hover); }
    .bt-body { display: none; padding: 0 12px 10px 29px; }
    .bt-task.open .bt-body { display: block; }
    .bt-body pre { margin: 0; max-height: 190px; overflow: auto; scrollbar-width: thin; color: var(--text-2);
      font: 12px/1.65 ui-monospace, "JetBrains Mono", monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
    .bt-body pre + pre { margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--line); }
    .bt-body pre:empty { display: none; }
    .bt-none { padding: 24px 8px; color: var(--dim); font-size: 12.5px; text-align: center; }
  `;
  document.head.appendChild(style);

  var latest = null;
  var view = null;
  // What the program says of the commands that are running, by the message of their call: the output
  // so far and how long they have been at it, with the moment that was said.
  var live = {};
  var asking = false;

  function el(tag, cls, words) {
    var node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (words !== undefined) { node.textContent = words; }
    return node;
  }
  function write(node, words) {
    if (node.textContent !== words) { node.textContent = words; }
  }
  function span(ms) {
    var seconds = Math.floor(ms / 1000);
    if (seconds < 60) { return seconds + 's'; }
    var minutes = Math.floor(seconds / 60);
    if (minutes < 60) { return minutes + 'm ' + (seconds % 60) + 's'; }
    return Math.floor(minutes / 60) + 'h ' + (minutes % 60) + 'm';
  }

  function send(path, body) {
    if (native) { return native('action', { path: path, body: body || {} }); }
    return window.fetch('/api/' + path, { method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body || {}) }).then(function (answer) { return answer.json(); });
  }

  function taskOf(m) {
    return m.task && ((latest && latest.tasks) || []).find(function (one) { return one.message === m.id; });
  }
  function runningOf(m) { return /^running \.\.\.$/i.test(m.tool || '') || !!taskOf(m); }
  // The message that brought the result of a command that ran in the background.
  function endOf(m) {
    return m.task && ((latest && latest.messages) || []).find(function (one) {
      return one.role === 'Tool' && one.task === m.task && one.id !== m.id && one.tool_name === 'terminal_task';
    });
  }

  function calls() {
    return ((latest && latest.messages) || []).filter(function (m) {
      return m.role === 'Tool' && m.tool_name === 'run_terminal';
    });
  }

  function card(id) {
    var node = el('div', 'bt-task');
    var top = el('div', 'bt-top');
    var title = el('button', 'bt-title');
    title.type = 'button';
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    var path = document.createElementNS(svg.namespaceURI, 'path');
    path.setAttribute('d', 'M6 3.5 10.5 8 6 12.5');
    svg.appendChild(path);
    var words = el('span');
    title.append(svg, words);
    var side = el('span', 'bt-side');
    var stop = el('button', 'bt-stop');
    stop.type = 'button';
    stop.title = 'Stop this command';
    stop.setAttribute('aria-label', stop.title);
    stop.addEventListener('click', function () {
      if (made.task) { send('task_stop', { id: made.task }); } else { send('tool_cancel'); }
    });
    top.append(title, side, stop);
    var body = el('div', 'bt-body');
    var command = el('pre');
    var output = el('pre');
    body.append(command, output);
    node.append(top, body);
    var made = { id: id, node: node, title: title, words: words, side: side, stop: stop,
      command: command, output: output, chosen: false, task: '' };
    title.addEventListener('click', function () {
      made.chosen = true;
      node.classList.toggle('open');
      title.setAttribute('aria-expanded', String(node.classList.contains('open')));
    });
    return made;
  }

  function fill(one, m) {
    var running = runningOf(m);
    var apart = taskOf(m);
    var end = !running && endOf(m);
    one.task = apart ? apart.id : '';
    var title = m.summary || commandHead(m.body) || 'A command';
    write(one.words, title);
    one.title.title = title;
    write(one.command, '$ ' + (m.body || ''));
    var mine = running ? live[m.id] : null;
    var output = running ? (mine ? mine.output : '') : ((end || m).tool || '');
    if (one.output.textContent !== output) {
      var low = one.output.scrollHeight - one.output.scrollTop - one.output.clientHeight < 24;
      one.output.textContent = output;
      // The output of a running command is followed while the view is at its end.
      if (running && low) { one.output.scrollTop = one.output.scrollHeight; }
    }
    var bad = !running && (m.failed || m.cancelled || (end && end.failed));
    var took = (end || m).took_ms;
    write(one.side, running
      ? (apart ? 'In the background' + (mine ? ' \u00b7 ' : '') : '') + (mine ? span(mine.elapsed + Date.now() - mine.at) : '')
      : m.cancelled ? 'Cancelled' : bad ? 'Failed'
        : took ? span(took) : m.task && !end ? 'Ended' : '');
    one.side.classList.toggle('bad', !!bad);
    one.stop.hidden = !running;
    // A running command stands open until the user says otherwise, and shuts when it is done.
    if (!one.chosen) { one.node.classList.toggle('open', running); }
    one.title.setAttribute('aria-expanded', String(one.node.classList.contains('open')));
  }

  // Put the cards of a list in order, moving only the ones out of place so that a list that is
  // being read keeps its scrolling.
  function place(list, nodes) {
    nodes.forEach(function (node, n) {
      if (list.children[n] !== node) { list.insertBefore(node, list.children[n] || null); }
    });
    while (list.children.length > nodes.length) { list.lastChild.remove(); }
  }

  function draw() {
    if (!view) { return; }
    var chat = (latest && latest.chat_id) || '';
    if (view.chat !== chat) {
      view.chat = chat;
      view.cards.clear();
      view.running.replaceChildren();
      view.finished.replaceChildren();
    }
    var running = [];
    var finished = [];
    calls().forEach(function (m) {
      var one = view.cards.get(m.id);
      if (!one) { one = card(m.id); view.cards.set(m.id, one); }
      (runningOf(m) ? running : finished).push(one.node);
      fill(one, m);
    });
    finished.reverse();
    place(view.running, running);
    place(view.finished, finished);
    write(view.runningCount, String(running.length));
    write(view.finishedCount, String(finished.length));
    view.runningHead.hidden = !running.length;
    view.finishedHead.hidden = !finished.length;
    view.none.hidden = !!(running.length || finished.length);
  }

  function shown() {
    var active = sidebar.active();
    return !!view && sidebar.isOpen() && !!active && active.tasks === true;
  }

  // The output of the running command is asked for only while the tab is looked at.
  function tick() {
    if (!shown() || !calls().some(runningOf)) { return; }
    draw();
    if (asking) { return; }
    asking = true;
    send('running_output').then(function (answer) {
      asking = false;
      live = {};
      if (answer && answer.id) { live[answer.id] = said(answer); }
      ((answer && answer.tasks) || []).forEach(function (one) { live[one.message] = said(one); });
      draw();
    }, function () { asking = false; });
  }

  function said(one) { return { output: one.output || '', elapsed: one.elapsed_ms || 0, at: Date.now() }; }

  function head(tag, words) {
    var node = el(tag, 'bt-head');
    var count = el('span', 'bt-count');
    node.append(el('span', '', words), count);
    return { node: node, count: count };
  }

  function open(inPlaceOf) {
    var there = sidebar.find(function (one) { return one.tasks === true; });
    if (there) {
      if (inPlaceOf) { sidebar.close(inPlaceOf, there.id); }
      sidebar.select(there.id);
      return;
    }
    var record = sidebar.add({ label: 'Terminal tasks', icon: 'tasks', tasks: true,
      onSelect: function () { draw(); tick(); },
      onClose: function () { view = null; } }, inPlaceOf);
    var page = el('div', 'bt');
    var runningHead = head('div', 'Running');
    var finishedHead = head('button', 'Finished');
    finishedHead.node.type = 'button';
    finishedHead.node.setAttribute('aria-expanded', 'true');
    var running = el('div', 'bt-list');
    var finished = el('div', 'bt-list');
    finishedHead.node.addEventListener('click', function () {
      finished.hidden = !finished.hidden;
      finishedHead.node.setAttribute('aria-expanded', String(!finished.hidden));
    });
    var none = el('div', 'bt-none', 'No terminal command has run in this chat.');
    page.append(runningHead.node, running, finishedHead.node, finished, none);
    record.pane.appendChild(page);
    view = { chat: null, cards: new Map(), running: running, finished: finished, none: none,
      runningHead: runningHead.node, runningCount: runningHead.count,
      finishedHead: finishedHead.node, finishedCount: finishedHead.count };
    sidebar.select(record.id);
  }

  window.addEventListener('autumn-agentic-state', function (event) {
    latest = event.detail || null;
    if (shown()) { draw(); }
  });
  window.setInterval(tick, 1000);

  window.autumnTasks = { open: open };
})();
