// The lists of the chat, on their way out of it and into the chat composer.
//
// A browser copies the words of a list and leaves its markers behind. When a list is among the
// words the user chose, this script writes the copy instead: as a real list for a program that
// takes one, and with its markers for a program that takes text only. A copy with no list in it
// is left to the browser.
//
// A paste goes the other way: a list or a heading of a web page, or of this chat, comes into the
// chat composer as Markdown.
//
// Both pages load this script. It needs nothing of the page but the classes markdown.js gives to
// what it draws.
(function () {
  'use strict';

  var BLOCKS = /^(ADDRESS|ARTICLE|ASIDE|BLOCKQUOTE|CENTER|DD|DETAILS|DIV|DL|DT|FIGCAPTION|FIGURE|FOOTER|FORM|H[1-6]|HEADER|HR|LI|MAIN|NAV|OL|P|PRE|SECTION|SUMMARY|TABLE|TBODY|TD|TFOOT|TH|THEAD|TR|UL)$/;
  var UNREAD = /^(BUTTON|HEAD|IFRAME|INPUT|NOSCRIPT|OBJECT|SCRIPT|SELECT|STYLE|SVG|TEMPLATE|TEXTAREA|TITLE)$/i;

  function isList(node) { return node.nodeName === 'UL' || node.nodeName === 'OL'; }

  // The number of an item in its list, counted from where the list begins.
  function numberOf(item) {
    var number = item.parentNode.start || 1;
    for (var one = item.parentNode.firstElementChild; one && one !== item; one = one.nextElementSibling) {
      if (one.nodeName === 'LI') { number = (one.value || number) + 1; }
    }
    return item.value || number;
  }

  // ---------------------------------------------------------------- what is chosen, as plain HTML

  // The words of the user stand among buttons, marks and closed panels. None of these is copied.
  function hidden(node, look) {
    return UNREAD.test(node.nodeName) || look.display === 'none' || look.visibility === 'hidden' || look.opacity === '0'
      || (look.userSelect || look.webkitUserSelect) === 'none';
  }

  // A copy of what `range` holds of `node`, put into `into` with none of the classes of the page.
  // `flat` is for the words of one block, where nothing begins a block of its own.
  function gather(node, range, into, flat) {
    if (!range.intersectsNode(node)) { return; }
    if (node.nodeType === 3) {
      var from = node === range.startContainer ? range.startOffset : 0;
      var words = node.data.slice(from, node === range.endContainer ? range.endOffset : node.data.length);
      if (into.closest('pre')) { into.append(words); return; }
      words.split('\n').forEach(function (line, n) {
        if (n) { into.append(document.createElement('br')); }
        if (line) { into.append(line); }
      });
      return;
    }
    if (node.nodeType !== 1) { return; }
    var look = getComputedStyle(node), name = node.nodeName, has = node.classList;
    if (hidden(node, look)) { return; }
    if (name === 'math') { into.append('$' + (node.getAttribute('aria-label') || node.textContent) + '$'); return; }

    var made = null, inner = flat;
    if (has.contains('h')) { made = 'h' + (/\bl([1-6])\b/.exec(node.className) || [0, 3])[1]; inner = true; }
    else if (has.contains('quote')) { made = 'blockquote'; }
    else if (has.contains('fnote')) { made = 'p'; inner = true; }
    else if (/^(UL|OL|LI|PRE|TABLE|THEAD|TBODY|TR|TD|TH|HR|BR|STRONG|EM|DEL|CODE|SUP|A)$/.test(name)) { made = name.toLowerCase(); }
    else if (!flat && !/^(inline|contents)/.test(look.display)) { made = 'p'; }
    if (/^(td|th)$/.test(made)) { inner = true; }

    var box = made ? document.createElement(made) : into;
    // A link to a file of the computer has a path in the place of an address.
    if (made === 'a') { box.setAttribute('href', node.dataset.file || node.getAttribute('href')); }
    if (made === 'li') {
      if (node.parentNode.nodeName === 'OL') {
        if (!into.firstChild) { into.start = numberOf(node); }
      }
      if (has.contains('task')) {
        var tick = document.createElement('input');
        tick.type = 'checkbox';
        tick.disabled = true;
        tick.toggleAttribute('checked', has.contains('done'));
        box.append(tick, ' ');
      }
    }
    if (made) { into.append(box); }
    node.childNodes.forEach(function (one) { gather(one, range, box, inner); });
    if (!made) { return; }
    if (made === 'pre' && node.dataset.lang) { box.dataset.lang = node.dataset.lang; }
    if (/^(hr|br|td|th)$/.test(made)) { return; }
    if (!box.textContent.trim() && !box.querySelector('hr')) { box.remove(); return; }
    // A block that only holds other blocks is no block of the text.
    if (made === 'p' && Array.from(box.children).some(function (one) { return BLOCKS.test(one.nodeName); })) { box.replaceWith.apply(box, box.childNodes); }
    // An item whose own words were not chosen has nothing to put a marker on.
    if (made === 'li' && !own(box).trim()) { box.style.listStyleType = 'none'; }
  }

  // The words of an item without those of the lists inside it.
  function own(item) {
    return Array.from(item.childNodes).map(function (one) { return isList(one) ? '' : one.textContent; }).join('');
  }

  // What the user chose, when there is a list in it, and nothing when there is none. Some words of
  // one item are words and not a list.
  function chosenList() {
    var chosen = window.getSelection();
    if (!chosen || chosen.isCollapsed || chosen.rangeCount !== 1) { return null; }
    var range = chosen.getRangeAt(0), root = range.commonAncestorContainer;
    if (root.nodeType !== 1) { root = root.parentElement; }
    if (!root) { return null; }
    root = root.closest('ul.marks, ol.marks') || root;
    if (!root.matches('.marks') && !root.querySelector('.marks')) { return null; }
    var clean = document.createElement('div');
    gather(root, range, clean, false);
    var items = Array.from(clean.querySelectorAll('li')).filter(function (one) { return own(one).trim(); });
    var alone = items.length === 1 && own(items[0]).replace(/\s/g, '').length === clean.textContent.replace(/\s/g, '').length;
    return items.length && !alone ? clean : null;
  }

  document.addEventListener('copy', function (event) {
    var at = event.target;
    if (event.defaultPrevented || !event.clipboardData || at && at.closest && at.closest('input, textarea, [contenteditable]')) { return; }
    var clean = chosenList();
    if (!clean) { return; }
    event.clipboardData.setData('text/plain', wordsOf(clean, false));
    event.clipboardData.setData('text/html', clean.innerHTML);
    event.preventDefault();
  });

  // ---------------------------------------------------------------- HTML as text

  // The text of a tree of HTML. With `marks` it is Markdown. Without them it is the bare words, and
  // only its lists keep their markers, for those are what makes them lists.
  function wordsOf(root, marks) {
    return blocksOf(root, marks).map(function (one) { return one.text; }).join('\n\n');
  }

  function indent(text, by) { return text.replace(/\n(?!\n|$)/g, '\n' + ' '.repeat(by)); }

  // The blocks of a node, each { list, text }. Words with no block around them make one of their own.
  function blocksOf(node, marks) {
    var out = [], run = '';
    function put(text, list) { if (text.trim()) { out.push({ text: text, list: !!list }); } }
    function flush() { put(run.replace(/[ \t]*\n[ \t]*/g, '\n').trim()); run = ''; }
    node.childNodes.forEach(function (one) {
      if (one.nodeType !== 1 || !(BLOCKS.test(one.nodeName) || one.querySelector('p, div, ul, ol, table, pre, blockquote, h1, h2, h3, h4, h5, h6'))) {
        run += inline(one, marks);
        return;
      }
      if (UNREAD.test(one.nodeName) || one.style.display === 'none') { return; }
      flush();
      var name = one.nodeName;
      if (isList(one)) { put(listOf(one, marks), true); }
      else if (name === 'TABLE') { put(tableOf(one, marks)); }
      else if (name === 'HR') { put(marks ? '---' : ''); }
      else if (name === 'PRE') { put(codeOf(one, marks)); }
      else if (/^H[1-6]$/.test(name)) {
        var head = lineOf(one, marks);
        put(marks && head ? '#'.repeat(Number(name[1])) + ' ' + head : head);
      } else if (name === 'BLOCKQUOTE') {
        var said = wordsOf(one, marks);
        put(marks ? said.replace(/^/gm, '> ').replace(/^> $/gm, '>') : said);
      } else { out.push.apply(out, blocksOf(one, marks)); }
    });
    flush();
    return out;
  }

  function lineOf(node, marks) {
    return Array.from(node.childNodes).map(function (one) { return inline(one, marks); }).join('').replace(/\s+/g, ' ').trim();
  }

  function codeOf(node, marks) {
    var text = node.textContent.replace(/\n$/, '');
    if (!marks) { return text; }
    var lang = node.dataset.lang || (/\blang(?:uage)?-([\w+#.-]+)/.exec(node.className + ' ' + (node.firstElementChild ? node.firstElementChild.className : '')) || [])[1] || '';
    return '```' + lang + '\n' + text + '\n```';
  }

  function listOf(list, marks) {
    var out = [], number = list.start || 1, wide = 2;
    Array.from(list.children).forEach(function (item) {
      // Some programs put a list inside a list with no item around it.
      if (isList(item)) { out.push(' '.repeat(wide) + indent(listOf(item, marks), wide)); return; }
      if (item.nodeName !== 'LI') { return; }
      number = item.value || number;
      var marker = list.nodeName === 'OL' ? number + '. ' : '- ', text = '';
      wide = marker.length;
      number++;
      var tick = item.querySelector('input[type="checkbox"]');
      if (tick && tick.closest('li') === item) { marker += tick.hasAttribute('checked') ? '[x] ' : '[ ] '; }
      blocksOf(item, marks).forEach(function (one) { text += (text || one.list ? '\n' : '') + one.text; });
      if (!text) { return; }
      text = indent(text, wide);
      // An item with a list in it and no words of its own has no line of its own.
      out.push(text.charAt(0) === '\n' ? text.slice(1) : marker + text);
    });
    return out.join('\n');
  }

  function tableOf(table, marks) {
    var rows = Array.from(table.rows).map(function (row) {
      return Array.from(row.cells).map(function (cell) {
        var said = lineOf(cell, marks);
        return marks ? said.replace(/\|/g, '\\|') : said;
      });
    });
    if (!marks) { return rows.map(function (row) { return row.join('\t'); }).join('\n'); }
    var wide = Math.max.apply(null, rows.map(function (row) { return row.length; }).concat(0));
    if (!wide) { return ''; }
    rows.splice(1, 0, new Array(wide).fill('---'));
    return rows.map(function (row) { return '| ' + row.concat(new Array(wide - row.length).fill('')).join(' | ') + ' |'; }).join('\n');
  }

  // The words of a run, with a marker on both sides of what is bold, italic or struck through. A
  // marker has to touch the words, so the space at either end is put outside.
  function inline(node, marks) {
    if (node.nodeType === 3) { return node.data.replace(/[ \t\r\n\f]+/g, ' '); }
    if (node.nodeType !== 1 || UNREAD.test(node.nodeName) || node.style.display === 'none') { return ''; }
    if (node.nodeName === 'BR') { return '\n'; }
    if (marks && node.nodeName === 'CODE') {
      var code = node.textContent, tick = '`';
      while (code.indexOf(tick) >= 0) { tick += '`'; }
      return !code.trim() ? code : tick.length > 1 ? tick + ' ' + code + ' ' + tick : tick + code + tick;
    }
    var said = Array.from(node.childNodes).map(function (one) { return inline(one, marks); }).join('');
    if (!marks || !said.trim() || said.indexOf('\n') >= 0) { return said; }
    var name = node.nodeName, weight = node.style.fontWeight, parts = /^(\s*)([^]*?)(\s*)$/.exec(said), words = parts[2];
    if (name === 'A' && /^(https?:|mailto:|file:|~\/|\/(?!\/)|[A-Z]:[\\/])/i.test(node.getAttribute('href') || '') && node.getAttribute('href') !== words) {
      words = '[' + words + '](' + node.getAttribute('href').replace(/\s/g, '%20') + ')';
    }
    // Some programs write the weight as a style, and one of them writes "not bold" around everything.
    if (/^(S|DEL|STRIKE)$/.test(name) && !/^~~/.test(words)) { words = '~~' + words + '~~'; }
    if ((/^(I|EM)$/.test(name) && node.style.fontStyle !== 'normal' || node.style.fontStyle === 'italic') && !/^\*(?!\*)/.test(words)) { words = '*' + words + '*'; }
    if ((/^(B|STRONG)$/.test(name) && !/^(normal|[1-5]00)$/.test(weight) || /^(bold|[6-9]00)$/.test(weight)) && !/^\*\*/.test(words)) { words = '**' + words + '**'; }
    return parts[1] + words + parts[3];
  }

  // What a paste brings, as Markdown, when it has a list, a heading or a quote in it. Nothing for
  // any other paste: its text is what the user means, as the colours of an editor or the cells of a
  // spreadsheet are not.
  function pasted(data) {
    var html = data && data.getData ? data.getData('text/html') : '';
    if (!/<(li|h[1-6]|blockquote)[\s>]/i.test(html)) { return ''; }
    return wordsOf(new DOMParser().parseFromString(html, 'text/html').body, true);
  }

  window.autumnCopy = { pasted: pasted, words: wordsOf };
})();
