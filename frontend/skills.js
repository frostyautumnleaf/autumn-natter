// The skills: long instructions for a kind of work, which the user switches on for a chat. This file has the list the
// command /skills opens over the chat composer, where several can be chosen, and the Skills tab of the settings, where the
// user writes their own. The tags over the box that show what is on are drawn by commands.js.
//
// The engine keeps what is on (crate::skills). Both pages load this script. It calls the page's own `el`, `cur`, `make`,
// `mark`, `post`, `touch`, `byId`, `mcpButton`, `sideAskYes`, `chatIdOf` and `openSettings`.
(function () {
  var MARK = 'M8 2.4 2.2 5.2 8 8l5.8-2.8zM4.4 6.4v3.4c0 1 1.6 2 3.6 2s3.6-1 3.6-2V6.4M13.8 5.2v4';
  var box = null;       // the list over the composer, while it is open
  var rows = [];
  var at = 0;
  var want = null;      // what was chosen here and has not come back with the state yet
  var wantIn = '';
  var sending = 0;

  (function () {
    var style = document.createElement('style');
    style.textContent = '.sk-box { position: absolute; left: 0; right: 0; bottom: 100%; z-index: 21; display: flex; flex-direction: column; margin: 0 0 4px;'
      + ' max-height: min(420px, 60vh); background: var(--surface); border: 1px solid var(--line-strong); border-radius: var(--r-m); box-shadow: var(--shadow-2); overflow: hidden; }'
      + '.sk-head, .sk-foot { flex: 0 0 auto; display: flex; align-items: center; gap: 8px; padding: 8px 10px; }'
      + '.sk-head { border-bottom: 1px solid var(--line); } .sk-foot { border-top: 1px solid var(--line); color: var(--dim); font-size: 12px; }'
      + '.sk-head input { flex: 1 1 auto; min-width: 0; height: 29px; padding: 0 9px; border: 1px solid var(--line-strong); border-radius: var(--r-s); background: var(--surface-2); color: var(--text); font: inherit; font-size: 13px; outline: none; }'
      + '.sk-head input:focus { border-color: var(--accent); }'
      + '.sk-foot span { flex: 1 1 auto; min-width: 0; } .sk-foot .over { color: var(--ink-fail); }'
      + '.sk-foot button, .sk-head button { flex: 0 0 auto; height: 29px; padding: 0 12px; border: 1px solid var(--line-strong); border-radius: var(--r-s); background: none; color: var(--text); font: inherit; font-size: 12.5px; cursor: pointer; }'
      + '.sk-foot button:hover, .sk-head button:hover { background: var(--hover); }'
      + '.sk-foot button:focus-visible, .sk-head button:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }'
      + '.sk-list { flex: 1 1 auto; min-height: 0; overflow-y: auto; margin: 0; padding: 5px; list-style: none; }'
      + '.sk-list li { display: grid; grid-template-columns: 18px minmax(0, 1fr) auto; gap: 2px 11px; align-items: center; padding: 8px 10px; border-radius: var(--r-s); cursor: pointer; }'
      + '.sk-list li.at { background: var(--hover); }'
      + '.sk-list li.none { display: block; color: var(--dim); font-size: 12.5px; cursor: default; }'
      + '.sk-tick { display: grid; place-items: center; width: 17px; height: 17px; border: 1.5px solid var(--line-strong); border-radius: 5px; }'
      + '.sk-tick .svg { width: 12px; height: 12px; stroke: var(--surface); stroke-width: 2.2; visibility: hidden; }'
      + '.sk-list li[aria-selected="true"] .sk-tick { border-color: var(--accent); background: var(--accent); }'
      + '.sk-list li[aria-selected="true"] .sk-tick .svg { visibility: visible; }'
      + '.sk-name { color: var(--text); font-size: 13.5px; font-weight: 600; overflow-wrap: anywhere; }'
      + '.sk-size { color: var(--dim); font-size: 11.5px; font-variant-numeric: tabular-nums; white-space: nowrap; }'
      + '.sk-about { grid-column: 2 / 4; color: var(--dim); font-size: 12px; line-height: 1.4; }'
      + 'body.silver .sk-list li[aria-selected="true"] .sk-tick { border-color: var(--text); background: var(--text); }'
      + 'body.pixel .sk-box, body.pixel .sk-tick, body.pixel .sk-box button, body.pixel .sk-box input { border-radius: 0; }'
      + '.sk-count { margin-top: 5px; color: var(--dim); font-size: 11.5px; font-variant-numeric: tabular-nums; }'
      + '.sheet textarea.sk-words { min-height: 380px; }'
      + '@media (max-width: 600px) { .sk-about { grid-column: 1 / 4; } }';
    document.head.appendChild(style);
  })();

  function all() { return (cur && cur.skills && cur.skills.list) || []; }
  function near(tokens) { return 'about ' + (tokens < 1000 ? Math.max(tokens, 1) : Math.round(tokens / 100) * 100).toLocaleString('en-US') + ' tokens'; }

  // What is on in this chat. A choice made here counts at once, before the engine has answered.
  function on() {
    if (want && wantIn === chatIdOf(cur)) { return want; }
    return (cur && cur.skills && cur.skills.on) || [];
  }

  function set(ids) {
    want = ids;
    wantIn = chatIdOf(cur);
    sending++;
    post('/api/skills', { op: 'set', ids: ids }, function () { sending--; if (!sending) { settled(); } });
    shown();
  }
  // The state that comes next has the choice in it.
  function settled() { setTimeout(function () { if (!sending) { want = null; shown(); } }, 900); }
  function shown() {
    if (box) { draw(); }
    if (window.autumnCommands) { window.autumnCommands.again(); }
  }

  function toggle(id) { set(on().indexOf(id) >= 0 ? on().filter(function (one) { return one !== id; }) : on().concat([id])); }

  // ---------------------------------------------------------------- the list over the composer

  function open() {
    if (box) { return; }
    box = make('div', 'sk-box');
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-label', 'Skills of this chat');
    var head = make('div', 'sk-head');
    var find = box.find = make('input');
    find.type = 'text';
    find.placeholder = 'Find a skill';
    find.setAttribute('aria-label', 'Find a skill');
    find.setAttribute('role', 'combobox');
    find.setAttribute('aria-controls', 'skList');
    find.setAttribute('aria-expanded', 'true');
    find.spellcheck = false;
    find.autocomplete = 'off';
    find.addEventListener('input', function () { at = 0; draw(); });
    find.addEventListener('keydown', keys);
    var done = make('button');
    done.type = 'button';
    done.textContent = 'Done';
    done.addEventListener('click', function () { shut(true); });
    head.append(find, done);
    box.list = make('ul', 'sk-list');
    box.list.id = 'skList';
    box.list.setAttribute('role', 'listbox');
    box.list.setAttribute('aria-multiselectable', 'true');
    // The writing stays in the field above while rows are pressed.
    box.list.addEventListener('mousedown', function (event) { event.preventDefault(); });
    box.list.addEventListener('click', function (event) {
      var row = event.target.closest('li[data-id]');
      if (row) { at = Number(row.dataset.at); toggle(row.dataset.id); }
    });
    box.list.addEventListener('mousemove', function (event) {
      var row = event.target.closest('li[data-id]');
      if (row && Number(row.dataset.at) !== at) { at = Number(row.dataset.at); light(); }
    });
    var foot = make('div', 'sk-foot');
    box.said = make('span');
    var more = make('button');
    more.type = 'button';
    more.textContent = 'Add your own';
    more.addEventListener('click', function () { shut(false); openSettings('skills'); });
    foot.append(box.said, more);
    box.append(head, box.list, foot);
    el.box.appendChild(box);
    at = 0;
    draw();
    document.addEventListener('mousedown', outside, true);
    if (!touch) { find.focus(); }
  }

  function outside(event) { if (box && !box.contains(event.target)) { shut(false); } }

  function shut(back) {
    if (!box) { return; }
    document.removeEventListener('mousedown', outside, true);
    box.remove();
    box = null;
    if (back) { el.draft.focus(); }
  }

  function keys(event) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (rows.length) { at = (at + (event.key === 'ArrowDown' ? 1 : rows.length - 1)) % rows.length; light(); }
    } else if (event.key === 'Enter') {
      event.preventDefault();
      if (event.ctrlKey || event.metaKey) { shut(true); } else if (rows[at]) { toggle(rows[at].id); }
    } else if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      shut(true);
    }
  }

  function draw() {
    var word = box.find.value.trim().toLowerCase(), now = on();
    rows = all().filter(function (one) { return !word || (one.name + ' ' + one.about).toLowerCase().indexOf(word) >= 0; });
    at = Math.min(at, Math.max(rows.length - 1, 0));
    box.list.replaceChildren();
    rows.forEach(function (one, n) {
      var row = make('li');
      row.id = 'skRow' + n;
      row.dataset.id = one.id;
      row.dataset.at = n;
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', String(now.indexOf(one.id) >= 0));
      var tick = make('span', 'sk-tick'), name = make('span', 'sk-name'), size = make('span', 'sk-size'), about = make('span', 'sk-about');
      tick.appendChild(mark('M3.4 8.4 6.6 11.4 12.6 4.8'));
      name.textContent = one.name;
      size.textContent = near(one.tokens);
      about.textContent = one.about;
      row.append(tick, name, size, about);
      box.list.appendChild(row);
    });
    if (!rows.length) {
      var none = make('li', 'none');
      none.textContent = word ? 'No skill is about that.' : 'There is no skill yet.';
      box.list.appendChild(none);
    }
    var tokens = all().reduce(function (sum, one) { return sum + (now.indexOf(one.id) >= 0 ? one.tokens : 0); }, 0);
    var room = Number(String((cur && cur.context && cur.context.total) || '').replace(/\D/g, ''));
    var over = room > 0 && tokens > room * 0.6;
    box.said.classList.toggle('over', over);
    box.said.textContent = !now.length ? 'None chosen'
      : now.length + ' chosen, ' + near(tokens) + (over ? '. That is most of this model\u2019s context of ' + room.toLocaleString('en-US') + '.'
        : cur && !cur.home && (cur.messages || []).length ? '. The model is told with your next message.' : '');
    light();
  }

  function light() {
    box.list.querySelectorAll('li[data-id]').forEach(function (row, n) {
      row.classList.toggle('at', n === at);
      if (n === at) { box.find.setAttribute('aria-activedescendant', row.id); row.scrollIntoView({ block: 'nearest' }); }
    });
  }

  // ---------------------------------------------------------------- the tab of the settings

  var tab = null;       // the parts of the tab, made once
  var edit = null;      // the skill in the fields, or nothing for a new one

  function field(words, sub, control, wide) {
    var row = make('div', 'fld' + (wide ? ' wide' : '')), name = make('span', 'lbl'), said = make('span', 'sub'), ctl = make('div', 'ctl');
    name.textContent = words;
    said.textContent = sub;
    (Array.isArray(control) ? control : [control]).forEach(function (one) { ctl.appendChild(one); });
    row.append(name, said, ctl);
    return row;
  }

  function section(words) { var node = make('div', 'sec'); node.textContent = words; return node; }

  function text(place, label) {
    var node = make('input', 'txt');
    node.type = 'text';
    node.spellcheck = false;
    node.placeholder = place;
    node.setAttribute('aria-label', label);
    return node;
  }

  function build() {
    tab = { list: make('div'), head: section('Add a skill'), name: text('Unit tests', 'Name of the skill'), about: text('Write and run tests the way our team does', 'Description of the skill') };
    tab.name.maxLength = 60;
    tab.about.maxLength = 400;
    var note = make('div', 'mcpnote');
    note.textContent = 'A skill is a long instruction for one kind of work. Write /skills in the message box to choose the skills of a chat, as many as you like.';
    tab.words = make('textarea', 'mcpcode sk-words');
    tab.words.spellcheck = false;
    tab.words.setAttribute('aria-label', 'Instructions of the skill');
    tab.words.addEventListener('input', count);
    tab.count = make('div', 'sk-count');
    tab.save = mcpButton('Keep this skill', 'Save this skill', true, save);
    tab.copy = mcpButton('Put the text into a skill of your own, which you can change', 'Make a copy to change', true, function () { copy(edit); });
    tab.fresh = mcpButton('Empty the fields for a new skill', 'Add another', false, function () { show(null); });
    tab.pick = make('input');
    tab.pick.type = 'file';
    tab.pick.accept = '.md,.markdown,.txt,text/markdown,text/plain';
    tab.pick.hidden = true;
    tab.pick.addEventListener('change', function () {
      var file = tab.pick.files && tab.pick.files[0];
      tab.pick.value = '';
      if (file) { file.text().then(function (words) { take(words, file.name); }); }
    });
    tab.file = mcpButton('Read the text of a SKILL.md or another text file into the fields', 'Open a file', false, function () { tab.pick.click(); });
    tab.said = make('div', 'mcpnote');
    tab.said.setAttribute('role', 'status');
    var last = field('Save', 'It can be chosen in every chat from then on. A chat in which it is on already is given the new text with your next message.', [tab.save, tab.copy, tab.file, tab.fresh, tab.pick], true);
    last.style.borderBottom = '0';
    byId('paneSkills').append(section('Skills'), note, tab.list, tab.head,
      field('Name', 'What you choose it by. The model sees it as well.', tab.name),
      field('Description', 'What it is for, in one sentence. Only you see this, in the list of the skills.', tab.about),
      field('Instructions', 'What the model is to know and do, in Markdown. It is sent as it is written here.', [tab.words, tab.count], true),
      last, tab.said);
  }

  function count() {
    var long = Array.from(tab.words.value).length;
    tab.count.textContent = long.toLocaleString('en-US') + ' characters' + (long ? ', ' + near(Math.ceil(long / 4)) : '');
  }

  function show(one) {
    edit = one;
    var fixed = !!(one && one.builtin);
    tab.head.textContent = !one ? 'Add a skill' : (fixed ? 'Read ' : 'Change ') + one.name;
    tab.name.value = one ? one.name : '';
    tab.about.value = one ? one.about : '';
    tab.words.value = one ? one.words : '';
    [tab.name, tab.about, tab.words].forEach(function (node) { node.readOnly = fixed; });
    tab.save.style.display = tab.file.style.display = fixed ? 'none' : '';
    tab.copy.style.display = fixed ? '' : 'none';
    tab.fresh.textContent = fixed ? 'Close' : one ? 'Add another' : 'Clear';
    tab.words.scrollTop = 0;
    say('');
    count();
  }

  function say(words, bad) { tab.said.textContent = words; tab.said.style.color = bad ? 'var(--ink-fail)' : ''; }

  // What is written and not kept is not thrown away by a press on another row.
  function leave(then) {
    var was = edit || { name: '', about: '', words: '' };
    var same = tab.name.value === was.name && tab.about.value === was.about && tab.words.value === was.words;
    if (same || edit && edit.builtin) { then(); return; }
    sideAskYes('Leave what you wrote?', 'The skill in the fields is not saved yet.', 'Leave it', then);
  }

  function copy(one) {
    show(null);
    tab.name.value = (one.name + ' (mine)').slice(0, 60);
    tab.about.value = one.about;
    tab.words.value = one.words;
    count();
    tab.name.focus();
  }

  // A SKILL.md has its name and description at its top, between two lines of dashes.
  function take(words, file) {
    words = words.replace(/^\ufeff/, '').replace(/\r\n/g, '\n');
    var head = /^\s*---\n([\s\S]*?)\n---[ \t]*(?:\n|$)/.exec(words);
    var part = function (key) {
      var one = head && new RegExp('^' + key + ':[ \\t]*(.*(?:\\n[ \\t]+.*)*)', 'm').exec(head[1]);
      if (!one) { return ''; }
      var said = one[1].replace(/^[>|]-?[ \t]*(?=\n)/, '').replace(/\s+/g, ' ').trim();
      if (/^".*"$/.test(said)) { try { return JSON.parse(said); } catch (fault) { return said.slice(1, -1); } }
      return /^'.*'$/.test(said) ? said.slice(1, -1).replace(/''/g, "'") : said;
    };
    tab.name.value = (part('name') || tab.name.value || file.replace(/\.[^.]*$/, '')).slice(0, 60);
    tab.about.value = (part('description') || tab.about.value).slice(0, 400);
    tab.words.value = (head ? words.slice(head[0].length) : words).trim();
    count();
    say('Read from ' + file + '. It is not saved yet.');
  }

  function save() {
    var body = { op: 'save', id: edit ? edit.id : '', name: tab.name.value.trim(), about: tab.about.value.trim(), words: tab.words.value };
    post('/api/skills', body, function (made) {
      if (!made || !made.ok) { say((made && made.status) || 'The skill could not be saved', true); return; }
      read(made.id, function (one) { show(one); say('Saved. Write /skills in a chat to switch it on.'); });
      load();
    });
  }

  function read(id, then) {
    post('/api/skills', { op: 'read', id: id }, function (one) {
      if (one && one.ok) { then(one); } else { say((one && one.status) || 'That skill could not be read', true); load(); }
    });
  }

  function load() {
    if (!tab) { build(); show(null); }
    post('/api/skills', { op: 'list' }, function (made) {
      var list = (made && made.list) || [];
      tab.list.replaceChildren();
      list.forEach(function (one) {
        var row = make('div', 'mcprow'), ico = make('span', 'ico'), body = make('div', 'mcpbody'), acts = make('div', 'mcpacts');
        var name = make('div', 'name'), about = make('div', 'kind'), size = make('div', 'kind');
        ico.appendChild(mark(MARK));
        name.textContent = one.name;
        about.textContent = one.about;
        size.textContent = (one.builtin ? 'Comes with the program, ' : 'Your own, ') + near(one.tokens);
        body.append(name, about, size);
        var go = function () { leave(function () { read(one.id, function (whole) { show(whole); tab.head.scrollIntoView({ block: 'start' }); }); }); };
        if (one.builtin) {
          acts.append(mcpButton('Read the text of this skill below', 'Read', false, go),
            mcpButton('Make a skill of your own out of this one', 'Copy', false, function () {
              leave(function () { read(one.id, function (whole) { copy(whole); tab.head.scrollIntoView({ block: 'start' }); }); });
            }));
        } else {
          acts.append(mcpButton('Change this skill below', 'Edit', false, go),
            mcpButton('Take this skill away', 'Remove', false, function () {
              sideAskYes('Remove ' + one.name + '?', 'Its text is deleted, and it is switched off in every chat.', 'Remove', function () {
                post('/api/skills', { op: 'remove', id: one.id }, function (gone) {
                  if (edit && edit.id === one.id) { show(null); }
                  if (gone && !gone.ok) { say(gone.status || 'It could not be removed', true); }
                  load();
                });
              });
            }));
        }
        row.append(ico, body, acts);
        tab.list.appendChild(row);
      });
    });
  }

  window.autumnSkills = {
    mark: MARK,
    open: open, close: function () { shut(false); }, load: load, toggle: toggle,
    // Those that are on, for the tags over the box.
    active: function () { var now = on(); return all().filter(function (one) { return now.indexOf(one.id) >= 0; }); },
    // The skill a word after the slash means, such as /blender.
    named: function (word) {
      var low = word.toLowerCase();
      return low ? all().find(function (one) {
        var name = one.name.toLowerCase();
        return one.id === low || name === low || name.replace(/[^a-z0-9]+/g, '-') === low || one.id === 'own-' + low;
      }) : undefined;
    },
    // What a message is sent with when a choice may not have reached the engine yet.
    pending: function () { return sending && want && wantIn === chatIdOf(cur) ? want : null; },
    chat: function () { if (want && wantIn !== chatIdOf(cur)) { want = null; } if (box && box.chat !== undefined && box.chat !== chatIdOf(cur)) { shut(false); } else if (box) { box.chat = chatIdOf(cur); } },
  };
})();
