// The commands of the chat composer: planning, a goal, an orchestration, an evaluation chat, a message that waits for the words of an
// answer, and a summary now. A slash at the start of the message, or the slash button, opens a list with a line for each,
// found by its name or by what it does. The one that is picked stands in the line of the message as a block, with the
// field it needs in it. What is on in the chat stands in tags over the box, each with its way to stop it: the plan, the
// orchestration, the evaluation and the messages that wait are made here, and the goal, whose row is in the page, stands among them.
// So do the skills, the commands that run in the background and the messages the model has not read yet. The list of the
// skills themselves is in skills.js.
//
// The commands and their words come from the engine (planning::list). Both pages load this script. It calls the page's
// own `el`, `cur`, `make`, `mark`, `post`, `grow`, `sendLook`, `chatIdOf`, `messageBody`, `heldFiles`, `drawParts`,
// `openPlan`, `queuePlanned`, `queueHeld`, `queueWords`, `editQueueRow` and `queueRoom`, which are there by the time the
// first chat is drawn.
(function () {
  var MARKS = {
    '/plan': 'M4 2.8h8v10.4H4zM6.2 6h3.6M6.2 8.6h3.6M6.2 11h2',
    '/goal': 'M8 2.6a5.4 5.4 0 1 0 0 10.8 5.4 5.4 0 0 0 0-10.8M8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4',
    '/orchestrate': 'M8 2.2a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4M8 5.6v4.8M3.2 10.4V8h9.6v2.4M3.2 10.4a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3M8 10.4a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3M12.8 10.4a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3',
    '/evaluation': 'M2.8 6h9.6l-2.2-2.2M13.2 10H3.6l2.2 2.2',
    '/program': 'M8 2.6a5.4 5.4 0 1 0 0 10.8 5.4 5.4 0 0 0 0-10.8M8 5.2V8l2 1.4',
    '/review': 'M7 2.8a4.2 4.2 0 1 0 0 8.4 4.2 4.2 0 0 0 0-8.4M10.1 10.1l3.3 3.3M5.2 7.1 6.6 8.5 9 5.8',
    '/summarise': 'M2.5 3.5h11M4.5 7h7M6 10.5h4M7.3 13.5h1.4',
    '/skills': 'M8 2.4 2.2 5.2 8 8l5.8-2.8zM4.4 6.4v3.4c0 1 1.6 2 3.6 2s3.6-1 3.6-2V6.4M13.8 5.2v4',
    tasks: 'M2.4 3.2h11.2v9.6H2.4zM4.6 6.4 6.6 8l-2 1.6M8.2 10.2h3.2',
    copy: 'M5.6 5.6h7.6v7.6H5.6zM3.6 10.4H2.8V2.8h7.6v.8',
    now: 'M3 8h9M8.6 4.4 12.2 8l-3.6 3.6',
  };
  var CROSS = 'M4.4 4.4l7.2 7.2M11.6 4.4l-7.2 7.2';
  var PENCIL = 'M3 12.6h2.2l6-6-2.2-2.2-6 6v2.2zM10 3.6l2.2 2.2';

  var parts = null;
  var picked = null;    // the command of the message being written
  var home = null;      // the chat it was picked in
  var rows = [];        // what the list holds, and the one that Enter takes
  var on = 0;
  var typed = false;    // whether the list was opened by a slash in the text, or by the button
  var tagMark = '';

  (function () {
    var style = document.createElement('style');
    style.textContent = '.draft-row { flex-wrap: wrap; position: relative; }'
      + '.draft-hold { flex: 1 1 170px; }'
      + '.cm-slash { flex: 0 0 auto; align-self: flex-start; display: grid; place-items: center; width: 28px; height: 35px; padding: 0; border: 0;'
      + ' border-radius: var(--r-s); background: none; color: var(--dim); cursor: pointer; }'
      + '.cm-slash:hover, .cm-slash[aria-expanded="true"] { color: var(--text); background: var(--hover); }'
      + '.cm-slash:focus-visible, .cm-x:focus-visible, .cm-tag button:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }'
      + '.cm-slash .svg { width: 15px; height: 15px; stroke: currentColor; }'
      + '.commands { max-height: min(320px, 50vh); padding: 5px; }'
      + '.commands li { flex-direction: row; align-items: center; gap: 11px; padding: 8px 10px; }'
      + '.commands li:hover { background: none; } .commands li.on { background: var(--hover); }'
      + '.commands li .svg { flex: 0 0 auto; width: 16px; height: 16px; stroke: currentColor; color: var(--dim); }'
      + '.commands li.on .svg { color: var(--accent); }'
      + '.commands li.no { cursor: default; } .commands li.no .cmd { color: var(--dim); }'
      + '.commands .cmd { flex: 0 0 auto; color: var(--text); font-size: 13.5px; }'
      + '.commands .cdesc { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12.5px; }'
      + '.commands kbd { flex: 0 0 auto; padding: 2px 6px; border: 1px solid var(--line-strong); border-radius: 4px; color: var(--dim); font-family: inherit; font-size: 11px; line-height: 1.3; }'
      + '.cm-tok { display: inline-flex; align-items: center; gap: 7px; flex: 0 1 auto; max-width: 100%; min-width: 0; height: 29px; margin: 3px 3px; padding: 0 4px 0 9px;'
      + ' align-self: flex-start; border-radius: var(--r-s); background: var(--accent-soft); color: var(--accent); font-size: 13px; font-weight: 600; white-space: nowrap; }'
      + '.cm-tok.wide { flex: 1 1 280px; max-width: 420px; } .cm-tok.wide input { flex: 1 1 60px; }'
      + '.cm-tok > .svg { flex: 0 0 auto; width: 14px; height: 14px; stroke: currentColor; }'
      + '.cm-tok input { flex: 0 1 170px; min-width: 60px; height: 23px; padding: 0 7px; border: 1px solid var(--accent-line); border-radius: 5px; background: var(--surface);'
      + ' color: var(--text); font-family: inherit; font-size: 13px; font-weight: 400; line-height: 1.4; outline: none; }'
      + '.cm-tok input:focus { border-color: var(--accent); }'
      + '.cm-tok input.seed { flex-basis: 84px; font-variant-numeric: tabular-nums; }'
      + '.cm-tok input.players { flex: 0 0 38px; min-width: 38px; } .cm-tok input.context { flex: 0 1 78px; min-width: 62px; font-variant-numeric: tabular-nums; }'
      + '.cm-tok .unit { font-weight: 400; }'
      + '.cm-tok input::placeholder { color: var(--faint); }'
      + '.cm-x { flex: 0 0 auto; display: grid; place-items: center; width: 22px; height: 22px; padding: 0; border: 0; border-radius: 50%; background: none; color: inherit; cursor: pointer; }'
      + '.cm-x:hover { background: var(--hover); } .cm-x:disabled { opacity: .4; cursor: default; }'
      + '.cm-x .svg { width: 12px; height: 12px; stroke: currentColor; }'
      + '.cm-miss { animation: cm-miss 300ms; }'
      + '.cm-tok input.cm-miss { border-color: var(--ink-fail); }'
      + '@keyframes cm-miss { 25% { transform: translateX(-4px); } 75% { transform: translateX(4px); } }'
      // The tags over the box.
      + '.cm-tags { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin: 0 0 6px; }'
      + '.cm-tag, .cm-tags .goalbar { display: flex; flex-direction: row; align-items: center; gap: 7px; min-width: 0; max-width: 100%; min-height: 29px; margin: 0; padding: 2px 4px 2px 10px;'
      + ' border: 1px solid var(--line-strong); border-radius: 15px; background: var(--surface); box-shadow: none; color: var(--dim); font-size: 12.5px; }'
      + '.cm-tag > .svg { flex: 0 0 auto; width: 14px; height: 14px; stroke: currentColor; color: var(--accent); }'
      + '.cm-tag b { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); font-weight: 600; }'
      + '.cm-tag > span { flex: 0 40 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-variant-numeric: tabular-nums; }'
      + '.cm-tag.held { border-color: var(--ink-fail); }'
      + 'button.cm-tag { padding-right: 11px; color: var(--dim); font: inherit; font-size: 12.5px; cursor: pointer; }'
      + 'button.cm-tag:hover { background: var(--hover); }'
      + '.cm-tag.cm-now b { flex: 0 0 auto; }'
      + '.cm-dot { flex: 0 0 auto; width: 6px; height: 6px; border-radius: 50%; background: var(--accent); animation: cm-beat 1.6s ease-in-out infinite; }'
      + '@keyframes cm-beat { 50% { opacity: .25; } }'
      + '@media (prefers-reduced-motion: reduce) { .cm-dot { animation: none; } }'
      + '.cm-tag .word { flex: 0 0 auto; padding: 0 4px; border: 0; background: none; color: var(--accent); font: inherit; cursor: pointer; }'
      + '.cm-tag .word:hover { text-decoration: underline; }'
      + '.cm-tag .qedit-box { width: min(420px, 70vw); margin: 4px 0; }'
      + '.cm-tags .goalbar { flex-wrap: wrap; }'
      + '.cm-tags .goalbar.hidden { display: none; }'
      + '.cm-tags .goalrow { flex: 0 1 auto; flex-wrap: nowrap; gap: 7px; max-width: 100%; }'
      + '.cm-tags .goalmark { width: 14px; height: 14px; border-radius: 0; background: none; }'
      + '.cm-tags .goalmark .svg { width: 14px; height: 14px; stroke-width: 1.8; }'
      + '.cm-tags .goallabel { color: var(--text); font-size: 12.5px; font-weight: 600; letter-spacing: 0; text-transform: none; }'
      + '.cm-tags .goalrequest { order: 0; flex: 0 1 auto; padding: 0; max-width: 420px; color: var(--dim); }'
      + '.cm-tags .goalpaused, .cm-tags .goaltime, .cm-tags .goalactions { order: 0; margin: 0; }'
      + '.cm-tags .goalpaused { padding: 0; border: 0; color: var(--accent); font-size: 12px; font-weight: 600; letter-spacing: 0; text-transform: none; }'
      + '.cm-tags .goaltime { font-size: 12px; }'
      + '.cm-tags .goalactions { gap: 0; }'
      + '.cm-tags .goalrow .goalaction { width: 22px; height: 22px; border: 0; border-radius: 50%; background: none; }'
      + '.cm-tags .goalrow .goalaction:hover { background: var(--hover); }'
      + '.cm-tags .goalrow .goalaction .svg { width: 12px; height: 12px; }'
      + '.cm-tags .goaleditor { flex: 1 0 100%; padding: 2px 0; }'
      // In a theme of greys the accent is too near the ground to be read on it.
      + 'body.silver .cm-tok, body.silver .cm-tag > .svg, body.silver .cm-tags .goalmark, body.silver .cm-tag .word, body.silver .commands li.on .svg { color: var(--text); }'
      + 'body.pixel .cm-tag, body.pixel .cm-tags .goalbar { border-radius: 0; }'
      + '@media (max-width: 600px) { .commands kbd { display: none; } .commands li { gap: 9px; }'
      + ' .cm-tok { order: -1; } .cm-tok.wide { flex: 1 0 calc(100% - 6px); max-width: none; } .cm-tok:not(.wide):not(.duo) { margin-right: calc(100% - 270px); }'
      + ' .cm-tok.duo { flex: 1 0 calc(100% - 6px); gap: 5px; font-size: 12px; } .cm-tok.duo > .svg, .cm-tok.duo .each { display: none; } .cm-tok.duo .cm-x { margin-left: auto; }'
      + ' .cm-tags .goaltime { display: none; } }'
      + '@media (prefers-reduced-motion: reduce) { .cm-miss { animation: none; } }';
    document.head.appendChild(style);
  })();

  function button(cls, path, words, run) {
    var node = make('button', cls);
    node.type = 'button';
    node.title = words;
    node.setAttribute('aria-label', words);
    node.appendChild(mark(path));
    node.addEventListener('click', run);
    return node;
  }

  function setUp() {
    if (parts) { return true; }
    if (!el.draft || !el.commands || !el.cmtags) { return false; }
    parts = { row: el.draft.closest('.draft-row'), hold: el.draft.closest('.draft-hold'), tok: null, field: null };
    parts.slash = button('cm-slash', 'M10.4 3 5.6 13', 'Commands', function () {
      if (listOpen()) { close(); return; }
      el.draft.focus();
      typed = false;
      fill('');
    });
    // A press on it leaves the writing where it is, or the list would go as it came.
    parts.slash.addEventListener('mousedown', function (event) { event.preventDefault(); });
    parts.slash.setAttribute('aria-expanded', 'false');
    parts.row.insertBefore(parts.slash, parts.hold);
    el.commands.setAttribute('role', 'listbox');
    el.commands.setAttribute('aria-label', 'Commands');
    el.commands.addEventListener('mousedown', function (event) {
      event.preventDefault();
      var row = event.target.closest('li[data-cmd]');
      if (row) { on = Number(row.dataset.at); choose(); }
    });
    el.commands.addEventListener('mousemove', function (event) {
      var row = event.target.closest('li[data-cmd]');
      if (row && Number(row.dataset.at) !== on) { on = Number(row.dataset.at); light(); }
    });
    el.commands.setAttribute('id', 'commands');
    return true;
  }

  // ---------------------------------------------------------------- what there is, and what is on

  function all() { return (cur && cur.commands) || []; }
  function named(name) { return all().find(function (one) { return one.name === name; }); }
  function chatNow() { return (cur && !cur.home && cur.chat) || {}; }
  function skills() { return window.autumnSkills ? window.autumnSkills.active() : []; }

  // What is on under the name of a command, in the words of its row, or nothing.
  function running(name) {
    var chat = chatNow();
    if (name === '/plan' && chat.planning) { return 'It is on in this chat'; }
    if (name === '/goal' && chat.goal) { return chat.goal.request || 'It is on in this chat'; }
    if (name === '/orchestrate' && chat.orchestra) { return 'It leads ' + chat.orchestra.words; }
    if (name === '/evaluation' && chat.evaluation) { return 'It is on, with the seed ' + chat.evaluation.seed; }
    return '';
  }

  // What keeps a command from being used now: planning and a goal are never on together, and an orchestration is on with
  // none of the others.
  function barred(name) {
    if (name === '/orchestrate' && !running(name)) {
      return running('/goal') ? 'Stop the goal first' : running('/plan') ? 'Stop the plan first' : running('/evaluation') ? 'Stop the evaluation first' : '';
    }
    if (/^\/(plan|goal|evaluation)$/.test(name) && !running(name) && running('/orchestrate')) { return 'Stop the orchestration first'; }
    if (name === '/plan' && running('/goal')) { return 'Stop the goal first'; }
    if (name === '/goal' && running('/plan')) { return 'Stop the plan first'; }
    if (name === '/evaluation' && running(name) && cur.generating) { return 'Wait for the answer to end, then stop it'; }
    return '';
  }

  function stop(name) {
    if (name === '/goal') { post('/api/goal', { op: 'clear' }); } else { post('/api/command_stop', { name: name }); }
  }

  // ---------------------------------------------------------------- the list

  function listOpen() { return !!parts && !el.commands.classList.contains('hidden'); }

  function close() {
    if (!parts) { return; }
    el.commands.classList.add('hidden');
    el.commands.replaceChildren();
    parts.slash.setAttribute('aria-expanded', 'false');
    el.draft.removeAttribute('aria-activedescendant');
    rows = [];
  }

  // The commands that answer to a word: those whose name begins with it first, then those that are about it.
  function found(word) {
    var low = word.toLowerCase();
    if (!low) { return all().slice(); }
    var first = [], then = [];
    all().forEach(function (one) {
      if (one.name.slice(1).indexOf(low) === 0 || String(one.title || '').toLowerCase().indexOf(low) === 0) { first.push(one); }
      else if (low.length > 1 && (one.title + ' ' + one.short + ' ' + one.find).toLowerCase().indexOf(low) >= 0) { then.push(one); }
    });
    // A skill can be switched on by its own name as well.
    var own = ((cur && cur.skills && cur.skills.list) || []).filter(function (one) {
      return one.name.toLowerCase().indexOf(low) === 0 || low.length > 2 && one.name.toLowerCase().indexOf(low) >= 0;
    }).map(function (one) { return { name: '/skills', kind: 'skill', skill: one.id, title: one.name, short: one.about, words: one.about }; });
    return first.concat(own, then);
  }

  function fill(word) {
    if (!all().length) { close(); return; }
    rows = found(word);
    // The first that can be used now is the one that Enter takes.
    on = Math.max(0, rows.findIndex(function (one) { return !barred(one.name); }));
    el.commands.replaceChildren();
    rows.forEach(function (one, at) {
      var going = running(one.name), no = barred(one.name);
      var row = make('li', no ? 'no' : '');
      row.id = 'cmdRow' + at;
      row.dataset.cmd = one.name;
      row.dataset.at = at;
      row.title = one.words || '';
      row.setAttribute('role', 'option');
      if (no) { row.setAttribute('aria-disabled', 'true'); }
      var name = make('span', 'cmd'), said = make('span', 'cdesc');
      name.textContent = going ? 'Stop ' + (one.name === '/orchestrate' ? 'orchestration' : String(one.title).toLowerCase()) : one.title || one.name;
      said.textContent = no || going || one.short || one.words || '';
      var held = skills();
      if (one.kind === 'skills' && held.length) { said.textContent = 'On: ' + held.map(function (skill) { return skill.name; }).join(', '); }
      if (one.kind === 'skill') {
        name.textContent = (held.some(function (skill) { return skill.id === one.skill; }) ? 'Stop skill: ' : 'Skill: ') + one.title;
      }
      row.append(mark(MARKS[one.name] || 'M10.4 3 5.6 13'), name, said);
      if (!touch && !no) { var key = make('kbd'); key.textContent = 'Enter'; row.appendChild(key); }
      el.commands.appendChild(row);
    });
    if (!rows.length) {
      var none = make('li', 'no');
      var words = make('span', 'cdesc');
      words.textContent = 'No command is about that. Enter sends it as a message.';
      none.appendChild(words);
      el.commands.appendChild(none);
    }
    el.commands.classList.remove('hidden');
    parts.slash.setAttribute('aria-expanded', 'true');
    light();
  }

  function light() {
    el.commands.querySelectorAll('li[data-cmd]').forEach(function (row, at) {
      row.classList.toggle('on', at === on);
      row.setAttribute('aria-selected', String(at === on));
      var key = row.querySelector('kbd');
      if (key) { key.classList.toggle('hidden', at !== on); }
      if (at === on) { el.draft.setAttribute('aria-activedescendant', row.id); row.scrollIntoView({ block: 'nearest' }); }
    });
  }

  // Take the row that is lit: stop what is on, or put the command in the line. A summary needs nothing more, so with its
  // name written out it is begun at once.
  function choose() {
    var one = rows[on];
    if (!one || barred(one.name)) { return; }
    var before = el.draft.value.slice(0, el.draft.selectionStart || 0);
    var whole = typed && before === one.name;
    if (typed) { cutDraft(before.length); }
    close();
    if (running(one.name)) { stop(one.name); grow(); return; }
    if (one.kind === 'skill') { window.autumnSkills.toggle(one.skill); grow(); return; }
    if (one.kind === 'now' && whole) { atOnce(one); return; }
    pick(one);
  }

  function cutDraft(length) {
    el.draft.value = el.draft.value.slice(length);
    el.draft.selectionStart = el.draft.selectionEnd = 0;
  }

  // The text changed: a slash that begins the message opens the list, and a command with a space after it goes into the
  // line, so a command that is written out or pasted is as good as one that is picked.
  function follow() {
    if (!setUp()) { return; }
    var text = el.draft.value;
    var done = /^(\/[a-z]+)\s/i.exec(text);
    var one = !picked && done && named(done[1].toLowerCase());
    if (one && !barred(one.name)) {
      var from = (el.draft.selectionStart || 0) - done[0].length;
      cutDraft(done[0].length);
      close();
      pick(one);
      if (document.activeElement === el.draft) { el.draft.selectionStart = el.draft.selectionEnd = Math.max(0, from); }
      return;
    }
    // The name of a skill in place of a command switches it on, and what follows is the message.
    var skill = !picked && !one && done && window.autumnSkills && window.autumnSkills.named(done[1].slice(1));
    if (skill) {
      cutDraft(done[0].length);
      close();
      if (!skills().some(function (held) { return held.id === skill.id; })) { window.autumnSkills.toggle(skill.id); }
      return;
    }
    var before = text.slice(0, el.draft.selectionStart || 0);
    var hit = !picked && /^\/([^\s/]*)$/.exec(one ? done[1] : before);
    if (!hit) { close(); return; }
    typed = true;
    fill(hit[1]);
  }

  // ---------------------------------------------------------------- the command in the line

  function drop() {
    if (parts && parts.tok) { parts.tok.remove(); }
    if (parts) { parts.tok = null; parts.field = null; parts.context = null; }
    picked = null;
    sendLook();
  }

  function pick(one) {
    drop();
    if (one.kind === 'skills') { if (window.autumnSkills) { window.autumnSkills.open(); } grow(); return; }
    picked = one;
    home = chatIdOf(cur);
    var tok = parts.tok = make('span', 'cm-tok' + (one.kind === 'match' ? ' wide' : one.kind === 'players' ? ' duo' : ''));
    var name = make('span');
    name.textContent = one.kind === 'match' ? 'Send when an answer has' : one.kind === 'seed' ? one.title + ', seed' : one.title;
    tok.append(mark(MARKS[one.name] || 'M10.4 3 5.6 13'), name);
    if (one.kind === 'players') { players(tok); }
    if (one.kind === 'match' || one.kind === 'seed') {
      var field = parts.field = make('input', one.kind);
      field.type = 'text';
      field.spellcheck = false;
      field.autocomplete = 'off';
      if (one.kind === 'seed') {
        field.inputMode = 'numeric';
        var now = chatNow().evaluation;
        field.value = String(now ? now.seed : 0);
        field.setAttribute('aria-label', 'Seed');
        // A number that was written before the command was picked is the seed.
        var given = /^(\d+)(\s+|$)/.exec(el.draft.value);
        if (given) { field.value = given[1]; el.draft.value = el.draft.value.slice(given[0].length); }
      } else {
        field.placeholder = 'these words';
        field.setAttribute('aria-label', 'The words an answer must have');
      }
      field.addEventListener('keydown', function (event) {
        var seed = one.kind === 'seed';
        if (event.key === 'Enter') {
          event.preventDefault();
          // A seed is all an evaluation needs. A message that waits needs the message as well.
          if (seed) { send(); } else { el.draft.focus(); }
        } else if (event.key === 'Tab' && !event.shiftKey || seed && event.key === ' ') {
          event.preventDefault();
          el.draft.focus();
        } else if (event.key === 'Backspace' && !field.value || event.key === 'Escape') {
          event.preventDefault();
          event.stopPropagation();
          drop();
          el.draft.focus();
        }
      });
      field.addEventListener('input', function () { field.classList.remove('cm-miss'); });
      tok.appendChild(field);
    }
    tok.appendChild(button('cm-x', CROSS, 'Take the command away', function () { drop(); el.draft.focus(); }));
    parts.row.insertBefore(tok, parts.hold);
    grow();
    if (parts.field) { parts.field.focus(); parts.field.select(); } else { el.draft.focus(); }
  }

  // How many players an orchestration has, and how large the context of each is. The two are filled in with what is usual,
  // or with the numbers that were written before the command was picked, and a space goes on from one to the next, so
  // the command can be written out from its first letter to its last.
  function players(tok) {
    var given = /^(\d+)(?:\s+(\d[\d,._]*k?))?(\s+|$)/i.exec(el.draft.value);
    if (given) { el.draft.value = el.draft.value.slice(given[0].length); }
    [['field', 'players', 'How many players', given ? given[1] : '3', 'players,'],
      ['context', 'context', 'Tokens of context for each player', given && given[2] || '32768', 'tokens']].forEach(function (one) {
      var field = parts[one[0]] = make('input', one[1]);
      field.type = 'text';
      field.inputMode = one[0] === 'field' ? 'numeric' : 'text';
      field.spellcheck = false;
      field.autocomplete = 'off';
      field.value = one[3];
      field.setAttribute('aria-label', one[2]);
      field.addEventListener('focus', function () { field.select(); });
      field.addEventListener('input', function () { field.classList.remove('cm-miss'); });
      field.addEventListener('keydown', function (event) {
        var first = field === parts.field;
        if (event.key === 'Enter' || event.key === ' ' || event.key === 'Tab' && !event.shiftKey) {
          event.preventDefault();
          (first ? parts.context : el.draft).focus();
        } else if (event.key === 'Backspace' && !field.value && !first) {
          event.preventDefault();
          parts.field.focus();
        } else if (event.key === 'Backspace' && !field.value || event.key === 'Escape') {
          event.preventDefault();
          event.stopPropagation();
          drop();
          el.draft.focus();
        }
      });
      var unit = make('span', 'unit');
      unit.textContent = one[4];
      if (one[0] === 'context') { var each = make('span', 'each'); each.textContent = ' each'; unit.appendChild(each); }
      tok.append(field, unit);
    });
  }

  function miss(node) {
    node.classList.remove('cm-miss');
    void node.offsetWidth;
    node.classList.add('cm-miss');
    node.focus();
    return null;
  }

  // A command that takes no words: what else is in the box stays there for the next message.
  function atOnce(one) {
    drop();
    grow();
    if (one.name === '/review') { post('/api/second_opinion', {}); return; }
    post(cur && cur.generating ? '/api/queue_add' : '/api/send', messageBody('/summarise', []));
  }

  // The message waits in the list of the chat for an answer with the words, and goes ahead of those that only wait.
  function wait(words) {
    var body = messageBody(words, heldFiles.slice());
    body.match = parts.field.value.trim();
    post('/api/queue_plan', body);
    el.draft.value = '';
    heldFiles = [];
    drawParts();
    drop();
    grow();
  }

  // The message is sent. This gives back what stands before its words, with nothing for an ordinary message, and null
  // when there is nothing for the page to send: the command was carried out here, or something is missing from it.
  function sending() {
    if (!setUp()) { return ''; }
    close();
    var text = el.draft.value.trim();
    if (!picked) {
      var one = /^\/[a-z]+$/i.test(text) && named(text.toLowerCase());
      if (!one || running(one.name)) { return ''; }
      if (barred(one.name)) { typed = true; fill(one.name.slice(1)); return null; }
      if (one.kind === 'now') { el.draft.value = ''; atOnce(one); return null; }
      if (one.kind === 'text' && one.name !== '/goal') { return ''; }
      el.draft.value = '';
      pick(one);
      return null;
    }
    if (barred(picked.name)) { fill(picked.name.slice(1)); return miss(parts.tok); }
    if (picked.kind === 'now') { atOnce(picked); return null; }
    if (picked.kind === 'match') {
      if (!parts.field.value.trim()) { return miss(parts.field); }
      if (!text && !heldFiles.length) { return miss(el.draft); }
      wait(text);
      return null;
    }
    var word = picked.name;
    if (picked.kind === 'seed') {
      var seed = parts.field.value.trim() || '0';
      if (!/^(\d{1,10}|off)$/i.test(seed) || Number(seed) > 4294967295) { return miss(parts.field); }
      word += ' ' + seed;
    }
    if (picked.kind === 'players') {
      var many = parts.field.value.trim(), size = parts.context.value.trim();
      if (!/^\d{1,2}$/.test(many) || !Number(many)) { return miss(parts.field); }
      if (!/^\d[\d,._]*k?$/i.test(size)) { return miss(parts.context); }
      if (!text && !heldFiles.length) { return miss(el.draft); }
      word += ' ' + many + ' ' + size;
    }
    // A goal is nothing without its words, but one that is on goes on with none.
    if (word === '/goal' && !text && !running(word)) { return miss(el.draft); }
    drop();
    return word;
  }

  // The keys of the message, before the page has them. True when the key was for the commands.
  function keys(event) {
    if (event.key === 'Backspace' && picked && !el.draft.selectionStart && !el.draft.selectionEnd) {
      event.preventDefault();
      drop();
      return true;
    }
    if (!listOpen()) { return false; }
    if (event.key === 'Escape') { event.preventDefault(); close(); return true; }
    if (!rows.length) { return false; }
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      on = (on + (event.key === 'ArrowDown' ? 1 : rows.length - 1)) % rows.length;
      light();
      return true;
    }
    if (event.key === 'Tab' || event.key === 'Enter' && !event.shiftKey) { event.preventDefault(); choose(); return true; }
    return false;
  }

  // ---------------------------------------------------------------- the tags over the box

  function tag(path, name, said, tip, as) {
    var node = make(as || 'div', 'cm-tag');
    var head = make('b');
    head.textContent = name;
    node.append(mark(path), head);
    if (said) { var words = make('span'); words.textContent = said; node.appendChild(words); }
    node.title = tip || '';
    return node;
  }

  function tags() {
    if (!setUp()) { return; }
    var chat = chatNow();
    var waiting = cur && !cur.home ? queuePlanned : [];
    var now = cur && !cur.home && cur.queue ? cur.queue.now || [] : [];
    var tasks = cur && !cur.home ? cur.tasks || [] : [];
    // The first screen has one as well: the copy is made with the first message.
    var copy = (cur && cur.chat && cur.chat.safe_copy) || {};
    var making = copy.on && typeof copy.making === 'number' ? Math.round(copy.making * 100) : -1;
    var made = JSON.stringify([chat.id, chat.planning, chat.planned, chat.evaluation, chat.orchestra, !!(cur && cur.players), !!(cur && cur.generating), queueHeld,
      waiting.map(function (one) { return [one.id, one.text, one.waits, one.files.length]; }),
      now.map(function (one) { return [one.id, one.text]; }), skills().map(function (one) { return [one.id, one.name]; }), copy.on, making, copy.files, tasks.map(function (one) { return one.id; })]);
    // A message that is being written again keeps its tag until it is done.
    if (made !== tagMark && !el.cmtags.querySelector('.qedit-box')) {
      tagMark = made;
      el.cmtags.querySelectorAll('.cm-tag').forEach(function (node) { node.remove(); });
      if (chat.planning || chat.planned) {
        var plan = tag(MARKS['/plan'], chat.planning ? 'Planning' : 'Planned work', '',
          chat.planning ? 'The model makes a plan with you, and does none of the work yet' : 'The work of this chat follows a plan');
        var read = make('button', 'word');
        read.type = 'button';
        read.textContent = 'Read the plan';
        read.addEventListener('click', openPlan);
        plan.appendChild(read);
        if (chat.planning) { plan.appendChild(button('cm-x', CROSS, 'Stop planning. What is written of the plan is kept.', function () { stop('/plan'); })); }
        el.cmtags.appendChild(plan);
      }
      if (chat.orchestra) {
        var lead = tag(MARKS['/orchestrate'], 'Orchestrating', chat.orchestra.words, 'This chat leads several chats that work at the same time');
        if (cur.players && window.autumnPlayers) {
          var watch = make('button', 'word');
          watch.type = 'button';
          watch.textContent = 'Show players';
          watch.addEventListener('click', function () { window.autumnPlayers.show(); });
          lead.appendChild(watch);
        }
        lead.appendChild(button('cm-x', CROSS, 'Stop the players and make this an ordinary chat again', function () { stop('/orchestrate'); }));
        el.cmtags.appendChild(lead);
      }
      if (chat.evaluation) {
        var test = tag(MARKS['/evaluation'], 'Evaluation', 'seed ' + chat.evaluation.seed, chat.evaluation.words);
        var end = button('cm-x', CROSS, cur.generating ? 'Wait for the answer to end, then stop it' : 'Make this an ordinary chat again', function () { stop('/evaluation'); });
        end.disabled = !!cur.generating;
        test.appendChild(end);
        el.cmtags.appendChild(test);
      }
      skills().forEach(function (one) {
        var skill = tag(MARKS['/skills'], one.name, '', 'This skill is on in this chat. ' + one.about);
        skill.appendChild(button('cm-x', CROSS, 'Switch off the skill ' + one.name, function () { window.autumnSkills.toggle(one.id); }));
        el.cmtags.appendChild(skill);
      });
      if (copy.on && window.autumnSafeCopy) {
        var safe = tag(MARKS.copy, 'Safe copy', making >= 0 ? 'being made, ' + making + '%' : copy.files ? (copy.files === 1 ? '1 file changed' : copy.files + ' files changed') : '',
          'The model works in a copy of the project. Nothing is in the real one until you take it over.');
        if (making < 0 && !cur.home) {
          var see = make('button', 'word');
          see.type = 'button';
          see.textContent = 'Show';
          see.addEventListener('click', function () { window.autumnSafeCopy.open(); });
          safe.appendChild(see);
        }
        safe.appendChild(button('cm-x', CROSS, 'Work in the project itself again', function () { window.autumnSafeCopy.toggle(); }));
        el.cmtags.appendChild(safe);
      }
      if (tasks.length) {
        var many = tag(MARKS.tasks, tasks.length === 1 ? '1 background task' : tasks.length + ' background tasks',
          tasks.length === 1 ? tasks[0].command.trim().split('\n')[0] : '', 'Commands that go on while the model works or waits. Click to see them.', 'button');
        many.type = 'button';
        many.insertBefore(make('i', 'cm-dot'), many.firstChild);
        many.addEventListener('click', function () { if (window.autumnTasks) { window.autumnTasks.open(); } });
        el.cmtags.appendChild(many);
      }
      now.forEach(function (one) {
        var node = tag(MARKS.now, 'Goes in next', one.text.trim().split('\n')[0] || (one.files || []).join(', '),
          'The model reads this message as soon as it is done with the step it is at');
        node.classList.add('cm-now');
        node.appendChild(button('cm-x', CROSS, 'Do not send this message', function () { post('/api/queue_remove', { id: one.id }); }));
        el.cmtags.appendChild(node);
      });
      waiting.forEach(function (one) {
        var node = tag(MARKS['/program'], 'Waits for \u201c' + one.waits + '\u201d', queueWords(one) + (one.text && one.files.length ? ', ' + (one.files.length === 1 ? '1 file' : one.files.length + ' files') : ''),
          queueHeld ? 'It could not be sent. The reason is on the status line.' : 'Sent when an answer has these words: ' + one.waits);
        node.classList.toggle('held', queueHeld);
        node.append(button('cm-x', PENCIL, 'Write this message again', function () { editQueueRow(node, one); }),
          button('cm-x', CROSS, 'Do not send this message', function () { post('/api/queue_remove', { id: one.id }); }));
        el.cmtags.appendChild(node);
      });
    }
    el.cmtags.classList.toggle('hidden', !el.cmtags.querySelector('.cm-tag, .goalbar:not(.hidden)'));
    queueRoom();
  }

  function draw(s) {
    if (!setUp()) { return; }
    // A command belongs to the chat it was picked in.
    if (picked && home !== chatIdOf(s)) { drop(); }
    if (window.autumnSkills) { window.autumnSkills.chat(); }
    tags();
  }

  window.autumnCommands = {
    draw: draw, tags: tags, follow: follow, keys: keys, close: close, sending: sending,
    // The command in the line, for the page to say what the box is for.
    picked: function () { return picked; },
    // What a message being written again leaves its tag with when nothing was changed.
    again: function () { tagMark = ''; tags(); },
  };
})();
