// What the model does before the first word of an answer: it is loaded, and it reads what it was sent.
//
// A twig grows where the answer will appear, with the words and the number beside it: bare while the
// model loads, and with a leaf for every stretch that is read. Meanwhile the message shows what is
// being read: its images are uncovered from top to bottom and its words light up. Each image and its
// big leaf share a colour. When the first word is there, the leaves drop. While the results of calls
// are read, the twig stands in the heading of the work instead.
//
// The simple form (`simple_reading` of the settings) has no twig: a line under the message, or in the
// heading of the work, says it in words that fill from left to right.
(function () {
  'use strict';

  // A reading shorter than this shows no words: a row that comes and goes at once is only a flicker.
  var WAIT = 350;
  // How long the leaves take to fall.
  var FALL = 620;
  // Between the model being ready and the reading being told there may be a moment of nothing.
  var GAP = 1500;
  // The words of a message with images, measured in images.
  var REST = 0.6;
  // The most images that get a leaf of their own.
  var LEAVES = 12;

  var still = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : { matches: false };

  var style = document.createElement('style');
  style.textContent = `
    .rd, .rd-msg, .rd-head { --rd-1: #eeae3e; --rd-2: #e8711c; --rd-3: #b3301a; --rd-wood: #9b7350;
      --rd-off: color-mix(in oklab, var(--dim) 84%, var(--bg)); }
    body:not(.dark):not(.silver):not(.corporate):not(.neon):not(.flat) :is(.rd, .rd-msg, .rd-head) {
      --rd-1: #d98c0f; --rd-2: #d95f0a; --rd-3: #a12410; --rd-wood: #8a5f3a; }
    .rd svg { flex: none; overflow: visible; display: block; }
    .rd .blade { fill: currentColor; }
    .rd .stalk { fill: none; stroke: color-mix(in oklab, currentColor 62%, #3a1408); stroke-width: 7; stroke-linecap: round; }
    .rd .rib { fill: none; stroke: color-mix(in oklab, currentColor 45%, #3a1408); stroke-width: 3.6; stroke-linecap: round; opacity: .55; }
    .rd .wood { fill: var(--rd-wood); }
    .rd .way { fill: none; stroke: var(--line-strong); stroke-width: 1; stroke-linecap: round; }
    .rd .run { fill: none; stroke: var(--dim); stroke-width: 1.4; stroke-linecap: round; stroke-dasharray: 14 400; display: none;
      animation: rd-run 2.4s linear infinite; }
    .rd.loads .run { display: inline; }
    .rd .sway { animation: rd-sway 2.8s ease-in-out infinite alternate; }
    @keyframes rd-sway { from { transform: rotate(-7deg); } to { transform: rotate(8deg); } }
    @keyframes rd-run { from { stroke-dashoffset: 14; } to { stroke-dashoffset: -330; } }

    .rd-in { display: flex; align-items: center; gap: 16px; min-width: 0; color: var(--dim); font-size: 14px; line-height: 1.5; }
    .rd-in > .one { width: 17px; height: 17px; color: var(--rd-2); }
    .rd-said { display: flex; gap: 8px; min-width: 0; white-space: nowrap; }
    .rd-num { color: var(--text); font-variant-numeric: tabular-nums; }
    .rd-num:empty { display: none; }
    .rd.simple .rd-in { gap: 9px; }
    .rd-fill { background: linear-gradient(90deg, var(--text) var(--rd, 0%), var(--rd-off) var(--rd, 0%));
      -webkit-background-clip: text; background-clip: text; color: transparent !important; }
    #reading.tight .rd-in:has(> .twig) { flex-direction: column; align-items: flex-start; gap: 4px; }
    /* On its way out the row gives its space back while the leaves are still falling. */
    #reading.leaves { overflow: visible; pointer-events: none; border-top-color: transparent;
      transition: height ${FALL}ms ease, margin-top ${FALL}ms ease, padding-top ${FALL}ms ease; }
    .leaves .rd-said, .leaves > .rd-in > .one { visibility: hidden; }

    /* In the heading of the work. */
    .work-turn-head .rd-in { flex: 0 0 auto; gap: 14px; font-size: inherit; font-weight: 500; line-height: 1.3; }
    .rd.simple.head .rd-in { gap: 9px; }
    .work-turn-head > .rd { flex: 0 0 auto; }
    .rd-head { position: relative; }
    .rd-head > .rd.leaves { position: absolute; top: 50%; transform: translateY(-50%); pointer-events: none; }
    .rd-head:has(> .rd:not(.leaves)) > .work-turn-dots { display: none; }
    .rd-head.rd-own > .work-turn-latest, .rd-head.tight > .work-turn-latest, .rd-head.tight > .work-turn-state { display: none; }

    /* The message that is being read. */
    .rd-msg .rd-off { color: var(--rd-off); animation: rd-dim 220ms ease-out; }
    @keyframes rd-dim { from { color: var(--text); } }
    .bubble .part.image.rd-pic { position: relative; isolation: isolate; }
    .rd-pic > i { position: absolute; left: 0; top: 0; width: 120px; height: 120px; border-radius: 11px; pointer-events: none;
      clip-path: inset(calc(100% * var(--rd, 0)) 0 0 0); }
    .rd-pic > .grey, .rd-pic > .veil { animation: rd-veil 220ms ease-out; }
    @keyframes rd-veil { from { opacity: 0; } }
    .rd-pic > .grey { background: #808080; mix-blend-mode: saturation; }
    .rd-pic > .veil { background: color-mix(in srgb, var(--bg) 60%, transparent); }
    .rd-pic > .at { height: 2px; border-radius: 0; clip-path: none; top: calc(120px * var(--rd, 0) - 1px); background: var(--rd-tone); }
    .rd-pic.wait > .at { display: none; }

    /* The simple form, under the message. */
    .rd-cap { overflow: visible; height: 19px; margin-top: 5px; padding-right: 4px; transition: height 200ms ease, margin-top 200ms ease, opacity 120ms; }
    .rd-cap .rd-in { gap: 7px; font-size: 12.5px; }
    .rd-cap.leaves { height: 0; margin-top: 0; opacity: 0; }

    /* The pen of a summary is there for the writing, and the reading comes before it. */
    body.rd-sums .sumwait { display: none; }
    @media (prefers-reduced-motion: reduce) { .rd .sway, .rd .run, .rd-msg .rd-off, .rd-pic > i { animation: none; } #reading.leaves, .rd-cap { transition: none; } }`;
  document.head.appendChild(style);

  function part(tag, cls, words) {
    var node = document.createElement(tag);
    if (cls) { node.className = cls; }
    if (words !== undefined) { node.textContent = words; }
    return node;
  }
  function clip(x) { return x < 0 ? 0 : x > 1 ? 1 : x; }
  function ease(x) { x = clip(x); return x * x * (3 - 2 * x); }

  // ---- how far it is

  // The reading that goes on now. What the server told of it is kept, for it tells of the images one
  // after the other, each from 0 to 100, and then of the words. The row counts once for all of it.
  var run = null;

  function lastOf(items) {
    for (var n = items.length - 1; n >= 0; n--) {
      var one = items[n];
      if (one.id !== 'live' && one.id !== 'live-work' && one.role !== 'Note') { return one; }
    }
    return null;
  }

  // What is being done, or nothing: { load, words, part, pics, body, images }. `part` is null where
  // nobody knows how far it is.
  function tell(s, last) {
    var chat = s.chat && s.chat.id || '';
    if (s.loading) {
      run = null;
      var percent = s.loading.percent;
      return { load: true, words: 'Loading the model', part: typeof percent === 'number' ? clip(percent / 100) : null,
        pics: [], body: 0, images: 0 };
    }
    var made = s.progress || {};
    if (!made.active) { run = null; return null; }
    var step = [chat, last ? last.id : '', !!s.summarising].join();
    var gone = clip((Number(made.percent) || 0) / 100);
    var many = Number(made.images) || 0, at = Number(made.image) || 0;
    if (!run || run.step !== step || (gone === 0 && !at && run.part > 0.9)) {
      run = { step: step, part: 0, body: 0, pics: [], images: 0, told: false };
    }
    run.images = Math.max(run.images, many);
    run.told = run.told || at > 0;
    var all = run.images, whole = all + REST, now, n, one;
    if (!all) { now = gone; }
    else if (at) { now = (at - 1 + gone) / whole; }
    else { now = run.told ? (all + gone * REST) / whole : gone; }
    run.part = Math.max(run.part, now);
    for (n = 0; n < all; n++) {
      one = !run.told ? run.part * whole - n : !at || n < at - 1 ? 1 : n === at - 1 ? gone : 0;
      run.pics[n] = Math.max(run.pics[n] || 0, clip(one));
    }
    run.body = Math.max(run.body, !all ? run.part : at ? 0 : clip((run.part * whole - all) / REST));
    return { load: false, words: said(s, last, many, at), part: run.part, pics: run.pics, body: run.body, images: all };
  }

  function said(s, last, many, at) {
    if (s.summarising) { return 'Reading the chat for a summary'; }
    if (many > 1) { return at ? 'Reading image ' + at + ' of ' + many : 'Reading ' + many + ' images'; }
    if (many === 1) { return 'Reading image'; }
    return last && last.role === 'Tool' ? 'Reading the results' : 'Reading text';
  }

  // ---- the twig

  function tone(u) {
    return u < 0.5 ? 'color-mix(in oklab, var(--rd-2) ' + Math.round(u * 200) + '%, var(--rd-1))'
      : 'color-mix(in oklab, var(--rd-3) ' + Math.round((u - 0.5) * 200) + '%, var(--rd-2))';
  }
  // The colour an image shares with its leaf.
  function toneOf(n, many) { return tone(many > 1 ? 0.12 + 0.76 * n / (many - 1) : 0.5); }

  function leafIn(late) {
    return '<g class="sway" style="animation-delay:-' + late.toFixed(1) + 's"><g transform="translate(-58 -130)">'
      + '<path class="stalk" d="M64 86C64 100 62 116 58 130"/><path class="blade" d="' + window.autumnChanges.blade + '"/>'
      + '<path class="rib" d="M64 92V34M64 80 94 60M64 80 34 60"/></g></g>';
  }
  function drawing(cls, box, inside) {
    var made = part('span');
    made.innerHTML = '<svg class="' + cls + '" viewBox="' + box + '" aria-hidden="true">' + inside + '</svg>';
    return made.firstChild;
  }
  function oneLeaf() { return drawing('one', '-64 -122 128 128', leafIn(0)); }

  function twig(w, h, small, images) {
    var out = [], n, base = h * 0.66;
    function y(x) { var u = x / w; return base + (small ? 1.3 : 3) * Math.sin(u * 5.4 + 0.5) - (small ? 1 : 5) * u; }
    var size = small ? 0.115 : 0.182;
    if (images && images <= LEAVES && !small) {
      var piece = 1 / (images + REST), big = Math.min(0.29, piece * w / 128);
      for (n = 0; n < images; n++) {
        out.push({ x: (n * piece + 0.025) * w, turn: [24, 38, 20][n % 3], size: big, image: n, tone: toneOf(n, images) });
        if (images < 5) { out.push({ x: (n + 0.6) * piece * w, turn: 138, size: 0.155 }); }
      }
      var free = images * piece * w;
      out.push({ x: free + (w - free) * 0.25, turn: 30, size: 0.175 }, { x: free + (w - free) * 0.65, turn: 140, size: 0.15 });
    } else {
      var from = small ? 6 : 12, gap = small ? 15 : 24;
      for (n = 0; from + n * gap < w - gap / 2; n++) {
        out.push({ x: from + n * gap, turn: n % 2 ? [136, 150, 128][n % 3] : [30, 16, 42, 24][(n / 2) % 4],
          size: size * [1, 0.88, 1.12, 0.94, 1.06][n % 5] });
      }
    }
    out.push({ x: w - 1, turn: 78, size: size * 1.08, tip: true });
    var way = '';
    for (n = 0; n <= w; n += 4) { way += (n ? 'L' : 'M') + n + ' ' + y(n).toFixed(1); }
    var svg = drawing('twig', '0 0 ' + w + ' ' + h, '<path class="way" d="' + way + '"/><path class="wood"/><path class="run" d="' + way + '"/>'
      + out.map(function (one, n) {
        return '<g class="leaf" style="color:' + (one.tone || tone(clip(one.x / w * 0.86 + [0, 0.14, -0.08, 0.1][n % 4]))) + '">'
          + leafIn((n * 0.7) % 2.8) + '</g>';
      }).join(''));
    svg.setAttribute('width', w);
    svg.setAttribute('height', h);
    var wood = svg.querySelector('.wood'), line = svg.querySelector('.way'), leaves = svg.querySelectorAll('.leaf');
    // `grown` is how far the wood is and `read` how far the leaves are; `fall` is how far they have dropped.
    function draw(grown, read, pics, fall) {
      var tip = Math.max(2, w * grown), up = '', down = '', x, at, half;
      for (x = 0; x < tip + 4; x += 4) {
        at = Math.min(x, tip);
        half = (small ? 0.55 : 0.7) + (small ? 0.7 : 1.25) * (1 - at / tip) * Math.min(1, tip / 60);
        up += (x ? 'L' : 'M') + at.toFixed(1) + ' ' + (y(at) - half).toFixed(2);
        down = 'L' + at.toFixed(1) + ' ' + (y(at) + half).toFixed(2) + down;
      }
      wood.setAttribute('d', up + down + 'Z');
      wood.style.opacity = line.style.opacity = 1 - clip(fall * 1.6);
      out.forEach(function (one, n) {
        var open = one.image === undefined ? ease((read * w - one.x + (one.tip ? 6 : 0)) / (small ? 9 : 15))
          : pics[one.image] > 0 ? 0.3 + 0.7 * pics[one.image] : 0;
        var f = clip(fall * 1.35 - (n % 5) * 0.07), move = still.matches ? 0 : f;
        leaves[n].setAttribute('transform', 'translate(' + (one.x + move * (8 + n % 3 * 7)).toFixed(1) + ' ' + (y(one.x) + move * move * 34).toFixed(1)
          + ') rotate(' + (one.turn + move * (n % 2 ? -70 : 80)).toFixed(1) + ') scale(' + (one.size * open).toFixed(4) + ')');
        leaves[n].style.opacity = open ? 1 - f : 0;
      });
    }
    return { node: svg, draw: draw };
  }

  // ---- the message that is read

  var marked = null;      // the row of that message, while anything of it is not read yet

  // Every run of the words is cut in two, what is read and what is not: a list or bold words are many
  // runs. The signs of a formula are left alone, for nothing may stand between them.
  function words(box, how) {
    var ons = box.querySelectorAll('.rd-on'), at = 0;
    var all = box.textContent, chosen = window.getSelection();
    // Words the user is selecting are left alone.
    if (chosen && !chosen.isCollapsed && box.contains(chosen.anchorNode)) { return; }
    var cut = how >= 1 ? all.length : Math.round(all.length * how);
    while (cut && cut < all.length && !/\s/.test(all.charAt(cut))) { cut++; }
    if (cut >= all.length) { whole(box); return; }
    if (!ons.length) {
      var walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT), runs = [];
      while (walk.nextNode()) { if (!walk.currentNode.parentNode.closest('math')) { runs.push(walk.currentNode); } }
      ons = runs.map(function (run) {
        var on = part('span', 'rd-on'), off = part('span', 'rd-off');
        off.textContent = run.data;
        run.replaceWith(on, off);
        return on;
      });
    }
    ons.forEach(function (on) {
      var off = on.nextSibling, run = on.textContent + off.textContent, here = Math.max(0, Math.min(run.length, cut - at));
      at += run.length;
      if (on.textContent.length === here) { return; }
      on.textContent = run.slice(0, here);
      off.textContent = run.slice(here);
    });
  }

  function whole(box) {
    box.querySelectorAll('.rd-on').forEach(function (on) {
      var off = on.nextSibling;
      on.replaceWith(on.textContent + off.textContent);
      off.remove();
    });
  }

  function image(block, how, colour) {
    var there = block.classList.contains('rd-pic');
    if (how >= 1) {
      if (there) {
        block.classList.remove('rd-pic', 'wait');
        block.querySelectorAll(':scope > i').forEach(function (one) { one.remove(); });
      }
      return;
    }
    if (!there) {
      block.classList.add('rd-pic');
      block.append(part('i', 'grey'), part('i', 'veil'), part('i', 'at'));
    }
    block.classList.toggle('wait', !(how > 0));
    block.style.setProperty('--rd', how.toFixed(3));
    block.style.setProperty('--rd-tone', colour);
  }

  function mark(row, now) {
    if (marked && marked !== row) { unmark(); }
    if (!row) { return; }
    marked = row;
    row.classList.add('rd-msg');
    var box = row.querySelector('.bubble > .body');
    if (box) { words(box, now.body); }
    // The newest images the server reads are those of this message.
    var blocks = row.querySelectorAll('.bubble .part.image:not(.video)'), many = now.pics.length;
    for (var n = 0; n < blocks.length; n++) {
      var at = n + many - blocks.length;
      image(blocks[n], at < 0 ? (now.load ? 0 : 1) : now.pics[at] || 0, toneOf(Math.max(at, 0), many));
    }
  }

  function unmark() {
    if (!marked) { return; }
    var box = marked.querySelector('.bubble > .body');
    if (box) { whole(box); }
    marked.querySelectorAll('.rd-pic').forEach(function (one) { image(one, 1); });
    marked.classList.remove('rd-msg');
    marked = null;
  }

  // ---- the words and the number

  var view = null;        // what is shown: { key, node, twig, said, num, head, ... }
  var shown = null;       // where the drawing stands, on its way to what was told last
  var told = null;        // what was told last
  var began = 0;          // since when there has been something to tell
  var seen = 0;           // when it was told last
  var frame = 0, before = 0, timer = 0;

  // Where it stands: in the heading of the work when its results are read and the block is shut, under
  // the message in the simple form, and else at the end of the chat, where the answer will be.
  function placeOf(s, last, simple) {
    if (last && !s.summarising && last.role === 'Tool') {
      var head = el.col.querySelector(':scope > .work-turn.shut[data-active="true"]:not(.thought-only) > .work-turn-head');
      if (head) { return { at: 'head', head: head }; }
    }
    var row = last && last.role === 'You' && !s.summarising ? rowOf(last.id) : null;
    return { at: simple && row ? 'under' : 'end', row: row };
  }
  function rowOf(id) {
    return Array.from(el.col.children).find(function (one) { return one.dataset.mid === String(id) && one.classList.contains('t-you'); }) || null;
  }

  function build(place, simple, now) {
    var head = place.at === 'head', room = el.col.clientWidth - 2 * parseFloat(getComputedStyle(el.col).paddingLeft || 0);
    var tight = room < (head ? 600 : 500);
    var node = part('div', 'rd' + (simple ? ' simple' : '') + (head ? ' head' : ''));
    var inner = part('div', 'rd-in'), made = null;
    node.setAttribute('role', 'progressbar');
    if (simple) { inner.append(oneLeaf()); }
    else {
      made = head ? twig(tight ? 70 : 110, 26, true, 0) : twig(Math.max(80, Math.min(room, 300)), 50, false, now.images);
      inner.append(made.node);
    }
    var both = part('span', 'rd-said'), said = part('span', simple && place.at !== 'under' ? 'rd-fill' : ''), num = part('span', 'rd-num');
    both.append(said, num);
    inner.append(both);
    node.append(inner);
    if (head) {
      place.head.classList.add('rd-head');
      place.head.classList.toggle('rd-own', simple);
      place.head.classList.toggle('tight', tight);
      place.head.append(node);
    } else if (place.at === 'under') {
      node.classList.add('rd-cap');
      place.row.querySelector('.bubble').after(node);
    } else {
      node.id = 'reading';
      node.classList.add('turn', 't-ai');
      node.classList.toggle('tight', tight);
      var asking = document.getElementById('planask');
      el.col.insertBefore(node, asking && asking.parentNode === el.col ? asking : document.getElementById('progresslist'));
    }
    // Its space was kept since the message was sent.
    if (!head) { window.autumnSend.came(); }
    if (stick) { el.thread.scrollTop = el.thread.scrollHeight; }
    return { node: node, twig: made, said: said, num: num, simple: simple, head: head ? place.head : null, latest: null, load: now.load };
  }

  function headDone(head) {
    if (!head) { return; }
    head.classList.remove('rd-head', 'rd-own', 'tight');
    var latest = head.querySelector('.work-turn-latest');
    if (latest) { latest.classList.remove('rd-fill'); latest.style.removeProperty('--rd'); }
  }

  // Take it away. The leaves of a twig fall first, where the reading came to its end.
  function leave(quick) {
    var old = view;
    view = null;
    if (!old) { return; }
    var node = old.node;
    if (quick || !node.isConnected || (still.matches || !old.twig) && !node.classList.contains('rd-cap')) {
      node.remove();
      headDone(old.head);
      return;
    }
    if (node.id === 'reading') {
      node.style.height = node.offsetHeight + 'px';
      void node.offsetHeight;
      node.style.height = node.style.marginTop = node.style.paddingTop = '0px';
      node.id = 'reading-gone';
    } else if (old.head) {
      node.style.left = node.offsetLeft + 'px';
      headDone(old.head);
      old.head.classList.add('rd-head');
    }
    node.classList.add('leaves');
    node.setAttribute('aria-hidden', 'true');
    old.gone = performance.now();
    if (old.twig) { falling.push(old); }
    setTimeout(function () {
      node.remove();
      if (old.head && !(view && view.head === old.head)) { old.head.classList.remove('rd-head'); }
      falling = falling.filter(function (one) { return one !== old; });
    }, old.twig ? FALL : 220);
    go();
  }
  var falling = [];

  // ---- the drawing, a little at a time toward what was told

  function near(from, to, k) { return Math.abs(to - from) < 0.002 ? to : from + (to - from) * k; }

  function paint() {
    if (view) {
      var fill = (shown.part * 100).toFixed(1) + '%';
      if (view.twig) { view.twig.draw(view.grown || shown.part, told.load ? 0 : shown.part, shown.pics, 0); }
      view.num.textContent = told.part === null ? '' : Math.round(shown.part * 100) + '%';
      if (view.simple) { view.said.style.setProperty('--rd', fill); }
      if (view.latest) { view.latest.style.setProperty('--rd', fill); }
    }
    if (marked) { mark(marked, { body: shown.body, pics: shown.pics, load: told && told.load }); }
  }

  function tick(now) {
    frame = 0;
    var k = still.matches ? 1 : 1 - Math.exp(-Math.min(100, now - before) / 110), moving = false, n;
    before = now;
    if (told && shown) {
      // How far a load is that nobody tells of: it goes on, ever slower, and never says a number.
      var goal = told.part === null ? 1 - Math.exp(-(now - began) / 20000) : told.part;
      shown.part = near(shown.part, goal, k);
      shown.body = near(shown.body, told.body, k);
      for (n = 0; n < told.pics.length; n++) { shown.pics[n] = near(shown.pics[n] || 0, told.pics[n], k); }
      moving = shown.part !== goal || shown.body !== told.body || told.part === null
        || told.pics.some(function (one, n) { return shown.pics[n] !== one; });
      paint();
    }
    falling.forEach(function (one) { one.twig.draw(one.end.grown, one.end.read, one.end.pics, (now - one.gone) / FALL); });
    if (moving || falling.length) { frame = requestAnimationFrame(tick); }
  }
  function go() {
    if (frame) { return; }
    before = performance.now();
    frame = requestAnimationFrame(tick);
  }

  // The page calls this with every state, after the messages have been drawn.
  function draw(s, items) {
    clearTimeout(timer);
    var time = performance.now(), last = lastOf(items), now = tell(s, last);
    var simple = !!(s.chatting && s.chatting.simple_reading);
    if (!now && told && told.load && s.generating && !s.live && !s.reasoning && time - seen < GAP) {
      timer = setTimeout(function () { draw(cur, threadItems()); }, GAP);
      return;
    }
    if (!now) {
      if (view && shown) {
        // The first word has come before the drawing was at its end, or the user stopped the reading.
        var over = Number((s.progress || {}).percent) >= 100;
        view.end = view.load ? { grown: shown.part, read: 0, pics: [] }
          : { grown: over ? 1 : view.grown || shown.part, read: over ? 1 : shown.part, pics: shown.pics.map(function (one) { return over ? 1 : one; }) };
      }
      leave(false);
      told = shown = null;
      unmark();
      document.body.classList.remove('rd-sums');
      return;
    }
    if (!told) { began = time; }
    seen = time;
    // What was told of a load is not where the reading begins, and a new step begins at nothing.
    if (!shown || (told && (told.load !== now.load || (now.part !== null && now.part < told.part)))) {
      shown = { part: still.matches ? now.part || 0 : 0, body: 0, pics: [] };
    }
    told = now;
    var place = placeOf(s, last, simple);
    // A message that was just sent opens bright, and is dimmed when it is there.
    mark(!window.autumnSend.opening() && place.row || null, { body: shown.body, pics: now.pics.map(function (one, n) { return shown.pics[n] || 0; }), load: now.load });
    document.body.classList.toggle('rd-sums', !!s.summarising);
    if (time - began < WAIT && !view) {
      timer = setTimeout(function () { draw(cur, threadItems()); }, WAIT - (time - began) + 5);
    } else {
      var key = [place.at, simple, now.images, s.chat && s.chat.id, place.at === 'end' ? '' : last.id].join();
      if (!view || view.key !== key || !view.node.isConnected || (view.head && view.head !== place.head)) {
        // The wood that grew while the model was loaded stays, and gets its leaves.
        var grown = view && (view.load || view.grown) ? 1 : 0;
        leave(true);
        view = build(place, simple, now);
        view.key = key;
        view.grown = now.load ? 0 : grown;
      } else if (view.load && !now.load) { view.grown = 1; }
      view.load = now.load;
      view.node.classList.toggle('loads', now.load);
      if (view.said.textContent !== now.words) {
        view.said.textContent = now.words;
        // In a narrow window the words are a line of their own under the twig.
        if (stick) { el.thread.scrollTop = el.thread.scrollHeight; }
      }
      view.node.setAttribute('aria-label', now.words);
      if (now.part === null) { view.node.removeAttribute('aria-valuenow'); }
      else { view.node.setAttribute('aria-valuenow', String(Math.round(now.part * 100))); }
      if (view.head && !simple) {
        view.latest = view.head.querySelector('.work-turn-latest');
        if (view.latest) { view.latest.classList.add('rd-fill'); }
      }
    }
    paint();
    go();
  }

  // The space the row takes under a message that was just sent, for the chat to keep it free until then.
  function room(simple) {
    if (simple) { return 24; }
    var wide = el.col.clientWidth - 2 * parseFloat(getComputedStyle(el.col).paddingLeft || 0);
    var node = part('div', 'turn t-ai rd' + (wide < 500 ? ' tight' : '')), inner = part('div', 'rd-in'), said = part('span', 'rd-said', 'Reading text');
    inner.append(twig(80, 50, false, 0).node, said);
    node.append(inner);
    if (wide < 500) { inner.style.cssText = 'flex-direction:column;align-items:flex-start;gap:4px'; }
    // The message it will stand under is not there yet.
    var over = part('div', 'turn t-you');
    el.col.append(over);
    var before = el.col.offsetHeight;
    el.col.append(node);
    var taken = el.col.offsetHeight - before;
    node.remove();
    over.remove();
    return Math.max(0, taken);
  }

  window.autumnReading = { draw: draw, room: room };
})();
