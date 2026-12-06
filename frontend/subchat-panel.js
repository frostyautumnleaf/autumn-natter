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
      label: 'Subchat', icon: 'subchat', subchat: true,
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
    var read = node('button', 'sc-read', 'Task');
    read.type = 'button';
    read.title = 'What the main chat gave this subchat to do';
    // TEMPORARY DEBUG: copies what is needed to find why the panel draws text above older blocks.
    var bug = node('button', 'sc-read sc-debug', 'Copy debug');
    bug.type = 'button';
    bug.title = 'Temporary: copies the recent states this panel was given and what it drew, to the clipboard. Press it while the problem is on screen.';
    bug.addEventListener('click', function () { debugCopy(bug); });
    line.append(dot, state, read, bug);
    var task = node('div', 'sc-task');
    head.append(line, task);
    var thread = node('div', 'thread sc-thread');
    var col = node('div', 'col');
    thread.appendChild(col);
    var foot = node('div', 'sc-foot', 'The main chat’s model runs this subchat. You cannot write in it.');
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
    return sub.state && sub.state.generating ? ['work', 'Working on the task'] : ['', 'Starting'];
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
  // other, for the writing of a live answer belongs to one chat at a time.
  function drawThread(inner) {
    var items = (inner.messages || []).slice();
    if (inner.live || inner.reasoning || (inner.live_work || []).length || inner.generating) {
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
    var saved = { col: el.col, thread: el.thread, cur: cur, stick: stick, marks: newMarks.draw, ink: ink };
    var shown = inner.generating;
    try {
      el.col = view.col;
      el.thread = view.thread;
      cur = inner;
      stick = view.stick;
      newMarks.draw = function () {};
      // The writer of the live answer is one for the whole page, and the drawing resets it when no
      // live answer is in the items. It is given a blank of its own here so that the chat that is
      // being written is never reset or fed by the drawing of the subchat.
      ink = blankInk();
      if (items.length) { drawWorkingThread(inner, items); }
    } finally {
      view.stick = stick;
      el.col = saved.col;
      el.thread = saved.thread;
      cur = saved.cur;
      stick = saved.stick;
      newMarks.draw = saved.marks;
      ink = saved.ink;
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
      var parts = [['Task', sub.details], ['Context from the main chat', sub.context]];
      if (sub.question) { parts.push(['Its question', sub.question]); }
      parts.forEach(function (part) {
        view.task.appendChild(node('b', '', part[0]));
        view.task.appendChild(document.createTextNode(part[1] || ''));
      });
    }
    if (sidebar.active() && sidebar.active().id === view.record.id) {
      try { drawThread(sub.state || {}); } catch (fault) {
        debug.errors.push({ at: clock(), drawing: String(fault), stack: head(fault && fault.stack, 500) });   // TEMPORARY DEBUG
        throw fault;
      }
      debugAfterDraw(sub);                  // TEMPORARY DEBUG
    }
  }

  // ------------------------------------------------------------------------------------------------
  // TEMPORARY DEBUG. Remove this block, the calls to it below, and the "Copy debug" button once the
  // subchat panel has been found to draw text above older blocks. It keeps, for the life of the page:
  //   - the last 80 distinct states the panel was given (short form), with the clock time of each;
  //   - after each draw, a check of what is on screen against the state, and the first 12 times the
  //     check failed, with the outline of the panel at that moment;
  //   - the errors the page raised (they used to stop the page without a word).
  // The button copies all of that, the latest state whole (long texts cut), the outline of the panel
  // now, and a summary of the main chat.
  var debug = { frames: [], last: '', anomalies: [], errors: [], begun: Date.now(), seen: 0, draws: 0 };
  var clock = function () { return new Date().toISOString().slice(11, 23); };
  var head = function (text, n) { text = String(text == null ? '' : text).replace(/\s+/g, ' ').trim(); return text.length > n ? text.slice(0, n) + '\u2026' : text; };
  var tail = function (text, n) { text = String(text == null ? '' : text).replace(/\s+/g, ' ').trim(); return text.length > n ? '\u2026' + text.slice(-n) : text; };
  var toolState = function (m) { return m.role !== 'Tool' ? '' : (m.tool === 'Running ...' ? 'run' : (m.failed ? 'fail' : 'ok')); };

  function brief(sub) {
    if (!sub) { return null; }
    var st = sub.state || {};
    return {
      phase: sub.phase, id: String(sub.id || '').slice(0, 6), gen: !!st.generating,
      live: [String(st.live || '').length, head(st.live, 50), tail(st.live, 50)],
      reasoning: String(st.reasoning || '').length,
      writes: (st.live_tools || []).map(function (t) { return [t.name, String(t.call_id || '').slice(0, 6), t.done ? 'done' : 'writing', String(t.command || '').length, head(t.command, 40)]; }),
      previews: (st.tool_previews || []).length,
      work: [(st.live_work || []).length, head(st.live_work_head, 30)],
      msgs: (st.messages || []).map(function (m) {
        return [String(m.id).slice(0, 6), m.role.charAt(0), m.tool_name || '', toolState(m), String(m.body || '').length, head(m.body, 30), String(m.call_id || '').slice(0, 6)].join('|');
      })
    };
  }

  function outline() {
    if (!view) { return 'the panel is not open'; }
    var rows = [];
    (function walk(parent, depth) {
      Array.prototype.forEach.call(parent.children, function (child) {
        if (rows.length >= 160) { return; }
        var cls = String(child.className && child.className.baseVal !== undefined ? child.className.baseVal : child.className || '').split(' ').slice(0, 3).join('.');
        var own = child.getAttribute('data-mid');
        var key = child.dataset ? child.dataset.viewKey : '';
        var interesting = own || key || /turn|work-turn|writes|corporate|tool|answer/.test(cls);
        if (interesting) {
          rows.push(new Array(depth + 1).join('  ') + child.tagName.toLowerCase() + '.' + cls + (own ? ' #' + own.slice(0, 8) : '') + (key ? ' key=' + key.slice(0, 24) : '')
            + ' "' + head(child.textContent, 44) + '"' + (/Running \.\.\./.test(child.textContent || '') && !child.querySelector('.turn') ? ' [shows Running]' : ''));
        }
        if (depth < 5) { walk(child, depth + 1); }
      });
    })(view.col, 0);
    return rows;
  }

  // What is on screen against the state: the rows in the order of the state, none twice, none left over, the
  // live text up to date, and no more "Running ..." than the state has running.
  function problems(sub) {
    var out = [];
    if (!view) { return out; }
    var st = sub.state || {};
    var ids = (st.messages || []).map(function (m) { return m.id; });
    // Rows and blocks only: the writer's own parts inside a row carry the id of the row, and are not rows.
    var all = Array.prototype.map.call(view.col.querySelectorAll('.turn[data-mid], .tool[data-mid]'), function (n) { return n.getAttribute('data-mid'); })
      .filter(function (x, at, list) { return x !== list[at - 1]; });
    var committed = all.filter(function (x) { return ids.indexOf(x) >= 0; });
    if (JSON.stringify(committed) !== JSON.stringify(ids)) { out.push('committed rows are not in the order of the state'); }
    var counts = {};
    all.forEach(function (x) { counts[x] = (counts[x] || 0) + 1; });
    Object.keys(counts).forEach(function (x) { if (counts[x] > 1) { out.push('row ' + x.slice(0, 8) + ' is drawn ' + counts[x] + ' times'); } });
    var firstLive = -1;
    all.forEach(function (x, at) { if (firstLive < 0 && x.indexOf('sub-') === 0) { firstLive = at; } });
    if (firstLive >= 0 && all.slice(firstLive).some(function (x) { return x.indexOf('sub-') !== 0; })) { out.push('a committed row stands below a live row'); }
    var stale = all.filter(function (x) { return x.indexOf('sub-') !== 0 && ids.indexOf(x) < 0; });
    if (stale.length) { out.push('rows the state does not have: ' + stale.map(function (x) { return x.slice(0, 8); }).join(',')); }
    var live = String(st.live || '').replace(/\s+/g, ' ').trim();
    var liveRow = view.col.querySelector('[data-mid="sub-live"]');
    if (liveRow) {
      var shown = String(liveRow.textContent || '').replace(/\s+/g, ' ').trim();
      if (live && shown.indexOf(live.slice(-25)) < 0) { out.push('the live row is behind the live text'); }
      if (!live && shown && !(st.reasoning || (st.live_work || []).length)) { out.push('the live row shows text the state no longer has: ' + head(shown, 60)); }
    } else if (live) { out.push('the state has live text and no live row is drawn'); }
    // More blocks of tool runs than the state has: what a panel that grew left standing under its parts.
    if (!(typeof chatting !== 'undefined' && chatting.corporate)) {
      var blocks = view.col.querySelectorAll('.tool').length;
      var wanted = (st.messages || []).filter(function (m) { return m.role === 'Tool'; }).length + (st.live_tools || []).length;
      if (blocks !== wanted) { out.push('tool blocks drawn ' + blocks + ', the state has ' + wanted); }
    }
    var running = 0;
    Array.prototype.forEach.call(view.col.querySelectorAll('*'), function (n) {
      if (n.children.length === 0 && /^Running \.\.\.$/.test((n.textContent || '').trim())) { running += 1; }
    });
    var want = (st.messages || []).filter(function (m) { return m.role === 'Tool' && m.tool === 'Running ...'; }).length + (st.live_tools || []).length;
    if (running !== want) { out.push('"Running ..." is shown ' + running + ' times and the state has ' + want + ' running'); }
    return out;
  }

  function debugSee(sub) {
    debug.seen += 1;
    var b = brief(sub);
    var key = JSON.stringify(b);
    if (key === debug.last) { return; }
    debug.last = key;
    debug.frames.push({ n: debug.seen, at: clock(), ms: Date.now() - debug.begun, b: b });
    if (debug.frames.length > 80) { debug.frames.shift(); }
  }

  function debugAfterDraw(sub) {
    debug.draws += 1;
    var bad;
    try { bad = problems(sub); } catch (fault) { bad = ['the check itself failed: ' + fault]; }
    if (bad.length && debug.anomalies.length < 12) {
      debug.anomalies.push({ at: clock(), n: debug.seen, problems: bad, outline: outline(), state: brief(sub) });
    }
  }

  var errorWas = window.console && console.error;
  window.addEventListener('error', function (event) {
    debug.errors.push({ at: clock(), message: String(event.message), where: String(event.filename || '').split('/').pop() + ':' + event.lineno, stack: head(event.error && event.error.stack, 400) });
    if (debug.errors.length > 30) { debug.errors.shift(); }
  });
  if (errorWas) {
    console.error = function () {
      debug.errors.push({ at: clock(), console: Array.prototype.map.call(arguments, function (a) { return a && a.stack ? head(a.stack, 400) : head(a, 200); }).join(' ') });
      if (debug.errors.length > 30) { debug.errors.shift(); }
      return errorWas.apply(console, arguments);
    };
  }

  // The state with every long text cut, so the whole of it can be read in a message.
  function cut(value) {
    return JSON.stringify(value, function (key, v) {
      return typeof v === 'string' && v.length > 500 ? v.slice(0, 300) + ' [\u2026' + v.length + ' chars]' : v;
    });
  }

  function report() {
    var main = typeof cur !== 'undefined' && cur ? cur : null;
    var last = view && view.last;
    var thread = view && view.thread;
    var lines = [];
    lines.push('NATTER SUBCHAT DEBUG (temporary "Copy debug" button) taken ' + new Date().toISOString());
    lines.push(JSON.stringify({
      page: location.pathname, size: [window.innerWidth, window.innerHeight], build: main && main.build,
      corporate: typeof chatting !== 'undefined' ? !!chatting.corporate : null,
      panelOpen: !!view, activeTab: !!(view && sidebar.active() && sidebar.active().id === view.record.id),
      stick: view && view.stick, scroll: thread ? [Math.round(thread.scrollTop), thread.scrollHeight, thread.clientHeight] : null,
      statesSeen: debug.seen, draws: debug.draws, sincePageLoadSeconds: Math.round((Date.now() - debug.begun) / 1000)
    }));
    lines.push('--- MAIN CHAT');
    lines.push(JSON.stringify(main ? {
      generating: !!main.generating, live: String(main.live || '').length, status: main.status,
      live_tools: (main.live_tools || []).map(function (t) { return [t.name, String(t.call_id || '').slice(0, 6), t.done ? 'done' : 'writing']; }),
      messages: (main.messages || []).slice(-8).map(function (m) { return [String(m.id).slice(0, 6), m.role.charAt(0), m.tool_name || '', toolState(m), String(m.body || '').length, head(m.body, 30)].join('|'); })
    } : null));
    lines.push('--- PROBLEMS THE PANEL FOUND IN ITSELF (first ones, with the outline of the panel at that moment)');
    lines.push(debug.anomalies.length ? JSON.stringify(debug.anomalies, null, 1) : 'none found so far');
    lines.push('--- PROBLEMS RIGHT NOW');
    try { lines.push(last ? JSON.stringify(problems(last)) : 'no state'); } catch (fault) { lines.push('check failed: ' + fault); }
    lines.push('--- OUTLINE OF THE PANEL NOW (row order as drawn)');
    lines.push(JSON.stringify(outline(), null, 1));
    lines.push('--- ERRORS THE PAGE RAISED');
    lines.push(debug.errors.length ? JSON.stringify(debug.errors, null, 1) : 'none');
    lines.push('--- LAST STATES THE PANEL WAS GIVEN, oldest first (msgs: id|role|tool|run/ok/fail|body length|start|call id)');
    debug.frames.forEach(function (f) { lines.push(JSON.stringify(f)); });
    lines.push('--- THE LATEST STATE WHOLE (texts over 500 characters cut)');
    lines.push(last ? cut(last) : 'none');
    return lines.join('\n');
  }

  // Put the text on the clipboard; where the page may not, show it in a box to copy by hand.
  function debugCopy(button) {
    var text;
    try { text = report(); } catch (fault) { text = 'The report could not be made: ' + fault + '\n' + (fault && fault.stack); }
    var said = function (words) {
      var was = button.getAttribute('data-was') || button.textContent;
      button.setAttribute('data-was', was);
      button.textContent = words;
      setTimeout(function () { button.textContent = was; }, 2500);
    };
    var by_hand = function () {
      var box = document.createElement('div');
      box.style.cssText = 'position:fixed;inset:6% 8%;z-index:99999;background:var(--surface-2,#fff);border:1px solid var(--line-strong,#999);border-radius:10px;padding:10px;display:flex;flex-direction:column;gap:8px;box-shadow:0 10px 40px rgba(0,0,0,.4)';
      var note = document.createElement('div');
      note.textContent = 'The clipboard was not given. Select all (Ctrl+A), copy (Ctrl+C), then close this.';
      var area = document.createElement('textarea');
      area.value = text;
      area.readOnly = true;
      area.style.cssText = 'flex:1;width:100%;font:11px ui-monospace,monospace;resize:none';
      var close = document.createElement('button');
      close.type = 'button';
      close.textContent = 'Close';
      close.addEventListener('click', function () { box.remove(); });
      box.append(note, area, close);
      document.body.appendChild(box);
      area.focus();
      area.select();
    };
    var kb = Math.round(text.length / 1024) + ' KB';
    var fallback = function () {
      var ok = false;
      try {
        var area = document.createElement('textarea');
        area.value = text;
        area.style.cssText = 'position:fixed;top:0;left:0;opacity:0';
        document.body.appendChild(area);
        area.focus();
        area.select();
        ok = document.execCommand('copy');
        area.remove();
      } catch (fault) { ok = false; }
      if (ok) { said('Copied ' + kb); } else { by_hand(); }
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(function () { said('Copied ' + kb); }, fallback);
    } else { fallback(); }
  }
  // ------------------------------------------------------------------------------ end of TEMPORARY DEBUG

  window.addEventListener('autumn-agentic-state', function (event) {
    var s = event.detail || {};
    var sub = s.subchat;
    debugSee(sub);                          // TEMPORARY DEBUG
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
