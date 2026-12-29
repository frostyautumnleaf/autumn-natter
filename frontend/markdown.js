// The markdown of the chat, for the window and the remote page alike.
'use strict';

// ---------------------------------------------------------------- the text
//
// The stored text keeps the markers of markdown. They are put in blocks of their own: a
// heading, a list, a block of code, a table, a quote, a rule across the page, and plain text.
// The markers of the text inside a block are taken out, so a bold word reads as a plain word. A
// link is kept as a link: its text is left where it falls and its address is in the link
// itself. No marker of the writing reaches the user.

// The text of a run with the markers of markdown taken out. A link that the cutting of the
// parts made nothing of is answered here as it always was: its text, and its address after
// them, so an address that is not one to follow is at least read.
function plain(text) {
  var words = String(text || '');
  // Two passes, so a bold run with markers of its own inside loses all of them.
  for (var pass = 0; pass < 2; pass++) { words = stripOnce(words); }
  return words;
}

// One run over the text, with the markers taken out.
function stripOnce(text) {
  return text
    // A link gives its text where it falls, and its address follows it.
    .replace(/!\[([^\]]*)\]\(([^)\s]*)[^)]*\)/g, '$1 ($2)')
    .replace(/\[([^\]]*)\]\(([^)\s]*)[^)]*\)/g, '$1 ($2)')
    // An italic or a bold word keeps its text and loses its markers. The markers go in pairs,
    // so a lone marker in the middle of a file name stays.
    .replace(/\*\*\*([^*]+?)\*\*\*/g, '$1')
    .replace(/\*\*([^*]+?)\*\*/g, '$1')
    .replace(/___([^_]+?)___/g, '$1')
    .replace(/__([^_]+?)__/g, '$1')
    .replace(/(^|[^\w*])\*([^*\s][^*]*?)\*(?=[^\w*]|$)/g, '$1$2')
    .replace(/(^|[^\w])_([^_\s][^_]*?)_(?=[^\w]|$)/g, '$1$2')
    .replace(/~~([^~]+?)~~/g, '$1')
    // A part of inline code keeps its text too.
    .replace(/`+/g, '')
    // HTML inside the text is dropped, so no tag can reach the page.
    .replace(/<[^>]*>/g, '');
}

// -------------------------------------------------- the text inside a block
//
// The text of a block is cut into parts: text, and the links in them. A link
// is the one marker of the writing that is kept, for a user may follow it. Every
// other marker is taken out, as it always was. The run is read line by line, so a
// stroke of emphasis in one line is never paired with a stroke in another.

// The address of a link, or nothing when it is not an address to follow. Only
// the addresses a user means to reach are let through: a web page, and a mail.
// The rest - a script of its own, a way from this page - is left as text, so the
// user sees what was written and the program makes nothing of it. The full path of
// a file is a link of another kind, see FILE_PATH.
function linkHref(address) {
  var path = String(address || '');
  if (/^https?:\/\//i.test(path) || /^mailto:/i.test(path)) { return path; }
  return '';
}

// The full path of a file or a folder of the computer. While the setting of the links to files is
// on, a press on such a link opens the file in the general sidebar (see files-panel.js).
var FILE_PATH = /^(?:file:\/\/|~\/|\/(?!\/)|[A-Za-z]:[\\/])/i;

// The path of a link to a file, which begins behind the bracket. Between < and > it is all that is
// between them. Without them it runs to the bracket that closes it, for a model writes the spaces
// of a path as they are.
function filePathAt(rest) {
  var held = /^<([^<>\n]+)>/.exec(rest), path = held ? held[1] : '', n = held ? held[0].length : 0;
  if (!FILE_PATH.test(held ? path : rest)) { return null; }
  for (var deep = 0; !held && n < rest.length; n++) {
    var ch = rest.charAt(n);
    if (ch === ')' && !deep--) { break; }
    if (ch === '(') { deep++; }
  }
  if (!held) {
    path = rest.slice(0, n).replace(/\s+(?:"[^"]*"|'[^']*')\s*$/, '').trim();
    return rest.charAt(n) === ')' ? { path: path, end: n + 1 } : null;
  }
  var ends = /^\s*(?:"[^"\n]*"|'[^'\n]*')?\s*\)/.exec(rest.slice(n));
  return ends ? { path: path, end: n + ends[0].length } : null;
}

// A link at one place of one line of text: the text of it, its address, and
// where the markers of it end. Nothing is made of a bracket that is not closed,
// of a marker that is not behind the bracket, or of an address that is not
// one to follow. A title remaining between the address and the marker that ends it
// has expired there.
function linkAt(words, at) {
  var close = words.indexOf(']', at + 1);
  if (close < 0 || words.charAt(close + 1) !== '(') { return null; }
  // The address runs to the marker that ends it. A pair of markers of rounding
  // inside it belongs to the address, as a web page of a bookshop often has.
  var rest = words.slice(close + 2), address = '', deep = 0, n = 0;
  var file = chatting.files || !asWritten ? filePathAt(rest) : null;
  if (file) {
    var name = words.slice(at + 1, close), end = close + 2 + file.end;
    // With the links to files turned off, the path stands behind the words.
    if (!chatting.files) { return { words: name, after: name ? ' (' + file.path + ')' : file.path, end: end }; }
    return { words: name || file.path, href: file.path, file: true, end: end };
  }
  for (n = 0; n < rest.length; n++) {
    var ch = rest.charAt(n);
    if (ch === ')') { if (!deep) { break; } deep--; }
    else if (ch === '(') { deep++; }
    else if (!deep && /\s/.test(ch)) { break; }
    address += ch;
  }
  var ends = /^\s*(?:"[^"\n]*"|'[^'\n]*')?\s*\)/.exec(rest.slice(n));
  if (!ends) { return null; }
  var href = linkHref(address);
  if (!href) { return null; }
  var said = words.slice(at + 1, close);
  // A link with no text of its own is reads by its address, for a link that
  // reports nothing cannot be checked.
  return { words: said || address, href: href, end: close + 2 + n + ends[0].length };
}

// A word held between markers of boldness: two markers of the same type, and the same two
// further along the line. The asterisks may stand in the middle of a word, for that is how a
// name of a file is written; underscores there are part of a name. A run of three closes with its
// last two, so the third is left to the italics inside: ***both*** is bold and italic.
function boldAt(words, at) {
  var mark = words.charAt(at);
  if (words.charAt(at + 1) !== mark) { return null; }
  var before = at > 0 ? words.charAt(at - 1) : '';
  if (mark === '_' && before && /[A-Za-z0-9_]/.test(before)) { return null; }
  var rest = words.slice(at + 2), near = 0;
  for (;;) {
    var close = rest.indexOf(mark + mark, near);
    if (close < 0) { return null; }
    while (rest.charAt(close + 2) === mark) { close++; }
    var said = rest.slice(0, close), after = rest.charAt(close + 2);
    if (said && !/^\s/.test(said) && !/[\s\\]$/.test(said)
        && (mark !== '_' || !after || !/[A-Za-z0-9_]/.test(after))) {
      return { words: said, end: at + 2 + close + 2 };
    }
    near = close + 2;
  }
}

// A run held between single markers of italics. A marker inside a word is part of a name, a
// product or a pattern of files, and pairs of markers on the way belong to bold inside.
function italicAt(words, at) {
  var mark = words.charAt(at);
  if (words.charAt(at + 1) === mark) { return null; }
  var before = at > 0 ? words.charAt(at - 1) : '';
  if (before === mark || /[A-Za-z0-9_\\]/.test(before)) { return null; }
  var close = at + 1;
  while ((close = words.indexOf(mark, close)) >= 0) {
    var run = 1;
    while (words.charAt(close + run) === mark) { run++; }
    if (run !== 2) {
      var last = close + run - 1;
      var said = words.slice(at + 1, last), after = words.charAt(last + 1);
      if (said && !/^\s/.test(said) && !/[\s\\]$/.test(said) && !/[A-Za-z0-9_]/.test(after)) {
        return { words: said, end: last + 1 };
      }
    }
    close += run;
  }
  return null;
}

// A run held between two tildes. A lone tilde remains ordinary text.
function strikeAt(words, at) {
  if (words.slice(at, at + 2) !== '~~') { return null; }
  var close = words.indexOf('~~', at + 2);
  if (close < 0) { return null; }
  var said = words.slice(at + 2, close);
  if (!said || /^\s/.test(said) || /\s$/.test(said)) { return null; }
  return { words: said, end: close + 2 };
}

// Mathematics inside a line: $x$, $$x$$, \(x\) or \[x\]. A single dollar opens only before a
// character and closes only after one and not before a word or a number, so that prices and the
// names of variables of a shell remain text.
function mathAt(words, at) {
  var two = words.slice(at, at + 2), open = '', close = '', display = false;
  if (two === '$$') { open = close = '$$'; display = true; }
  else if (two === '\\(') { open = two; close = '\\)'; }
  else if (two === '\\[') { open = two; close = '\\]'; display = true; }
  else if (words.charAt(at) === '$') { open = close = '$'; }
  else { return null; }
  var from = at + open.length;
  if (open === '$' && (/[A-Za-z0-9$]/.test(words.charAt(at - 1))
      || /^(\s|\$|$)/.test(words.charAt(from)))) { return null; }
  var end = words.indexOf(close, from);
  while (open === '$' && end > 0 && words.charAt(end - 1) === '\\') {
    end = words.indexOf(close, end + 1);
  }
  if (end < 0) { return null; }
  var said = words.slice(from, end);
  if (!said.trim()) { return null; }
  if (open === '$' && (/\s$/.test(said) || /[A-Za-z0-9$]/.test(words.charAt(end + 1)))) {
    return null;
  }
  // An escaped bracket of ordinary text, as a citation \[1\] is, holds no mathematics.
  if (open === '\\[' && !/[\\^_=+]/.test(said)) { return null; }
  return { words: said.trim(), math: true, display: display, end: end + close.length };
}

// The name of a footnote: a number, or a word. Anything else in these brackets is text, as the
// [^a-z] of a pattern is.
var FOOT_NAME = '([0-9]+|[A-Za-z][A-Za-z0-9_]*)';
var FOOT_MARK = new RegExp('^\\[\\^' + FOOT_NAME + '\\]');
var FOOT_LINE = new RegExp('^\\[\\^' + FOOT_NAME + '\\]:\\s*(.*)$');

// A run between matching backtick markers. Code spans keep their contents literally: links,
// emphasis and colour markers inside them are text, not formatting.
function codeAt(words, at) {
  var ticks = 1;
  while (words.charAt(at + ticks) === '`') { ticks++; }
  var marker = new Array(ticks + 1).join('`');
  var before = at - 1, slashes = 0;
  while (before >= 0 && words.charAt(before--) === '\\') { slashes++; }
  if (slashes % 2) { return null; }
  var close = at + ticks;
  while (close < words.length) {
    close = words.indexOf(marker, close);
    if (close < 0) { return null; }
    var left = close > 0 ? words.charAt(close - 1) : '';
    var right = words.charAt(close + ticks);
    if (left !== '`' && right !== '`') {
      var said = words.slice(at + ticks, close).replace(/\n/g, ' ');
      if (said.length > 1 && said.charAt(0) === ' ' && said.charAt(said.length - 1) === ' '
          && /[^ ]/.test(said)) { said = said.slice(1, -1); }
      return { words: said, code: true, end: close + ticks };
    }
    close += ticks;
  }
  return null;
}

// The four colours a model may put on its text, and the class that paints each
// of them. The names and the markers are the same in the engine, which takes them
// out of the conversation that goes back to the model, and in the stylesheet, which shows
// what each of them looks like.
var COLOUR_OPEN = /^<(green|light_green|red|light_red)>/;
var COLOUR_CLOSE = { green: '</green>', light_green: '</light_green>',
  red: '</red>', light_red: '</light_red>' };
var COLOUR_CLASS = { green: 'tint-green', light_green: 'tint-light-green',
  red: 'tint-red', light_red: 'tint-light-red' };

// A colour the model requested: the text between a marker that opens one of the
// four colours and the marker that closes that colour again. The run is read inside
// one line, as every other marker of this page is. Nothing returns while the
// switch of the colours remains off, while no marker of a colour is here, and
// while nothing closes it: the text then remains as they were written, so a marker
// that is only half arrive is not lost from the answer.
function colourAt(words, at) {
  if (!chatting.colour) { return null; }
  var open = COLOUR_OPEN.exec(words.slice(at));
  if (!open) { return null; }
  var close = COLOUR_CLOSE[open[1]];
  var from = at + open[0].length;
  var end = words.indexOf(close, from);
  // A pair of markers with nothing between them is no colour, and is left as it
  // was written, as the engine leaves it.
  if (end <= from) { return null; }
  return { words: words.slice(from, end), colour: open[1], end: end + close.length };
}

// Set while the words of the user are drawn. A model that writes a tag or a lone marker means
// nothing by it, but what the user wrote is shown whole: a tag they ask about, or a backtick.
var asWritten = false;

// The parts of one line of text. `style` is what the run being read is already inside of, so
// bold, italics, a line through and a colour may hold one another.
function lineParts(line, out, style) {
  var words = String(line || ''), run = '', n = 0;
  style = style || {};
  function put(part) {
    var made = Object.assign({}, style, part);
    delete made.end;
    out.push(made);
  }
  // The emphasis was read above, so a marker still in the run is part of the text, as the
  // asterisk of *.txt is.
  function flush() {
    if (!run) { return; }
    if (asWritten) { put({ words: run }); run = ''; return; }
    put({ words: run.replace(/!\[([^\]]*)\]\(([^)\s]*)[^)]*\)/g, '$1 ($2)')
      .replace(/\[([^\]]*)\]\(([^)\s]*)[^)]*\)/g, '$1 ($2)')
      .replace(/`+/g, '').replace(/<[^>]*>/g, '') });
    run = '';
  }
  function inside(held, more) {
    flush();
    lineParts(held.words, out, Object.assign({}, style, more));
    n = held.end;
  }
  function take(part) {
    flush();
    put(part);
    n = part.end;
  }
  while (n < words.length) {
    var ch = words.charAt(n);
    var back = n > 0 ? words.charAt(n - 1) : '';
    // A dollar with a line before it is a dollar.
    if (ch === '\\' && words.charAt(n + 1) === '$') { run += '$'; n += 2; continue; }
    if (ch === '`') {
      var code = codeAt(words, n);
      if (code) { take(code); continue; }
    }
    if (ch === '$' || ch === '\\') {
      var math = mathAt(words, n);
      if (math) { take(math); continue; }
      if (words.slice(n, n + 2) === '$$') { run += '$$'; n += 2; continue; }
    }
    if (ch === '[' && back !== '\\' && back !== '!') {
      var foot = FOOT_MARK.exec(words.slice(n));
      if (foot) { take({ words: foot[1], foot: true, end: n + foot[0].length }); continue; }
      var link = linkAt(words, n);
      if (link) { take({ words: plain(link.words) + (link.after || ''), href: link.href, file: link.file, end: link.end }); continue; }
    }
    if (ch === '*' || ch === '_') {
      var bold = boldAt(words, n);
      // With bold switched off the markers still go, and the words are of the ordinary weight.
      if (bold) { inside(bold, chatting.bold ? { bold: true } : {}); continue; }
      var italic = italicAt(words, n);
      if (italic) { inside(italic, { italic: true }); continue; }
    }
    if (ch === '~') {
      var strike = strikeAt(words, n);
      if (strike) { inside(strike, { strike: true }); continue; }
    }
    if (ch === '<') {
      // The text the model put a colour on, read before the address of a link,
      // for a colour is the shorter marker of the two and is here more often.
      var painted = !asWritten && colourAt(words, n);
      if (painted) { inside(painted, { colour: painted.colour }); continue; }
      // An address between markers of less-than is a link of its own, and the
      // address is all of its text.
      var straight = /^<((?:https?:\/\/|mailto:)[^\s<>]*)>/.exec(words.slice(n));
      if (straight) {
        take({ words: plain(straight[1]), href: linkHref(straight[1]),
          end: n + straight[0].length });
        continue;
      }
    }
    run += ch; n++;
  }
  flush();
  return out;
}

// The parts of the text of one block. The text of a block may remains over more
// than one line, and every line is read on its own.
function inlineParts(text) {
  var lines = String(text || '').split('\n'), out = [];
  for (var n = 0; n < lines.length; n++) {
    if (n) { out.push({ words: '\n' }); }
    lineParts(lines[n], out);
  }
  return out;
}

// The text of a list of parts, as the user sees it.
function inlineWords(parts) {
  var said = '';
  for (var n = 0; n < parts.length; n++) { said += parts[n].words; }
  return said;
}

// A card of the board, named in an answer as [c3]: a press shows it. Only where there is a board.
var CARD = /\[c\d{1,4}\]/g;
function namesCards(part) {
  return !!(part.words && !part.href && !part.code && !part.math && !part.foot && window.autumnBoard && window.autumnBoard.any() && part.words.search(CARD) >= 0);
}
function cardsInto(words) {
  var held = document.createDocumentFragment(), from = 0;
  words.replace(CARD, function (found, at) {
    if (at > from) { held.appendChild(document.createTextNode(words.slice(from, at))); }
    var link = make('a', 'link card');
    link.dataset.card = found.slice(1, -1);
    link.setAttribute('role', 'link');
    link.setAttribute('tabindex', '0');
    link.setAttribute('title', 'Show this card on the board');
    link.textContent = found.slice(1, -1);
    held.appendChild(link);
    from = at + found.length;
    return found;
  });
  if (from < words.length) { held.appendChild(document.createTextNode(words.slice(from))); }
  return held;
}

// The links and the colours of a run of text as one line. A link that arrives
// changes the appearance of a block as much as a new line of text does, and so does a
// colour the model requested, so both are in the format of the text.
function linkShape(text) {
  var parts = inlineParts(text), shape = '';
  for (var n = 0; n < parts.length; n++) {
    if (parts[n].href) { shape += ' link' + parts[n].href; }
    if (parts[n].colour) { shape += ' colour' + parts[n].colour; }
    if (parts[n].code) { shape += ' inline-code'; }
    if (parts[n].bold) { shape += ' b'; }
    if (parts[n].italic) { shape += ' i'; }
    if (parts[n].strike) { shape += ' s'; }
    if (parts[n].math) { shape += ' math' + parts[n].words; }
    if (parts[n].foot) { shape += ' foot' + parts[n].words; }
    if (namesCards(parts[n])) { shape += ' cards' + parts[n].words.match(CARD).join(); }
  }
  return shape;
}

// The link itself. Its text is set as text and never as markers, so nothing the
// model wrote can come into the page as a tag. The address is in the tip of
// the link, and the link is opened away from this page, so the chat is never
// navigated away from and nothing is fetched for it.
function linkNode(words, href, fade, file) {
  var link = make('a', 'link' + (fade && !reduce ? ' fade' : ''));
  if (file) {
    // No address, so nothing but the press on it leads anywhere: this page never goes to a file.
    link.classList.add('file');
    link.dataset.file = href;
    link.setAttribute('role', 'link');
    link.setAttribute('tabindex', '0');
    link.setAttribute('title', 'Open ' + href + ' in the sidebar');
    link.textContent = words;
    return link;
  }
  link.setAttribute('href', href);
  link.setAttribute('title', href);
  link.setAttribute('target', '_blank');
  link.setAttribute('rel', 'noopener noreferrer external');
  link.textContent = words;
  return link;
}

function inlineCodeNode(words, fade) {
  var held = make('code', 'inline-code');
  if (fade) { fresh(held, words); }
  else { held.textContent = words; }
  return held;
}

// The parts of a run of text put into a node. `fade` puts the text behind a
// fade, as the new text of an answer is. Every text is set as text and never as markers.
function inlineInto(node, parts, fade) {
  for (var n = 0; n < parts.length; n++) {
    var part = parts[n];
    if (!part.words) { continue; }
    var made;
    if (part.code) { made = inlineCodeNode(part.words, fade); }
    else if (part.math) { made = mathNode(part.words, part.display); }
    else if (part.foot) { made = make('sup', 'fnref'); made.textContent = part.words; }
    else if (part.href) { made = linkNode(part.words, part.href, fade, part.file); }
    else if (namesCards(part)) { made = cardsInto(part.words); }
    else if (fade && !reduce) { made = make('span', 'ink'); made.textContent = part.words; }
    else { made = document.createTextNode(part.words); }
    var around = [
      part.colour ? ['span', COLOUR_CLASS[part.colour] || ''] : null,
      part.strike ? ['del'] : null,
      part.italic ? ['em'] : null,
      part.bold ? ['strong'] : null
    ];
    for (var w = 0; w < around.length; w++) {
      if (!around[w]) { continue; }
      var held = make(around[w][0], around[w][1]);
      held.appendChild(made);
      made = held;
    }
    putLast(node, made);
  }
}

// The markers of the lines that begin a table or a quote. The line under the header
// of a table is made of cells of dashes, and a colon at either end of one reports
// which way the text of that column remains.
var QUOTE_LINE = /^(?:>\s?)+(.*)$/;
var RULE_CELL = /^:?-+:?$/;
// The line that is a rule across the page: three of one marker, with space between
// them, and nothing else on the line.
var RULE_LINE = /^([-*_])(?:[ \t]*\1){2,}[ \t]*$/;

// The cells of one line, with the text in them as they were written. The wall
// at each end of a row is cut off, and a pipe with a line before it is a pipe
// of the text and not a wall between two cells.
function splitCells(line) {
  var text = String(line).trim();
  if (text.charAt(0) === '|') { text = text.slice(1); }
  if (text.length > 1 && text.charAt(text.length - 1) === '|'
      && text.charAt(text.length - 2) !== '\\') { text = text.slice(0, -1); }
  var out = [], word = '';
  for (var n = 0; n < text.length; n++) {
    var ch = text.charAt(n);
    if (ch === '\\' && text.charAt(n + 1) === '|') { word += '|'; n++; continue; }
    if (ch === '|') { out.push(word); word = ''; continue; }
    word += ch;
  }
  out.push(word);
  for (var m = 0; m < out.length; m++) { out[m] = out[m].replace(/^\s+|\s+$/g, ''); }
  return out;
}

// Which way the text of each column remains, read from the line of dashes under
// the header: left, centre, right, or as they come.
function tableAligns(line) {
  var raw = splitCells(line), out = [];
  for (var n = 0; n < raw.length; n++) {
    var cell = raw[n];
    var before = cell.charAt(0) === ':';
    var after = cell.charAt(cell.length - 1) === ':';
    out.push(before && after ? 'c' : after ? 'r' : before ? 'l' : '');
  }
  return out;
}

// Whether a line is the line of dashes under the header of a table. The line must
// hold a wall, or three markers on their own - which draw a rule across the page
// and are no table - would be taken for one.
function isRuleRow(line) {
  if (line.indexOf('|') < 0) { return false; }
  var cells = splitCells(line);
  if (!cells.length) { return false; }
  for (var n = 0; n < cells.length; n++) {
    if (!RULE_CELL.test(cells[n])) { return false; }
  }
  return true;
}

// Whether a line goes on as a row of the table that is being read. A quote, a
// heading, or a fence is an item of its own and ends the table.
function isRow(cut) {
  return !!cut && cut.indexOf('|') >= 0 && !QUOTE_LINE.test(cut)
    && !/^```/.test(cut) && !/^(#{1,6})\s/.test(cut);
}

// The blocks of one list of lines, with the markers of the writing left in the text of each
// block: the text inside a block are cut into parts after it. A quote holds lines of its own,
// and so the rule runs over them again: a list, a heading, a block of code, a rule, or a quote
// may be inside a quote.
function blocksFromLines(lines) {
  var out = [];
  var para = [];
  var list = null;
  // How far in the items of each depth of that list stand.
  var indents = [];
  var fence = null;
  // The lines of a quote that is being read, and the table that is being read.
  var quote = null;
  var table = null;
  // The word after the three markers of a fence reports which type of file the block holds, and
  // the colours of the block follow it.
  var fenceLang = '';
  function flushPara() {
    var joined = para.join('\n').replace(asWritten ? /\s+$/ : /^\s+|\s+$/g, '');
    if (joined) { out.push({ kind: 'text', text: joined }); }
    para = [];
  }
  function flushList() {
    if (list && list.length) { out.push({ kind: 'list', items: list.slice() }); }
    list = null;
  }
  function flushQuote() {
    if (quote && quote.length) {
      var made = blocksFromLines(quote);
      if (made.length) { out.push({ kind: 'quote', blocks: made }); }
    }
    quote = null;
  }
  function flushTable() {
    if (table) {
      // Every row is created as wide as the widest item in the table, so the sandbox boundaries
      // of it remain straight when a row lost a cell on the way.
      var wide = table.head.length;
      for (var n = 0; n < table.rows.length; n++) {
        if (table.rows[n].length > wide) { wide = table.rows[n].length; }
      }
      while (table.head.length < wide) { table.head.push(''); }
      while (table.align.length < wide) { table.align.push(''); }
      for (var m = 0; m < table.rows.length; m++) {
        while (table.rows[m].length < wide) { table.rows[m].push(''); }
      }
      table.width = wide;
      out.push(table);
    }
    table = null;
  }

  for (var n = 0; n < lines.length; n++) {
    var line = lines[n];
    var cut = line.replace(/^\s*/, '');
    // A table goes on for as long as the lines are rows of cells, and ends at the first line
    // that is not one.
    if (table) {
      if (isRow(cut)) { table.rows.push(splitCells(cut)); continue; }
      flushTable();
    }
    // A quote goes on for as long as the lines carry the marker, and ends at the first line
    // that does not.
    if (quote !== null) {
      var more = QUOTE_LINE.exec(cut);
      if (more) { quote.push(more[1]); continue; }
      flushQuote();
    }
    if (fence !== null) {
      if (/^```/.test(cut)) {
        out.push({ kind: 'code', text: fence.join('\n').replace(/\s+$/, ''),
          lang: fenceLang });
        fence = null;
        fenceLang = '';
      } else {
        fence.push(line);
      }
      continue;
    }
    if (/^```/.test(cut)) {
      var opened = /^```[ \t]*([A-Za-z0-9+#._-]{1,20})/.exec(cut);
      flushList(); flushPara();
      fence = [];
      fenceLang = opened ? opened[1] : '';
      continue;
    }
    var head = /^(#{1,6})\s+(.*)$/.exec(cut);
    if (head) {
      flushList(); flushPara();
      out.push({ kind: 'heading', text: head[2], level: head[1].length });
      continue;
    }
    // The markers across the page, dividing one part of an answer from the next.
    // The search for them is before the markers of a list, for three markers with
    // space between them are a rule and not three items; and a line of dashes
    // under a row of cells was read above as the line of a table. A line of
    // dashes under a line of text is a rule here too, for the program has no
    // heading made by an underline.
    if (RULE_LINE.test(cut)) {
      flushList(); flushPara();
      out.push({ kind: 'rule' });
      continue;
    }
    var foot = FOOT_LINE.exec(cut);
    if (foot) {
      flushList(); flushPara();
      out.push({ kind: 'footnote', id: foot[1], text: foot[2] });
      continue;
    }
    // Mathematics on lines of its own. One that was never closed is text as it was written.
    var math = mathBlockAt(lines, n);
    if (math) {
      flushList(); flushPara();
      out.push({ kind: 'math', text: math.text });
      n = math.end;
      continue;
    }
    var item = /^([-*+]|\d+[.)])\s+(.*)$/.exec(cut);
    if (item) {
      flushPara();
      var indent = line.slice(0, line.length - cut.length).replace(/\t/g, '    ').length;
      if (!list) { list = []; indents = [indent]; }
      while (indents.length > 1 && indent < indents[indents.length - 1]) { indents.pop(); }
      if (indent >= indents[indents.length - 1] + 2) { indents.push(indent); }
      // Dots after numbers, or numbers after dots, are a list of their own.
      if (list.length && indents.length === 1 && list[0].ordered !== /\d/.test(item[1])) { flushList(); list = []; }
      var entry = { text: item[2], ordered: /\d/.test(item[1]), depth: indents.length - 1 };
      if (entry.ordered) { entry.number = parseInt(item[1], 10); }
      var task = /^\[([ xX])\](?:\s+|$)(.*)$/.exec(entry.text);
      if (task) { entry.task = task[1] !== ' '; entry.text = task[2]; }
      list.push(entry);
      continue;
    }
    if (!cut) {
      // A blank line before an item that is further in does not end the list it is part of.
      var next = n + 1;
      while (next < lines.length && !lines[next].trim()) { next++; }
      if (list && /^(\t|\s{2,})\s*([-*+]|\d+[.)])\s+/.test(lines[next] || '')) { continue; }
      // Blank lines between the items of a list leave it one list: a list of numbers whose items
      // are set apart is not a row of lists that each begin at 1.
      var after = /^(\s*)([-*+]|\d+[.)])\s+/.exec(lines[next] || '');
      if (list && after && /\d/.test(after[2]) === list[0].ordered) { continue; }
      flushList(); flushPara();
      continue;
    }
    // A table is a row of cells with the line of dashes under it. The row of
    // cells is read again below, as the header of a table with no rows yet; the
    // line of dashes under it has expired here.
    var under = n + 1 < lines.length ? lines[n + 1].replace(/^\s*/, '') : '';
    if (cut.indexOf('|') >= 0 && isRuleRow(under)) {
      flushList(); flushPara();
      table = { kind: 'table', head: splitCells(cut), align: tableAligns(under),
        rows: [] };
      n++;
      continue;
    }
    // The marker of another voice at the header of the line.
    var quoted = QUOTE_LINE.exec(cut);
    if (quoted) {
      flushList(); flushPara();
      quote = [quoted[1]];
      continue;
    }
    flushList();
    para.push(line);
  }
  if (fence !== null) {
    out.push({ kind: 'code', text: fence.join('\n').replace(/\s+$/, ''), lang: fenceLang });
  }
  flushTable();
  flushQuote();
  flushList();
  flushPara();
  return out;
}

// The mathematics that starts at this line and takes whole lines: between $$ and $$, or
// between \[ and \].
function mathBlockAt(lines, at) {
  var first = lines[at].trim();
  var close = first.slice(0, 2) === '$$' ? '$$' : first.slice(0, 2) === '\\[' ? '\\]' : '';
  if (!close) { return null; }
  var held = [], text = first.slice(2);
  for (var n = at; n < lines.length; n++) {
    if (n > at) { text = lines[n].trim(); }
    var end = text.indexOf(close);
    if (end >= 0) {
      // Words after the closing marker make this a line of text with mathematics in it.
      if (end !== text.length - 2) { return null; }
      held.push(text.slice(0, end));
      var said = held.join('\n').trim();
      return said ? { text: said, end: n } : null;
    }
    held.push(text);
  }
  return null;
}

// The blocks of one message. Each block has a type and text of its own.
function blocks(text) {
  return blocksFromLines(String(text || '').split('\n'));
}

// The box of an item of a list of tasks, empty or ticked.
function taskMark(done) {
  var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('class', 'taskbox');
  svg.setAttribute('role', 'img');
  svg.setAttribute('aria-label', done ? 'Done' : 'Not done');
  var box = document.createElementNS(svg.namespaceURI, 'rect');
  var places = { x: 1.75, y: 1.75, width: 12.5, height: 12.5, rx: 3.5 };
  for (var name in places) { box.setAttribute(name, places[name]); }
  svg.appendChild(box);
  if (done) {
    var tick = document.createElementNS(svg.namespaceURI, 'path');
    tick.setAttribute('d', 'M4.7 8.3l2.3 2.3 4.4-4.9');
    svg.appendChild(tick);
  }
  return svg;
}

// A list, with the items that are further in as lists inside the item above them.
function listNode(items) {
  var ordered = items.some(function (one) { return one.ordered && !one.depth; });
  var open = [make(ordered ? 'ol' : 'ul', 'marks')];
  // A list that does not begin at 1 says where it begins, so numbers go on after a paragraph.
  var first = items.find(function (one) { return one.ordered && !one.depth; });
  if (ordered && first && first.number > 1) { open[0].start = first.number; }
  for (var n = 0; n < items.length; n++) {
    var item = items[n], depth = item.depth || 0;
    while (open.length > depth + 1) { open.pop(); }
    // Bullets and numbers that are further in make lists of their own.
    if (depth && open.length === depth + 1
        && (open[depth].tagName === 'OL') !== item.ordered) { open.pop(); }
    var above = open[open.length - 1].lastElementChild;
    if (open.length < depth + 1 && above) {
      var inner = make(item.ordered ? 'ol' : 'ul', 'marks');
      above.appendChild(inner);
      open.push(inner);
    }
    var li = make('li');
    if (item.task !== undefined) {
      li.className = item.task ? 'task done' : 'task';
      li.appendChild(taskMark(item.task));
    }
    var words = make('span', 'li-words');
    inlineInto(words, inlineParts(item.text), false);
    li.appendChild(words);
    open[open.length - 1].appendChild(li);
  }
  return open[0];
}

// One block of text, as the window sets it.
function blockNode(block) {
  if (block.kind === 'rule') {
    // The markers across the page. A hairline of its own, between the two parts of the answer
    // it divides.
    return make('hr', 'mdrule');
  }
  if (block.kind === 'heading') {
    var level = Math.max(1, Math.min(6, block.level || 1));
    var head = make('div', 'h l' + level);
    var span = make('span');
    inlineInto(span, inlineParts(block.text), false);
    head.appendChild(span);
    return head;
  }
  if (block.kind === 'list') { return listNode(block.items); }
  if (block.kind === 'math') {
    var shown = make('div', 'mathblock');
    shown.appendChild(mathNode(block.text, true));
    return shown;
  }
  if (block.kind === 'footnote') {
    var note = make('div', 'fnote');
    var name = make('sup');
    name.textContent = block.id;
    var told = make('span');
    inlineInto(told, inlineParts(block.text), false);
    note.append(name, told);
    return note;
  }
  if (block.kind === 'quote') {
    // The text of another voice. What is inside a quote is markdown as much as anything else,
    // so the blocks of it are created by the same rule.
    var quote = make('div', 'quote');
    for (var q = 0; q < block.blocks.length; q++) {
      quote.appendChild(blockNode(block.blocks[q]));
    }
    return quote;
  }
  if (block.kind === 'table') {
    // A table of the markdown. The header is always the first row, which is how the markers of
    // a table say which row it was.
    var wrap = make('div', 'tablewrap');
    var table = make('table', 'mdtable');
    var wide = block.width || block.head.length;
    var head = make('tr');
    for (var c = 0; c < wide; c++) {
      var th = make('th');
      inlineInto(th, inlineParts(block.head[c] || ''), false);
      if (block.align[c]) { th.className = 'a' + block.align[c]; }
      head.appendChild(th);
    }
    var thead = make('thead');
    thead.appendChild(head);
    table.appendChild(thead);
    if (block.rows.length) {
      var body = make('tbody');
      for (var r = 0; r < block.rows.length; r++) {
        var row = make('tr');
        for (var k = 0; k < wide; k++) {
          var td = make('td');
          inlineInto(td, inlineParts(block.rows[r][k] || ''), false);
          if (block.align[k]) { td.className = 'a' + block.align[k]; }
          row.appendChild(td);
        }
        body.appendChild(row);
      }
      table.appendChild(body);
    }
    wrap.appendChild(table);
    return wrap;
  }
  if (block.kind === 'code') {
    var code = make('pre', 'code');
    code.dataset.lang = block.lang || '';
    watchCode(code);
    paintCode(code, block.text, block.lang);
    return codeBox(code);
  }
  var text = make('div', 'body');
  inlineInto(text, inlineParts(block.text), false);
  return text;
}

// The words of the user put into a node: their lists, code and bold words as such, and the rest as
// it was written. Words with nothing of the kind in them are left exactly as they are.
function saidInto(node, text) {
  asWritten = true;
  try {
    var made = blocks(text);
    var bare = made.every(function (block) {
      return block.kind === 'text' && inlineParts(block.text).every(function (part) { return Object.keys(part).length === 1; });
    });
    if (bare) { node.textContent = text; }
    else { made.forEach(function (block) { node.appendChild(blockNode(block)); }); }
  } finally { asWritten = false; }
}

// The blocks of an answer as one line, so a change of form is seen at once.
function shapeOf(made) {
  var parts = [];
  for (var n = 0; n < made.length; n++) {
    var block = made[n];
    var one = block.kind + (block.level || 0) + (block.items ? block.items.length : 0);
    // A row of cells added to a table, and a block added to a quote, change the form of the
    // answer as much as a line of text does.
    if (block.rows) {
      var lastRow = block.rows.length ? block.rows[block.rows.length - 1] : block.head;
      one += block.rows.length + 'row' + lastRow.join('\u0001');
    }
    // A link that arrived changes the appearance of a block as much as a new line of text does,
    // so the links of the text is in the form too. The text of a table is in it already, and a
    // block of code keeps its markers whole.
    if (block.kind === 'text' || block.kind === 'heading') { one += linkShape(block.text); }
    if (block.kind === 'footnote') { one += block.id + linkShape(block.text); }
    if (block.items) {
      for (var k = 0; k < block.items.length; k++) {
        var item = block.items[k];
        one += ';' + item.depth + (item.ordered ? 'o' + (item.number || '') : 'u') + item.task + linkShape(item.text);
      }
    }
    if (block.blocks) { one += 'quote(' + shapeOf(block.blocks) + ')'; }
    parts.push(one);
  }
  return parts.join(' ');
}

// The text of the last block, as they were written. Only that block can still grow.
function tailText(made) {
  if (!made.length) { return ''; }
  var last = made[made.length - 1];
  if (last.kind === 'list') { return last.items[last.items.length - 1].text; }
  // The text that can still grow is the last cell of the last row of a table, and the last text
  // inside a quote.
  if (last.kind === 'table') {
    var row = last.rows.length ? last.rows[last.rows.length - 1] : last.head;
    return row.length ? row[row.length - 1] : '';
  }
  if (last.kind === 'quote') { return last.blocks.length ? tailText(last.blocks) : ''; }
  // Mathematics on lines of its own is put down once it is closed, and does not grow.
  if (last.kind === 'math') { return ''; }
  return last.text || '';
}

// The node inside a block that holds the text which can still grow.
function holderOf(node) {
  if (!node) { return null; }
  if (node.tagName === 'UL' || node.tagName === 'OL') {
    var words = node.querySelectorAll('.li-words');
    return words[words.length - 1] || node;
  }
  if (node.classList.contains('mathblock')) { return null; }
  if (node.classList.contains('fnote')) { return node.lastChild; }
  if (node.classList.contains('h')) { return node.lastChild; }
  // The text that can still grow is in the last block of a quote, and in the last cell of the
  // last row of a table.
  if (node.classList.contains('quote')) {
    return node.lastElementChild ? holderOf(node.lastElementChild) : node;
  }
  if (node.classList.contains('tablewrap')) {
    return node.querySelector('tbody tr:last-child td:last-child')
      || node.querySelector('thead tr:last-child th:last-child') || node;
  }
  // The text of a block of code is in the block, and the marker of the copy is beside it, so
  // the block is what can still grow.
  if (node.classList.contains('codebox')) { return node.querySelector('pre.code') || node; }
  return node;
}

// The new text of the block that can still grow. They are given as they were written, and put
// on the page as parts. A block of code is painted again whole, so its colours stay right while
// the text arrive; a block of text takes the new text at its end, behind a fade.
function putTail(holder, written, rebuilt, fadeRebuilt) {
  if (holder.classList.contains('code')) {
    // The place the block was at is kept across the painting, for a block of code the user was
    // reading in the middle must not be sent back to its first line because a colour was put on
    // a note about it.
    var place = holder.scrollTop;
    // Text the user is selecting must not move from under the pointer.
    if (userHolds(holder)) { holder.dataset.looked = '1'; }
    paintCode(holder, written, holder.dataset.lang || '');
    if (holder.dataset.looked === '1') { putPlace(holder, place); }
    else { placeCode(holder); }
    return;
  }
  var parts = inlineParts(written);
  var want = inlineWords(parts);
  if (rebuilt) {
    // A changed Markdown shape may rebuild text the user has already read.
    // Only fade the first rendering, so completed inline formatting does not flash it again.
    holder.textContent = '';
    inlineInto(holder, parts, fadeRebuilt);
    return;
  }
  var have = holder.textContent;
  // What is drawn of mathematics is not its text, so a run with some is always put on again.
  if (!parts.some(function (part) { return part.math; })
      && want.length > have.length && want.slice(0, have.length) === have) {
    // Only text was added to the end, and no link arrived, so what is on the page keeps its
    // place.
    fresh(holder, want.slice(have.length));
  } else {
    // The text changed instead of growing: a marker was finished, or a link was removed. The
    // block is put on again whole.
    holder.textContent = '';
    inlineInto(holder, parts, false);
  }
}

// ---------------------------------------------------------------- the mathematics
//
// The TeX a model writes is turned into MathML, which the page sets by itself: no library and
// no file is read for it. A command this does not know is shown as it was written.

function texList(words, kind) {
  var out = {};
  words.split(' ').forEach(function (one) {
    var at = one.indexOf(kind);
    out[one.slice(0, at)] = one.slice(at + 1);
  });
  return out;
}

// Letters of other alphabets, which are names.
var TEX_LETTERS = texList('alpha=α beta=β gamma=γ delta=δ epsilon=ϵ varepsilon=ε zeta=ζ eta=η '
  + 'theta=θ vartheta=ϑ iota=ι kappa=κ lambda=λ mu=μ nu=ν xi=ξ pi=π rho=ρ sigma=σ tau=τ '
  + 'upsilon=υ phi=ϕ varphi=φ chi=χ psi=ψ omega=ω Gamma=Γ Delta=Δ Theta=Θ Lambda=Λ Xi=Ξ Pi=Π '
  + 'Sigma=Σ Phi=Φ Psi=Ψ Omega=Ω infty=∞ partial=∂ nabla=∇ ell=ℓ hbar=ℏ emptyset=∅', '=');
var TEX_SIGNS = texList('times:× cdot:⋅ div:÷ pm:± mp:∓ leq:≤ le:≤ geq:≥ ge:≥ neq:≠ ne:≠ '
  + 'approx:≈ equiv:≡ sim:∼ simeq:≃ cong:≅ propto:∝ ll:≪ gg:≫ to:→ rightarrow:→ leftarrow:← '
  + 'gets:← Rightarrow:⇒ Leftarrow:⇐ Leftrightarrow:⇔ leftrightarrow:↔ mapsto:↦ implies:⟹ '
  + 'iff:⟺ uparrow:↑ downarrow:↓ in:∈ notin:∉ ni:∋ subset:⊂ subseteq:⊆ supset:⊃ supseteq:⊇ '
  + 'cup:∪ cap:∩ setminus:∖ forall:∀ exists:∃ neg:¬ lnot:¬ land:∧ wedge:∧ lor:∨ vee:∨ '
  + 'ldots:… cdots:⋯ dots:… vdots:⋮ ddots:⋱ circ:∘ bullet:∙ ast:∗ star:⋆ oplus:⊕ otimes:⊗ '
  + 'perp:⊥ parallel:∥ angle:∠ mid:∣ langle:⟨ rangle:⟩ lfloor:⌊ rfloor:⌋ lceil:⌈ rceil:⌉ '
  + 'prime:′ degree:° vert:| Vert:‖ colon:: backslash:\\ lbrace:{ rbrace:}', ':');
var TEX_BIG = texList('sum=∑ prod=∏ coprod=∐ int=∫ iint=∬ iiint=∭ oint=∮ bigcup=⋃ bigcap=⋂ '
  + 'bigoplus=⨁ bigotimes=⨂', '=');
var TEX_NAMED = ('sin cos tan cot sec csc arcsin arccos arctan sinh cosh tanh log ln lg exp lim '
  + 'max min sup inf det gcd deg dim ker arg Pr mod').split(' ');
var TEX_OVER = texList('hat:^ widehat:^ bar:¯ overline:¯ vec:→ dot:˙ ddot:¨ tilde:~ widetilde:~',
  ':');
var TEX_DOUBLE = texList('R=ℝ N=ℕ Z=ℤ Q=ℚ C=ℂ P=ℙ E=𝔼 H=ℍ', '=');
var TEX_SPACE = { ',': '0.17em', ':': '0.22em', ';': '0.28em', '!': '0em', ' ': '0.25em',
  quad: '1em', qquad: '2em' };
var TEX_FENCES = { pmatrix: ['(', ')'], bmatrix: ['[', ']'], Bmatrix: ['{', '}'],
  vmatrix: ['|', '|'], Vmatrix: ['‖', '‖'], cases: ['{', ''] };

function mathNode(source, display) {
  var tokens = String(source).match(/\\[A-Za-z]+\*?|\\[\s\S]|\d+(?:\.\d+)?|\s+|[\s\S]/gu) || [];
  var at = 0;

  function el(tag, children, text) {
    var node = document.createElementNS('http://www.w3.org/1998/Math/MathML', tag);
    if (text !== undefined) { node.textContent = text; }
    (children || []).forEach(function (child) { node.appendChild(child); });
    return node;
  }
  function peek() {
    while (at < tokens.length && /^\s+$/.test(tokens[at])) { at++; }
    return tokens[at];
  }
  function take() {
    var token = peek();
    at++;
    return token;
  }
  // The text of a group, taken as it was written, as the words of \text{} are.
  function raw() {
    if (peek() !== '{') { return take() || ''; }
    at++;
    var depth = 1, said = '';
    while (at < tokens.length) {
      var token = tokens[at++];
      if (token === '{') { depth++; }
      if (token === '}' && !--depth) { break; }
      said += token.length === 2 && token.charAt(0) === '\\' ? token.charAt(1) : token;
    }
    return said;
  }
  function row(ends) {
    var out = [];
    while (peek() !== undefined && ends.indexOf(peek()) < 0) { out.push(scripted()); }
    return el('mrow', out);
  }
  // One argument of a command or of a script: a group, or the one thing that follows.
  function argument() {
    var token = peek();
    if (token === undefined) { return el('mrow'); }
    // TeX takes one digit and leaves the others of the number.
    if (/^\d.+/.test(token)) {
      tokens.splice(at, 1, token.charAt(0), token.slice(1));
    }
    return atom();
  }
  function scripted() {
    var big = TEX_BIG[String(peek()).slice(1)] !== undefined || peek() === '\\lim';
    var integral = /int$/.test(String(peek()));
    var base = atom(), low = null, high = null;
    for (;;) {
      var next = peek();
      if (next === '_') { at++; low = argument(); }
      else if (next === '^') { at++; high = argument(); }
      else if (next === "'") { at++; high = el('mo', [], '′'); }
      else if (next === '\\limits' || next === '\\nolimits') { at++; }
      else { break; }
    }
    var stacked = big && display && !integral;
    if (low && high) { return el(stacked ? 'munderover' : 'msubsup', [base, low, high]); }
    if (low) { return el(stacked ? 'munder' : 'msub', [base, low]); }
    if (high) { return el(stacked ? 'mover' : 'msup', [base, high]); }
    return base;
  }
  function fence(sign) {
    var node = el('mo', [], sign);
    node.setAttribute('stretchy', 'true');
    node.setAttribute('fence', 'true');
    return node;
  }
  function delimiter() {
    var token = take() || '.';
    if (token === '.') { return el('mrow'); }
    if (token.charAt(0) === '\\') {
      var name = token.slice(1);
      token = name === '|' ? '‖' : TEX_SIGNS[name] || name;
    }
    return fence(token);
  }
  function environment() {
    var name = raw().replace('*', '');
    // The columns an array asks for are not set here.
    if (name === 'array') { raw(); }
    var rows = [], cells = [];
    for (;;) {
      cells.push(el('mtd', [row(['&', '\\\\', '\\end'])]));
      var token = take();
      if (token === '&') { continue; }
      rows.push(cells);
      cells = [];
      if (token === '\\\\') {
        if (peek() === '\\end') { at++; raw(); break; }
        continue;
      }
      if (token === '\\end') { raw(); }
      break;
    }
    var table = el('mtable', rows.map(function (one) {
      one.forEach(function (cell, column) {
        if (name === 'cases') { cell.style.textAlign = 'left'; }
        if (/^align|^split/.test(name)) { cell.style.textAlign = column % 2 ? 'left' : 'right'; }
      });
      return el('mtr', one);
    }));
    var around = TEX_FENCES[name];
    if (!around) { return table; }
    var out = [fence(around[0]), table];
    if (around[1]) { out.push(fence(around[1])); }
    return el('mrow', out);
  }
  function command(name) {
    if (/^[dt]?frac$|^cfrac$/.test(name)) { return el('mfrac', [argument(), argument()]); }
    if (name === 'binom') {
      var parts = el('mfrac', [argument(), argument()]);
      parts.setAttribute('linethickness', '0');
      return el('mrow', [fence('('), parts, fence(')')]);
    }
    if (name === 'sqrt') {
      if (peek() !== '[') { return el('msqrt', [argument()]); }
      at++;
      var index = row([']']);
      at++;
      return el('mroot', [argument(), index]);
    }
    if (/^(text|textrm|textit|textbf|texttt|mbox)$/.test(name)) { return el('mtext', [], raw()); }
    if (/^(mathrm|operatorname\*?|mathsf|mathtt)$/.test(name)) {
      var upright = el('mi', [], raw());
      upright.setAttribute('mathvariant', 'normal');
      return upright;
    }
    if (name === 'mathbb') {
      var set = raw();
      return el('mi', [], TEX_DOUBLE[set] || set);
    }
    if (/^(mathbf|boldsymbol|bm)$/.test(name)) {
      var heavy = el('mrow', [argument()]);
      heavy.style.fontWeight = '700';
      return heavy;
    }
    if (name === 'mathcal' || name === 'mathit') { return argument(); }
    if (TEX_OVER[name]) {
      var topped = el('mover', [argument(), el('mo', [], TEX_OVER[name])]);
      topped.setAttribute('accent', 'true');
      return topped;
    }
    if (name === 'underline') { return el('munder', [argument(), el('mo', [], '_')]); }
    if (name === 'boxed') {
      var boxed = el('mrow', [argument()]);
      boxed.style.border = '1px solid currentColor';
      boxed.style.padding = '0.15em 0.35em';
      return boxed;
    }
    if (name === 'left' || name === 'right' || /^[Bb]igg?[lr]?$/.test(name)) { return delimiter(); }
    if (name === 'begin') { return environment(); }
    if (name === 'displaystyle' || name === 'textstyle') { return el('mrow'); }
    if (TEX_SPACE[name]) {
      var space = el('mspace');
      space.setAttribute('width', TEX_SPACE[name]);
      return space;
    }
    if (TEX_LETTERS[name]) { return el('mi', [], TEX_LETTERS[name]); }
    if (TEX_SIGNS[name]) { return el('mo', [], TEX_SIGNS[name]); }
    if (TEX_BIG[name]) { return el('mo', [], TEX_BIG[name]); }
    if (TEX_NAMED.indexOf(name) >= 0) { return el('mi', [], name); }
    if (name === '|') { return el('mo', [], '‖'); }
    if (/^[{}%$#&_]$/.test(name)) { return el('mo', [], name); }
    if (name === '\\') { return el('mrow'); }
    return el('mtext', [], '\\' + name);
  }
  function atom() {
    var token = take();
    if (token === '{') {
      var group = row(['}']);
      at++;
      return group;
    }
    if (token.length > 1 && token.charAt(0) === '\\') { return command(token.slice(1)); }
    if (/^\d/.test(token)) { return el('mn', [], token); }
    if (/^\p{L}$/u.test(token)) { return el('mi', [], token); }
    // A script with nothing before it stands on an empty base.
    if (token === '^' || token === '_') { at--; return el('mrow'); }
    if (token === '&' || token === '}') { return el('mrow'); }
    if (token === '~') { return command(' '); }
    return el('mo', [], token === '-' ? '−' : token === '*' ? '∗' : token);
  }

  var math = el('math', [row([])]);
  if (display) { math.setAttribute('display', 'block'); }
  // What was written is kept on the node, for a reader that does not set MathML.
  math.setAttribute('aria-label', String(source));
  return math;
}
