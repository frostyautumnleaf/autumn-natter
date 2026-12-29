// The search over every chat of every repository, and the chats that are never saved.
//
// The search box stands at the head of the side bar. While there are words in it, the found chats stand in the place of
// the list: each with its repository and the lines the words are in. A press on a line opens the chat at that message
// and marks the words there. Both pages load it. It calls the page's own `el`, `post`, `make`, `mark`, `gotoPlace`,
// `sideChosen`, `sideAskYes` and the state the page last drew, `cur`.
(function () {
  'use strict';

  var WAIT = 160;         // how long the user has to pause before the search begins
  var MARKED = 12000;     // how long the words stay marked in the chat
  var bar = document.getElementById('side');
  var box = document.getElementById('sideFind');
  var found = document.getElementById('sideFound');
  if (!bar || !box || !found) { return; }
  var timer = 0;
  var turn = 0;           // the number of the newest search, so a late answer of an older one is dropped
  var going = null;       // the message that is to be shown once its chat is open
  var unmark = 0;
  var waits = 0;

  var CSS = `
  .side-find { position: relative; display: flex; align-items: center; margin: 1px 0 4px; }
  .side-find svg { position: absolute; left: 8px; width: 14px; height: 14px; fill: none; stroke: var(--dim); stroke-width: 1.9;
    stroke-linecap: round; pointer-events: none; }
  .side-find input { width: 100%; min-width: 0; padding: 6px 26px 6px 29px; font: inherit; font-size: 13px; color: var(--text);
    background: var(--field, var(--surface)); border: 1px solid var(--line); border-radius: var(--r-s); outline: none; }
  .side-find input::placeholder { color: var(--dim); }
  .side-find input:focus { border-color: var(--accent-line, var(--accent)); }
  .side-find input::-webkit-search-cancel-button { display: none; }
  .side-find button { position: absolute; right: 4px; width: 20px; height: 20px; padding: 0; border: 0; border-radius: var(--r-s);
    background: none; color: var(--dim); font: inherit; font-size: 14px; line-height: 1; cursor: pointer; display: none; }
  .side-find.some button { display: block; }
  .side-find button:hover { color: var(--ink); background: var(--side-hover, var(--hover)); }
  .side-found { display: none; flex: 1 1 auto; overflow-y: auto; overflow-x: hidden; padding: 4px 6px 14px; }
  .side.finding .side-found { display: block; }
  .side.finding .side-body { display: none; }
  .sf-note { padding: 6px 9px; font-size: 11.5px; line-height: 1.45; color: var(--faint); }
  .sf-chat { margin: 0 0 6px; }
  .side-found button { display: block; width: 100%; padding: 5px 9px; border: 0; border-radius: var(--r-s); background: none;
    font: inherit; text-align: left; color: var(--text-2); cursor: pointer; }
  .side-found button:hover, .side-found button:focus-visible { background: var(--side-hover, var(--hover)); color: var(--ink); }
  .side-found .sf-title { display: flex; align-items: baseline; gap: 8px; color: var(--text); font-size: 13px; font-weight: 600; }
  .sf-title span:first-child { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sf-title .sf-when { flex: 0 0 auto; font-size: 10.5px; font-weight: 400; color: var(--faint); }
  .sf-place { display: block; margin-top: 1px; font-size: 11px; font-weight: 400; color: var(--faint); }
  .side-found .sf-line { padding: 3px 9px 3px 12px; font-size: 12px; line-height: 1.4; }
  .sf-line > span { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
  .sf-who { margin-right: 6px; font-size: 10.5px; color: var(--dim); }
  .side-found mark { padding: 0 1px; border-radius: 2px; background: var(--accent-soft); color: var(--strong, var(--ink)); font-weight: 600; }
  ::highlight(chat-search) { background: var(--accent); color: var(--on-accent); }
  .srow.temp { border-style: dashed; border-color: var(--line-strong); }
  .srow.temp .sshut { flex: 0 0 auto; width: 20px; height: 18px; padding: 0; border: 0; border-radius: var(--r-s); background: none;
    color: var(--dim); font: inherit; font-size: 14px; line-height: 1; cursor: pointer; }
  .srow.temp .sshut:hover { color: var(--ink); background: var(--hover); }
  .badge.tempchat { border-style: dashed; }
  `;
  document.head.appendChild(document.createElement('style')).textContent = CSS;

  // ---------------------------------------------------------------- the box

  var glass = 'M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 1 0 0-13zM15.4 15.4 20 20';
  box.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="' + glass + '"/></svg>'
    + '<input type="search" placeholder="Search all chats" aria-label="Search all chats" spellcheck="false" autocomplete="off"'
    + ' title="Search every chat of every repository (Ctrl+Shift+F). Put a phrase in quotation marks.">'
    + '<button type="button" title="Clear the search" aria-label="Clear the search">×</button>';
  var field = box.querySelector('input');
  box.querySelector('button').addEventListener('click', function () { clear(); field.focus(); });
  field.addEventListener('input', function () {
    window.clearTimeout(timer);
    var words = field.value.trim();
    box.classList.toggle('some', field.value !== '');
    if (!words) { clear(); return; }
    timer = window.setTimeout(function () { ask(words); }, WAIT);
  });
  field.addEventListener('keydown', function (event) {
    if (event.key === 'Escape') { event.stopPropagation(); if (field.value) { clear(); } else { field.blur(); } }
    if (event.key === 'ArrowDown') { event.preventDefault(); step(null, 1); }
    if (event.key === 'Enter') {
      event.preventDefault();
      var first = found.querySelector('button');
      if (first) { first.click(); }
    }
  });
  found.addEventListener('keydown', function (event) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') { event.preventDefault(); step(event.target.closest('button'), event.key === 'ArrowDown' ? 1 : -1); }
    if (event.key === 'Escape') { event.stopPropagation(); field.focus(); }
  });
  window.addEventListener('keydown', function (event) {
    if ((event.ctrlKey || event.metaKey) && event.shiftKey && !event.altKey && event.key.toLowerCase() === 'f') {
      event.preventDefault();
      if (typeof sideShown === 'function' && !sideShown()) { sideShow(true); }
      field.focus();
      field.select();
    }
  });

  function step(from, way) {
    var all = Array.from(found.querySelectorAll('button'));
    var at = from ? all.indexOf(from) + way : 0;
    if (at < 0) { field.focus(); return; }
    if (all[at]) { all[at].focus(); }
  }

  function clear() {
    window.clearTimeout(timer);
    turn += 1;
    field.value = '';
    box.classList.remove('some');
    bar.classList.remove('finding');
    found.innerHTML = '';
  }

  function ask(words) {
    var mine = ++turn;
    post('/api/search_chats', { words: words }, function (made) {
      if (mine !== turn) { return; }
      draw(made || {});
    });
  }

  // ---------------------------------------------------------------- what was found

  // A line in pieces, of which every second one is a word that was looked for.
  function pieces(node, list) {
    (list || []).forEach(function (text, place) {
      if (!text) { return; }
      if (place % 2) { node.appendChild(make('mark')).textContent = text; } else { node.appendChild(document.createTextNode(text)); }
    });
    return node;
  }

  function note(text) {
    var one = make('div', 'sf-note');
    one.textContent = text;
    found.appendChild(one);
  }

  function button(cls, act) {
    var one = make('button', cls);
    one.type = 'button';
    one.addEventListener('click', act);
    return one;
  }

  function draw(made) {
    bar.classList.add('finding');
    found.innerHTML = '';
    found.scrollTop = 0;
    var chats = made.chats || [];
    var repos = made.repositories || [];
    if (!chats.length && !repos.length) {
      note(made.chats ? 'No chat holds these words.' : 'The chats cannot be searched right now.');
      return;
    }
    repos.forEach(function (repo) {
      var head = button('sf-title', function () { showRepo(repo.id); });
      pieces(head.appendChild(make('span')), repo.name);
      head.appendChild(make('span', 'sf-when')).textContent = 'Repository';
      found.appendChild(head);
    });
    chats.forEach(function (chat) {
      var card = make('div', 'sf-chat');
      var first = (chat.places || [])[0];
      var head = button('', function () { open(chat, first || null, made.words); });
      var title = head.appendChild(make('span', 'sf-title'));
      pieces(title.appendChild(make('span')), chat.title);
      title.appendChild(make('span', 'sf-when')).textContent = chat.when || '';
      var rest = chat.count - (chat.places || []).length;
      var place = [chat.place || 'Loose chat', rest > 0 ? 'in ' + chat.count + ' messages' : ''].filter(Boolean).join(' · ');
      head.appendChild(make('span', 'sf-place')).textContent = place;
      card.appendChild(head);
      (chat.places || []).forEach(function (one) {
        var row = button('sf-line', function () { open(chat, one, made.words); });
        var line = row.appendChild(make('span'));
        line.appendChild(make('span', 'sf-who')).textContent = one.who;
        pieces(line, one.line);
        card.appendChild(row);
      });
      found.appendChild(card);
    });
    if (made.more > 0) { note(made.more + ' more chats hold these words. Add a word to narrow the search.'); }
  }

  // Show a repository in the list: opened, and in view.
  function showRepo(id) {
    clear();
    side.fold[id] = false;
    side.arch = false;
    sideSave();
    drawSide(cur);
    var group = Array.from(document.querySelectorAll('#sideBody .sgroup')).filter(function (one) { return one.dataset.repo === id; })[0];
    if (group) { group.scrollIntoView({ block: 'nearest' }); }
  }

  function open(chat, place, words) {
    sideChosen();
    window.dispatchEvent(new Event('autumn-show-chat'));
    going = { chat: chat.id, place: place, words: words || [], until: Date.now() + 8000 };
    if (!cur || !cur.chat || cur.chat.id !== chat.id) { post('/api/open_chat', { id: chat.id }); }
    arrive();
  }

  // Go to the message once the chat it is in is the one that is drawn.
  function arrive() {
    if (!going) { return; }
    if (Date.now() > going.until) { going = null; return; }
    window.clearTimeout(waits);
    waits = window.setTimeout(arrive, 80);
    if (!cur || !cur.chat || cur.chat.id !== going.chat) { return; }
    if (!going.place) { going = null; return; }
    var at = function (id) { return el.col.querySelector('[data-mid="' + CSS_escape(id) + '"]'); };
    var node = at(going.place.id) || at(going.place.turn);
    if (!node) { return; }
    var words = going.words;
    going = null;
    // The page brings a chat that was just opened to its end first.
    window.setTimeout(function () {
      if (!node.isConnected) { return; }
      var first = light(node, words);
      var shown = first && first.getBoundingClientRect().height;
      if (shown) { bring(first); } else { gotoPlace(node); }
    }, 60);
  }
  function CSS_escape(text) { return window.CSS && window.CSS.escape ? window.CSS.escape(text) : String(text).replace(/"/g, ''); }

  // Mark the words in the message and its answer for a while, without a change to what is drawn.
  function light(node, words) {
    var can = window.Highlight && window.CSS && window.CSS.highlights;
    var marks = can ? new window.Highlight() : null;
    var low = words.map(function (one) { return one.toLowerCase(); });
    var walk = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    var first = null;
    for (var text = walk.nextNode(); text; text = walk.nextNode()) {
      var said = text.data.toLowerCase();
      // Letters that change their number with the case would put the marks in the wrong place.
      if (said.length !== text.data.length) { continue; }
      low.forEach(function (word) {
        for (var from = said.indexOf(word); word && from >= 0; from = said.indexOf(word, from + word.length)) {
          var range = document.createRange();
          range.setStart(text, from);
          range.setEnd(text, from + word.length);
          if (marks) { marks.add(range); }
          first = first || range;
        }
      });
    }
    if (!can) { return first; }
    window.CSS.highlights.set('chat-search', marks);
    window.clearTimeout(unmark);
    unmark = window.setTimeout(function () { window.CSS.highlights.delete('chat-search'); }, MARKED);
    return first;
  }

  // Put the first of the words into the upper third of the chat. What is above it may still change its height while the
  // chat is being drawn, so the place is looked at again a few times.
  function bring(range) {
    stick = false;
    [0, 80, 240, 500].forEach(function (after) {
      window.setTimeout(function () {
        var place = range.getBoundingClientRect();
        var view = el.thread.getBoundingClientRect();
        if (place.height && (place.bottom > view.bottom - 60 || place.top < view.top + 20)) {
          el.thread.scrollTop += place.top - view.top - view.height / 3;
        }
      }, after);
    });
  }

  // ---------------------------------------------------------------- chats that are never saved

  function shut(id) {
    var close = function () { post('/api/temporary_chat', { do: 'close', id: id || '' }); };
    if (!id) { close(); return; }
    post('/api/temporary_chat', { do: 'files', id: id }, function (made) {
      var files = (made && made.files) || 0;
      if (!files) { close(); return; }
      sideAskYes('Close the temporary chat?', 'Its folder holds ' + files + (files === 1 ? ' file, which goes' : ' files, which go')
        + ' with it. Copy what you want to keep first.', 'Close it', close);
    });
  }

  // The badge in the row under the composer says that this chat is a temporary one, and closes it.
  var badge = null;
  function drawBadge(s) {
    var on = !!(s && s.chat && s.chat.temporary);
    if (!on) { if (badge) { badge.remove(); badge = null; } return; }
    if (!badge) {
      badge = make('button', 'badge on tempchat');
      badge.type = 'button';
      badge.appendChild(mark('M8 2.2a5.8 5.8 0 1 0 0 11.6 5.8 5.8 0 1 0 0-11.6zM8 5v3.2l2 1.6'));
      badge.appendChild(make('span')).textContent = 'Temporary chat';
      badge.appendChild(mark('M5 5l6 6M11 5l-6 6'));
      badge.addEventListener('click', function () { shut(cur && cur.chat && cur.chat.id); });
      var row = document.getElementById('bleft');
      if (row) { row.insertBefore(badge, row.firstChild); }
    }
    badge.title = 'This chat is never saved, and gone when you close it or the program. Click to close it.';
  }

  // The row of one in the side bar.
  function row(chat) {
    var one = make('div', 'srow temp' + (cur && cur.chat && cur.chat.id === chat.id ? ' on' : ''));
    one.dataset.id = chat.id;
    one.title = 'This chat is never saved, and gone when you close it or the program.';
    one.appendChild(make('span', 'dot'));
    one.appendChild(make('span', 'stitle')).textContent = chat.title || 'A temporary chat';
    var close = make('button', 'sshut');
    close.type = 'button';
    close.textContent = '×';
    close.title = 'Close this chat for good';
    close.setAttribute('aria-label', close.title);
    close.addEventListener('click', function (event) { event.stopPropagation(); shut(chat.id); });
    one.appendChild(close);
    one.addEventListener('click', function () { sideChosen(); post('/api/open_chat', { id: chat.id }); });
    return one;
  }

  var begin = document.getElementById('sideTemp');
  if (begin) { begin.addEventListener('click', function () { sideChosen(); post('/api/temporary_chat', {}); }); }

  window.addEventListener('autumn-agentic-state', function (event) { drawBadge(event.detail); });
  window.autumnChatSearch = { row: row, clear: clear };
})();
