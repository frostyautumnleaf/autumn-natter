// The Markdown of the chat composer.
//
// The box is a field of plain text, and what is written in it is what is sent. This script draws
// the same text over the field with its Markdown in view: a dash that begins an item is a dot, a
// box of a task is a box, bold words are bold. Every character stays at the place it has in the
// field, so the caret, the selection, the undo and the keyboards of a phone are those of the field
// itself. Text with no Markdown in it is drawn by the field as it always was.
//
// The keys of a list are here too. A new line goes on with the list, and one on an empty item ends
// it. Tab and Shift+Tab move an item in and out. Every change is typed into the field, so Ctrl+Z
// takes it back.
//
// Both pages load this script after markdown.js, whose rules say what is bold and what is a list.
(function () {
  'use strict';

  var field = document.getElementById('draft');
  var hold = field && field.closest('.draft-hold');
  if (!hold) { return; }

  var style = document.createElement('style');
  style.textContent = `
    .draft-hold { position: relative; display: flex; flex: 1 1 auto; min-width: 0; }
    .draft-look { position: absolute; inset: 0; overflow: hidden; pointer-events: none; color: var(--text); }
    .draft-look > div > div { white-space: pre-wrap; overflow-wrap: break-word; }
    /* The two have to set every letter at the same place, also where a marker ends and a word begins. */
    #draft, .draft-look { font-kerning: none; font-variant-ligatures: none; }
    .draft-hold:not(.drawn) > .draft-look { display: none; }
    .draft-hold.drawn > #draft { color: transparent; -webkit-text-fill-color: transparent; caret-color: var(--text); }
    .draft-hold.drawn > #draft::selection { color: transparent; -webkit-text-fill-color: transparent;
      background: color-mix(in srgb, var(--accent) 34%, transparent); }
    .dm-mark { color: var(--faint); }
    .dm-bold, .dm-head { -webkit-text-stroke: .5px currentColor; }
    .dm-head { color: var(--ink); }
    .dm-italic, .dm-math { color: var(--ink-leaf); }
    .dm-strike { text-decoration: line-through; color: var(--dim); }
    .dm-link { color: var(--accent); text-decoration: underline; text-underline-offset: 2px; }
    .dm-code { background: color-mix(in srgb, var(--text) 9%, transparent); border-radius: 4px; }
    .draft-look .dm-block { background: color-mix(in srgb, var(--text) 7%, transparent); }
    .dm-quote { color: var(--text-2); }
    .dm-number { color: var(--ink-leaf); -webkit-text-stroke: .4px currentColor; }
    .dm-dot, .dm-box { position: relative; color: transparent; }
    .dm-dot::before, .dm-box::before { content: ''; position: absolute; left: 50%; top: 50%; box-sizing: border-box; }
    .dm-dot::before { width: 5px; height: 5px; margin: -2px 0 0 -2.5px; border-radius: 50%; background: var(--text-2); }
    .dm-dot.in1::before { background: none; border: 1px solid var(--text-2); }
    .dm-dot.in2::before { border-radius: 0; }
    .dm-box::before { width: 13px; height: 13px; margin: -6.5px 0 0 -6.5px; border: 1.4px solid var(--dim); border-radius: 3.5px; }
    .dm-box.done::before { background: var(--accent); border-color: var(--accent); }
    .dm-box.done::after { content: ''; position: absolute; left: 50%; top: 50%; width: 3px; height: 6px; margin: -4.5px 0 0 -1.8px;
      border: solid var(--bg); border-width: 0 1.6px 1.6px 0; transform: rotate(42deg); }`;
  document.head.appendChild(style);

  var pane = document.createElement('div');
  pane.className = 'draft-look';
  pane.setAttribute('aria-hidden', 'true');
  var sheet = document.createElement('div');
  pane.appendChild(sheet);
  hold.appendChild(pane);

  // ---------------------------------------------------------------- the look

  function part(name, words) {
    var node = document.createElement('span');
    node.className = name;
    if (words) { node.textContent = words; }
    return node;
  }

  // The words of one line put into `into`, every character of them. True when a marker was found.
  function inline(into, words) {
    var run = '', n = 0, found = false;
    function flush() { if (run) { into.append(run); run = ''; } }
    // `open` and `close` are how many characters the markers take on each side.
    function take(name, end, open, close, deep) {
      flush();
      var box = part(name), inside = words.slice(n + open, end - close);
      if (deep) { inline(box, inside); } else { box.textContent = inside; }
      if (open) { into.append(part('dm-mark', words.slice(n, n + open))); }
      into.append(box);
      if (close) { into.append(part('dm-mark', words.slice(end - close, end))); }
      n = end;
      found = true;
    }
    while (n < words.length) {
      var ch = words.charAt(n), made = null;
      if (ch === '\\' && words.charAt(n + 1) === '$') { run += '\\$'; n += 2; continue; }
      if (ch === '`' && (made = codeAt(words, n))) {
        var ticks = /^`+/.exec(words.slice(n))[0].length;
        take('dm-code', made.end, ticks, ticks);
      } else if ((ch === '$' || ch === '\\') && (made = mathAt(words, n))) {
        take('dm-math', made.end, 0, 0);
      } else if (ch === '[' && !/[\\!]/.test(words.charAt(n - 1)) && (made = linkAt(words, n)) && made.href) {
        take('dm-link', made.end, 1, made.end - words.indexOf(']', n + 1));
      } else if ((ch === '*' || ch === '_') && (made = boldAt(words, n))) {
        take(chatting.bold ? 'dm-bold' : 'dm-plain', made.end, 2, 2, true);
      } else if ((ch === '*' || ch === '_') && (made = italicAt(words, n))) {
        take('dm-italic', made.end, 1, 1, true);
      } else if (ch === '~' && (made = strikeAt(words, n))) {
        take('dm-strike', made.end, 2, 2, true);
      } else { run += ch; n++; }
    }
    flush();
    return found;
  }

  // A row of cells, with the walls between them out of the way of the words.
  function cells(into, line) {
    line.split(/((?:^|[^\\])\|)/).forEach(function (one) {
      if (!/\|$/.test(one)) { if (one) { inline(into, one); } return; }
      if (one.length > 1) { into.append(one.slice(0, -1)); }
      into.append(part('dm-mark', '|'));
    });
  }

  // The lines of the text, each a node, and nothing when there is no Markdown in any of them.
  function draw(text) {
    var lines = text.split('\n'), out = [], any = false, fence = false, table = false, steps = [];
    lines.forEach(function (line, n) {
      var row = document.createElement('div'), cut = line.trim(), item, head, quote;
      out.push(row);
      if (/^```/.test(cut)) {
        fence = !fence; any = true; steps = []; table = false;
        row.className = 'dm-block dm-mark';
        row.textContent = line;
        return;
      }
      if (fence) { row.className = 'dm-block'; row.textContent = line || '\u200b'; return; }
      if (!cut) { row.textContent = '\u200b'; table = false; return; }
      if (table && !isRow(cut)) { table = false; }
      if (!table && cut.indexOf('|') >= 0 && isRuleRow((lines[n + 1] || '').trim())) {
        table = any = true;
        row.className = 'dm-head';
      }
      if (table) {
        if (isRuleRow(cut)) { row.className = 'dm-mark'; row.textContent = line; } else { cells(row, line); }
        return;
      }
      quote = QUOTE.exec(line);
      if (quote) {
        any = true;
        row.className = 'dm-quote';
        row.append(part('dm-mark', quote[0]));
        line = line.slice(quote[0].length);
        cut = line.trim();
      }
      if (RULE_LINE.test(cut)) { any = true; steps = []; row.append(part('dm-mark', line)); return; }
      head = /^(\s*#{1,6}\s+)(.*)$/.exec(line);
      if (head) {
        any = true; steps = [];
        var said = part('dm-head');
        inline(said, head[2]);
        row.append(part('dm-mark', head[1]), said);
        return;
      }
      item = itemOf(line);
      if (!item) {
        steps = [];
        if (inline(row, line)) { any = true; }
        return;
      }
      // How deep an item is follows the rule of the chat: two spaces further in than the one above.
      any = true;
      var far = width(item.lead);
      while (steps.length > 1 && far < steps[steps.length - 1]) { steps.pop(); }
      if (!steps.length || far >= steps[steps.length - 1] + 2) { steps.push(far); }
      row.append(item.lead);
      if (item.box) {
        row.append(part('dm-mark hush', item.mark + item.gap), part('dm-box' + (/x/i.test(item.box) ? ' done' : ''), item.box.slice(0, 3)), item.box.slice(3));
        row.querySelector('.hush').style.color = 'transparent';
      } else {
        row.append(item.number === null ? part('dm-dot in' + Math.min(2, steps.length - 1), item.mark) : part('dm-number', item.mark), item.gap);
      }
      inline(row, line.slice(item.size));
    });
    return any ? out : null;
  }

  var seen = '';

  function paint() {
    var text = field.value;
    if (text === seen) { fit(); return; }
    seen = text;
    var rows = null;
    // Whatever goes wrong with the look, the words are in view: the field shows them itself.
    try { rows = text ? draw(text) : null; } catch (fault) { if (window.console) { console.error(fault); } }
    sheet.replaceChildren.apply(sheet, rows || []);
    hold.classList.toggle('drawn', !!rows);
    fit();
  }

  // The look is as wide as the text of the field, which a scroll bar makes narrower, and stands
  // where the field is scrolled to.
  function fit() {
    if (!hold.classList.contains('drawn')) { return; }
    var like = getComputedStyle(field);
    ['fontFamily', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing', 'wordSpacing', 'tabSize', 'textAlign'].forEach(function (name) { pane.style[name] = like[name]; });
    sheet.style.padding = like.padding;
    sheet.style.boxSizing = 'border-box';
    sheet.style.width = field.clientWidth + 'px';
    pane.scrollTop = field.scrollTop;
  }

  // The page puts text into the field in several places. The look follows each of them.
  var plain = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value');
  Object.defineProperty(field, 'value', {
    configurable: true, enumerable: true,
    get: function () { return plain.get.call(field); },
    set: function (words) { plain.set.call(field, words); paint(); },
  });
  field.addEventListener('input', paint);
  field.addEventListener('scroll', function () { pane.scrollTop = field.scrollTop; });
  // A field that became narrower or wider, as beside a side bar that opens, breaks its lines anew
  // and needs another height.
  var wide = field.offsetWidth;
  if (window.ResizeObserver) {
    new ResizeObserver(function () {
      if (field.offsetWidth !== wide && typeof grow === 'function') { wide = field.offsetWidth; grow(); }
      fit();
    }).observe(field);
  }
  // Letters that arrive late, or another theme, are measured again.
  if (document.fonts && document.fonts.addEventListener) { document.fonts.addEventListener('loadingdone', fit); }
  new MutationObserver(fit).observe(document.body, { attributes: true, attributeFilter: ['class'] });

  // ---------------------------------------------------------------- the items of a list

  var QUOTE = /^(?:[ \t]*>[ ]?)+/;

  // An item of a list, cut into what stands before its words. Nothing when the line is none.
  function itemOf(line) {
    var quote = (QUOTE.exec(line) || [''])[0], rest = line.slice(quote.length);
    if (RULE_LINE.test(rest.trim())) { return null; }
    var cut = /^([ \t]*)([-*+]|(\d{1,9})([.)]))([ \t]+)(\[[ xX]\](?:[ \t]+|$))?/.exec(rest);
    return cut && { quote: quote, lead: cut[1], mark: cut[2], number: cut[3] ? Number(cut[3]) : null, ends: cut[4] || '', gap: cut[5],
      box: cut[6] || '', size: quote.length + cut[0].length };
  }

  function width(lead) { return lead.replace(/\t/g, '    ').length; }

  function markerOf(like, number) { return like.number === null ? like.mark : number + like.ends; }

  // A line with another place and another marker in front of the same words.
  function lineOf(line, item, far, mark) {
    return item.quote + ' '.repeat(far) + mark + item.gap + item.box + line.slice(item.size);
  }

  // The text as lines, and the two ends of the selection told from the ends of their lines, for a
  // change of what stands before the words does not move them from there. A selection that begins
  // with a line goes on beginning with it.
  function open(text, from, to) {
    var lines = text.split('\n');
    function at(place) {
      for (var n = 0; n < lines.length; n++) {
        if (place <= lines[n].length) { return { line: n, back: lines[n].length - place, whole: !place && from !== to }; }
        place -= lines[n].length + 1;
      }
      return { line: lines.length - 1, back: 0 };
    }
    return { lines: lines, from: at(from), to: at(to) };
  }

  function close(page) {
    var starts = [], sum = 0;
    page.lines.forEach(function (line) { starts.push(sum); sum += line.length + 1; });
    function at(end) { return starts[end.line] + (end.whole ? 0 : Math.max(0, page.lines[end.line].length - end.back)); }
    return { text: page.lines.join('\n'), from: at(page.from), to: at(page.to) };
  }

  // Whether this line stands inside a block of code, where a dash is a dash.
  function fenced(lines, at) {
    return lines.slice(0, at).filter(function (line) { return /^\s*```/.test(line); }).length % 2 === 1;
  }

  function inFence(text, start) { return fenced(text.slice(0, start).split('\n')); }

  // The lines the selection covers. One that ends before the first character of a line leaves it out.
  function covered(page) {
    var last = page.to.line;
    if (last > page.from.line && page.to.back === page.lines[last].length) { last--; }
    return [page.from.line, last];
  }

  // The numbers of the list this line is part of, counted again from the first of each run.
  function count(lines, at) {
    function goesOn(n) { return !!itemOf(lines[n]) || /^(\s+\S|\s*$)/.test(lines[n]); }
    var top = at, runs = [];
    while (top > 0 && goesOn(top - 1)) { top--; }
    for (var n = top; n < lines.length && goesOn(n); n++) {
      var item = itemOf(lines[n]);
      if (!item) { continue; }
      var far = width(item.lead);
      while (runs.length && runs[runs.length - 1].far > far) { runs.pop(); }
      var run = runs[runs.length - 1];
      if (!run || run.far < far) { runs.push({ far: far, number: item.number }); continue; }
      if (item.number === null || run.number === null) { run.number = item.number; continue; }
      run.number++;
      if (run.number !== item.number) { lines[n] = lineOf(lines[n], { quote: item.quote + item.lead, gap: item.gap, box: item.box, size: item.size }, 0, run.number + item.ends); }
    }
  }

  // The item above this one that is no deeper than `far`, and nothing when the list begins here.
  function above(lines, at, far) {
    for (var n = at - 1; n >= 0; n--) {
      var item = itemOf(lines[n]);
      if (item && width(item.lead) <= far) { return item; }
      if (!item && /^\S/.test(lines[n])) { return null; }
    }
    return null;
  }

  // ---------------------------------------------------------------- what the keys do
  //
  // Each of these takes the text and the selection, and gives back what they become, or nothing when
  // the key is to do what it does in any field.

  // The items chosen, one step further in or out, with the items under them.
  function shift(text, from, to, out) {
    var page = open(text, from, to), lines = page.lines, ends = covered(page), first = ends[0], last = ends[1];
    var top = itemOf(lines[first]);
    if (!top || fenced(lines, first)) { return null; }
    var far = width(top.lead), goal = far, near;
    if (out) {
      near = far ? above(lines, first, far - 1) : null;
      goal = near ? width(near.lead) : 0;
    } else {
      near = above(lines, first, far);
      if (near) { goal = width(near.lead) + near.mark.length + near.gap.length; }
      if (goal <= far) { goal = far; }
    }
    if (goal === far) { return { text: text, from: from, to: to }; }
    // The one it stands beside from now on, whose marker it takes.
    var beside = above(lines, first, goal);
    if (beside && width(beside.lead) !== goal) { beside = null; }
    while (last + 1 < lines.length && lines[last + 1].trim() && width(/^\s*/.exec(lines[last + 1])[0]) > far) { last++; }
    for (var n = first; n <= last; n++) {
      var item = itemOf(lines[n]);
      if (!item) {
        if (lines[n].trim()) { lines[n] = ' '.repeat(Math.max(0, width(/^\s*/.exec(lines[n])[0]) + goal - far)) + lines[n].trimStart(); }
        continue;
      }
      var mine = width(item.lead), like = mine === far && beside || item;
      lines[n] = lineOf(lines[n], item, Math.max(0, mine + goal - far), mine === far ? markerOf(like, beside ? (beside.number || 0) + 1 : 1) : item.mark);
    }
    count(lines, first);
    return close(page);
  }

  // A new line. In a list it begins the next item, and on an item with no words it ends the list.
  function newLine(text, from, to) {
    var start = text.lastIndexOf('\n', from - 1) + 1, stop = (text + '\n').indexOf('\n', start);
    var line = text.slice(start, stop), at = from - start, item = itemOf(line), before = '';
    if (inFence(text, start)) {
      item = null;
      before = /^[ \t]*/.exec(line.slice(0, at))[0];
      if (!before) { return null; }
    } else if (item && at >= item.size) {
      if (from === to && !line.slice(item.size).trim()) {
        if (item.lead) { return shift(text, from, to, true); }
        return { text: text.slice(0, start) + item.quote + text.slice(stop), from: start + item.quote.length, to: start + item.quote.length };
      }
      before = item.quote + item.lead + markerOf(item, item.number + 1) + item.gap + (item.box ? '[ ] ' : '');
    } else {
      var quote = QUOTE.exec(line);
      if (!quote || at < quote[0].length) { return null; }
      if (from === to && line === quote[0]) { return { text: text.slice(0, start) + text.slice(stop), from: start, to: start }; }
      before = quote[0].replace(/>$/, '> ');
    }
    // The space at the caret does not go along to the new line.
    while (before && item && /[ \t]/.test(text.charAt(to))) { to++; }
    var made = text.slice(0, from) + '\n' + before + text.slice(to), caret = from + 1 + before.length;
    if (!item || item.number === null) { return { text: made, from: caret, to: caret }; }
    var page = open(made, caret, caret);
    count(page.lines, page.from.line);
    return close(page);
  }

  // Backspace right behind the marker takes the marker away, or a step of an item that is further in.
  function unmark(text, from, to) {
    var start = text.lastIndexOf('\n', from - 1) + 1, line = text.slice(start, (text + '\n').indexOf('\n', start)), item = itemOf(line);
    if (from !== to || !item || from - start !== item.size || inFence(text, start)) { return null; }
    if (item.lead) { return shift(text, from, to, true); }
    var caret = start + item.quote.length;
    return { text: text.slice(0, caret) + text.slice(from), from: caret, to: caret };
  }

  // The lines chosen as a list of dots, of numbers or of tasks, and as plain lines again.
  function toggle(text, from, to, kind) {
    var page = open(text, from, to), lines = page.lines, ends = covered(page), rows = [], n;
    for (n = ends[0]; n <= ends[1]; n++) { if (lines[n].trim() || ends[0] === ends[1]) { rows.push(n); } }
    if (!rows.length || fenced(lines, ends[0])) { return null; }
    function is(item) { return !!item && (kind === 'number' ? item.number !== null : item.number === null && !!item.box === (kind === 'task')); }
    var off = rows.every(function (n) { return is(itemOf(lines[n])); });
    rows.forEach(function (n) {
      var item = itemOf(lines[n]), quote = (QUOTE.exec(lines[n]) || [''])[0], lead = item ? item.lead : /^[ \t]*/.exec(lines[n].slice(quote.length))[0];
      var words = lines[n].slice(item ? item.size : quote.length + lead.length);
      lines[n] = quote + lead + (off ? '' : kind === 'number' ? '1. ' : kind === 'task' ? '- [ ] ' : '- ') + words;
    });
    if (!off) { count(lines, rows[0]); }
    return close(page);
  }

  // The words chosen between two markers, or out of them when they stand between them already.
  function wrap(text, from, to, mark) {
    var many = mark.length;
    while (from < to && /\s/.test(text.charAt(from))) { from++; }
    while (to > from && /\s/.test(text.charAt(to - 1))) { to--; }
    // Whether the characters from here on, one way, hold the marker. A pair of asterisks belongs to
    // bold words, so italics have one or three.
    function held(at, step) {
      var run = 0;
      while (text.charAt(at) === mark.charAt(0)) { run++; at += step; }
      return mark === '*' ? run % 2 === 1 : run >= many;
    }
    if (held(from - 1, -1) && held(to, 1)) {
      return { text: text.slice(0, from - many) + text.slice(from, to) + text.slice(to + many), from: from - many, to: to - many };
    }
    if (to - from > 2 * many && held(from, 1) && held(to - 1, -1)) {
      return { text: text.slice(0, from) + text.slice(from + many, to - many) + text.slice(to), from: from, to: to - 2 * many };
    }
    // A pair of markers holds words of one line, so every line has a pair of its own.
    var start = text.lastIndexOf('\n', from - 1) + 1, made = text.slice(from, to).split('\n').map(function (words, n) {
      var line = n ? words : text.slice(start, from) + words, skip = 0, item = itemOf(line), quote = QUOTE.exec(line);
      skip = Math.max(0, (item ? item.size : quote ? quote[0].length : /^\s*/.exec(line)[0].length) - (n ? 0 : from - start));
      return words.slice(skip).trim() || from === to ? words.slice(0, skip) + mark + words.slice(skip).trimEnd() + mark : words;
    }).join('\n');
    var whole = made.indexOf('\n') < 0 && made.slice(0, many) === mark;
    return { text: text.slice(0, from) + made + text.slice(to), from: from + (whole ? many : 0), to: from + made.length - (whole ? many : 0) };
  }

  // Markdown put in at the caret. A list begins on a line of its own, or in the empty item that waits for it.
  function insert(text, from, to, words) {
    var start = text.lastIndexOf('\n', from - 1) + 1, stop = (text + '\n').indexOf('\n', to);
    var line = text.slice(start, from), item = itemOf(line), rest = text.slice(to, stop);
    var block = /\n/.test(words) || !!itemOf(words);
    if (block && item && item.size === line.length && itemOf(words)) {
      from = start;
      words = words.replace(/^(?=.)/gm, item.quote + item.lead);
    } else if (block && line.trim()) { words = '\n' + words; }
    if (block && rest.trim()) { words += '\n'; }
    return { text: text.slice(0, from) + words + text.slice(to), from: from + words.length, to: from + words.length };
  }

  // ---------------------------------------------------------------- the field

  // The change as if it were typed: only what differs is written, in one step of the undo.
  function put(made) {
    var old = field.value, text = made.text, a = 0, b = 0;
    field.focus();
    if (text !== old) {
      while (a < old.length && a < text.length && old[a] === text[a]) { a++; }
      while (b < old.length - a && b < text.length - a && old[old.length - 1 - b] === text[text.length - 1 - b]) { b++; }
      var words = text.slice(a, text.length - b);
      field.setSelectionRange(a, old.length - b);
      try { document.execCommand(words ? 'insertText' : 'delete', false, words); } catch (why) { /* written below */ }
      if (field.value !== text) {
        field.value = text;
        field.dispatchEvent(new Event('input', { bubbles: true }));
      }
    }
    field.setSelectionRange(made.from, made.to);
    show(made.text.slice(0, made.to).split('\n').length - 1);
  }

  // A long text is moved until the line of the caret is in sight.
  function show(line) {
    var row = sheet.children[line];
    if (!row || field.scrollHeight <= field.clientHeight) { return; }
    var top = row.offsetTop, foot = top + row.offsetHeight;
    if (top < field.scrollTop) { field.scrollTop = top; }
    if (foot > field.scrollTop + field.clientHeight) { field.scrollTop = foot - field.clientHeight; }
    pane.scrollTop = field.scrollTop;
  }

  // The digits are told by their place, for Shift makes another character of each.
  var LISTS = { Digit7: 'number', Digit8: 'dot', Digit9: 'task' };
  var MARKS = { b: '**', i: '*', e: '`' };

  field.addEventListener('keydown', function (event) {
    if (event.isComposing || event.altKey || event.defaultPrevented) { return; }
    var text = field.value, from = field.selectionStart, to = field.selectionEnd, made = null;
    if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
      made = newLine(text, from, to) || { text: text.slice(0, from) + '\n' + text.slice(to), from: from + 1, to: from + 1 };
    } else if (event.ctrlKey || event.metaKey) {
      var mark = !event.shiftKey && MARKS[event.key.toLowerCase()], kind = event.shiftKey && LISTS[event.code];
      made = mark ? wrap(text, from, to, mark) : kind ? toggle(text, from, to, kind) : null;
    // While an answer is written, Shift and Enter put the message into the waiting list instead.
    } else if (event.key === 'Enter' && (touch || event.shiftKey && !(cur && cur.generating))) { made = newLine(text, from, to); }
    else if (event.key === 'Tab') { made = shift(text, from, to, event.shiftKey); }
    else if (event.key === 'Backspace' && !event.shiftKey) { made = unmark(text, from, to); }
    if (!made) { return; }
    event.preventDefault();
    put(made);
  });

  window.autumnDraft = {
    // Markdown that was pasted, put in at the caret.
    paste: function (words) { put(insert(field.value, field.selectionStart, field.selectionEnd, words)); },
    // Whether the caret stands in a block of code, which takes a paste as it is.
    inCode: function () {
      var page = open(field.value, field.selectionStart, field.selectionEnd);
      return fenced(page.lines, page.from.line);
    },
    // The look of the words now, for the message that leaves the box, or nothing when the field draws them.
    look: function () { return hold.classList.contains('drawn') ? Array.from(sheet.cloneNode(true).childNodes) : null; },
  };
  paint();
})();
