// The subchat tab of the general sidebar. A subchat is a chat the model opens to do one task so that
// what it reads stays out of the main chat. It is not in the list of chats and has no file; the user
// watches it here, drawn the way a chat is, and cannot write in it: the main chat's model gives it
// the task and answers its questions. The tab opens by itself when a subchat begins and goes when
// the subchat ends.
(function () {
  'use strict';

  var sidebar = window.autumnSidebar;
  if (!sidebar) { return; }

  var style = document.createElement('style');
  style.textContent = `
    .sc { flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; }
    .sc-head { flex: 0 0 auto; padding: 10px 14px 8px; border-bottom: 1px solid var(--line); }
    .sc-line { display: flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--dim); }
    .sc-dot { flex: 0 0 auto; width: 7px; height: 7px; border-radius: 50%; background: var(--faint); }
    .sc-dot.work { background: var(--accent); animation: sc-pulse 1.2s ease-in-out infinite; }
    .sc-dot.wait { background: var(--ink-warn, var(--dim)); }
    @keyframes sc-pulse { 50% { opacity: .35; } }
    @media (prefers-reduced-motion: reduce) { .sc-dot.work { animation: none; } }
    .sc-state { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .sc-read { flex: 0 0 auto; border: 0; background: none; padding: 0; color: var(--dim); font-size: 12px;
      cursor: pointer; text-decoration: underline; text-underline-offset: 3px; }
    .sc-read:hover { color: var(--ink); }
    .sc-task { display: none; margin-top: 8px; max-height: 38vh; overflow: auto; scrollbar-width: thin;
      font-size: 12.5px; line-height: 1.55; color: var(--text-2); white-space: pre-wrap; overflow-wrap: anywhere; }
    .sc.reading .sc-task { display: block; }
    .sc-task b { display: block; margin: 8px 0 2px; color: var(--dim); font-weight: 600; font-size: 11.5px;
      text-transform: uppercase; letter-spacing: .04em; }
    .sc-task b:first-child { margin-top: 0; }
    .sc-thread { position: relative; flex: 1 1 auto; min-height: 0; overflow: auto; padding: 12px 14px 22px;
      scrollbar-width: thin; }
    .sc-thread .acts { display: none; }
    .sc-foot { flex: 0 0 auto; padding: 8px 14px; border-top: 1px solid var(--line); color: var(--dim);
      font-size: 12px; text-align: center; }
  `;
  document.head.appendChild(style);

  // The tab, and what is drawn in it.
  var view = null;
  // The subchat whose tab the user closed: it is not put back while it goes on.
  var dismissed = '';

  function node(tag, cls, words) {
    var one = document.createElement(tag);
    if (cls) { one.className = cls; }
    if (words !== undefined) { one.textContent = words; }
    return one;
  }

  function open(sub) {
    var record = sidebar.add({
      label: sub.review ? 'Second opinion' : 'Subchat', icon: 'subchat', subchat: true, closable: false,
      onSelect: function () { if (view && view.last) { draw(view.last); } },
      onClose: function () {
        if (view) { dismissed = view.id; }
        view = null;
      }
    });
    var page = node('div', 'sc');
    var head = node('div', 'sc-head');
    var line = node('div', 'sc-line');
    var dot = node('span', 'sc-dot');
    var state = node('span', 'sc-state');
    var read = node('button', 'sc-read', sub.review ? 'What it was told' : 'Task');
    read.type = 'button';
    read.title = sub.review ? 'Your messages, the result and the changed files. It sees nothing else of the chat.' : 'What the main chat gave this subchat to do';
    line.append(dot, state, read);
    var task = node('div', 'sc-task');
    head.append(line, task);
    var thread = node('div', 'thread sc-thread');
    var col = node('div', 'col');
    thread.appendChild(col);
    var foot = node('div', 'sc-foot', sub.review ? 'A fresh chat checks the work and reports to the main chat.' : 'The main chat’s model runs this subchat. You cannot write in it.');
    page.append(head, thread, foot);
    record.pane.appendChild(page);
    view = { id: sub.id, record: record, page: page, dot: dot, state: state, task: task, col: col,
      thread: thread, stick: true, last: null, taskKey: '' };
    read.addEventListener('click', function () { page.classList.toggle('reading'); });
    thread.addEventListener('scroll', function () {
      view.stick = thread.scrollHeight - (thread.scrollTop + thread.clientHeight) < 40;
    });
    sidebar.select(record.id);
  }

  function close() {
    if (!view) { return; }
    var record = view.record;
    view = null;
    sidebar.close(record.id);
  }

  function say(sub) {
    var phase = sub.phase;
    if (phase === 'asked') { return ['wait', 'Waiting for the main chat to answer its question']; }
    if (phase === 'done') { return ['', 'Finished']; }
    return sub.state && sub.state.generating ? ['work', sub.review ? 'Checking the work' : 'Working on the task'] : ['', 'Starting'];
  }

  // A writer in its resting state, with the same fields as the page's own.
  function blankInk() {
    var blank = {};
    Object.keys(ink).forEach(function (key) {
      var value = ink[key];
      if (key === 'thoughtShape') { blank[key] = { shape: '' }; }
      else if (typeof value === 'number') { blank[key] = 0; }
      else if (typeof value === 'string') { blank[key] = ''; }
      else if (typeof value === 'boolean') { blank[key] = false; }
      else if (Array.isArray(value)) { blank[key] = []; }
      else { blank[key] = null; }
    });
    return blank;
  }

  // The chat is drawn by the same drawing the main chat is: its globals are put over the subchat for
  // the length of the call and given back after it. The live answer is drawn as a message like any
  // other, for the writing of a live answer belongs to one chat at a time. `into` is where it is drawn:
  // the column, the thread around it and whether that is held at its end. The players of an
  // orchestration are drawn by it too (players-panel.js).
  function drawThread(into, inner) {
    var items = (inner.messages || []).slice();
    // While a summary is written there is no answer: the heading of the summary says what the model is at, and a
    // live row would stand under it as a block of work with nothing in it.
    if (!inner.summarising && (inner.live || inner.reasoning || (inner.live_work || []).length || inner.generating)) {
      var held = liveMessage(inner);
      held.id = 'sub-live';
      if (held.body || held.reasoning || (held.work || []).length || held.work_head) { items.push(held); }
    }
    // The calls the model is writing now stand as blocks of running calls, so a long call, such as the
    // result of the task, is seen while it is written and not only once it has been sent.
    var writing = inner.live_tools || [];
    var previews = (inner.tool_previews || []);
    for (var w = 0; w < writing.length; w++) {
      var call = writing[w];
      var block = {
        id: 'sub-write-' + w, role: 'Tool', body: call.command || '', tool_name: call.name,
        tool: 'Running ...', mono: true, failed: false, when: '', summary: call.summary || '',
        reasoning: '', reasoning_ms: 0, thought_offsets: [], work: [], work_head: '', attachments: [],
        downloads: [], displayed: [], sources: [], suggestions: [], steps: null
      };
      if (previews[w]) { block.activity = Object.assign({}, previews[w]); }
      items.push(block);
    }
    var saved = { col: el.col, thread: el.thread, cur: cur, stick: stick, marks: newMarks.draw, ink: ink, corporate: chatting.corporate };
    var shown = inner.generating;
    try {
      el.col = into.col;
      el.thread = into.thread;
      cur = inner;
      stick = into.stick;
      // The Computer use window has the corporate look whatever the chat has.
      if (into.corporate !== undefined) { chatting.corporate = into.corporate; }
      newMarks.draw = function () {};
      // The writer of the live answer is one for the whole page, and the drawing resets it when no
      // live answer is in the items. It is given a blank of its own here so that the chat that is
      // being written is never reset or fed by the drawing of the subchat.
      ink = blankInk();
      if (items.length) { keepSelection(function () { drawWorkingThread(inner, items); }); }
    } finally {
      into.stick = stick;
      el.col = saved.col;
      el.thread = saved.thread;
      cur = saved.cur;
      stick = saved.stick;
      newMarks.draw = saved.marks;
      ink = saved.ink;
      chatting.corporate = saved.corporate;
    }
    return shown;
  }

  function draw(sub) {
    if (!view) { return; }
    view.last = sub;
    var said = say(sub);
    view.dot.className = 'sc-dot ' + said[0];
    if (view.state.textContent !== said[1]) { view.state.textContent = said[1]; }
    var key = [sub.details, sub.context, sub.question].join('\u0000');
    if (view.taskKey !== key) {
      view.taskKey = key;
      view.task.textContent = '';
      var parts = sub.review ? [['', sub.context]] : [['Task', sub.details], ['Context from the main chat', sub.context]];
      if (sub.question) { parts.push(['Its question', sub.question]); }
      parts.forEach(function (part) {
        if (part[0]) { view.task.appendChild(node('b', '', part[0])); }
        view.task.appendChild(document.createTextNode(part[1] || ''));
      });
    }
    if (sidebar.active() && sidebar.active().id === view.record.id) { drawThread(view, sub.state || {}); }
  }

  window.autumnSideThread = drawThread;

  window.addEventListener('autumn-agentic-state', function (event) {
    var s = event.detail || {};
    var sub = s.subchat;
    if (!sub) {
      dismissed = '';
      close();
      return;
    }
    if (view && view.id !== sub.id) { close(); }
    if (!view) {
      if (dismissed === sub.id) { return; }
      open(sub);
    }
    draw(sub);
  });
})();
