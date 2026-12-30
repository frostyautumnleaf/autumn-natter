// The Computer use window: a conversation of its own in which the model works on the user's desktop,
// what it is doing there, and the settings of it. It takes the place of the chat and is opened from the
// side bar, as the Live weights window is.
//
// Everything goes through one call of the program, `/api/computer`. The window asks for the state while
// it is shown; for the dot in the side bar the state of the page is enough. The second half draws the
// tab with which the user watches the private workspace of a chat.
(function () {
  'use strict';

  var main = document.getElementById('main');
  var chatArea = document.getElementById('area');
  var opener = document.getElementById('sideDesk');
  if (!main || !chatArea || !opener) { return; }

  var style = document.createElement('style');
  style.textContent = `
    .cu { display: none; flex: 1 1 auto; min-height: 0; flex-direction: column; position: relative; z-index: 1; background: var(--bg); }
    body.deskwin .cu { display: flex; }
    body.deskwin #area, body.deskwin .fall, body.deskwin .splash { display: none; }
    body.deskwin #sideDesk { color: var(--ink); }
    #sideDesk .cu-live { display: none; flex: 0 0 auto; width: 7px; height: 7px; margin-left: auto; border-radius: 50%; background: var(--accent); }
    #sideDesk.works .cu-live { display: block; animation: cu-pulse 1.2s ease-in-out infinite; }
    @keyframes cu-pulse { 50% { opacity: .35; } }
    .cu-head { flex: 0 0 auto; display: flex; align-items: center; gap: 8px 12px; min-height: 53px; padding: 10px 20px; border-bottom: 1px solid var(--line); }
    .cu-head h1 { flex: 0 0 auto; margin: 0; font-size: 16px; font-weight: 650; }
    .cu-now { flex: 1 1 0; min-width: 0; display: flex; align-items: center; gap: 8px; color: var(--dim); font-size: 13px; }
    .cu-now span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .cu-now i { flex: 0 0 auto; width: 7px; height: 7px; border-radius: 50%; background: var(--faint); }
    .cu-now.works { color: var(--ink); }
    .cu-now.works i { background: var(--accent); animation: cu-pulse 1.2s ease-in-out infinite; }
    .cu-head .btn { flex: 0 0 auto; }
    .cu-head .btn[aria-expanded="true"], .cu-head .btn[aria-pressed="true"] { background: var(--hover); border-color: var(--line-strong); color: var(--ink); }
    .cu-body { flex: 1 1 auto; min-height: 0; display: flex; position: relative; }
    .cu-talk { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; position: relative; }
    .cu-thread { position: relative; flex: 1 1 auto; min-height: 0; overflow: auto; padding: 18px 22px 26px; scrollbar-width: thin; }
    .cu-thread .col { max-width: 780px; margin: 0 auto; }
    .cu-thread .acts { display: none; }
    .cu-first { max-width: 620px; margin: 9vh auto 0; display: grid; gap: 14px; }
    .cu-first h2 { margin: 0; font-size: 20px; font-weight: 650; }
    .cu-first p { margin: 0; max-width: 62ch; color: var(--text-2); font-size: 14px; line-height: 1.55; }
    .cu-tasks { display: grid; grid-template-columns: minmax(0, 1fr); gap: 2px; margin-top: 6px; }
    .cu-tasks h3 { margin: 6px 0 2px; color: var(--faint); font-size: 11.5px; font-weight: 600; }
    .cu-task { display: flex; align-items: center; gap: 10px; border-radius: var(--r-s); }
    .cu-task:hover { background: var(--hover); }
    .cu-task > button:first-child { flex: 1 1 auto; min-width: 0; padding: 7px 10px; border: 0; background: none; color: var(--text); font-size: 13px; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .cu-task time { flex: 0 0 auto; color: var(--faint); font-size: 12px; }
    .cu-gone { flex: 0 0 auto; width: 26px; height: 26px; border: 0; border-radius: var(--r-s); background: none; color: var(--faint); font-size: 16px; line-height: 1; }
    .cu-gone:hover { color: var(--ink); background: var(--surface-3); }
    .cu-list { position: absolute; z-index: 3; top: 0; left: 0; right: 0; max-height: 60%; overflow: auto; padding: 8px 14px 14px; border-bottom: 1px solid var(--line); background: var(--surface); box-shadow: var(--shadow-2); }
    .cu-list > .cu-tasks { max-width: 780px; margin: 0 auto; }
    .cu .hidden { display: none; }
    .cu-write { flex: 0 0 auto; padding: 0 22px 18px; }
    .cu-write > * { max-width: 780px; margin-left: auto; margin-right: auto; }
    .cu-why { margin-bottom: 8px; color: var(--ink-fail); font-size: 13px; }
    .cu-next { margin-bottom: 8px; color: var(--dim); font-size: 12.5px; }
    .cu-box { display: flex; align-items: flex-end; gap: 8px; padding: 7px 8px 7px 14px; border: 1px solid var(--line-strong); border-radius: var(--r-l); background: var(--surface); }
    .cu-box:focus-within { border-color: var(--accent); box-shadow: var(--ring); }
    .cu-box textarea { flex: 1 1 auto; min-width: 0; height: 34px; max-height: 30vh; padding: 7px 0; border: 0; outline: none; background: none; color: var(--text); font: inherit; font-size: 14px; line-height: 20px; resize: none; }
    .cu-round { flex: 0 0 auto; width: 34px; height: 34px; display: grid; place-items: center; border: 0; border-radius: 50%; background: none; color: var(--dim); }
    .cu-round:hover { background: var(--hover); color: var(--ink); }
    .cu-round svg { width: 17px; height: 17px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
    .cu-round.go { background: var(--accent); color: var(--on-accent); }
    .cu-round.go[disabled] { opacity: .38; }
    .cu-round.halt { background: var(--strong); color: var(--on-accent); }
    .cu-round.halt svg { fill: currentColor; stroke: none; }
    .cu-round.hears { background: var(--accent-soft); color: var(--ink); animation: cu-pulse 1.2s ease-in-out infinite; }
    .cu-files { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 8px; }
    .cu-file { display: inline-flex; align-items: center; gap: 6px; max-width: 240px; height: 28px; padding: 0 4px 0 10px; border: 1px solid var(--line); border-radius: 999px; background: var(--surface); color: var(--text-2); font-size: 12.5px; }
    .cu-file span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .cu-file button { width: 20px; height: 20px; border: 0; border-radius: 50%; background: none; color: var(--dim); }
    .cu-side { flex: 0 0 336px; overflow: auto; padding: 4px 18px 28px; border-left: 1px solid var(--line); scrollbar-width: thin; }
    .cu-side section { padding: 14px 0 16px; border-bottom: 1px solid var(--line-soft); display: grid; gap: 11px; }
    .cu-side section:last-child { border-bottom: 0; }
    .cu-side h2 { margin: 0; font-size: 13.5px; font-weight: 650; }
    .cu-fact { display: grid; grid-template-columns: 88px minmax(0, 1fr); gap: 2px 12px; font-size: 13px; line-height: 1.45; }
    .cu-fact > b { color: var(--dim); font-weight: 400; }
    .cu-fact > div { min-width: 0; color: var(--text); overflow-wrap: anywhere; }
    .cu-fact small, .cu-opt small { display: block; color: var(--dim); font-size: 12px; line-height: 1.45; }
    .cu-fact .btn { margin-top: 6px; }
    .cu-fact .bad { color: var(--ink-fail); }
    .cu-bar { display: block; height: 4px; margin-top: 7px; border-radius: 2px; background: var(--surface-3); overflow: hidden; }
    .cu-bar b { display: block; height: 100%; background: var(--accent); transition: width 300ms; }
    .cu-opt { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 3px 12px; align-items: center; color: var(--text); font-size: 13px; line-height: 1.4; }
    .cu-opt.under { grid-template-columns: minmax(0, 1fr); gap: 6px; }
    .cu-sw { flex: 0 0 auto; position: relative; width: 34px; height: 20px; padding: 0; border: 0; border-radius: 999px; background: var(--line-strong); transition: background .16s ease; }
    .cu-sw::after { content: ''; position: absolute; top: 3px; left: 3px; width: 14px; height: 14px; border-radius: 50%; background: var(--surface); transition: transform .16s ease; }
    .cu-sw[aria-checked="true"] { background: var(--accent); }
    .cu-sw[aria-checked="true"]::after { transform: translateX(14px); background: var(--on-accent); }
    .cu-sw:focus-visible, .cu-pick button:focus-visible, .cu-round:focus-visible { outline: none; box-shadow: var(--ring); }
    .cu-pick { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
    .cu-pick button { display: grid; justify-items: center; align-content: end; gap: 6px; min-height: 82px; padding: 9px 4px 7px; border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface); color: var(--dim); font-size: 12px; }
    .cu-pick button:hover { border-color: var(--line-strong); color: var(--text); }
    .cu-pick button[aria-checked="true"] { border-color: var(--accent); background: var(--accent-soft); color: var(--ink); font-weight: 600; }
    .cu-pick img { display: block; max-width: 100%; height: 40px; object-fit: contain; }
    .cu-pick.tall img { height: 58px; }
    .cu-side select, .cu-side input[type="text"] { width: 100%; height: 32px; padding: 0 9px; border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface); color: var(--text); font: inherit; font-size: 13px; }
    .cu-side select:focus-visible, .cu-side input:focus-visible { outline: none; border-color: var(--accent); box-shadow: var(--ring); }
    .cu-side input[type="range"] { width: 128px; accent-color: var(--accent); }
    .cu-shade { display: none; }
    .cu.slim .cu-side { display: none; position: absolute; z-index: 5; top: 0; right: 0; bottom: 0; width: min(336px, 100%); background: var(--bg); box-shadow: var(--shadow-2); }
    .cu.slim.aside .cu-side { display: block; }
    .cu.slim.aside .cu-shade { display: block; position: absolute; z-index: 4; inset: 0; border: 0; background: rgba(0, 0, 0, .35); }
    .cu.noside:not(.slim) .cu-side { display: none; }
    .cu.tiny .cu-head { flex-wrap: wrap; padding: 10px 14px; }
    .cu.tiny .cu-now { flex: 1 1 calc(100% - 150px); min-height: 22px; }
    .cu.tiny .cu-thread { padding: 14px 14px 20px; }
    .cu.tiny .cu-write { padding: 0 12px 12px; }
    .cu.tiny .cu-first { margin-top: 4vh; }
    @media (prefers-reduced-motion: reduce) { .cu-now.works i, #sideDesk.works .cu-live, .cu-round.hears { animation: none; } }
    .cu-room { flex: 1 1 auto; min-height: 0; display: flex; flex-direction: column; }
    .cu-room-pic { flex: 1 1 auto; min-height: 0; display: grid; place-items: start center; padding: 12px; overflow: auto; }
    .cu-room-pic img { display: block; max-width: 100%; height: auto; border: 1px solid var(--line); border-radius: var(--r-s); }
    .cu-room-foot { flex: 0 0 auto; display: flex; align-items: center; gap: 12px; padding: 9px 14px; border-top: 1px solid var(--line); color: var(--dim); font-size: 12.5px; }
    .cu-room-foot span { flex: 1 1 auto; min-width: 0; }
  `;
  document.head.appendChild(style);

  // ---------------------------------------------------------------- small parts

  function h(kind, more) {
    var parts = kind.split('.');
    var one = document.createElement(parts[0]);
    if (parts.length > 1) { one.className = parts.slice(1).join(' '); }
    Object.keys(more || {}).forEach(function (key) {
      var value = more[key];
      if (value === undefined || value === null) { return; }
      if (key.slice(0, 2) === 'on') { one.addEventListener(key.slice(2), value); } else if (key in one) { one[key] = value; } else { one.setAttribute(key, value); }
    });
    return add(one, Array.prototype.slice.call(arguments, 2));
  }
  function add(to, children) {
    children.forEach(function (child) {
      if (Array.isArray(child)) { add(to, child); return; }
      if (child === null || child === undefined || child === false) { return; }
      to.appendChild(typeof child === 'object' ? child : document.createTextNode(String(child)));
    });
    return to;
  }
  function icon(paths, box) {
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', box || '0 0 24 24');
    svg.setAttribute('aria-hidden', 'true');
    var path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    path.setAttribute('d', paths);
    svg.appendChild(path);
    return svg;
  }
  function put(to, words) { if (to.textContent !== words) { to.textContent = words; } }

  function call(body) {
    return new Promise(function (done, failed) {
      window.dispatchEvent(new CustomEvent('autumn-agentic-action', { detail: { path: '/api/computer', body: body, onResult: function (answer) {
        if (answer && answer.ok) { done(answer); } else { failed(new Error((answer && answer.status) || 'The program did not answer')); }
      } } }));
    });
  }

  // ---------------------------------------------------------------- the window

  var shown = false;
  var state = null;
  var timer = 0;
  var asking = false;
  var since = null;
  var looks = null;
  var files = [];
  var column = '';

  var now = h('div.cu-now', { role: 'status' }, h('i'), h('span'));
  var fresh = h('button.btn', { type: 'button', title: 'Begin a new task. This one stays under Earlier tasks.', onclick: function () { act({ op: 'new' }).then(function () { box.focus(); }); } }, 'New task');
  var earlier = h('button.btn', { type: 'button', 'aria-expanded': 'false', onclick: function () { unfold(list.classList.contains('hidden')); } }, 'Earlier tasks');
  var aside = h('button.btn', { type: 'button', title: 'What it can use, and its settings', onclick: function () {
    page.classList.toggle(page.classList.contains('slim') ? 'aside' : 'noside');
    pressAside();
  } }, 'Settings');
  var list = h('div.cu-list.hidden');
  var thread = h('div.thread.cu-thread');
  var first = h('div.cu-first');
  var view = { col: null, thread: thread, stick: true, corporate: true };
  var why = h('div.cu-why.hidden', { role: 'alert' });
  var next = h('div.cu-next.hidden');
  var chips = h('div.cu-files.hidden');
  var box = h('textarea', { rows: 1, placeholder: 'What should be done on your desktop?', 'aria-label': 'Message to the computer use' });
  var picker = h('input.hidden', { type: 'file', multiple: true, onchange: function () { take(picker.files); picker.value = ''; } });
  var clip = h('button.cu-round', { type: 'button', title: 'Add pictures or files', 'aria-label': 'Add pictures or files', onclick: function () { picker.click(); } }, icon('M20.5 11.5 12 20a5.5 5.5 0 0 1-7.8-7.8l8.9-8.9a3.7 3.7 0 0 1 5.2 5.2l-8.8 8.8a1.8 1.8 0 0 1-2.6-2.6l8-8'));
  var halt = h('button.cu-round.halt.hidden', { type: 'button', title: 'Stop. Everything it holds down is let go of.', 'aria-label': 'Stop', onclick: function () { act({ op: 'stop' }); } }, icon('M7 7h10v10H7z'));
  var go = h('button.cu-round.go', { type: 'button', title: 'Send (Enter)', 'aria-label': 'Send', onclick: send }, icon('M12 19V5M6 11l6-6 6 6'));
  var mic = h('button.cu-round.hidden', { type: 'button', onclick: function () { act({ op: 'voice', on: !hearsNow() }); } }, icon('M12 15a3.4 3.4 0 0 0 3.4-3.4V6.4a3.4 3.4 0 0 0-6.8 0v5.2A3.4 3.4 0 0 0 12 15ZM5.8 11.4a6.2 6.2 0 0 0 12.4 0M12 17.6V21'));
  var talk = h('div.cu-talk', null, list, thread, h('div.cu-write', null, why, next, chips, h('div.cu-box', null, box, picker, clip, mic, halt, go)));
  var side = h('div.cu-side');
  var shade = h('button.cu-shade', { type: 'button', 'aria-label': 'Close the settings', onclick: function () { page.classList.remove('aside'); pressAside(); } });
  var page = h('section.cu', { 'aria-label': 'Computer use' },
    h('header.cu-head', null, h('h1', null, 'Computer use'), now, fresh, earlier, aside),
    h('div.cu-body', null, talk, shade, side));
  chatArea.parentNode.insertBefore(page, chatArea.nextSibling);

  function pressAside() {
    var narrow = page.classList.contains('slim');
    aside.setAttribute('aria-pressed', String(narrow ? page.classList.contains('aside') : !page.classList.contains('noside')));
  }
  function unfold(on) {
    list.classList.toggle('hidden', !on);
    earlier.setAttribute('aria-expanded', String(on));
  }
  thread.addEventListener('scroll', function () { view.stick = thread.scrollHeight - (thread.scrollTop + thread.clientHeight) < 40; });

  function say(problem) {
    var words = problem ? problem.message || String(problem) : '';
    put(why, words);
    why.classList.toggle('hidden', !words);
  }
  // Something the user did. The state is read again right after it.
  function act(body) {
    say('');
    return call(body).then(function (answer) { look(); return answer; }, function (problem) { say(problem); look(); throw problem; }).catch(function () { return null; });
  }

  // ---------------------------------------------------------------- writing

  function grow() {
    box.style.height = '34px';
    // Nothing has a height while the window is hidden.
    var most = Math.max(120, Math.round(window.innerHeight * 0.3));
    box.style.height = Math.max(34, Math.min(box.scrollHeight, most)) + 'px';
    box.style.overflowY = box.scrollHeight > most ? 'auto' : 'hidden';
    go.disabled = !box.value.trim() && !files.length;
  }
  function send() {
    var text = box.value;
    if (!text.trim() && !files.length) { return; }
    var sent = files;
    say('');
    go.disabled = true;
    call({ op: 'send', text: text, attachments: sent }).then(function () {
      box.value = '';
      files = [];
      drawFiles();
      grow();
      view.stick = true;
      look();
    }, function (problem) { say(problem); grow(); });
  }
  function take(some) {
    Array.prototype.slice.call(some || []).forEach(function (file) {
      if (file.size > 24 * 1024 * 1024) { say(file.name + ' is larger than 24 MB'); return; }
      var reader = new FileReader();
      var plain = /^text\/|json|xml|javascript|toml|yaml/.test(file.type) || /\.(md|txt|csv|log|rs|py|js|ts|c|h|cpp|java|toml|yaml|yml|ini|sh)$/i.test(file.name);
      reader.onload = function () {
        files.push(plain ? { name: file.name, mime: file.type || 'text/plain', text: String(reader.result) } : { name: file.name || 'picture.png', mime: file.type, data: String(reader.result) });
        drawFiles();
        grow();
      };
      reader.onerror = function () { say(file.name + ' could not be read'); };
      if (plain) { reader.readAsText(file); } else { reader.readAsDataURL(file); }
    });
  }
  function drawFiles() {
    chips.textContent = '';
    chips.classList.toggle('hidden', !files.length);
    files.forEach(function (file) {
      chips.appendChild(h('span.cu-file', { title: file.name }, h('span', null, file.name), h('button', { type: 'button', 'aria-label': 'Remove ' + file.name, onclick: function () {
        files.splice(files.indexOf(file), 1);
        drawFiles();
        grow();
      } }, '×')));
    });
  }
  box.addEventListener('input', grow);
  box.addEventListener('keydown', function (event) {
    event.stopPropagation();
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); send(); }
  });
  box.addEventListener('paste', function (event) {
    var held = event.clipboardData && event.clipboardData.files;
    event.stopPropagation();
    if (held && held.length) { event.preventDefault(); take(held); }
  });
  talk.addEventListener('dragover', function (event) { event.preventDefault(); event.stopPropagation(); });
  talk.addEventListener('drop', function (event) {
    event.preventDefault();
    event.stopPropagation();
    take(event.dataTransfer && event.dataTransfer.files);
  });

  // ---------------------------------------------------------------- the conversation

  function taskRows(tasks, heading) {
    return h('div.cu-tasks', null, h('h3', null, heading), tasks.map(function (task) {
      return h('div.cu-task', null,
        h('button', { type: 'button', title: task.title, onclick: function () { unfold(false); act({ op: 'open', id: task.id }); } }, task.title || 'A task'),
        h('time', null, task.when),
        h('button.cu-gone', { type: 'button', title: 'Delete this task', 'aria-label': 'Delete the task ' + task.title, onclick: function () {
          var gone = function () { act({ op: 'remove', id: task.id }); };
          if (typeof window.sideAskYes === 'function') { window.sideAskYes('Delete this task?', '“' + task.title + '” and its pictures are deleted. This cannot be undone.', 'Delete', gone); } else { gone(); }
        } }, '×'));
    }));
  }

  var firstKey = '';
  var listKey = '';
  function drawTalk(s) {
    var key = JSON.stringify(s.tasks);
    if (listKey !== key) {
      listKey = key;
      list.textContent = '';
      list.appendChild(taskRows(s.tasks, 'Earlier tasks'));
    }
    earlier.classList.toggle('hidden', !s.tasks.length || !s.id);
    if (!s.tasks.length || !s.id) { unfold(false); }
    if (!s.id) {
      column = '';
      view.col = null;
      if (firstKey !== key || first.parentNode !== thread) {
        firstKey = key;
        first.textContent = '';
        add(first, [h('h2', null, 'Work done on your own desktop'),
          h('p', null, 'The model reads the buttons, texts and boxes your programs show, moves a pointer of its own to them, clicks and types. It takes a picture only when the list does not tell it enough. What it has to say it writes on your screen, near what it is about. Click its companion there to type to it.'),
          h('p', null, 'It works in the programs you have open, with what they may do. You can stop it here or at the companion on your screen, and by pushing your pointer into a corner of the screen.'),
          s.tasks.length ? taskRows(s.tasks.slice(0, 6), 'Earlier tasks') : null]);
        thread.replaceChildren(first);
      }
      return;
    }
    if (column !== s.id) {
      column = s.id;
      view.stick = true;
      view.col = h('div.col');
      thread.replaceChildren(view.col);
    }
    if (s.chat && !s.chat.unchanged) { window.autumnSideThread(view, s.chat); }
  }

  // ---------------------------------------------------------------- the settings

  function set(name, value) {
    var body = {};
    body[name] = value;
    if (state) { state.settings[name] = value; drawSide(state); }
    act({ op: 'set', settings: body });
  }
  function turn(name, label, note) {
    var on = state.settings[name] === true;
    return h('div.cu-opt', null, h('div', null, label, note ? h('small', null, note) : null),
      h('button.cu-sw', { type: 'button', role: 'switch', 'aria-checked': String(on), 'aria-label': label, onclick: function () { set(name, !on); } }));
  }
  function choose(name, label, options, note) {
    var field = h('select', { 'aria-label': label, onchange: function () { set(name, field.value); } }, options.map(function (one) { return h('option', { value: one[0] }, one[1]); }));
    field.value = state.settings[name];
    return h('div.cu-opt.under', null, h('div', null, label, note ? h('small', null, note) : null), field);
  }
  function pick(name, tall, options) {
    return h('div.cu-pick' + (tall ? '.tall' : ''), { role: 'radiogroup' }, options.map(function (one) {
      var picture = looks && looks[one[0]];
      return h('button', { type: 'button', role: 'radio', 'aria-checked': String(state.settings[name] === one[0]), onclick: function () { set(name, one[0]); } }, picture ? h('img', { src: picture, alt: '' }) : null, one[1]);
    }));
  }
  function fact(name) { return h('div.cu-fact', null, h('b', null, name), h('div', null, Array.prototype.slice.call(arguments, 1))); }
  function megabytes(bytes) { return Math.max(1, Math.round(bytes / 1e6)) + ' MB'; }

  function coming(name, told, all) {
    return fact(name, 'Downloading ' + megabytes(told.done) + ' of ' + megabytes(told.all || all),
      h('span.cu-bar', null, h('b', { style: 'width:' + Math.round(100 * told.done / Math.max(1, told.all)) + '%' })));
  }
  function sight(s) {
    var told = s.recognition || {};
    if (!s.settings.recognition) { return fact('Drawn text', 'Off', h('small', null, 'Only what programs tell about themselves is read.')); }
    if (told.state === 'ready') { return fact('Drawn text', 'Is read, on this computer', h('small', null, 'For what programs draw and do not tell: maps, games, remote desktops.')); }
    if (told.state === 'coming') {
      return coming('Drawn text', told, s.recognition_bytes);
    }
    return fact('Drawn text', told.state === 'failed' ? h('span.bad', null, told.why) : 'Not read yet',
      h('small', null, 'The text recognition reads what programs draw and do not tell. It runs on this computer; its files are downloaded once from Hugging Face.'),
      h('button.btn', { type: 'button', onclick: function () { act({ op: 'fetch' }); } }, (told.state === 'failed' ? 'Try again, ' : 'Download, ') + megabytes(s.recognition_bytes)));
  }

  var sideKey = '';
  function drawSide(s) {
    var key = JSON.stringify([s.settings, s.recognition, s.model, s.sees, s.open, s.input, s.own_pointer, s.problem, s.windows, s.at_login, s.folder, s.speech, !!looks]);
    if (key === sideKey) { return; }
    // A field the user is writing in is not taken from under them.
    if (side.contains(document.activeElement) && document.activeElement.matches('input[type="text"], input[type="range"], select') && sideKey) { return; }
    sideKey = key;
    var held = side.scrollTop;
    var at = document.activeElement && side.contains(document.activeElement) ? Array.prototype.indexOf.call(side.querySelectorAll('button, input, select'), document.activeElement) : -1;
    var size = h('input', { type: 'range', min: 0.6, max: 2.5, step: 0.1, value: s.settings.size, 'aria-label': 'Size of the pointer', onchange: function () { size.blur(); set('size', Number(size.value)); } });
    var folder = h('input', { type: 'text', value: s.settings.pictures, placeholder: s.folder, 'aria-label': 'Folder for the pictures', onchange: function () { folder.blur(); set('pictures', folder.value.trim()); } });
    side.textContent = '';
    add(side, [
      h('section', null, h('h2', null, 'Now'),
        fact('Model', s.model || 'None chosen', h('small', null, !s.model ? 'Choose one in the top bar.' : s.sees ? 'Sees pictures, when the list is not enough.' : 'Works from the list alone: it cannot see pictures.')),
        s.problem ? fact('Desktop', h('span.bad', null, s.problem)) : s.open ? fact('Desktop', !s.windows ? 'Being looked at' : s.windows === 1 ? '1 window' : s.windows + ' windows',
          h('small', null, s.own_pointer ? 'It has a pointer of its own. You can go on working beside it.' : 'It moves your pointer. Leave the mouse alone while it works.')) : fact('Desktop', 'Not in use'),
        sight(s),
        typeof s.at_login !== 'boolean' ? null : h('div.cu-opt', null, h('div', null, 'Chromium and Electron programs',
          h('small', null, 'They tell what they show only when they were started with a setting. This gives it to all programs from your next login on.')),
        h('button.cu-sw', { type: 'button', role: 'switch', 'aria-checked': String(s.at_login), 'aria-label': 'Let Chromium and Electron programs tell what they show', onclick: function () { act({ op: 'at_login', on: !s.at_login }); } }))),
      h('section', null, h('h2', null, 'Pointer'),
        pick('pointer', false, [['autumn', 'Autumn'], ['maple', 'Maple'], ['blue', 'Blue']]),
        h('div.cu-opt', null, 'Size', size),
        choose('hand', 'Whose pointer', [['auto', 'Its own where the desktop has a way'], ['own', 'Its own, yours only where nothing else works'], ['shared', 'Yours, moved by it']])),
      h('section', null, h('h2', null, 'Companion'),
        pick('companion', true, [['mistral', 'Mistral'], ['drift', 'Drift'], ['', 'None']]),
        s.settings.companion ? choose('place', 'Its place', [['top', 'Top centre'], ['bottom_right', 'Bottom right'], ['bottom_left', 'Bottom left'], ['top_right', 'Top right'], ['top_left', 'Top left']]) : null),
      h('section', null, h('h2', null, 'What it may do'),
        turn('search', 'Search the web', 'With the search of Autumn Natter, without opening a browser.'),
        turn('dangerous', 'Closing shortcuts', 'Alt+F4, Ctrl+W and others that close or delete. Those that end your session stay blocked.')),
      h('section', null, h('h2', null, 'What it reads'),
        turn('recognition', 'Read drawn text'),
        s.settings.recognition ? choose('letters', 'Letters', [['latin', 'Latin, for English and most of Europe'], ['main', 'Chinese, Japanese and English']]) : null,
        turn('full_pictures', 'Pictures in full size', 'Finer, and several times as many tokens for each.'),
        h('div.cu-opt.under', null, h('div', null, 'Folder for pictures you ask for'), folder)),
      voicePart(s),
      h('section', null, h('button.btn', { type: 'button', title: 'Take away every note, line and box it put on your screen', onclick: function () { act({ op: 'clear' }); } }, 'Clear its notes and drawings'))
    ]);
    side.scrollTop = held;
    var back = at >= 0 && side.querySelectorAll('button, input, select')[at];
    if (back) { back.focus({ preventScroll: true }); }
  }
  function voicePart(s) {
    var part = h('section', null, h('h2', null, 'Voice'),
      turn('voice', 'Microphone in the message box', 'What you say in English is written down on this computer and sent as a message. The microphone is open only after you press it.'));
    var told = s.speech || {};
    if (!s.settings.voice || told.state === 'ready') { return part; }
    return add(part, [told.state === 'coming' ? coming('Speech', told, s.speech_bytes) : fact('Speech', told.state === 'failed' ? h('span.bad', null, told.why) : 'Not understood yet',
      h('small', null, 'The speech recognition is Whisper. Its file is downloaded once from Hugging Face.'),
      h('button.btn', { type: 'button', onclick: function () { act({ op: 'fetch', what: 'voice' }); } }, (told.state === 'failed' ? 'Try again, ' : 'Download, ') + megabytes(s.speech_bytes)))]);
  }

  // What the microphone does, in the words of its button and of the line above the box.
  var hearing = { loading: 'Getting ready to listen', listening: 'Listening', hearing: 'Hearing you', writing: 'Writing down what you said' };
  function hearsNow() { return !!(state && state.voice && hearing[state.voice.state]); }
  function drawVoice(s) {
    var told = s.voice || {};
    var on = hearsNow();
    mic.classList.toggle('hidden', !s.settings.voice);
    mic.classList.toggle('hears', on);
    mic.setAttribute('aria-pressed', String(on));
    mic.title = on ? hearing[told.state] + '. Press to close the microphone' : 'Speak instead of writing';
    mic.setAttribute('aria-label', on ? 'Close the microphone' : 'Open the microphone');
    if (told.state === 'failed' && told.why !== lost) { say(told.why); }
    lost = told.state === 'failed' ? told.why : '';
  }
  var lost = '';

  // ---------------------------------------------------------------- the state

  function draw(s) {
    state = s;
    var working = s.working;
    now.classList.toggle('works', working);
    put(now.lastChild, working ? s.objective || 'Working' : s.id && s.objective ? s.objective : '');
    now.firstChild.classList.toggle('hidden', !now.lastChild.textContent);
    halt.classList.toggle('hidden', !working);
    fresh.classList.toggle('hidden', !s.id);
    fresh.disabled = working;
    earlier.disabled = working;
    var waits = s.waiting || [];
    put(next, waits.length ? 'It reads this at its next step: ' + waits.join(' · ') : '');
    next.classList.toggle('hidden', !waits.length);
    drawVoice(s);
    box.placeholder = hearsNow() ? hearing[s.voice.state] + '…' : working ? 'Tell it something. It reads it at its next step.' : s.id ? 'What next?' : 'What should be done on your desktop?';
    drawTalk(s);
    drawSide(s);
  }

  function look() {
    clearTimeout(timer);
    if (!shown) { return; }
    if (asking) { asking = 'again'; return; }
    asking = true;
    var id = state && state.id;
    call({ op: 'state', since: since }).then(function (s) {
      // The number of the state counts for one conversation.
      if (s.id !== id && s.chat && s.chat.unchanged) { since = null; asking = 'again'; return; }
      if (s.chat && !s.chat.unchanged) { since = s.chat.rev; }
      if (!s.id) { since = null; }
      draw(s);
    }).catch(say).then(function () {
      var again = asking === 'again';
      asking = false;
      if (!shown) { closed(); return; }
      if (again) { look(); return; }
      timer = setTimeout(look, document.hidden ? 4000 : state && (state.working || hearsNow() || (state.recognition || {}).state === 'coming' || (state.speech || {}).state === 'coming') ? 250 : 1000);
    });
  }

  // The pointer of the model and its companion stay on the screen as long as this window is open. The program knows
  // that from being asked for the state; an answer still on its way would open it again.
  function closed() {
    if (!shown && !asking) { call({ op: 'closed' }).catch(function () {}); }
  }

  function show(on) {
    var was = shown;
    shown = !!on;
    document.body.classList.toggle('deskwin', shown);
    opener.setAttribute('aria-pressed', shown ? 'true' : 'false');
    if (!shown) { page.classList.remove('aside'); clearTimeout(timer); if (was) { closed(); } }
    pressAside();
    if (shown) {
      if (typeof window.sideChosen === 'function') { window.sideChosen(); }
      since = null;
      grow();
      look();
      if (!looks) { call({ op: 'looks' }).then(function (told) { looks = told.looks; if (state) { drawSide(state); } }, function () { looks = {}; }); }
      if (!window.matchMedia('(pointer: coarse)').matches) { box.focus(); }
    }
    window.dispatchEvent(new Event('resize'));
  }

  opener.addEventListener('click', function () { show(!shown); });
  var bar = document.getElementById('side');
  if (bar) {
    bar.addEventListener('click', function (event) {
      if (shown && !event.target.closest('#sideDesk') && event.target.closest('#sideNew, #sideTemp, #sideArch, #sideLive, .srow')) { show(false); }
    });
  }
  // A place in the chat that is open already, picked in the search.
  window.addEventListener('autumn-show-chat', function () { if (shown) { show(false); } });
  // How much room it has depends on the side bars too, not only on the window.
  new ResizeObserver(function () {
    var wide = page.clientWidth;
    if (!wide) { return; }
    page.classList.toggle('slim', wide < 780);
    page.classList.toggle('tiny', wide < 560);
    pressAside();
  }).observe(page);
  grow();

  // ---------------------------------------------------------------- the private workspace of a chat

  var sidebar = window.autumnSidebar;
  var openChat = null;
  var room = null;
  // The workspace whose tab the user closed: it is not put back while it is open.
  var dismissed = '';

  function openRoom(id) {
    var record = sidebar.add({
      label: 'Workspace', icon: 'desk', onSelect: watch,
      onClose: function () { if (room) { dismissed = room.id; clearTimeout(room.timer); } room = null; }
    });
    var image = h('img', { alt: 'The private workspace' });
    var words = h('span', null, 'Opening');
    record.pane.appendChild(h('div.cu-room', null, h('div.cu-room-pic', null, image),
      h('div.cu-room-foot', null, words, h('button.btn', { type: 'button', title: 'Ends every program in it. The model can open it again.', onclick: function () {
        call({ op: 'close_workspace', chat: id }).catch(function () {});
      } }, 'Close it'))));
    room = { id: id, record: record, image: image, words: words, timer: 0, asking: false };
    // On a narrow window the side bar lies over the chat, so there it waits to be asked for.
    if (!window.matchMedia('(max-width: 760px)').matches) { sidebar.select(record.id); }
  }
  function closeRoom() {
    if (!room) { return; }
    var record = room.record;
    clearTimeout(room.timer);
    room = null;
    sidebar.close(record.id);
  }
  function watch() {
    var mine = room;
    if (!mine || mine.asking) { return; }
    clearTimeout(mine.timer);
    if (document.hidden || !sidebar.isOpen() || (sidebar.active() || {}).id !== mine.record.id) { mine.timer = setTimeout(watch, 700); return; }
    mine.asking = true;
    call({ op: 'workspace', chat: mine.id }).then(function (told) {
      if (told.picture && mine.image.src !== told.picture) { mine.image.src = told.picture; }
      put(mine.words, told.problem || told.objective || 'The model’s own desktop in this chat. Nothing of it is on yours.');
    }).catch(function () {}).then(function () {
      mine.asking = false;
      if (room === mine) { mine.timer = setTimeout(watch, 350); }
    });
  }

  window.addEventListener('autumn-agentic-state', function (event) {
    var s = event.detail || {};
    if (s.unchanged) { return; }
    var desk = s.computer || {};
    opener.classList.toggle('hidden', s.computer_use_available === false);
    if (shown && s.computer_use_available === false) { show(false); }
    // Whatever opens another chat brings the chat back.
    var id = (s.chat && s.chat.id) || s.chat_id || '';
    if (shown && openChat !== null && id !== openChat) { show(false); }
    openChat = id;
    opener.classList.toggle('works', !!(desk.working || desk.hears));
    opener.title = desk.working ? 'Computer use: ' + (desk.objective || 'working') : desk.hears ? 'Computer use is listening' : 'Let the model work on your desktop';
    if (shown) { look(); }
    if (!sidebar) { return; }
    var there = !!id && (desk.rooms || []).indexOf(id) >= 0;
    if (!there && dismissed === id) { dismissed = ''; }
    if (room && (room.id !== id || !there)) { closeRoom(); }
    if (there && !room && dismissed !== id) { openRoom(id); }
  });

  window.autumnComputer = { show: show };
}());
