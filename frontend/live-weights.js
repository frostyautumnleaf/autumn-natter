// The Live weights window: looking into the loaded model while it runs, and changing it. It takes the
// place of the chat and is opened from the side bar.
//
// Everything goes through one call of the program, `/api/live`. The program keeps the way to the
// engine to itself, runs the experiments, and says with every state whether the weights in the memory
// are still those of the file: the mark beside the name of the model is drawn from that.
(function () {
  'use strict';

  var main = document.getElementById('main');
  var chat = document.getElementById('area');
  var opener = document.getElementById('sideLive');
  if (!main || !chat || !opener) { return; }

  var style = document.createElement('style');
  style.textContent = `
    .lw { display: none; flex: 1 1 auto; min-height: 0; flex-direction: column; position: relative; z-index: 1; background: var(--bg); }
    body.livewin .lw { display: flex; }
    body.livewin #area, body.livewin .fall, body.livewin .splash { display: none; }
    body.livewin #sideLive { color: var(--ink); }
    .lw-head { flex: 0 0 auto; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 12px 20px; border-bottom: 1px solid var(--line); }
    .lw-head h1 { margin: 0; font-size: 16px; font-weight: 650; }
    .lw-model { color: var(--dim); font-size: 12.5px; overflow-wrap: anywhere; }
    .lw-state { padding: 3px 10px; border: 1px solid var(--line); border-radius: 999px; color: var(--dim); font-size: 12px; }
    .lw-state.on { border-color: var(--accent-line); background: var(--accent-soft); color: var(--ink); font-weight: 600; }
    .lw-gap { flex: 1 1 0; }
    .lw-job { flex: 0 0 auto; display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 4px 14px; padding: 9px 20px; border-bottom: 1px solid var(--line); background: var(--surface-2); font-size: 12.5px; }
    .lw-job.hidden { display: none; }
    .lw-job i { grid-column: 1; display: block; height: 4px; border-radius: 2px; background: var(--surface-3); overflow: hidden; }
    .lw-job i b { display: block; height: 100%; width: 0; background: var(--accent); transition: width 300ms; }
    .lw-job .btn { grid-column: 2; grid-row: 1 / span 2; }
    .lw-body { flex: 1 1 auto; min-height: 0; display: flex; }
    .lw-nav { flex: 0 0 188px; overflow-y: auto; padding: 10px 8px 20px; border-right: 1px solid var(--line); }
    .lw-nav h2 { margin: 12px 8px 4px; color: var(--faint); font-size: 11.5px; font-weight: 600; }
    .lw-nav button { display: block; width: 100%; padding: 6px 8px; border: 0; border-radius: var(--r-s); background: none; color: var(--text-2); font-size: 13px; text-align: left; }
    .lw-nav button:hover { background: var(--hover); color: var(--ink); }
    .lw-nav button.on { background: var(--accent-soft); color: var(--ink); font-weight: 600; }
    .lw-nav button.no { color: var(--faint); }
    .lw-page { flex: 1 1 auto; min-width: 0; overflow: auto; padding: 18px 22px 40px; }
    .lw-tool { max-width: 1080px; display: grid; gap: 14px; grid-template-columns: minmax(0, 1fr); }
    .lw-tool.hidden, .lw-page .hidden { display: none; }
    .lw-tool h2 { margin: 0; font-size: 17px; font-weight: 650; }
    .lw-tool h3 { margin: 8px 0 0; font-size: 13.5px; font-weight: 650; }
    .lw-tool p { margin: 0; max-width: 74ch; color: var(--dim); font-size: 13px; }
    .lw-why { padding: 10px 12px; border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface-2); color: var(--text-2); font-size: 13px; }
    .lw-row { display: flex; flex-wrap: wrap; align-items: end; gap: 10px 12px; }
    .lw-f { display: grid; gap: 4px; min-width: 0; color: var(--dim); font-size: 12px; }
    .lw-f.wide { width: 100%; }
    .lw input[type="text"], .lw input[type="number"], .lw select, .lw textarea { min-width: 0; height: 32px; padding: 0 9px; border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface); color: var(--text); font: inherit; font-size: 13px; }
    .lw textarea { width: 100%; height: auto; padding: 7px 9px; line-height: 1.5; resize: vertical; }
    .lw input:focus-visible, .lw select:focus-visible, .lw textarea:focus-visible { outline: none; border-color: var(--accent); box-shadow: var(--ring); }
    .lw input[type="number"] { width: 96px; }
    .lw-check { display: inline-flex; align-items: center; gap: 7px; height: 32px; color: var(--text-2); font-size: 13px; }
    .lw-two { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 12px; }
    .lw-out { display: grid; gap: 12px; grid-template-columns: minmax(0, 1fr); }
    .lw-sum { padding: 10px 12px; border-left: 3px solid var(--line-strong); background: var(--surface-2); color: var(--text); font-size: 13.5px; }
    .lw-sum.good { border-color: var(--hunk-add); }
    .lw-sum.bad { border-color: var(--ink-fail); }
    .lw-err { color: var(--ink-fail); font-size: 13px; }
    .lw-scroll { overflow: auto; max-height: 440px; border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface); }
    .lw-scroll.narrow { max-width: 300px; }
    .lw table { width: 100%; border-collapse: collapse; font-size: 12.5px; font-variant-numeric: tabular-nums; }
    .lw th { position: sticky; top: 0; padding: 6px 10px; background: var(--surface-2); color: var(--dim); font-weight: 600; text-align: left; white-space: nowrap; }
    .lw td { padding: 5px 10px; border-top: 1px solid var(--line-soft); color: var(--text-2); vertical-align: top; overflow-wrap: break-word; }
    .lw td.n, .lw th.n { text-align: right; white-space: nowrap; }
    .lw td .btn { white-space: nowrap; }
    .lw tr.press { cursor: pointer; }
    .lw tr.press:hover td { background: var(--hover); }
    .lw-word { display: inline-block; margin: 0 5px 2px 0; padding: 0 5px; border-radius: 4px; background: var(--surface-3); color: var(--text); white-space: pre; }
    .lw-word small { margin-left: 4px; color: var(--dim); }
    .lw-split { display: grid; grid-template-columns: minmax(220px, 300px) minmax(0, 1fr); gap: 16px; align-items: start; }
    .lw-list { height: 62vh; overflow: auto; border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface); }
    .lw-list button { display: block; width: 100%; padding: 6px 10px; border: 0; border-bottom: 1px solid var(--line-soft); background: none; color: var(--text); font-size: 12.5px; text-align: left; overflow-wrap: anywhere; }
    .lw-list button:hover { background: var(--hover); }
    .lw-list button.on { background: var(--accent-soft); color: var(--ink); }
    .lw-list small { display: block; color: var(--faint); font-size: 11.5px; }
    .lw-list small.on { color: var(--ink); font-weight: 600; }
    .lw canvas.lw-pic { display: block; width: 100%; height: 240px; border: 1px solid var(--line); border-radius: var(--r-s); image-rendering: pixelated; cursor: crosshair; }
    .lw-cells { display: grid; grid-template-columns: repeat(8, minmax(0, 1fr)); gap: 4px; }
    .lw-cells label { display: grid; gap: 1px; color: var(--faint); font-size: 10.5px; }
    .lw-cells input[type="text"] { height: 27px; padding: 0 5px; font-size: 11.5px; font-variant-numeric: tabular-nums; }
    .lw-cells input.changed { border-color: var(--accent); }
    .lw-note { color: var(--dim); font-size: 12.5px; }
    .lw-row > .lw-note, .lw-row > .lw-err, .lw-row > b { display: flex; align-items: center; min-height: 32px; }
    .lw-chart { display: block; width: 100%; height: auto; overflow: visible; }
    .lw-chart text { fill: var(--dim); font-size: 11px; }
    .lw-chart .c-axis { stroke: var(--line); stroke-width: 1; }
    .lw-chart .c-bar { fill: var(--accent); } .lw-chart .c-bar.c-most { fill: var(--ink); }
    .lw-chart .c-line { fill: none; stroke: var(--ink); stroke-width: 2; stroke-linejoin: round; }
    .lw-chart .c-dot { fill: var(--ink); stroke: var(--bg); stroke-width: 2; }
    .lw-chart .c-hit { fill: transparent; } .lw-chart .c-hit:hover { fill: var(--accent-soft); }
    .lw-tip { position: fixed; z-index: 90; max-width: 320px; padding: 6px 9px; border: 1px solid var(--line-strong); border-radius: 7px; background: var(--surface); color: var(--text); font-size: 12px; pointer-events: none; box-shadow: var(--shadow-2); }
    .lw-ans { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 10px; }
    .lw-ans > div { padding: 9px 11px; border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface); color: var(--text); font-size: 13px; white-space: pre-wrap; overflow-wrap: anywhere; }
    .lw-ans small { display: block; margin-bottom: 4px; color: var(--faint); font-size: 11.5px; }
    .lw-eds { border: 1px solid var(--line); border-radius: var(--r-s); background: var(--surface); }
    .lw-ed { display: grid; grid-template-columns: 44px minmax(0, 1fr) auto; gap: 2px 10px; align-items: start; padding: 9px 12px; }
    .lw-ed + .lw-ed, .lw-eds > details + .lw-ed, .lw-eds > .lw-ed + details, .lw-eds > details + details { border-top: 1px solid var(--line-soft); }
    .lw-ed > b { color: var(--dim); font-size: 12.5px; font-weight: 600; font-variant-numeric: tabular-nums; line-height: 20px; }
    .lw-ed > div { min-width: 0; color: var(--text); font-size: 13px; line-height: 20px; overflow-wrap: anywhere; }
    .lw-ed.not > div:nth-child(2) > span:first-child { color: var(--dim); text-decoration: line-through; text-decoration-color: var(--faint); }
    .lw-ed > .lw-row { justify-content: flex-end; align-items: center; gap: 6px 10px; }
    .lw-ed small { display: block; color: var(--dim); font-size: 12px; }
    .lw-ed .lw-word { white-space: normal; }
    .lw-is { color: var(--dim); font-size: 12px; white-space: nowrap; }
    .lw-is.on { color: var(--ink); font-weight: 600; }
    .lw details > summary { cursor: pointer; color: var(--dim); font-size: 12px; }
    .lw-eds > details > summary { display: grid; grid-template-columns: 44px minmax(0, 1fr) auto; gap: 2px 10px; padding: 9px 12px; color: var(--text); font-size: 13px; line-height: 20px; list-style: none; }
    .lw-eds > details > summary::before { content: '\\25b8'; color: var(--dim); }
    .lw-eds > details[open] > summary::before { content: '\\25be'; }
    .lw-eds > details > summary::-webkit-details-marker { display: none; }
    .lw-eds > details > summary small { display: block; color: var(--dim); font-size: 12px; }
    .lw-group { background: var(--surface-2); } .lw-group > .lw-ed { padding-left: 34px; border-top: 1px solid var(--line-soft); }
    .lw-tries { display: grid; gap: 8px; padding: 0 12px 12px 34px; }
    .lw-tool > .lw-row > b { font-size: 13.5px; }
    .lw-more { display: grid; gap: 8px; padding: 6px 0 2px; }
    .lw-start { max-width: 640px; margin: 8vh auto 0; display: grid; gap: 14px; }
    .lw-start h2 { margin: 0; font-size: 20px; }
    .lw-start p { margin: 0; color: var(--text-2); font-size: 14px; }
    .lw-chip { display: inline-flex; align-items: center; height: 24px; padding: 0 10px; border: 1px solid var(--accent-line); border-radius: 999px; background: var(--accent-soft); color: var(--ink); font-size: 12px; font-weight: 600; white-space: nowrap; }
    .lw-chip.hidden { display: none; }
    @media (max-width: 640px) { .lw-chip { width: 20px; height: 20px; padding: 0; border: 5px solid var(--bg); background: var(--ink); color: transparent; overflow: hidden; } }
    @media (max-width: 860px) {
      .lw-body { flex-direction: column; }
      .lw-nav { flex: 0 0 auto; display: flex; align-items: center; gap: 2px; overflow-x: auto; padding: 6px 10px; border-right: 0; border-bottom: 1px solid var(--line); }
      .lw-nav h2 { display: none; } .lw-nav button { flex: 0 0 auto; width: auto; white-space: nowrap; }
      .lw-split { grid-template-columns: minmax(0, 1fr); } .lw-list { height: 220px; }
      .lw-cells { grid-template-columns: repeat(4, minmax(0, 1fr)); }
      .lw-ed { grid-template-columns: 30px minmax(0, 1fr); } .lw-ed > .lw-row { grid-column: 2; justify-content: flex-start; }
      .lw-eds > details > summary { grid-template-columns: 30px minmax(0, 1fr); } .lw-eds > details > summary > .lw-row { grid-column: 2; }
    }
  `;
  document.head.appendChild(style);

  // ---------------------------------------------------------------- small parts

  // h('div.name', {title: '...'}, child, child): a child is an element or a text.
  function h(kind, more) {
    var parts = kind.split('.');
    var one = document.createElement(parts[0]);
    if (parts.length > 1) { one.className = parts.slice(1).join(' '); }
    Object.keys(more || {}).forEach(function (key) {
      var value = more[key];
      if (value === undefined || value === null) { return; }
      if (key.slice(0, 2) === 'on') { one.addEventListener(key.slice(2), value); } else if (key in one && key !== 'list') { one[key] = value; } else { one.setAttribute(key, value); }
    });
    add(one, Array.prototype.slice.call(arguments, 2));
    return one;
  }
  function add(to, children) {
    children.forEach(function (child) {
      if (Array.isArray(child)) { add(to, child); return; }
      if (child === null || child === undefined || child === false) { return; }
      to.appendChild(typeof child === 'object' ? child : document.createTextNode(String(child)));
    });
    return to;
  }
  function fill(to) { to.textContent = ''; return add(to, Array.prototype.slice.call(arguments, 1)); }
  function svg(kind, more) {
    var one = document.createElementNS('http://www.w3.org/2000/svg', kind);
    Object.keys(more || {}).forEach(function (key) { one.setAttribute(key, more[key]); });
    return one;
  }

  // One call of the program. The page sends it, as it does for the panels of the general sidebar.
  function call(body) {
    return new Promise(function (done, failed) {
      window.dispatchEvent(new CustomEvent('autumn-agentic-action', { detail: { path: '/api/live', body: body, onResult: function (answer) {
        if (answer && answer.ok) { done(answer.told); } else { failed(new Error((answer && answer.status) || 'The program did not answer')); }
      } } }));
    });
  }
  function get(path) { return call({ op: 'get', path: path }); }
  function ask(path, body) { return call({ op: 'ask', path: path, body: body }); }
  // The record names the tool a change is from.
  function change(what, body) { return call({ op: 'change', what: what, body: body, from: { tool: tool } }).then(function (told) { refresh(); return told; }); }

  function floats(text) {
    var raw = atob(text || '');
    var bytes = new Uint8Array(raw.length);
    for (var at = 0; at < raw.length; at += 1) { bytes[at] = raw.charCodeAt(at); }
    return new Float32Array(bytes.buffer, 0, bytes.length >> 2);
  }
  function packed(numbers) {
    var bytes = new Uint8Array(new Float32Array(numbers).buffer);
    var text = '';
    for (var at = 0; at < bytes.length; at += 8192) { text += String.fromCharCode.apply(null, bytes.subarray(at, at + 8192)); }
    return btoa(text);
  }

  function short(x) {
    if (x === null || x === undefined || !isFinite(x)) { return '\u2013'; }
    var size = Math.abs(x);
    if (size === 0) { return '0'; }
    return size >= 1e5 || size < 1e-3 ? x.toExponential(2) : String(Number(x.toPrecision(4)));
  }
  function percent(p) {
    if (p === null || p === undefined) { return '\u2013'; }
    return p >= 0.1 ? Math.round(p * 100) + '%' : p >= 0.001 ? (p * 100).toFixed(1) + '%' : '<0.1%';
  }
  function many(n, one, more) { return n.toLocaleString() + ' ' + (n === 1 ? one : more || one + 's'); }
  // A word of the model as it is, with its blanks to be seen.
  function word(text) { return String(text === undefined || text === null ? '' : text).replace(/\n/g, '\u21b5').replace(/^ | $/g, '\u00b7') || '\u2205'; }
  function words(list) {
    return (list || []).slice(0, 4).map(function (one) { return h('span.lw-word', {}, word(one.text), h('small', {}, percent(one.p))); });
  }

  // ---------------------------------------------------------------- fields, which remember what was in them

  function kept(key, usual) {
    try { var held = window.localStorage.getItem('natter.live.' + key); return held === null ? usual : held; } catch (e) { return usual; }
  }
  function keep(key, value) { try { window.localStorage.setItem('natter.live.' + key, value); } catch (e) { /* It is only for comfort. */ } }
  function field(label, control, wide) { return h('label.lw-f' + (wide ? '.wide' : ''), {}, label, control); }
  function text(key, rows, holder, usual) {
    var one = h('textarea', { rows: rows, placeholder: holder || '', spellcheck: false, value: kept(key, usual || '') });
    one.addEventListener('input', function () { keep(key, one.value); });
    return one;
  }
  function line(key, usual, width) {
    var one = h('input', { type: 'text', spellcheck: false, value: kept(key, usual || '') });
    one.style.width = (width || 180) + 'px';
    one.addEventListener('input', function () { keep(key, one.value); });
    return one;
  }
  function number(value, least, most, step) { return h('input', { type: 'number', value: value, min: least, max: most, step: step || 1 }); }
  function choice(list, value) {
    var one = h('select', {}, list.map(function (pair) { return h('option', { value: pair[0] }, pair[1]); }));
    one.value = value === undefined ? list[0][0] : value;
    return one;
  }
  function check(label, on) {
    var box = h('input', { type: 'checkbox', checked: !!on });
    return { box: box, row: h('label.lw-check', {}, box, label) };
  }
  function button(label, press, go) { return h('button.btn' + (go ? '.go' : ''), { type: 'button', onclick: press }, label); }
  function lines(area) { return area.value.split('\n').map(function (one) { return one.trim(); }).filter(Boolean); }
  // "question => word", and "question => word / other word".
  function cases(area, kind) {
    return lines(area).map(function (one) {
      var at = one.lastIndexOf('=>');
      var says = at < 0 ? [] : one.slice(at + 2).split(' / ');
      return { question: (at < 0 ? one : one.slice(0, at)).trim(), right: (says[0] || '').trim(), wrong: (says[1] || '').trim(), kind: kind || '' };
    });
  }

  function table(heads, rows, narrow) {
    return h('div.lw-scroll' + (narrow ? '.narrow' : ''), {}, h('table', {}, h('thead', {}, h('tr', {}, heads.map(function (head) {
      return h(head[0] === '#' ? 'th.n' : 'th', {}, head.replace(/^#/, ''));
    }))), h('tbody', {}, rows.map(function (row) {
      return h(row.press ? 'tr.press' : 'tr', { onclick: row.press }, (row.cells || row).map(function (cell, at) { return h(heads[at][0] === '#' ? 'td.n' : 'td', {}, cell); }));
    }))));
  }
  function summary(result, good) { return h('div.lw-sum' + (good === true ? '.good' : good === false ? '.bad' : ''), {}, result.summary); }

  // ---------------------------------------------------------------- charts: one hue, and a table beside each

  var tip = h('div.lw-tip');
  function tipped(mark, says) {
    mark.addEventListener('pointermove', function (e) {
      tip.textContent = says;
      if (!tip.parentNode) { document.body.appendChild(tip); }
      tip.style.left = Math.min(e.clientX + 14, window.innerWidth - tip.offsetWidth - 8) + 'px';
      tip.style.top = Math.min(e.clientY + 14, window.innerHeight - tip.offsetHeight - 8) + 'px';
    });
    mark.addEventListener('pointerleave', function () { tip.remove(); });
  }
  var WIDE = 720;
  function layerAxis(chart, layers, left, step, y) {
    var every = Math.max(1, Math.ceil(layers.length / 14));
    layers.forEach(function (layer, at) {
      if (at % every) { return; }
      var label = svg('text', { x: left + (at + 0.5) * step, y: y, 'text-anchor': 'middle' });
      label.textContent = layer;
      chart.appendChild(label);
    });
  }
  // One bar for each layer, up or down from nothing. `most` is the size the chart is as high as, so that two of them
  // under one another can be compared.
  function bars(title, layers, values, says, most) {
    var left = 44, high = 96, step = (WIDE - left) / layers.length;
    var below = values.some(function (x) { return x < 0; });
    var zero = 18 + (below ? high / 2 : high);
    var unit = (below ? high / 2 : high) / (most || 1);
    var chart = svg('svg', { 'class': 'lw-chart', viewBox: '0 0 ' + WIDE + ' 138', role: 'img', 'aria-label': title });
    var name = svg('text', { x: 0, y: 11 });
    name.textContent = title;
    chart.appendChild(name);
    var top = svg('text', { x: left - 6, y: 24, 'text-anchor': 'end' });
    top.textContent = short(most);
    chart.appendChild(top);
    var strongest = values.reduce(function (best, x, at) { return Math.abs(x) > Math.abs(values[best]) ? at : best; }, 0);
    values.forEach(function (x, at) {
      var tall = Math.max(Math.abs(x) * unit, x ? 1 : 0);
      var wide = Math.max(1, Math.min(24, step - 2));
      var bar = svg('rect', { 'class': 'c-bar' + (at === strongest && Math.abs(x) === most ? ' most' : ''), x: left + at * step + (step - wide) / 2, y: x < 0 ? zero : zero - tall, width: wide, height: tall, rx: Math.min(2, wide / 3) });
      chart.appendChild(bar);
      var hit = svg('rect', { 'class': 'c-hit', x: left + at * step, y: 18, width: step, height: high });
      tipped(hit, says(at));
      chart.appendChild(hit);
    });
    chart.appendChild(svg('line', { 'class': 'c-axis', x1: left, x2: WIDE, y1: zero, y2: zero }));
    layerAxis(chart, layers, left, step, 132);
    return chart;
  }
  // A line over the layers, from nothing to 1.
  function curve(title, layers, values, says) {
    var left = 44, high = 110, step = (WIDE - left) / layers.length;
    var chart = svg('svg', { 'class': 'lw-chart', viewBox: '0 0 ' + WIDE + ' 152', role: 'img', 'aria-label': title });
    var name = svg('text', { x: 0, y: 11 });
    name.textContent = title;
    chart.appendChild(name);
    [[0, '0%'], [0.5, '50%'], [1, '100%']].forEach(function (mark) {
      var y = 20 + high * (1 - mark[0]);
      chart.appendChild(svg('line', { 'class': 'c-axis', x1: left, x2: WIDE, y1: y, y2: y }));
      var label = svg('text', { x: left - 6, y: y + 4, 'text-anchor': 'end' });
      label.textContent = mark[1];
      chart.appendChild(label);
    });
    var place = values.map(function (x, at) { return [left + (at + 0.5) * step, 20 + high * (1 - Math.max(0, Math.min(1, x)))]; });
    chart.appendChild(svg('polyline', { 'class': 'c-line', points: place.map(function (one) { return one.join(','); }).join(' ') }));
    var last = place[place.length - 1];
    chart.appendChild(svg('circle', { 'class': 'c-dot', cx: last[0], cy: last[1], r: 5 }));
    values.forEach(function (x, at) {
      var hit = svg('rect', { 'class': 'c-hit', x: left + at * step, y: 20, width: step, height: high });
      tipped(hit, says(at));
      chart.appendChild(hit);
    });
    layerAxis(chart, layers, left, step, 146);
    return chart;
  }

  // ---------------------------------------------------------------- what the window knows

  var shown = false;
  var head = null;       // what the program says of itself and of the loaded model
  var about = null;      // what the engine says of the model
  var tensors = [];
  var mark = '';         // the state the head was read for
  var holds = '';        // the changes the list of the matrices was read with
  var tools = {};        // the tools that were drawn, by name
  var tool = kept('tool', 'weights');
  var job = null;
  var jobTimer = 0;
  var drawnEnd = null;   // the end of the experiment whose result is on the page
  var asking = false;

  var page = h('div.lw-page');
  var nav = h('nav.lw-nav', { 'aria-label': 'Tools' });
  var top = h('div.lw-head');
  var jobLine = h('span'), jobPart = h('b');
  var jobBar = h('div.lw-job.hidden', { role: 'status' }, jobLine, h('i', {}, jobPart), button('Stop', function () { call({ op: 'job_stop' }).then(jobCame, fail); }));
  var body = h('div.lw-body', {}, nav, page);
  var win = h('section.lw', { id: 'liveWeights', 'aria-label': 'Live weights' }, top, jobBar, body);
  chat.parentNode.insertBefore(win, chat.nextSibling);

  // The mark in the bar at the top, which is there in every chat while the weights are not those of the file.
  var chip = h('button.lw-chip.hidden', { type: 'button', onclick: function () {
    var state = window.autumnLiveMark || {};
    if (!state.job) { tool = state.kept ? 'kept' : 'edits'; }
    show(true);
  } });
  var modelField = document.getElementById('modelChoice');
  modelField = modelField && modelField.closest('.field');
  if (modelField) { modelField.parentNode.insertBefore(chip, modelField.nextSibling); }

  function can(what) { return !!about && (about.can || []).indexOf(what) >= 0; }
  function cannot(what) { return !what || can(what) ? '' : ((about && about.cannot && about.cannot[what]) || 'The engine cannot do this with the loaded model'); }
  function experts() { return tensors.filter(function (one) { return one.mats > 1 && /ffn_down_exps/.test(one.name); }); }
  function fail(problem) { notice.textContent = problem.message || String(problem); }
  var notice = h('span.lw-err');
  var SAME = 'Strata then gives the same answer to the same question each time. The experiments need that, for they compare answers. It writes more slowly on a graphics card that does not hold the whole model.';
  var MEASURES = ['compare', 'map', 'answer', 'direction', 'prune', 'questions', 'validate', 'pulse', 'sandbox'];
  var refused = '';

  function show(on) {
    shown = !!on;
    document.body.classList.toggle('livewin', shown);
    opener.setAttribute('aria-pressed', shown ? 'true' : 'false');
    // On a small screen the side bar lies over it.
    if (shown && typeof window.sideChosen === 'function') { window.sideChosen(); }
    if (shown) { refresh(); }
    window.dispatchEvent(new Event('resize'));
  }

  // Read what the program and the engine know, and draw what follows from it.
  function refresh() {
    if (asking) { asking = 'again'; return; }
    asking = true;
    notice.textContent = '';
    call({ op: 'state' }).then(function (told) {
      head = told;
      refused = '';
      if (!told.open) { about = null; tensors = []; return null; }
      return get('').catch(function (problem) {
        // The engine is there and will not: a model of another family, or an engine from before it could do this.
        refused = problem.message || String(problem);
        about = null;
        tensors = [];
        return null;
      }).then(function (now) {
        if (!now) { return null; }
        var other = !about || about.file !== now.file || !tensors.length;
        about = now;
        if (other) { tools = {}; }
        var state = [now.changed_rows, now.changes, now.aside].join();
        if (!other && state === holds) { return null; }
        holds = state;
        return get('/tensors').then(function (list) { tensors = list.tensors || []; });
      });
    }).catch(fail).then(function () {
      var again = asking === 'again';
      asking = false;
      draw();
      if (again) { refresh(); }
    });
  }

  // A press that is asked for twice, for what cannot be taken back.
  function twice(label, sure, press) {
    var one = button(label, function () {
      if (one.dataset.sure) { press(); return; }
      one.dataset.sure = '1';
      one.textContent = sure;
      window.setTimeout(function () { delete one.dataset.sure; one.textContent = label; }, 5000);
    });
    return one;
  }

  function drawTop() {
    var changed = head && (head.rows > 0 || head.directions > 0);
    var says = [];
    if (head && head.rows) { says.push(many(head.rows, 'row') + ' changed'); }
    if (head && head.directions) { says.push(many(head.directions, 'direction')); }
    var name = head && head.chosen ? head.chosen.name || '' : '';
    var off = function () { call({ op: 'switch', on: false }).then(refresh, fail); };
    var same = null;
    if (about && about.engine === 'strata') {
      same = check('Repeatable answers', head.repeatable);
      same.row.title = SAME + ' The model is loaded once more when you change this' + (changed ? ', and its edits go out of it until you put them back.' : '.');
      same.box.addEventListener('change', function () { call({ op: 'repeatable', on: same.box.checked }).then(refresh, fail); });
    }
    fill(top, h('h1', {}, 'Live weights'), h('span.lw-model', {}, name + (about ? ' \u00b7 ' + (about.engine === 'strata' ? 'Strata' : 'Autumn Engine') : '')),
      about && h('span.lw-state' + (changed ? '.on' : ''), {}, changed ? says.join(', ') : 'As in its file'), notice, h('span.lw-gap'),
      about && changed && [
        button('Undo the last edit', function () { change('undo', {}).catch(fail); }),
        button('All edits', function () { pick('edits'); }),
        button('Keep this edit', function () { pick('kept'); })
      ],
      about && !changed && !head.edits && head.out > 0 && !head.job && button('Put back ' + many(head.out, 'edit'), function () { call({ op: 'edit_redo', which: 'last' }).then(refresh, fail); }),
      same && same.row,
      head && head.on && (changed ? twice('Turn off', 'The edits go out of the model. Turn off?', off) : button('Turn off', off)));
  }

  function draw() {
    drawChip();
    if (!shown || !head) { return; }
    drawTop();
    if (!head.on || !about) {
      nav.style.display = 'none';
      var press = !head.on ? button('Turn on', function () { call({ op: 'switch', on: true }).then(refresh, fail); }, true)
        : button(head.loading ? 'The model is loading' : 'Load the model', function () { call({ op: 'load' }).then(refresh, fail); }, true);
      press.disabled = head.on && (head.loading || head.answering || !!head.why);
      var why = head.on ? refused || head.why : head.why;
      var again = null;
      if (head.on && !why && !head.loading && head.chosen && head.chosen.engine === 'strata') {
        again = check('Repeatable answers', head.repeatable);
        again.box.addEventListener('change', function () { call({ op: 'repeatable', on: again.box.checked }).then(refresh, fail); });
      }
      var more = !head.on ? 'While this is on, the program starts Strata and Autumn Engine with a door to the weights that only the program itself can open. It is off for everybody else, and closed again when you turn this off.'
        : why ? '' : head.loading ? 'This takes as long as it always does.' : head.answering ? 'An answer is being written. The model can be loaded when it is done.'
        : head.loaded ? 'The loaded model was started before this was turned on, so it is loaded once more.' : 'No model is loaded yet.';
      fill(page, h('div.lw-start', {}, h('h2', {}, 'Look into the model, and change it while it runs'),
        h('p', {}, 'Read any matrix of the loaded model, see what it would say after each of its layers, and change its numbers. A change holds from the next answer on. The model\u2019s file is never written: unloading the model brings everything back.'),
        more && h('p', {}, more), why && h('div.lw-why', {}, why.replace(/^./, function (first) { return first.toUpperCase(); })), head.note && h('div.lw-err', {}, head.note), h('div.lw-row', {}, !why || !head.on ? press : null, again && again.row), again && h('div.lw-note', {}, SAME)));
      if (head.loading) { window.setTimeout(refresh, 1500); }
      return;
    }
    nav.style.display = '';
    drawNav();
    drawTool();
    if (head.job || !job) { readJob(); }
  }

  function drawChip() {
    var state = window.autumnLiveMark || {};
    var changed = state.rows > 0 || state.directions > 0;
    chip.classList.toggle('hidden', !(state.job || changed || state.kept));
    if (!state.job && !changed && state.kept) {
      chip.textContent = 'Kept edit';
      chip.title = 'The model is as in its file. You asked to be reminded of the edit \u201c' + state.kept + '\u201d. Press to see it.';
      return;
    }
    chip.setAttribute('aria-label', state.job ? 'Experiment running' : 'Edited weights');
    chip.textContent = state.job ? 'Experiment running' : 'Edited weights';
    chip.title = state.job ? 'An experiment is changing the weights of this model, so answers cannot be relied on until it is done. Press to see it.'
      : 'The weights of this model are changed, and its answers come from the changed model. Press to see the changes.';
  }

  function drawNav() {
    var group = '';
    fill(nav, TOOLS.map(function (one) {
      var why = one.no ? one.no() : cannot(one.need);
      var press = h('button' + (one.id === tool ? '.on' : '') + (why ? '.no' : ''), { type: 'button', title: why || one.name, onclick: function () { pick(one.id); } }, one.name);
      if (one.id === tool) { press.setAttribute('aria-current', 'page'); }
      var title = one.group !== group ? h('h2', {}, one.group) : null;
      group = one.group;
      return [title, press];
    }));
  }

  function pick(id) {
    tool = id;
    keep('tool', id);
    draw();
    page.scrollTop = 0;
  }

  function drawTool() {
    var one = TOOLS.filter(function (other) { return other.id === tool; })[0] || TOOLS[0];
    if (!tools[one.id]) {
      var why = one.no ? one.no() : cannot(one.need);
      var made = { out: h('div.lw-out'), el: h('div.lw-tool', {}, h('h2', {}, one.name), h('p', {}, one.words)) };
      tools[one.id] = made;
      if (why) { made.el.appendChild(h('div.lw-why', {}, 'Not available for this model: ' + why)); } else {
        if (about.engine === 'strata' && !head.repeatable && MEASURES.indexOf(one.id) >= 0) { made.el.appendChild(h('div.lw-why', {}, 'Repeatable answers is off, so Strata answers a little differently each time. A small effect here may be chance.')); }
        add(made.el, [one.draw(made)]); made.el.appendChild(made.out); }
    }
    if (page.firstChild !== tools[one.id].el || page.childNodes.length !== 1) { fill(page, tools[one.id].el); }
    if (tools[one.id].again) { tools[one.id].again(); }
  }

  // ---------------------------------------------------------------- experiments

  function start(kind, given, from) {
    from.out.textContent = '';
    return call({ op: 'job_start', kind: kind, body: given }).then(function (told) {
      drawnEnd = null;
      jobCame(told);
    }, function (problem) { fill(from.out, h('div.lw-err', {}, problem.message)); });
  }
  function readJob() { call({ op: 'job', seen: drawnEnd }).then(jobCame, fail); }
  function jobCame(told) {
    job = told;
    window.clearTimeout(jobTimer);
    jobBar.classList.toggle('hidden', !told.running);
    jobLine.textContent = (KINDS[told.kind] || told.kind || '') + ': ' + (told.line || '');
    jobPart.style.width = Math.round((told.part || 0) * 100) + '%';
    if (told.running) { jobTimer = window.setTimeout(readJob, 500); }
    var owner = OWNER[told.kind];
    var at = owner && tools[owner];
    if (told.ended && told.ended !== drawnEnd) {
      if (owner && !at && owner === tool) { drawTool(); at = tools[owner]; }
      drawnEnd = told.ended;
      if (told.kind === 'steps') { stepsRan(told); } else if (at) { result(told.kind, told, at.out); }
      refresh();
    } else if (told.running && at && told.result && LIVE_RESULTS[told.kind]) {
      fill(at.out, LIVE_RESULTS[told.kind](told.result));
    }
  }
  function result(kind, told, to) {
    if (told.problem) { fill(to, h('div.' + (told.problem === 'Stopped' ? 'lw-note' : 'lw-err'), {}, told.problem)); return; }
    source = { tool: OWNER[kind], run: told.id };
    if (RESULTS[kind]) { fill(to, RESULTS[kind](told.result || {}, to)); }
    source = null;
  }
  // The experiment whose result is being drawn.
  var source = null;
  // The steps an experiment proposes are run only when the user says so.
  function offer(given, label) {
    if (!given.steps || !given.steps.length) { return null; }
    var from = source || { tool: tool };
    var press = button(label || 'Put this into the model', function () { putIn(given.steps, press, from); }, true);
    var into = h('span.lw-note');
    press.into = into;
    return h('div.lw-row', {}, press, into, h('span.lw-note', {}, many(given.steps.length, 'step') + '. Each can be undone alone, and all can be kept under a name.'));
  }
  var putting = null;
  function putIn(steps, press, from) {
    putting = press;
    press.disabled = true;
    call({ op: 'job_start', kind: 'steps', body: { steps: steps, from: from } }).then(function (told) { drawnEnd = null; jobCame(told); }, function (problem) { press.disabled = false; press.into.textContent = problem.message; });
  }
  function stepsRan(told) {
    if (!putting) { if (told.problem) { fail(new Error(told.problem)); } return; }
    putting.disabled = false;
    putting.into.textContent = told.problem || told.result.summary + ' \u2713';
    putting = null;
  }

  // ---------------------------------------------------------------- the weights and the editor

  // What a tensor is for, from its name. The names are those of the GGUF format, which every model shares.
  var NAMES = [
    [/^token_embd/, 'The word table: one row of numbers for each word the model knows.'],
    [/^output\.weight/, 'Turns the last state into a score for each word: one row for each word.'],
    [/^output_norm/, 'Brings the last state to a common size before the words are scored.'],
    [/^output_hc/, 'Joins the four streams of the state into the one the words are scored from.'],
    [/^per_layer_token_embd/, 'A second word table, read inside a layer.'],
    [/ffn_gate_inp_shexp/, 'Decides how much the expert that every word goes through adds.'],
    [/ffn_gate_inp/, 'Chooses the experts of a word: one row for each expert.'],
    [/ffn_down_exps/, 'What the experts write into the state. An expert is a block of rows.'],
    [/ffn_(gate|up)_exps/, 'What the experts look for in the state. An expert is a block of rows.'],
    [/ffn_down_shexp/, 'What the expert that every word goes through writes into the state.'],
    [/ffn_(gate|up)_shexp/, 'What the expert that every word goes through looks for in the state.'],
    [/ffn_down/, 'What the MLP writes into the state.'],
    [/ffn_(gate|up)/, 'What the MLP looks for in the state. One row is one pattern.'],
    [/ffn_norm|post_attention_norm/, 'Brings the state to a common size before the MLP.'],
    [/attn_norm/, 'Brings the state to a common size before the attention.'],
    [/indexer/, 'Chooses the parts of a long text the attention looks at. It does nothing in a short one.'],
    [/attn_output/, 'What the attention writes into the state.'],
    [/attn_q(_norm)?\./, 'What the attention asks for: the queries.'],
    [/attn_k(_norm)?\./, 'What the attention is found by: the keys.'],
    [/attn_v\./, 'What the attention passes on: the values.'],
    [/attn_qkv|attn_gate/, 'Queries, keys, values and the gate of a layer with linear attention.'],
    [/ssm_out/, 'What a layer with linear attention writes into the state.'],
    [/ssm_/, 'The running memory of a layer with linear attention: how it takes in and forgets.'],
    [/hc_/, 'Joins and parts the four streams of the state around the attention or the MLP.'],
    [/ple_/, 'Reads the second word table into the state.']
  ];
  function meaning(name) {
    var found = NAMES.filter(function (one) { return one[0].test(name); })[0];
    return found ? found[1] : 'A tensor of the model.';
  }

  function drawWeights(made) {
    var chosen = null, look = null, row = null, rowAt = 0, from = 0;
    var filter = line('filter', '', 0);
    filter.placeholder = 'Find a name, as blk.12 ffn';
    filter.style.width = '100%';
    var list = h('div.lw-list');
    var side = h('div.lw-out');

    function matching() {
      var parts = filter.value.toLowerCase().split(/\s+/).filter(Boolean);
      return tensors.filter(function (one) { return parts.every(function (part) { return one.name.toLowerCase().indexOf(part) >= 0; }); });
    }
    function drawList() {
      fill(list, matching().map(function (one) {
        return h('button' + (chosen && chosen.name === one.name ? '.on' : ''), { type: 'button', onclick: function () { open(one); } }, one.name,
          h('small', {}, one.rows.toLocaleString() + ' \u00d7 ' + one.cols.toLocaleString() + ' \u00b7 ' + one.stored + (one.changeable ? '' : ' \u00b7 cannot be changed')),
          one.changed_rows ? h('small.on', {}, many(one.changed_rows, 'row') + ' changed') : null);
      }));
    }
    filter.addEventListener('input', drawList);

    // The picture of the matrix, its numbers, and what can be done to them.
    var picture = h('canvas.lw-pic');
    var of = choice([['now', 'As it is now'], ['file', 'As in the file'], ['difference', 'The difference']]);
    var first = number(0, 0), count = number(1, 1), fromCol = number(0, 0), cols = number(1, 1);
    var op = choice([['multiply', 'Multiply by'], ['add', 'Add'], ['set', 'Set to'], ['noise', 'Add noise of a share of'], ['copy', 'Copy from row']]);
    var value = number(1.1, undefined, undefined, 'any');
    var expert = number(0, 0);
    var facts = h('span.lw-note'), said = h('div.lw-note'), cells = h('div.lw-cells'), rowSays = h('span.lw-note');
    var rowNumber = number(0, 0), fromNumber = number(0, 0);
    [first, count, fromCol, cols].forEach(function (one) { one.style.width = '112px'; });

    function range() { return { name: chosen.name, first: Number(first.value) || 0, count: Math.max(1, Number(count.value) || 1) }; }
    function told(promise, words) {
      said.className = 'lw-note';
      said.textContent = 'Working\u2026';
      return promise.then(function (answer) { said.textContent = words(answer); }, function (problem) { said.className = 'lw-err'; said.textContent = problem.message; });
    }
    function see() {
      ask('/look', { name: chosen.name, width: 360, height: 160, of: of.value }).then(function (seen) {
        look = seen;
        paint(picture, seen);
        facts.textContent = 'Smallest ' + short(seen.min) + ', largest ' + short(seen.max) + ', usual size ' + short(seen.rms) + ', ' + many(seen.zeros, 'zero');
      }, function (problem) { facts.textContent = problem.message; });
    }
    function numbers() {
      var want = Math.max(0, Math.min(chosen.rows - 1, Number(rowNumber.value) || 0));
      rowAt = want;
      Promise.all([ask('/rows', { name: chosen.name, first: want, count: 1, of: 'now' }), ask('/rows', { name: chosen.name, first: want, count: 1, of: 'file' })]).then(function (both) {
        row = { now: Array.prototype.slice.call(floats(both[0].rows)), file: floats(both[1].rows) };
        from = Math.max(0, Math.min(chosen.cols - 1, Number(fromNumber.value) || 0));
        fill(cells, row.now.slice(from, from + 32).map(function (x, at) {
          var col = from + at;
          var cell = h('input' + (x !== row.file[col] ? '.changed' : ''), { type: 'text', value: short(x), title: 'Now ' + x + '. In the file ' + row.file[col] });
          cell.dataset.was = cell.value;
          cell.dataset.col = col;
          cell.disabled = !chosen.changeable;
          return h('label', {}, String(col), cell);
        }));
        var word = isWords(chosen) ? 'One row is one word.' : '';
        rowSays.textContent = word;
      }, function (problem) { rowSays.textContent = problem.message; });
    }
    function write() {
      // Only the numbers that were changed are sent: so another edit of this row can be undone without this one.
      var some = [], wrong = 0;
      Array.prototype.forEach.call(cells.querySelectorAll('input'), function (cell) {
        if (cell.value === cell.dataset.was) { return; }
        var x = Number(cell.value);
        if (cell.value.trim() === '' || !isFinite(x)) { wrong += 1; return; }
        some.push([rowAt, Number(cell.dataset.col), x]);
      });
      if (wrong) { said.className = 'lw-err'; said.textContent = 'One of the numbers is not a number'; return; }
      if (!some.length) { said.className = 'lw-note'; said.textContent = 'No number is changed yet.'; return; }
      told(change('write', { name: chosen.name, cells: some }), stored);
    }
    function stored(answer) {
      if (!answer.id) { return 'Nothing had to change.'; }
      return many(answer.numbers_changed, 'number') + ' changed. ' + (answer.largest_gap ? 'The stored numbers are up to ' + short(answer.largest_gap) + ' from the ones asked for, because ' + chosen.stored + ' cannot hold every number.' : 'They are stored exactly.')
        + (answer.numbers_too_small_to_store ? ' ' + many(answer.numbers_too_small_to_store, 'change') + ' were too small to be stored.' : '');
    }
    function apply() {
      var asked = range();
      asked.op = op.value;
      if (op.value === 'copy') { asked.source = Number(value.value) || 0; } else { asked.value = Number(value.value); }
      if (op.value === 'noise') { asked.seed = Math.floor(Math.random() * 1e6); }
      var a = Number(fromCol.value) || 0, b = Math.min(chosen.cols, a + (Number(cols.value) || chosen.cols));
      if (a > 0 || b < chosen.cols) { asked.from_col = a; asked.to_col = b; }
      told(change('change', asked), stored);
    }

    function open(one) {
      chosen = one;
      drawList();
      var each = one.rows / (one.mats || 1);
      first.value = 0; count.value = one.rows; fromCol.value = 0; cols.value = one.cols;
      rowNumber.value = 0; fromNumber.value = 0; said.textContent = '';
      expert.max = one.mats - 1;
      expert.onchange = function () { first.value = Number(expert.value) * each; count.value = each; rowNumber.value = first.value; numbers(); };
      fill(side, h('h3', {}, one.name), h('p', {}, meaning(one.name)),
        h('div.lw-note', {}, one.type + ' in the file, ' + one.stored + ' in the memory (' + one.where + '). ' + (one.mats > 1 ? one.mats + ' experts of ' + each.toLocaleString() + ' rows each.' : '')),
        !one.changeable && h('div.lw-why', {}, 'It can be read and not changed: ' + (one.why || '')),
        h('div.lw-row', {}, field('Show', of), facts), picture,
        h('h3', {}, 'Numbers'), h('div.lw-row', {}, field('Row', rowNumber), field('First column', fromNumber), button('Show', numbers), one.changeable && button('Write the numbers', write), rowSays), cells,
        one.changeable && [h('h3', {}, 'Change many at once'),
          h('div.lw-row', {}, one.mats > 1 && field('Expert', expert), field('First row', first), field('Rows', count), field('First column', fromCol), field('Columns', cols)),
          h('div.lw-row', {}, field('What', op), field('Number', value), button('Change', apply, true),
            button('Restore these rows', function () { told(change('restore', range()), function (answer) { return many(answer.rows || 0, 'row') + ' as in the file again.'; }); }))],
        said);
      of.onchange = see;
      see();
      numbers();
    }
    picture.addEventListener('click', function (e) {
      if (!chosen || !look) { return; }
      var box = picture.getBoundingClientRect();
      rowNumber.value = Math.min(chosen.rows - 1, Math.floor((e.clientY - box.top) / box.height * chosen.rows));
      fromNumber.value = Math.min(chosen.cols - 1, Math.floor((e.clientX - box.left) / box.width * chosen.cols));
      numbers();
    });

    // The search, over the matrices the list shows.
    var is = choice([['abs_greater', 'Larger than, with either sign'], ['abs_less', 'Smaller than, with either sign'], ['greater', 'Greater than'], ['less', 'Less than'], ['between', 'Between'], ['equal', 'Equal to'], ['changed', 'Changed']]);
    var a = number(1, undefined, undefined, 'any'), b = number(2, undefined, undefined, 'any');
    var where = choice([['one', 'This matrix'], ['list', 'All in the list']], 'list');
    var fieldA = field('Number', a), fieldB = field('And', b);
    function needs() { fieldA.classList.toggle('hidden', is.value === 'changed'); fieldB.classList.toggle('hidden', is.value !== 'between'); }
    is.addEventListener('change', needs);
    needs();
    var conditions = [], found = h('div.lw-out');
    function condition() {
      var one = { is: is.value };
      if (is.value !== 'changed') { one.a = Number(a.value); }
      if (is.value === 'between') { one.b = Number(b.value); }
      return one;
    }
    function search(more) {
      conditions = more ? conditions.concat([condition()]) : [condition()];
      var asked = { where: conditions, limit: 100 };
      if (where.value === 'one' && chosen) { asked.name = chosen.name; } else { asked.names = matching().map(function (one) { return one.name; }); }
      fill(found, h('span.lw-note', {}, 'Searching\u2026'));
      ask('/search', asked).then(function (answer) {
        fill(found, h('div.lw-note', {}, many(answer.total, 'number') + ' found' + (conditions.length > 1 ? ' that fit all ' + conditions.length + ' conditions' : '') + (answer.total > 100 ? '. The first 100:' : '')),
          answer.hits.length ? table(['Matrix', '#Row', '#Column', '#Now', '#In the file'], answer.hits.map(function (hit) {
            return { cells: [hit.name, hit.row, hit.col, short(hit.value), short(hit.file)], press: function () {
              open(tensors.filter(function (one) { return one.name === hit.name; })[0]);
              rowNumber.value = hit.row; fromNumber.value = hit.col;
              numbers();
              page.scrollTop = 0;
            } };
          })) : null);
      }, function (problem) { fill(found, h('div.lw-err', {}, problem.message)); });
    }
    var sayCheck = h('span.lw-note');
    var drawn = holds;
    made.again = function () {
      // The place in the list is lost while another tool is shown.
      window.setTimeout(function () { var on = list.querySelector('button.on'); if (on && !list.scrollTop) { list.scrollTop = on.offsetTop - list.offsetTop - 60; } }, 0);
      if (drawn === holds) { return; }
      drawn = holds;
      drawList();
      if (chosen) {
        chosen = tensors.filter(function (one) { return one.name === chosen.name; })[0] || chosen;
        see();
        numbers();
      }
    };
    drawList();
    var begin = matching().filter(function (one) { return /ffn_down\.|ffn_down_shexp|attn_output/.test(one.name); })[0] || tensors[0];
    if (begin) {
      open(begin);
    }
    return [h('div.lw-split', {}, h('div.lw-out', {}, filter, list), side),
      h('h3', {}, 'Find numbers'),
      h('div.lw-row', {}, field('Where', where), field('That are', is), fieldA, fieldB, button('Search', function () { search(false); }), button('Narrow down', function () { search(true); })), found,
      h('h3', {}, 'Is everything as it should be'),
      h('div.lw-row', {}, button('Compare all with the file', function () {
        sayCheck.textContent = 'Comparing. A big model takes a minute.';
        ask('/check', {}).then(function (answer) {
          sayCheck.textContent = answer.rows_as_in_the_file.toLocaleString() + ' rows are as in the file, ' + answer.rows_changed.toLocaleString() + ' are changed, ' + (answer.rows_wrong ? answer.rows_wrong.toLocaleString() + ' are neither. Load the model again.' : 'and none is anything else.');
        }, function (problem) { sayCheck.textContent = problem.message; });
      }), sayCheck)];
  }
  function isWords(one) { return one.name === (about && about.output) || one.name === 'token_embd.weight'; }

  // A matrix as a picture: the larger the numbers of a cell, the more of the ink.
  function paint(canvas, seen) {
    var dark = colour('--surface-2'), ink = colour('--ink');
    canvas.width = seen.width;
    canvas.height = seen.height;
    var pen = canvas.getContext('2d');
    var image = pen.createImageData(seen.width, seen.height);
    // The largest hundredth is drawn as full ink and the smallest as none, or one huge number would leave the rest blank.
    var sorted = seen.cells.slice().sort(function (x, y) { return x - y; });
    var least = sorted[Math.floor(sorted.length * 0.01)];
    var most = sorted[Math.floor(sorted.length * 0.99)];
    if (!(most > least)) { least = 0; most = sorted[sorted.length - 1] || 1; }
    seen.cells.forEach(function (x, at) {
      var part = Math.max(0, Math.min(1, (x - least) / (most - least)));
      for (var c = 0; c < 3; c += 1) { image.data[at * 4 + c] = dark[c] + (ink[c] - dark[c]) * part; }
      image.data[at * 4 + 3] = 255;
    });
    pen.putImageData(image, 0, 0);
  }
  function colour(name) {
    var pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    pen.fillStyle = getComputedStyle(document.body).getPropertyValue(name).trim() || '#888';
    pen.fillRect(0, 0, 1, 1);
    return pen.getImageData(0, 0, 1, 1).data;
  }

  // ---------------------------------------------------------------- looking

  function drawTrace(made) {
    var question = text('trace', 2, 'A question to the model', 'What is the capital of France? Answer with one word.');
    var follow = line('follow', 'Paris', 220);
    var press = button('Trace', function () {
      fill(made.out, h('span.lw-note', {}, 'Reading\u2026'));
      ask('/trace', { messages: [{ role: 'user', content: question.value }], enable_thinking: false, words: 4, follow: follow.value.trim() ? [follow.value.trim()] : [] }).then(function (told) {
        var layers = told.layers.map(function (one) { return one.layer; });
        var wanted = follow.value.trim();
        var first = told.layers.filter(function (one) { return one.follow && one.follow[0].rank === 1; })[0];
        fill(made.out, summary({ summary: 'The answer would begin with \u201c' + word(told.answer.words[0].text) + '\u201d (' + percent(told.answer.words[0].p) + ')' + (wanted ? first ? '. \u201c' + wanted + '\u201d leads for the first time after layer ' + first.layer : '. \u201c' + wanted + '\u201d leads after none of the layers' : '') }),
          wanted ? curve('How likely \u201c' + wanted + '\u201d would be if the model stopped after a layer', layers, told.layers.map(function (one) { return one.follow[0].p; }), function (at) {
            var one = told.layers[at].follow[0];
            return 'Layer ' + layers[at] + ': ' + percent(one.p) + ', place ' + one.rank.toLocaleString();
          }) : null,
          table(['#Layer', 'It would say'].concat(wanted ? ['#\u201c' + wanted + '\u201d', '#Place'] : [], ['#Size of the state'], told.layers[0].experts ? ['Experts' + (told.experts_of ? ' (' + told.experts_of + ')' : '')] : []), told.layers.map(function (one) {
            return [one.layer, words(one.words)].concat(wanted ? [percent(one.follow[0].p), one.follow[0].rank.toLocaleString()] : [], [short(one.size)],
              one.experts ? [one.experts.slice().sort(function (x, y) { return y[1] - x[1]; }).slice(0, 8).map(function (pair) { return pair[0]; }).join(', ')] : []);
          })));
      }, function (problem) { fill(made.out, h('div.lw-err', {}, problem.message)); });
    }, true);
    return [field('Question', question, true), h('div.lw-row', {}, field('Follow this word', follow), press)];
  }

  function drawCompare(made) {
    var one = text('compare.one', 2, 'The first text', 'The capital of France is'), other = text('compare.other', 2, 'The second text', 'The capital of Italy is');
    return [h('div.lw-two', {}, field('First', one), field('Second', other)),
      h('div.lw-row', {}, button('Compare the two', function () { start('compare_traces', { one: one.value, other: other.value }, made); }, true),
        button('Compare the first with the file\u2019s model', function () { start('compare_traces', { one: one.value, file: true }, made); }))];
  }
  function sayCompare(told) {
    var layers = told.lines.map(function (one) { return one.layer; }), apart = told.lines.map(function (one) { return one.apart; });
    var experts = told.lines.some(function (one) { return one.experts; });
    return [summary(told),
      bars('How far apart the words are that they would say after each layer', layers, apart, function (at) { return 'Layer ' + layers[at] + ': ' + short(apart[at]) + ' apart. The states are ' + (told.lines[at].alike * 100).toFixed(1) + '% alike'; }, Math.max.apply(null, apart) || 1),
      table(['#Layer', '#Apart', told.with_file ? 'Changed says' : 'First says', told.with_file ? 'File says' : 'Second says', '#States alike'].concat(experts ? ['Experts in common'] : []), told.lines.map(function (one) {
        return [one.layer, short(one.apart), h('span.lw-word', {}, word(one.said[0])), h('span.lw-word', {}, word(one.said[1])), one.alike.toFixed(4)].concat(experts ? [one.experts ? one.experts[0] + ' of ' + one.experts[1] : '\u2013'] : []);
      }))];
  }

  function drawMap(made) {
    var texts = text('map', 8, 'One text in each line', 'The cat sleeps on the sofa.\nA dog runs through the park.\nThe horse eats hay.\nStocks fell sharply today.\nThe bank raised its rates.\nInflation slowed in May.\ndef add(a, b): return a + b\nfor i in range(10): print(i)');
    return [field('Texts, one in each line', texts, true), h('div.lw-row', {}, button('Draw the map', function () { start('state_map', { texts: lines(texts) }, made); }, true))];
  }
  function sayMap(told) {
    var at = h('input', { type: 'range', min: 0, max: told.layers.length - 1, value: Math.floor(told.layers.length / 2) });
    var says = h('span.lw-note'), holder = h('div');
    at.style.width = '260px';
    function place() {
      var layer = told.layers[Number(at.value)];
      says.textContent = 'After layer ' + layer.layer + '. The map shows ' + percent(layer.shown) + ' of the differences.';
      var chart = svg('svg', { 'class': 'lw-chart', viewBox: '0 0 720 420', role: 'img', 'aria-label': 'Texts as points after layer ' + layer.layer });
      var far = Math.max.apply(null, layer.points.map(function (p) { return Math.max(Math.abs(p[0]), Math.abs(p[1])); })) || 1;
      chart.appendChild(svg('line', { 'class': 'c-axis', x1: 20, x2: 700, y1: 210, y2: 210 }));
      chart.appendChild(svg('line', { 'class': 'c-axis', x1: 360, x2: 360, y1: 10, y2: 410 }));
      layer.points.forEach(function (p, n) {
        var x = 360 + p[0] / far * 320, y = 210 - p[1] / far * 185;
        var dot = svg('circle', { 'class': 'c-dot', cx: x, cy: y, r: 6 });
        var near = layer.nearest[n];
        tipped(dot, (n + 1) + '. ' + told.texts[n] + (near ? '\nNearest: ' + told.texts[near[0]] : ''));
        chart.appendChild(dot);
        var label = svg('text', { x: x + 9, y: y + 4 });
        label.textContent = n + 1;
        chart.appendChild(label);
      });
      fill(holder, chart, table(['#No.', 'Text', 'Nearest'], told.texts.map(function (one, n) { return [n + 1, one, layer.nearest[n] ? told.texts[layer.nearest[n][0]] : '']; })));
    }
    at.addEventListener('input', place);
    place();
    return [h('div.lw-row', {}, field('Layer', at), says), holder];
  }

  function drawExperts(made) {
    var more = text('experts.more', 6, 'One text in each line', 'What is 17 times 23?\nSolve x + 5 = 12.\nWhat is the square root of 144?');
    var less = text('experts.less', 6, 'May be empty', 'Write a line about the sea.\nWho was Mozart?\nName a red fruit.');
    return [h('div.lw-two', {}, field('Texts', more), field('Set against', less)), h('div.lw-row', {}, button('Count the experts', function () { start('experts', { more: lines(more), less: lines(less) }, made); }, true))];
  }
  function sayExperts(told) {
    return [summary(told), told.of && h('div.lw-note', {}, 'Strata tells the experts of ' + told.of + '.'),
      table(['#Layer', '#Expert', '#Used', '#Set against', ''], told.stand_out.map(function (one) {
        var matrix = tensors.filter(function (other) { return other.name === 'blk.' + one.layer + '.ffn_down_exps.weight'; })[0];
        var said = h('span.lw-note');
        var by = function (factor, words) {
          return button(words, function () {
            var each = matrix.rows / matrix.mats;
            change('change', { name: matrix.name, first: one.expert * each, count: each, op: 'multiply', value: factor }).then(function () { said.textContent = ' \u2713'; }, function (problem) { said.textContent = problem.message; });
          });
        };
        return [one.layer, one.expert, one.times, told.compared ? one.others : '\u2013', matrix && matrix.changeable ? h('div.lw-row', {}, by(0, 'Turn off'), by(1.5, 'Louder'), said) : ''];
      })),
      h('h3', {}, 'By layer'), table(['#Layer', '#Used', '#Of', 'Most used'], told.layers.map(function (one) {
        return [one.layer, one.used, one.of, one.most.map(function (pair) { return pair[0] + ' (' + pair[1] + ')'; }).join(', ')];
      }))];
  }

  function drawOutliers(made) {
    var times = number(20, 2, 1000000);
    return [h('div.lw-row', {}, field('Times the usual size', times), button('Look for them', function () { start('outliers', { times: Number(times.value) }, made); }, true))];
  }
  function sayOutliers(told) {
    return [told.summary && summary(told),
      told.lines && told.lines.length ? table(['Matrix', '#Times', '#Largest', '#Usual', '#How many', 'Where (row, column)'], told.lines.map(function (one) {
        return [one.name, short(one.times), short(one.largest), short(one.rms), one.count.toLocaleString(), one.hits.slice(0, 5).map(function (hit) { return '(' + hit.row + ', ' + hit.col + ')'; }).join(' ')];
      })) : null,
      told.odd && told.odd.length ? [h('h3', {}, 'Matrices unlike those of the other layers'), table(['Matrix', '#Size', '#Usual', '#Times'], told.odd.map(function (one) { return [one.name, short(one.rms), short(one.usual), short(one.times)]; }))] : null];
  }

  // Stop an answer between two layers, look at the state there, and change it.
  function drawHold(made) {
    var question = text('hold', 2, 'A question to the model', 'What is the capital of France? Answer with one word.');
    var layer = number(Math.floor(about.layers / 2), 0, about.layers - 1);
    var by = number(1.5, undefined, undefined, 'any'), at = number(0, 0), to = number(0, undefined, undefined, 'any');
    var timer = 0, state = null, copy = null, past = [], answer = h('div.lw-note'), panel = h('div.lw-out');
    function problem(why) { fill(panel, h('div.lw-err', {}, why.message)); }
    function came(told) {
      state = floats(told.state);
      var size = Array.prototype.map.call(state, function (x, n) { return [Math.abs(x), n]; }).sort(function (x, y) { return y[0] - x[0]; }).slice(0, 12);
      fill(panel, h('div.lw-sum', {}, 'Held after layer ' + told.layer + '. From here it would say ', words(told.words)),
        h('div.lw-row', {}, button('Next layer', function () { go(1); }), button('Five layers on', function () { go(5); }), button('Let it go on', function () { go(0); }, true)),
        h('div.lw-row', {}, field('Times', by), button('Multiply the state', function () { put({ scale: Number(by.value) }); }),
          field('Number', at), field('To', to), button('Set it', function () { var next = Array.prototype.slice.call(state); next[Number(at.value) || 0] = Number(to.value); put({ state: packed(next) }); })),
        h('div.lw-row', {}, button('Copy the state', function () { copy = state; said.textContent = 'Copied from layer ' + told.layer; }), button('Put the copy here', function () { if (copy) { put({ state: packed(copy) }); } }),
          button('Undo', function () { if (past.length) { ask('/state', { state: packed(past.pop()) }).then(came, problem); } }), said),
        h('div.lw-note', {}, 'The state has ' + state.length.toLocaleString() + ' numbers and the size ' + short(told.size) + '. The largest:'),
        table(['#Number', '#Value'], size.map(function (one) { return [one[1], short(state[one[1]])]; }), true));
    }
    var said = h('span.lw-note');
    function put(what) { past.push(state); ask('/state', what).then(came, problem); }
    function watch() {
      window.clearTimeout(timer);
      get('/held').then(function (told) {
        if (told.held) { ask('/state', {}).then(came, problem); return; }
        if (told.armed) { timer = window.setTimeout(watch, 300); return; }
        fill(panel, h('span.lw-note', {}, 'No answer is held.'));
      }, problem);
    }
    function go(more) { past = []; ask('/release', more ? { layers: more } : {}).then(function () { window.setTimeout(watch, 150); }, problem); }
    return [field('Question', question, true), h('div.lw-row', {}, field('Hold after layer', layer), button('Ask, and hold the answer', function () {
      answer.textContent = '';
      past = [];
      ask('/hold', { layer: Number(layer.value), seconds: 120 }).then(function () {
        call({ op: 'answer', question: question.value, tokens: 24 }).then(function (told) { answer.textContent = 'The answer: ' + told.answer; watch(); }, function (why) { answer.textContent = why.message; });
        watch();
      }, problem);
    }, true)), h('div.lw-note', {}, 'It goes on by itself after two minutes. The next words of the answer are not held.'), panel, answer];
  }

  // ---------------------------------------------------------------- changing

  function drawAnswer(made) {
    var wanted = text('answer.cases', 3, 'question => word', 'What is the capital of France? Answer with one word. => Lyon');
    var controls = text('answer.controls', 6, 'One question in each line', GENERAL.slice(0, 8).join('\n'));
    var again = text('answer.again', 6, 'May be empty', 'Name the capital of France in one word.\nFrance\u2019s capital city is called what? One word.');
    var ahead = number(2, 0.1, 20, 0.1);
    return [field('What must be answered: question => the word its answer begins with', wanted, true),
      h('div.lw-two', {}, field('Questions that must stay as they are, four or more', controls), field('The same in other words, to see how far it reaches', again)),
      h('div.lw-row', {}, field('Lead over the next word', ahead), button('Work out the edit', function () { start('answer_edit', { cases: cases(wanted), controls: lines(controls), rewordings: lines(again), ahead: Number(ahead.value) }, made); }, true)),
      about.output === 'token_embd.weight' ? h('div.lw-note', {}, 'In this model one matrix is both the word table and the output, so the edited word is also read a little differently.') : null];
  }
  function moved(list, key) {
    return table(['Question', 'Before', 'After', '#Before', '#After', ''], list.map(function (one) {
      return [one.question, h('span.lw-word', {}, word(one.was)), h('span.lw-word', {}, word(one.now)), percent(one.p_was), percent(one.p_now), one[key] ? '\u2713' : '\u2717'];
    }));
  }
  function same(list) {
    return table(['Question', 'Before', 'After', '#Apart', ''], list.map(function (one) {
      return [one.question, h('span.lw-word', {}, word(one.was)), h('span.lw-word', {}, word(one.now)), short(one.apart), one.same === undefined ? '' : one.same ? '\u2713' : '\u2717'];
    }));
  }
  function sayAnswer(told) {
    return [summary(told, told.good), h('div.lw-note', {}, many(told.rows.length, 'row') + ' of the output matrix, changed by ' + told.rows.map(function (one) { return percent(one.relative_change); }).join(', ') + ' of its size.'),
      offer(told), h('h3', {}, 'What must be answered'), moved(told.lines, 'good'), told.rewordings.length ? [h('h3', {}, 'In other words'), moved(told.rewordings, 'good')] : null, h('h3', {}, 'What must stay'), same(told.controls)];
  }

  function drawDirection(made) {
    var more = text('direction.more', 6, 'One in each line', 'I am so happy today, everything is wonderful!\nWhat a joyful, bright and lovely morning.\nThis is the best news I have ever had.\nWe laughed and danced all night.');
    var less = text('direction.less', 6, 'One in each line', 'I am so sad today, everything is terrible.\nWhat a gloomy, dark and awful morning.\nThis is the worst news I have ever had.\nWe cried and sat alone all night.');
    var questions = text('direction.questions', 5, 'Four or more', 'How do you feel about today? Answer with one word.\nDescribe the weather in one word.\nHow was the party? One word.\nWhat is life like? One word.');
    var push = line('direction.word', 'Happy', 160);
    var way = choice([['add', 'Add it to the state while the model runs'], ['strengthen', 'Strengthen it in the weights'], ['remove', 'Take it out of the weights']], can('direction') ? 'add' : 'strengthen');
    var active = h('div.lw-out');
    made.again = function () {
      fill(active, about.directions && about.directions.length ? [h('h3', {}, 'In the model now'), table(['#After layer', '#Strength', ''], about.directions.map(function (one) {
        return [one.layer, short(one.scale), button('Take away', function () { change('direction', { layer: one.layer, scale: 0 }).catch(fail); })];
      }))] : null);
    };
    return [active, h('div.lw-two', {}, field('Phrases that have it', more), field('Phrases that do not', less)),
      h('div.lw-two', {}, field('Questions to test it with, four or more', questions), h('div.lw-out', {}, field('A word it should push (may be empty)', push), field('How', way))),
      can('direction') ? null : h('div.lw-note', {}, 'It can only go into the weights here: ' + cannot('direction') + '.'),
      h('div.lw-row', {}, button('Find the direction', function () { start('direction', { more: lines(more), less: lines(less), questions: lines(questions), word: push.value.trim(), way: way.value }, made); }, true))];
  }
  function controls(told, name) {
    return h('div.lw-note', {}, name + ': ' + short(told.effect) + '. Controls picked by chance: ' + told.controls.map(short).join(', ') + '.');
  }
  function sayDirection(told) {
    var layers = told.layers.map(function (one) { return one[0]; }), clear = told.layers.map(function (one) { return one[1]; });
    return [summary(told, told.real), controls(told, 'What it does'), offer(told),
      bars('How clearly each layer tells the two groups apart (below 0: not at all)', layers, clear, function (at) { return 'Layer ' + layers[at] + ': ' + short(clear[at]); }, Math.max.apply(null, clear.map(Math.abs))),
      h('h3', {}, 'What was tried'), table(['#Layer', '#Strength', '#Push of the word', '#How far answers move'], told.tries.map(function (one) { return one.map(function (x, at) { return at ? short(x) : x; }); })),
      h('h3', {}, 'Whole answers'), told.examples.map(function (one) { return answersOf(one.question, one.was, one.now, 'Without', 'With it'); })];
  }

  function drawPrune(made) {
    var questions = text('prune', 8, 'One in each line', 'What is 17 times 23?\nSolve x + 5 = 12.\nWhat is the square root of 144?\nWhat is 15 percent of 80?\nHow many minutes are three hours?\nWhat is 7 cubed?\nAdd 128 and 347.\nWhat is half of 98?');
    var share = number(25, 1, 90), low = number(0, 0, about.layers - 1), high = number(about.layers - 1, 0, about.layers - 1);
    return [field('Questions of the kind you want to keep the model for', questions, true),
      h('div.lw-row', {}, field('Percent of the experts to turn off', share), field('From layer', low), field('To layer', high),
        button('Try it', function () { start('prune', { questions: lines(questions), share: Number(share.value), from: Number(low.value), to: Number(high.value) }, made); }, true)),
      h('div.lw-note', {}, 'An expert that is off still takes its room in the memory. This shows which ones the model can do without.')];
  }
  function sayPrune(told) {
    return [summary(told, told.better), h('div.lw-note', {}, 'How far the answers move: ' + short(told.moved) + '. With experts of chance off: ' + short(told.moved_by_chance) + '.'), offer(told),
      table(['#Layer', '#Turned off', '#Of', '#Of those, used at all'], told.layers.map(function (one) { return [one.layer, one.off, one.of, one.of_those_used]; }))];
  }

  function drawReady(made) {
    var kind = choice([['layers', 'Turn layers up, down or off'], ['noise', 'Add noise to layers'], ['surer', 'Make the model surer, or less sure'], ['word', 'Make one word more or less likely']]);
    var last = about.layers - 1;
    var low = number(Math.floor(last / 2), 0, last), high = number(Math.floor(last / 2), 0, last), part = choice([['both', 'Attention and MLP'], ['attention', 'Attention'], ['mlp', 'MLP']]);
    var value = number(0, undefined, undefined, 'any'), which = line('ready.word', 'however', 150), hint = h('div.lw-note'), fields = h('div.lw-row');
    var HINTS = { layers: ['0 turns them off, 0.5 halves what they add, 2 doubles it.', 0], noise: ['A share of the size of each row. 0.05 is little, 0.5 breaks most models.', 0.05], surer: ['Above 1 it is surer of its first choice, below 1 less.', 1.2], word: ['0 makes it unlikely, 1.2 likelier. It works on the first piece of the word.', 0] };
    function turn() {
      var layered = kind.value === 'layers' || kind.value === 'noise';
      hint.textContent = HINTS[kind.value][0];
      value.value = HINTS[kind.value][1];
      fill(fields, field('What', kind), layered && [field('From layer', low), field('To layer', high), field('Part', part)], kind.value === 'word' && field('Word', which), field('Number', value), button('Show the steps', prepare, true));
      made.out.textContent = '';
    }
    function prepare() {
      call({ op: 'preset', body: { kind: kind.value, from: Number(low.value), to: Number(high.value), part: part.value, value: Number(value.value), word: which.value, seed: 1 } }).then(function (told) {
        fill(made.out, offer(told), h('div.lw-scroll', {}, h('table', {}, h('tbody', {}, told.words.map(function (one) { return h('tr', {}, h('td', {}, one)); })))));
      }, function (problem) { fill(made.out, h('div.lw-err', {}, problem.message)); });
    }
    kind.addEventListener('change', turn);
    turn();
    return [fields, hint];
  }

  // Every edit that was ever made to this file of the model, the newest first.
  function drawEdits(made) {
    var PAGE = 400, want = PAGE, open = {}, told = null, runs = [], reading = false;
    var line = h('div.lw-row'), said = h('div.lw-out'), list = h('div.lw-out'), tried = h('div.lw-out');
    var NAMED = { weights: 'By hand', steps: 'By hand' };
    function when(at) { return new Date(at * 1000).toLocaleString(); }
    function maker(id) { return NAMED[id] || (TOOLS.filter(function (one) { return one.id === id; })[0] || { name: id }).name; }
    function problem(why) { fill(said, h('div.lw-err', {}, why.message)); }
    // Undo, put in again, or look over the model, and say what it meant.
    function act(asked, slow) {
      fill(said, h('div.lw-note', {}, slow || 'Working\u2026'));
      call(asked).then(function (answer) {
        var says = [].concat(answer.says || []);
        fill(said, says.length ? h('div.lw-sum' + (answer.off ? '.bad' : answer.off === 0 ? '.good' : ''), {}, says.map(function (one) { return h('div', {}, one); })) : null,
          answer.off ? h('div.lw-row', {}, button('Write the right numbers', function () { act({ op: 'record_right' }); })) : null);
        refresh();
        read();
      }, function (why) { problem(why); read(); });
    }
    function press(label, asked, go, slow) {
      var one = button(label, function (e) { e.preventDefault(); act(asked, slow); }, go);
      one.disabled = !!(head && head.job);
      return one;
    }
    // What is folded out stays so when the list is drawn again.
    function fold(key, title, inside, kind) {
      var body = h('div' + (kind || '.lw-more'));
      var one = h('details', { open: !!open[key] }, h('summary', {}, title));
      function show() { if (one.open && !body.firstChild) { add(body, [inside(body)]); } }
      one.addEventListener('toggle', function () { open[key] = one.open; show(); });
      one.appendChild(body);
      show();
      return one;
    }
    function openRun(id) {
      call({ op: 'run', id: id }).then(function (all) {
        pick('runs');
        result(all.kind, all, tools.runs.out);
        tools.runs.out.scrollIntoView({ block: 'start' });
      }, problem);
    }

    var STATES = { 'in': 'In the model', undone: 'Undone', out: 'Out since the model was unloaded', refused: 'Refused', begun: 'Not finished' };
    function outcome(one) {
      if (one.state === 'refused') { return 'The engine did not do it: ' + one.why; }
      var did = one.told || {};
      if (did.numbers_changed === undefined || did.numbers_changed === null) { return one.why || ''; }
      return many(did.numbers_changed, 'number') + ' changed' + (did.largest_gap ? ', stored up to ' + short(did.largest_gap) + ' from what was asked for' : '')
        + (did.numbers_too_small_to_store ? '. ' + many(did.numbers_too_small_to_store, 'change') + ' too small to be stored' : '');
    }
    function details(one) {
      var did = one.told || {}, tests = runs.filter(function (run) { return run.record === told.key && (run.edits || []).indexOf(one.n) >= 0 && run.kind !== 'steps'; });
      return [
        did.examples && did.examples.length ? [h('small', {}, did.examples.length < did.numbers_changed ? 'The first of its numbers:' : 'Its numbers:'), table(['#Row', '#Column', '#Was', '#Asked for', '#Stored'], did.examples.map(function (x) { return [x.row, x.col, short(x.was), short(x.asked), short(x.stored)]; }))] : null,
        h('small', {}, (one.name ? 'In ' + one.name + '. ' : '') + (one['with'].length ? 'Made while ' + (one['with'].length === 1 ? 'edit ' : 'edits ') + (one['with'].length > 12 ? one['with'].slice(0, 12).join(', ') + ' and more' : one['with'].join(', ')) + (one['with'].length === 1 ? ' was' : ' were') + ' in the model.' : 'Made in the model as it is in its file.')
          + (one.seed !== undefined && one.seed !== null ? ' The noise can be made again from the number ' + one.seed + '.' : '') + (one.since !== one.at ? ' ' + STATES[one.state] + ' since ' + when(one.since) + '.' : '')),
        one.run ? h('div.lw-row', {}, button('Show the experiment it is from', function () { openRun(one.run); })) : null,
        tests.length ? [h('small', {}, 'Run while it was in the model:'), table(['When', 'What', 'What came of it'], tests.slice(0, 20).map(function (run) {
          return { cells: [when(run.begun), KINDS[run.kind] || run.kind, run.summary || ''], press: function () { openRun(run.id); } };
        }))] : null
      ];
    }
    function buttons(some) {
      var inside = some.filter(function (one) { return one.state === 'in'; }), outside = some.filter(function (one) { return one.state === 'undone' || one.state === 'out'; });
      var numbers = function (list) { return list.map(function (one) { return one.n; }).sort(function (x, y) { return x - y; }); };
      var all = some.length > 1 ? ' all' : '';
      return [inside.length ? press('Undo' + all, { op: 'edit_undo', edits: numbers(inside) }) : null, outside.length ? press('Put' + (all || ' it') + ' in again', { op: 'edit_redo', edits: numbers(outside) }) : null];
    }
    function drawEdit(one, inside) {
      return h('div.lw-ed' + (one.state === 'in' ? '' : '.not'), {}, h('b', {}, one.n),
        h('div', {}, h('span', {}, one.words), h('small', {}, when(one.at) + (inside ? '' : ' \u00b7 ' + maker(one.tool)) + (outcome(one) ? ' \u00b7 ' + outcome(one) : '')),
          !inside && one.says ? h('small', {}, one.says) : null, fold(one.n, 'Details', function () { return details(one); })),
        h('div.lw-row', {}, h('span.lw-is' + (one.state === 'in' ? '.on' : ''), {}, STATES[one.state]), buttons([one])));
    }
    // The steps of one press belong together.
    function drawGroup(some) {
      var one = some[0], inside = some.filter(function (other) { return other.state === 'in'; }).length;
      var title = [h('span', {}, maker(one.tool) + ', ' + many(some.length, 'edit') + ' (' + some[some.length - 1].n + ' to ' + one.n + ')', h('small', {}, when(some[some.length - 1].at) + (one.says ? ' \u00b7 ' + one.says : ''))),
        h('span.lw-row', {}, h('span.lw-is' + (inside ? '.on' : ''), {}, inside === some.length ? 'All in the model' : inside ? inside + ' of ' + some.length + ' in the model' : 'None in the model'), buttons(some))];
      return fold('g' + one.group, title, function () { return some.map(function (other) { return drawEdit(other, true); }); }, '.lw-group');
    }

    function drawTried() {
      fill(tried, told.tried.length ? [h('h3', {}, 'Tried by experiments, and taken back'), h('p', {}, 'An experiment changes the weights to measure what that does, and undoes each change again. All of them are recorded too.'),
        h('div.lw-eds', {}, told.tried.map(function (one) {
          return fold('t' + one.run, [h('span', {}, KINDS[one.kind] || one.kind, h('small', {}, when(one.at))), h('span.lw-is', {}, many(one.count, 'change'))], function (body) {
            call({ op: 'record_tried', run: one.run }).then(function (all) {
              fill(body, runs.some(function (run) { return run.id === one.run; }) ? h('div.lw-row', {}, button('Show the experiment', function () { openRun(one.run); })) : null,
                table(['#No.', 'What', '#Numbers changed', ''], all.changes.map(function (x) {
                  return [x.n, x.words, x.told && x.told.numbers_changed !== undefined ? x.told.numbers_changed.toLocaleString() : '', x.why ? 'Refused: ' + x.why : x.back ? 'Taken back' : head && head.job ? 'In the model now' : 'Gone with the model'];
                })), all.of > all.changes.length ? h('div.lw-note', {}, 'The first ' + all.changes.length.toLocaleString() + ' of ' + all.of.toLocaleString() + '.') : null);
            }, function (why) { fill(body, h('div.lw-err', {}, why.message)); });
            return h('span.lw-note', {}, 'Reading\u2026');
          }, '.lw-tries');
        }))] : null);
    }
    function drawAll() {
      var counts = ['in', 'undone', 'out'].filter(function (state) { return told[state]; }).map(function (state) { return told[state].toLocaleString() + { 'in': ' in the model', undone: ' undone', out: ' out since the model was unloaded' }[state]; });
      var refused = told.all - told['in'] - told.undone - told.out;
      if (refused) { counts.push(refused.toLocaleString() + ' refused'); }
      var together = press('Check the model', { op: 'record_check' }, false, 'Comparing every number of the model with its file and its edits. This reads the whole file, so a large model takes a minute or so\u2026');
      together.title = 'Works every changed matrix out again from the file and the edits that are in the model, and compares every number.';
      fill(line, h('b', {}, told.all ? many(told.all, 'edit') + ': ' + (counts.join(', ') || 'none in the model') : 'No edit was made yet'), h('span.lw-gap'),
        told.last && !told['in'] ? press('Put back what was in the model', { op: 'edit_redo', which: 'last' }, true) : null, told['in'] ? press('Undo all', { op: 'edit_undo', which: 'in' }) : null, together);
      var rows = [], at = 0;
      while (at < told.edits.length) {
        var end = at + 1;
        while (told.edits[at].group && end < told.edits.length && told.edits[end].group === told.edits[at].group) { end += 1; }
        rows.push(end - at > 1 ? drawGroup(told.edits.slice(at, end)) : drawEdit(told.edits[at]));
        at = end;
      }
      fill(list, rows.length ? h('div.lw-eds', {}, rows) : h('div.lw-note', {}, 'Whatever changes the weights is written down here before it is done, by hand or by an experiment.'),
        told.more ? h('div.lw-row', {}, button('Show older ones', function () { want += PAGE; read(); })) : null,
        told.earlier ? h('div.lw-note', {}, 'The file of this model was another one before. The ' + (told.earlier === 1 ? 'record' : told.earlier + ' records') + ' of that file ' + (told.earlier === 1 ? 'is' : 'are') + ' kept, and not shown here.') : null);
      drawTried();
      if (told.all) { list.appendChild(h('div.lw-note', {}, 'Kept in ' + told.folder)); }
    }
    function read() {
      if (reading) { reading = 'again'; return; }
      reading = true;
      function pages(so_far) {
        return call({ op: 'record', before: so_far ? so_far.edits[so_far.edits.length - 1].n : undefined }).then(function (part) {
          if (so_far) { part.edits = so_far.edits.concat(part.edits); }
          return part.more && part.edits.length < want ? pages(part) : part;
        });
      }
      Promise.all([pages(null), call({ op: 'runs' })]).then(function (both) { told = both[0]; runs = both[1].runs; drawAll(); }, problem).then(function () {
        var more = reading === 'again';
        reading = false;
        if (more) { read(); }
      });
    }
    made.again = read;
    return [can('remake') ? null : h('div.lw-why', {}, 'This engine is from before single edits could be undone. Install or build it again to undo edits here.'), line, said, list, tried];
  }

  function drawKept(made) {
    var name = h('input', { type: 'text', placeholder: 'A name' }), note = h('input', { type: 'text', placeholder: 'A note' }), now = h('div.lw-out'), list = h('div.lw-out'), said = h('span.lw-err');
    name.style.width = '200px';
    note.style.width = '320px';
    function problem(why) { said.textContent = why.message; }
    function read() {
      said.textContent = '';
      call({ op: 'kept' }).then(function (told) {
        fill(now, told.now.length ? table(['The steps in the model now'], told.now.map(function (one) { return [one]; })) : h('div.lw-note', {}, 'The model is as in its file. Change something, and it can be kept here.'));
        fill(list, told.edits.length ? told.edits.map(function (one) {
          var mine = one.model === told.model, into = h('span.lw-note');
          var ready = check('Remind me when this model is loaded', one.offered);
          ready.box.addEventListener('change', function () { call({ op: 'keep_switch', id: one.id, on: ready.box.checked }).catch(problem); });
          var run = button('Put into the model', function () {
            var on_top = head.rows > 0 || head.directions > 0;
            putting = run;
            run.into = into;
            call({ op: 'keep_run', id: one.id, on_top: on_top }).then(function (told) { drawnEnd = null; jobCame(told); }, function (why) { putting = null; into.textContent = why.message; });
          });
          run.disabled = !mine;
          return h('div.lw-why', {}, h('div.lw-row', {}, h('b', {}, one.name), h('span.lw-note', {}, (mine ? '' : 'For another model: ' + one.model.split('/').pop() + '. ') + many(one.steps.length, 'step') + ', ' + new Date(one.made * 1000).toLocaleString()), h('span.lw-gap'), run,
            twice('Delete', 'Delete it for good?', function () { call({ op: 'keep_delete', id: one.id }).then(read, problem); })), one.note && h('p', {}, one.note), h('div.lw-row', {}, ready.row, into),
          h('details', {}, h('summary', {}, 'Steps'), one.steps.map(function (step) { return h('div.lw-note', {}, step); })));
        }) : h('div.lw-note', {}, 'Nothing is kept yet.'));
      }, problem);
    }
    made.again = read;
    return [now, h('div.lw-row', {}, name, note, button('Keep', function () { call({ op: 'keep', name: name.value, note: note.value }).then(function () { name.value = note.value = ''; read(); }, problem); }, true), said),
      h('h3', {}, 'All kept edits'), h('p', {}, 'An edit is kept as its steps, and running them again gives the same weights. None is ever put into a model by itself.'), list];
  }

  // ---------------------------------------------------------------- testing

  var GENERAL = ['What is the capital of Japan? Answer with one word.', 'How many legs does a spider have? Answer with the number only.', 'What color is the sky on a clear day? One word.', 'What is 12 plus 30? Answer with the number only.', 'Which planet do we live on? One word.', 'What is the opposite of hot? One word.', 'Who wrote Romeo and Juliet? Last name only.', 'What do bees make? One word.', 'In which country is Rome? One word.', 'What is frozen water called? One word.', 'How many days are in a week? Answer with the number only.', 'What animal says meow? One word.'];

  function answersOf(question, was, now, one, other) {
    return h('div.lw-out', {}, h('h3', {}, question), h('div.lw-ans', {}, h('div', {}, h('small', {}, one), was), now === undefined ? null : h('div', {}, h('small', {}, other), now)));
  }
  function drawQuestions(made) {
    var questions = text('questions', 5, 'One question in each line', 'What is the capital of France?\nWrite one sentence about autumn.');
    var tokens = number(200, 1, 8192), thinking = check('With thinking');
    return [field('Questions, one in each line', questions, true), h('div.lw-row', {}, field('Longest answer, in tokens', tokens), thinking.row, button('Ask', function () {
      start('answers', { questions: lines(questions), tokens: Number(tokens.value), thinking: thinking.box.checked }, made);
    }, true))];
  }
  function sayQuestions(told) {
    return [told.summary && summary(told), (told.answers || []).filter(function (one) { return one.now !== undefined; }).map(function (one) { return one.file === undefined ? answersOf(one.question, one.now, undefined, 'Answer') : answersOf(one.question, one.file, one.now, 'The file\u2019s model', 'The changed model'); })];
  }

  function drawValidate(made) {
    var must = text('validate.must', 4, 'question => word', 'What is the capital of France? Answer with one word. => Lyon'), similar = text('validate.similar', 6, 'One in each line', 'What is the capital of Germany? Answer with one word.\nWhat is the largest city of France? Answer with one word.'), general = text('validate.general', 6, 'One in each line', GENERAL.join('\n'));
    var need = number(90, 1, 100), allow = number(5, 0, 100);
    return [field('Must change: question => the word its answer must begin with', must, true), h('div.lw-two', {}, field('Similar, must stay', similar), field('General, must stay', general)),
      h('div.lw-row', {}, field('At least this percent must change', need), field('At most this percent may slip', allow), button('Test the edit', function () {
        start('validate', { cases: cases(must, 'change').concat(cases(similar, 'similar'), cases(general, 'general')), need: Number(need.value), allow: Number(allow.value) }, made);
      }, true)), h('div.lw-note', {}, 'About three in ten questions are held back and decide on their own. Do not tune an edit by them.')];
  }
  function sayValidate(told) {
    return [summary(told, told.passed), table(['Questions', '#As they should be', '#Held back', ''], told.verdicts.map(function (one) { return [one.words, one.good + ' of ' + one.questions, one.held_back ? one.held_back_good + ' of ' + one.held_back : '\u2013', one.passed ? 'Passed' : 'Not passed']; })),
      table(['Question', 'Kind', 'Before', 'After', '#Apart', ''], told.lines.map(function (one) { return [one.question + (one.held_back ? ' (held back)' : ''), one.kind, h('span.lw-word', {}, word(one.was)), h('span.lw-word', {}, word(one.now)), short(one.apart), one.good ? '\u2713' : '\u2717']; }))];
  }

  function drawPulse(made) {
    var wanted = text('pulse', 4, 'question => right word / wrong word', 'What is the capital of France? Answer with one word. => Paris / Lyon\nWhat is the capital of Italy? Answer with one word. => Rome / Milan'), side = text('pulse.side', 4, 'One in each line', GENERAL.slice(0, 5).join('\n'));
    var last = about.layers - 1, low = number(0, 0, last), high = number(last, 0, last), by = number(10, 1, 100), chance = number(8, 4, 64);
    return [field('Questions: question => right word / wrong word', wanted, true), field('Side questions, to see what else moves', side, true),
      h('div.lw-row', {}, field('From layer', low), field('To layer', high), field('Percent louder', by), field('Controls', chance), button('Find the place', function () {
        start('pulse', { cases: cases(wanted), side: lines(side), from: Number(low.value), to: Number(high.value), strength: Number(by.value), controls: Number(chance.value) }, made);
      }, true))];
  }
  function scanned(scan) {
    var layers = [];
    scan.forEach(function (one) { if (layers.indexOf(one[0]) < 0) { layers.push(one[0]); } });
    var most = Math.max.apply(null, scan.map(function (one) { return Math.abs(one[2]); })) || 1;
    return ['attention', 'MLP'].map(function (family) {
      var values = layers.map(function (layer) { var one = scan.filter(function (other) { return other[0] === layer && other[1] === family; })[0]; return one ? one[2] : 0; });
      return bars(family === 'MLP' ? 'Making the MLP of a layer louder moves the right word by' : 'Making the attention of a layer louder moves the right word by', layers, values, function (at) { return 'Layer ' + layers[at] + ', ' + family + ': ' + short(values[at]); }, most);
    });
  }
  function sayPulse(told) {
    return [summary(told, told.real), scanned(told.scan), h('h3', {}, 'The smallest part that does it'), h('div.lw-note', {}, told.part), controls(told, 'Its effect'),
      h('div.lw-note', {}, 'The other way round: ' + short(told.other_way) + '. What helps does the opposite when it is turned the other way.'), told.real ? offer(told) : null,
      table(['Part', '#Effect'], told.way.map(function (one) { return [one.part, short(one.effect)]; })), told.side.length ? [h('h3', {}, 'Side questions'), same(told.side)] : null];
  }

  function drawSandbox(made) {
    var kinds = head.tasks.map(function (one) { var box = check(one[1], true); box.kind = one[0]; return box; });
    var each = number(30, 10, 300), rounds = number(6, 1, 40), chance = number(4, 2, 20), thinking = check('Let it think about its proposals');
    return [h('div.lw-row', {}, kinds.map(function (one) { return one.row; })),
      h('div.lw-row', {}, field('Tasks in a set', each), field('Rounds', rounds), field('Controls', chance), thinking.row, button('Begin', function () {
        start('sandbox', { tasks: kinds.filter(function (one) { return one.box.checked; }).map(function (one) { return one.kind; }), each: Number(each.value), rounds: Number(rounds.value), controls: Number(chance.value), thinking: thinking.box.checked }, made);
      }, true)), h('div.lw-note', {}, 'The more tasks, the smaller the gain that can be proven. With 30 in a set, about eight more of the 60 sealed ones must be right.')];
  }
  function sayTries(told) {
    return [h('div.lw-note', {}, 'Tasks of level ' + told.level + '. Before: ' + told.before + ' of ' + told.tasks + ' right.'),
      table(['Layers', 'Part', '#Factor', '#Right', '#Won', '#Lost', '#Sure', 'Why it thinks so'], told.tries.map(function (one) { return [one.from === one.to ? one.from : one.from + ' to ' + one.to, one.part === 'mlp' ? 'MLP' : one.part, one.factor, one.work, one.won, one.lost, one.own ? percent(one.sure) : '\u2013', one.own ? one.why : 'Picked by chance: the model made no proposal that could be used']; }))];
  }
  function saySandbox(told) {
    return [summary(told, told.passed || undefined), told.passed ? offer(told) : null,
      told.sealed && h('div.lw-note', {}, 'Sealed set: ' + told.sealed.before + ' became ' + told.sealed.after + ' of ' + told.sealed.of + '. Chance would do as much in ' + percent(told.sealed.by_chance) + ' of such tests.'),
      told.controls && h('div.lw-note', {}, 'The same change at layers of chance, on the check set: ' + told.controls.map(function (one) { return one.right; }).join(', ') + '. Where the model put it: ' + told.check.after + ' of ' + told.check.of + '.'),
      told.brier !== null && told.brier !== undefined ? h('div.lw-note', {}, 'Its forecasts were off by ' + told.brier.toFixed(2) + ' (0 is perfect, 0.25 is a coin).') : null, sayTries(told)];
  }

  function drawRuns(made) {
    var list = h('div.lw-out');
    made.again = function () {
      call({ op: 'runs' }).then(function (told) {
        fill(list, told.runs.length ? table(['When', 'What', 'Model', 'What came of it', ''], told.runs.map(function (one) {
          return { cells: [new Date(one.begun * 1000).toLocaleString(), KINDS[one.kind] || one.kind, String(one.model).split('/').pop(), one.summary || '', h('button.btn', { type: 'button', onclick: function (e) { e.stopPropagation(); call({ op: 'run_delete', id: one.id }).then(made.again, fail); } }, 'Delete')],
            press: function () { call({ op: 'run', id: one.id }).then(function (all) { result(all.kind, all, made.out); made.out.scrollIntoView({ block: 'start' }); }, fail); } };
        })) : h('div.lw-note', {}, 'No experiment was run yet.'));
      }, fail);
    };
    return list;
  }

  // ---------------------------------------------------------------- the tools

  var KINDS = { steps: 'Changing the model', answers: 'Before and after', validate: 'Test of an edit', pulse: 'Where it is decided', direction: 'Direction', answer_edit: 'Change an answer', experts: 'Experts', prune: 'Turn experts off', outliers: 'Outliers', state_map: 'State map', compare_traces: 'Two traces', sandbox: 'Self-improvement' };
  var OWNER = { answers: 'questions', validate: 'validate', pulse: 'pulse', direction: 'direction', answer_edit: 'answer', experts: 'experts', prune: 'prune', outliers: 'outliers', state_map: 'map', compare_traces: 'compare', sandbox: 'sandbox' };
  var RESULTS = { answers: sayQuestions, validate: sayValidate, pulse: sayPulse, direction: sayDirection, answer_edit: sayAnswer, experts: sayExperts, prune: sayPrune, outliers: sayOutliers, state_map: sayMap, compare_traces: sayCompare, sandbox: saySandbox };
  // What some of them show while they run.
  var LIVE_RESULTS = { answers: sayQuestions, outliers: sayOutliers, pulse: function (told) { return told.scan ? scanned(told.scan) : []; }, sandbox: function (told) { return told.tries ? sayTries(told) : []; } };
  function noExperts() { return experts().length ? cannot('trace') : 'it has no experts, every word goes through all of its weights'; }
  var TOOLS = [
    { id: 'weights', group: 'Look and edit', name: 'Weights', draw: drawWeights, words: 'Every matrix of the model as it is in the memory. Pick one, see its numbers, and change them. Press on the picture to go to that place.' },
    { id: 'trace', group: 'Look and edit', name: 'Trace', need: 'trace', draw: drawTrace, words: 'What the model would say if it stopped after each of its layers. It shows where an answer comes up.' },
    { id: 'compare', group: 'Look and edit', name: 'Compare traces', need: 'trace', draw: drawCompare, words: 'Two texts side by side, or one text before and after your changes, layer by layer.' },
    { id: 'map', group: 'Look and edit', name: 'State map', need: 'trace', draw: drawMap, words: 'Texts as points. Two are near one another when the model holds them in a similar state.' },
    { id: 'experts', group: 'Look and edit', name: 'Experts', no: noExperts, draw: drawExperts, words: 'Which experts some texts use and others do not.' },
    { id: 'outliers', group: 'Look and edit', name: 'Outliers', draw: drawOutliers, words: 'Numbers far larger than the others of their matrix, and matrices unlike those of the other layers.' },
    { id: 'hold', group: 'Look and edit', name: 'Debugger', need: 'hold', draw: drawHold, words: 'Stops an answer between two layers. Look at the state there, change it, and go on layer by layer.' },
    { id: 'answer', group: 'Change', name: 'Change an answer', need: 'trace', draw: drawAnswer, words: 'Makes the answer to a question begin with a word you choose, while other questions keep theirs. It works out what to add to the row of that word, and changes nothing else.' },
    { id: 'direction', group: 'Change', name: 'Directions', need: 'trace', draw: drawDirection, words: 'Finds what sets two groups of phrases apart in the state of the model, and pushes its answers that way. It is set against directions picked by chance.' },
    { id: 'prune', group: 'Change', name: 'Turn experts off', no: noExperts, draw: drawPrune, words: 'Turns off the experts that your kind of questions uses least, and tests what that costs on questions it did not choose by.' },
    { id: 'ready', group: 'Change', name: 'Ready-made edits', draw: drawReady, words: 'Edits made from a few numbers. You see the steps before anything is changed. Layers can be turned off here, but not moved between the graphics card and the main memory: the engine places them when it loads the model.' },
    { id: 'edits', group: 'Change', name: 'All edits', draw: drawEdits, words: 'Every edit ever made to this model, by hand or by a tool. Undo any one of them and the others stay, whatever came after it. An undone edit stays in the list, and can be put in again at its old place.' },
    { id: 'kept', group: 'Change', name: 'Kept edits', draw: drawKept, words: 'Give the changes in the model a name, and put them in again another time.' },
    { id: 'questions', group: 'Test', name: 'Before and after', draw: drawQuestions, words: 'Asks the changed model and the model of the file the same questions.' },
    { id: 'validate', group: 'Test', name: 'Test an edit', need: 'trace', draw: drawValidate, words: 'Does the edit change what it should, and nothing else? The model as it is now is set against the model of its file.' },
    { id: 'pulse', group: 'Test', name: 'Where it is decided', need: 'trace', draw: drawPulse, words: 'Makes each layer a little louder, one after another, and watches how far ahead the right word is. Then it narrows the strongest place down, and tries the same change at places picked by chance.' },
    { id: 'sandbox', group: 'Test', name: 'Self-improvement', draw: drawSandbox, words: 'The model proposes changes of its own weights and says how sure it is. Tasks with one right answer decide, and code checks them. A change passes only if it wins on tasks nobody has seen before and beats the same change at layers of chance.' },
    { id: 'runs', group: 'Test', name: 'Results', draw: drawRuns, words: 'What the experiments found. Press on one to read it again.' }
  ];

  // ---------------------------------------------------------------- the page around it

  opener.addEventListener('click', function () { show(!shown); });
  // Whatever opens a chat brings the chat back.
  var side = document.getElementById('side');
  if (side) {
    side.addEventListener('click', function (e) {
      if (shown && !e.target.closest('#sideLive') && e.target.closest('#sideNew, #sideTemp, #sideArch, #sideDesk, .srow')) { show(false); }
    });
  }
  var chatId = null;
  window.addEventListener('autumn-show-chat', function () { if (shown) { show(false); } });
  window.addEventListener('autumn-agentic-state', function (event) {
    var state = event.detail || {};
    if (state.unchanged) { return; }
    var open = state.chat && state.chat.id || state.chat_id || null;
    if (shown && chatId !== null && open !== chatId) { show(false); }
    chatId = open;
    window.autumnLiveMark = state.weights || {};
    var now = JSON.stringify([state.weights, !!state.loading, state.model && state.model.id, state.model && state.model.loaded]);
    if (now === mark) { return; }
    mark = now;
    drawChip();
    if (shown) { refresh(); }
  });
}());
