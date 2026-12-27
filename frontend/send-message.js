// A message on its way from the chat composer into the chat.
//
// The words leave the box to the right, and the message opens from the right at its place. Nothing
// waits for the program: a stand-in takes the place of the message at once, and gives it to the
// message when that is there. Both look the same and move by the same clock, so nobody sees the
// change. A message the program took stays in the chat however long it has to wait for the model,
// and one that it refuses goes back into the box.
//
// Every movement ends by itself and leaves nothing set, so a page that is given no frames, or a
// draw in the middle of it, cannot leave a message out of sight.
//
// Both pages load this script. It calls the page's own `el`, `cur`, `make`, `stick`, `reduce`,
// `chatting`, `heldFiles`, `attPics` or `attUrls`, `chatIdOf`, `drawHome`, `drawThread`, `drawParts` and `grow`.
(function () {
  'use strict';

  var LEAVE = 150;                    // how long the words take to leave the box
  var OPEN = 260, OPEN_AT = 80;       // how long the message takes to open, and when it begins
  var MOVE = 280, MOVE_AT = 30;       // the same for the chat, and for the box of the first message
  var ALL = OPEN_AT + OPEN;
  var OUT = 'cubic-bezier(.2,.75,.2,1)', INOUT = 'cubic-bezier(.45,.02,.15,1)', IN = 'cubic-bezier(.5,0,.9,.5)';

  var style = document.createElement('style');
  style.textContent = `
    .sent-words, .sent-parts, .sent-box { position: absolute; pointer-events: none; }
    .sent-words { z-index: 2; overflow: hidden; }
    .sent-words > div { white-space: pre-wrap; overflow-wrap: break-word; box-sizing: border-box; }
    /* While it is still as tall as its words were, the box stands over the end of the chat. */
    .box.sent { isolation: isolate; z-index: 2; }
    .sent-parts { z-index: 2; box-sizing: border-box; }
    .sent-box { z-index: -1; box-sizing: border-box; }
    #draft::placeholder { transition: opacity 160ms; }
    #draft.sent::placeholder { opacity: 0; transition: none; }
    .turn.sent-now img.pic { animation: none; }`;
  document.head.appendChild(style);

  // The messages that were sent and are not in the chat yet, and those that have just come and
  // are still opening: { key, chat, home, text, words, files, seen, at, moves, mid, taken }.
  var sent = [];
  var count = 0;
  var moving = false;     // the box of the first message is on its way down by this script

  // The pictures the page has, by the file they belong to. Each page has its own name for them.
  function pictures() { return typeof attPics === 'undefined' ? attUrls : attPics; }

  function opening() { return sent.some(function (one) { return one.moves && performance.now() - one.at < ALL; }); }

  // ---- what is seen before the box is emptied

  // `bare` leaves the box out of it, for words that were not written in it.
  function look(bare) {
    var box = el.box.getBoundingClientRect(), draft = el.draft.getBoundingClientRect();
    var rows = new Map(), view = el.thread.getBoundingClientRect();
    // A chat that was not at its end goes there at once: rows that slide such a long way would make it taller.
    if (view.height && el.thread.scrollHeight - el.thread.scrollTop - el.thread.clientHeight < 4) {
      Array.from(el.col.children).forEach(function (row) {
        var at = row.getBoundingClientRect();
        if (at.height && at.bottom > view.top && at.top < view.bottom) { rows.set(row, at.top); }
      });
    }
    var parts = null;
    if (!bare && !el.parts.classList.contains('hidden')) {
      // The blocks themselves are kept, for the image of a copy is not there in the first frame.
      parts = { row: el.parts.cloneNode(false), blocks: Array.from(el.parts.children), at: el.parts.getBoundingClientRect(), pad: getComputedStyle(el.parts).padding };
    }
    return { box: box, draft: draft, text: bare ? '' : el.draft.value, look: bare ? null : window.autumnDraft.look(), up: el.draft.scrollTop, wide: el.draft.clientWidth,
      parts: parts, rows: rows };
  }

  // ---- the sending

  // The message is put into the chat, and the words leave the box. `was` is what `look` saw, and
  // nothing for words that were not in the box.
  function go(text, words, files, was) {
    var seen = {};
    ((cur && cur.messages) || []).forEach(function (m) { seen[m.id] = true; });
    var one = { key: 'live-sent-' + (++count), chat: chatIdOf(cur), home: !!(cur && cur.home), text: text, words: words,
      files: files, seen: seen, at: performance.now(), mid: '', taken: false,
      moves: chatting.send_anim !== false && !reduce && !document.hidden };
    files.forEach(function (file, n) { if (file.url) { pictures()[one.key + ':' + n] = file.url; } });
    sent.push(one);
    // Whatever goes wrong with the looks, the message is sent.
    try {
      moving = true;
      if (one.home) { drawHome(cur); }
      hold(one);
      drawThread(cur);
      drawHeading(one.moves);
      if (one.moves && was) {
        if (was.text || was.parts) { leaveBox(was); }
        followChat(was, one);
      }
    } catch (fault) { if (window.console) { console.error(fault); } } finally { moving = false; }
    setTimeout(tidy, ALL + 60);
    return function (answer) { answered(one, answer); };
  }

  function answered(one, answer) {
    if (answer && answer.ok !== false && answer.sent !== false) { one.taken = true; return; }
    giveBack(one);
  }

  // The message did not go out. It leaves the chat, and its words and files are in the box again.
  function giveBack(one) {
    var at = sent.indexOf(one);
    if (at < 0 || one.mid) { return; }
    sent.splice(at, 1);
    forget(one);
    free(true);
    if (one.home || chatIdOf(cur) === one.chat) {
      el.draft.value = one.text + (el.draft.value ? '\n\n' + el.draft.value : '');
      heldFiles = one.files.concat(heldFiles);
      drawParts();
      grow();
    }
    if (one.home) { drawHome(cur); }
    drawThread(cur);
    drawHeading(false);
  }

  // The second message of a chat brings the row over the chat. It comes with the message, for it
  // moves the chat down.
  function drawHeading(moves) {
    var box = document.getElementById('msghead'), hidden = box && box.classList.contains('hidden');
    if (!box || !window.autumnHeading) { return; }
    window.autumnHeading.draw(cur);
    if (moves && hidden && !box.classList.contains('hidden')) { play(box, [{ opacity: 0 }, { opacity: 1 }], MOVE, 0, OUT); }
  }

  function forget(one) { one.files.forEach(function (file, n) { delete pictures()[one.key + ':' + n]; }); }

  // A message that is in the chat, and has opened, needs nothing more from here.
  function tidy() {
    sent = sent.filter(function (one) {
      if (!one.mid || performance.now() - one.at < ALL) { return true; }
      forget(one);
      return false;
    });
  }

  // ---- the stand-in, and the message that takes its place

  // The messages of the chat, with a stand-in for each that is on its way to it.
  function items(s, list) {
    if (!sent.length || !s) { return list; }
    tidy();
    var chat = chatIdOf(s), out = null;
    sent.forEach(function (one) {
      // The first message opened a chat, which has a name now.
      if (one.home && !one.chat && chat && !s.home
          && (s.messages || []).filter(function (m) { return m.role === 'You'; }).length < 2) { one.chat = chat; }
      if (one.chat !== chat || one.mid) { return; }
      var came = (s.messages || []).filter(function (m) {
        return m.role === 'You' && !one.seen[m.id] && !sent.some(function (other) { return other.mid === m.id; });
      });
      // It is told by its words. A command may have changed them: then it is the new message that no other one is.
      came = came.find(function (m) { return m.body === one.words; }) || (one.taken && came.find(function (m) {
        return !sent.some(function (other) { return other.chat === chat && other.words === m.body; });
      }));
      if (came) {
        one.mid = came.id;
        // The pictures are here already, so the message has them from the start.
        (came.attachments || []).forEach(function (file, n) {
          var held = one.files[n];
          if (held && held.url && held.name === file.name && !pictures()[file.id]) { pictures()[file.id] = held.url; }
        });
        setTimeout(tidy, ALL);
        return;
      }
      out = out || list.slice();
      out.push({ id: one.key, role: 'You', body: one.words, when: '', tool: '', mono: false, failed: false, reasoning: '', reasoning_ms: 0,
        attachments: one.files.map(function (file, n) {
          return { id: one.key + ':' + n, name: file.name, mime: file.mime, image: file.kind === 'image', video: file.kind === 'video' };
        }) });
    });
    return out || list;
  }

  // The chat has made a row. A message that was just sent opens in it, from where it is by now.
  function row(node, m) {
    if (!m || !sent.length) { return; }
    var one = sent.find(function (one) { return one.key === m.id || one.mid === m.id; });
    if (!one) { return; }
    node.classList.add('sent-now');
    // The pictures of the stand-in go into the row that takes its place: new ones would be missing
    // in its first frame.
    var pics = node.querySelectorAll('.pic'), held = one.row && one.row !== node ? one.row.querySelectorAll('.pic') : [];
    if (pics.length === held.length) {
      pics.forEach(function (pic, n) { if (pic.tagName === held[n].tagName && pic.tagName !== 'SPAN') { pic.replaceWith(held[n]); } });
    }
    one.row = node;
    var gone = performance.now() - one.at;
    if (!one.moves || gone >= ALL) { return; }
    // It is opened once it stands in the page, for its size is needed.
    one.node = node;
  }

  function open(one) {
    var node = one.node, bubble = node && node.isConnected && node.querySelector('.bubble');
    if (!bubble || one.opened === node) { return; }
    one.opened = node;
    var gone = performance.now() - one.at, wide = bubble.offsetWidth, round = getComputedStyle(bubble).borderRadius || '0px';
    // Two pixels more than the bubble, for a theme that draws a ring around it.
    play(bubble, [{ clipPath: 'inset(-2px -2px -2px ' + wide + 'px round ' + round + ')' },
      { clipPath: 'inset(-2px -2px -2px -2px round ' + round + ')' }], OPEN, OPEN_AT, OUT, gone);
    Array.from(bubble.children).forEach(function (part) {
      play(part, [{ transform: 'translateX(' + -Math.min(90, wide * 0.3) + 'px)', opacity: 0.2 }, { transform: 'none', opacity: 1 }],
        OPEN, OPEN_AT, OUT, gone);
    });
  }

  function play(node, frames, time, late, how, gone) {
    var made = node.animate(frames, { duration: time, delay: late, easing: how, fill: 'backwards' });
    if (gone) { made.currentTime = gone; }
    return made;
  }

  // ---- the box

  function leaveBox(was) {
    clearBox();
    var box = el.box, now = box.getBoundingClientRect(), edge = getComputedStyle(box);
    var left = now.left + box.clientLeft, foot = parseFloat(edge.borderBottomWidth) || 0;
    // Where something was in the box, told from the corner of the box that does not move.
    function put(node, at) {
      node.style.left = (at.left - was.box.left + now.left - left) + 'px';
      node.style.bottom = (was.box.bottom - at.bottom - foot) + 'px';
      node.style.width = at.width + 'px';
      node.style.height = at.height + 'px';
      node.setAttribute('aria-hidden', 'true');
      box.appendChild(node);
    }
    if (was.text.trim()) {
      var words = make('div', 'sent-words'), inner = make('div'), like = getComputedStyle(el.draft);
      ['fontFamily', 'fontSize', 'fontWeight', 'fontStyle', 'lineHeight', 'letterSpacing', 'color', 'padding', 'textAlign', 'tabSize']
        .forEach(function (name) { inner.style[name] = like[name]; });
      inner.style.width = was.wide + 'px';
      inner.style.marginTop = -was.up + 'px';
      if (was.look) { inner.append.apply(inner, was.look); } else { inner.textContent = was.text; }
      words.appendChild(inner);
      put(words, was.draft);
      play(inner, [{ transform: 'none', clipPath: 'inset(0 0 0 0)', opacity: 1 },
        { transform: 'translateX(46px)', clipPath: 'inset(0 0 0 100%)', opacity: 0.4 }], LEAVE, 0, IN).effect.updateTiming({ fill: 'both' });
    }
    if (was.parts) {
      var row = was.parts.row;
      row.removeAttribute('id');
      row.classList.add('sent-parts');
      row.inert = true;
      row.style.padding = was.parts.pad;
      was.parts.blocks.forEach(function (one) { row.appendChild(one); });
      put(row, was.parts.at);
      play(row, [{ transform: 'none', opacity: 1 }, { transform: 'translateX(46px)', opacity: 0 }], LEAVE, 0, IN).effect.updateTiming({ fill: 'both' });
    }
    // The box keeps its height until the words are gone, and then gives it up. Only its look does:
    // the chat over it has its final size from the start.
    var more = was.box.height - now.height;
    if (more > 1) {
      var skin = make('div', 'sent-box'), clear = /^(transparent|rgba\(.*, 0\))$/.test(edge.backgroundColor);
      skin.style.background = clear ? 'var(--bg)' : edge.background;
      ['Top', 'Right', 'Bottom', 'Left'].forEach(function (side) {
        skin.style['border' + side] = edge['border' + side + 'Width'] + ' ' + edge['border' + side + 'Style'] + ' ' + edge['border' + side + 'Color'];
        skin.style[side.toLowerCase()] = -(parseFloat(edge['border' + side + 'Width']) || 0) + 'px';
      });
      skin.style.borderRadius = edge.borderRadius;
      skin.style.boxShadow = edge.boxShadow;
      skin.setAttribute('aria-hidden', 'true');
      box.classList.add('sent');
      box.appendChild(skin);
      var rest = parseFloat(skin.style.top) || 0;
      play(skin, [{ top: (rest - more) + 'px' }, { top: rest + 'px' }], OPEN, LEAVE, OUT);
    }
    // The words that say what the box is for come back when the others are gone.
    el.draft.classList.add('sent');
    setTimeout(function () { el.draft.classList.remove('sent'); }, LEAVE + 20);
    clearTimeout(clearing);
    clearing = setTimeout(clearBox, LEAVE + OPEN + 40);
  }
  var clearing = 0;

  function clearBox() {
    el.box.querySelectorAll('.sent-words, .sent-parts, .sent-box').forEach(function (one) { one.remove(); });
    el.box.classList.remove('sent');
  }

  // ---- the chat over the message, and the box of the first screen

  function followChat(was, one) {
    var now = el.box.getBoundingClientRect(), dx = was.box.left - now.left, dy = was.box.bottom - now.bottom;
    if (Math.abs(dx) > 1 || Math.abs(dy) > 1) {
      play(el.dock, [{ transform: 'translate(' + dx + 'px,' + dy + 'px)' }, { transform: 'none' }], MOVE, MOVE_AT, INOUT);
    }
    if (!was.rows.size) { return; }
    var view = el.thread.getBoundingClientRect(), last = 0, moves = [];
    Array.from(el.col.children).forEach(function (row) {
      if (row === one.node) { return; }
      var at = row.getBoundingClientRect(), by = was.rows.has(row) ? was.rows.get(row) - at.top : last;
      last = by;
      if (Math.abs(by) > 1 && at.height && at.top + Math.min(by, 0) < view.bottom && at.bottom + Math.max(by, 0) > view.top) { moves.push([row, by]); }
    });
    moves.forEach(function (move) {
      play(move[0], [{ transform: 'translateY(' + move[1] + 'px)' }, { transform: 'none' }], MOVE, MOVE_AT, OUT);
    });
  }

  // ---- the space for what comes under the message
  //
  // The row that says how far the reading is opens a moment later, and would push the message up
  // just when it is there. Its space is kept from the start and given to it when it comes.

  var kept = null;    // the message the space is kept for

  function hold(one) {
    if (!stick || !window.autumnReading) { return; }
    el.col.style.transition = '';
    el.col.style.paddingBottom = window.autumnReading.room(!!(cur && cur.chatting && cur.chatting.simple_reading)) + 'px';
    kept = one;
  }

  function free(quick) {
    if (!kept) { return; }
    kept = null;
    if (quick || reduce) { el.col.style.transition = ''; el.col.style.paddingBottom = ''; return; }
    // An answer that began without a reading is lower than the space that was kept.
    el.col.style.transition = 'padding-bottom 220ms ease';
    el.col.style.paddingBottom = '0px';
    setTimeout(function () { if (!kept) { el.col.style.transition = ''; el.col.style.paddingBottom = ''; } }, 260);
  }

  // The chat has been drawn.
  function drawn(s, list) {
    sent.forEach(open);
    if (!kept) { return; }
    var last = list[list.length - 1];
    if (!last || chatIdOf(s) !== kept.chat) { free(true); return; }
    if (last.role === 'You') { return; }
    if (last.id !== 'live' || last.body || last.reasoning || (last.tools || []).length || (last.work || []).length) { free(false); }
  }

  window.autumnSend = {
    look: look, go: go, items: items, row: row, drawn: drawn, opening: opening,
    // The row about the reading is there, in the space that was kept for it.
    came: function () { free(true); },
    // The first screen is left as soon as its message is sent, and not only when the program says so.
    leaves: function () { return sent.some(function (one) { return one.home && !one.mid && !one.chat && performance.now() - one.at < 5000; }); },
    // Whether this chat was opened by a message that is still coming into it.
    opened: function (chat) { return !!chat && sent.some(function (one) { return one.home && one.chat === chat; }); },
    // Whether the box is moved by this script, and not by the page.
    moving: function () { return moving; },
  };
})();
