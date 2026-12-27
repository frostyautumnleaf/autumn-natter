// Check the Markdown of the chat composer, and the lists that are copied out of the chat.
//
//   node tools/draft-markdown-check.js
//   AN_PAGE=web/page.html node tools/draft-markdown-check.js
//
// In the box: every key of a list and what it leaves behind, with the caret where it belongs; the
// look, which has to set every letter where the field has it; and a paste, which comes in as
// Markdown when it is a list and as it is when it is not. In the chat: the words of the user are
// drawn with their lists and nothing of them is lost, and a list that is copied is a list both for
// a program that takes HTML and for one that takes text. A copy goes to a clipboard of the check
// and never to that of the computer.
const path = require('path');
const puppeteer = require('puppeteer');

const PAGE = process.env.AN_PAGE ? path.resolve(process.env.AN_PAGE) : path.join(__dirname, '..', 'frontend', 'index.html');

(async () => {
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--allow-file-access-from-files'] });
  const page = await browser.newPage();
  await page.goto('file://' + PAGE);
  const faults = await page.evaluate(() => {
    var found = [], draft = document.getElementById('draft');
    function is(good, what, got) { if (!good) { found.push(what + (got === undefined ? '' : ': ' + JSON.stringify(got))); } }

    // ---- the keys. A bar is the caret, and two are the ends of a selection.
    function put(text) {
      var from = text.indexOf('|'), to = text.lastIndexOf('|');
      draft.value = text.replace(/\|/g, '');
      draft.focus();
      draft.setSelectionRange(from, to > from ? to - 1 : from);
    }
    function now() {
      var text = draft.value, from = draft.selectionStart, to = draft.selectionEnd;
      return text.slice(0, from) + '|' + (to > from ? text.slice(from, to) + '|' : '') + text.slice(to);
    }
    function press(name, more) {
      var event = new KeyboardEvent('keydown', Object.assign({ key: name, bubbles: true, cancelable: true }, more));
      draft.dispatchEvent(event);
      return event.defaultPrevented;
    }
    function key(name, more, before, after, what) {
      put(before);
      press(name, more);
      is(now() === after, what, now());
    }
    var line = { shiftKey: true }, back = { shiftKey: true }, ctrl = { ctrlKey: true };
    key('Enter', line, '- one|', '- one\n- |', 'a new line goes on with the dots');
    key('Enter', line, '* one|', '* one\n* |', 'with the marker the list has');
    key('Enter', line, '9. one|', '9. one\n10. |', 'a new line goes on with the numbers');
    key('Enter', line, '1. one|\n2. two\n3. three', '1. one\n2. |\n3. two\n4. three', 'the numbers after it are counted again');
    key('Enter', line, '1. one|\n   - in\n2. two', '1. one\n2. |\n   - in\n3. two', 'past what is further in');
    key('Enter', line, '- [x] one|', '- [x] one\n- [ ] |', 'a new task is not done');
    key('Enter', line, '- one| two', '- one\n- |two', 'an item is cut in two');
    key('Enter', line, '  - in|', '  - in\n  - |', 'as far in as the one above');
    key('Enter', line, '- one\n- |', '- one\n|', 'an empty item ends the list');
    key('Enter', line, '- one\n  - |', '- one\n- |', 'an empty item that is further in comes out first');
    key('Enter', line, '1. one\n   - |', '1. one\n2. |', 'and takes the number of the list it comes to');
    key('Enter', line, '> said|', '> said\n> |', 'a quote goes on');
    key('Enter', line, '> said\n> |', '> said\n|', 'and ends');
    key('Enter', line, '> - one|', '> - one\n> - |', 'a list in a quote');
    key('Enter', line, '```\n  - a|', '```\n  - a\n  |', 'a dash in code is a dash, and the line begins where the one above does');
    ['words|', '|- one', '-|', '- - -|', '```\n- a|'].forEach(function (text) { put(text); is(!press('Enter', line), 'a new line of the field itself', text); });
    put('- one|'); is(press('Enter', {}) && !/\n/.test(draft.value), 'Enter alone sends', now());
    key('Tab', {}, '- one\n- two|', '- one\n  - two|', 'an item goes in');
    key('Tab', {}, '1. one\n2. two|\n3. three', '1. one\n   1. two|\n2. three', 'the numbers of both lists are right');
    key('Tab', {}, '1. one\n   1. a\n2. b|', '1. one\n   1. a\n   2. b|', 'beside the ones that are there');
    key('Tab', {}, '- one\n- two|\n  - under', '- one\n  - two|\n    - under', 'with what is under it');
    key('Tab', {}, '- one\n|- two\n- three|', '- one\n|  - two\n  - three|', 'several at once');
    key('Tab', {}, '- one|', '- one|', 'the first item has nothing to go into');
    key('Tab', back, '- one\n  - two|', '- one\n- two|', 'and out again');
    key('Tab', back, '1. one\n   - two|\n2. three', '1. one\n2. two|\n3. three', 'into the numbers');
    put('words|'); is(!press('Tab', {}), 'Tab leaves the box where there is no list');
    key('Backspace', {}, '- |one', '|one', 'the marker goes in one');
    key('Backspace', {}, '- a\n  - |one', '- a\n- |one', 'an item that is further in comes out');
    put('- one|'); is(!press('Backspace', {}), 'a letter goes as ever');
    key('b', ctrl, 'a |word| here', 'a **|word|** here', 'bold');
    key('b', ctrl, 'a **|word|** here', 'a |word| here', 'not bold');
    key('i', ctrl, 'a **|word|** here', 'a ***|word|*** here', 'italic inside bold');
    key('i', ctrl, 'a |*word*| here', 'a |word| here', 'not italic');
    key('i', ctrl, 'a |**word**| here', 'a *|**word**|* here', 'the markers of bold are not those of italics');
    key('e', ctrl, 'a |word| here', 'a `|word|` here', 'code');
    key('b', ctrl, 'a |', 'a **|**', 'two markers with the caret between');
    key('b', ctrl, '|- one\n- two|', '|- **one**\n- **two**|', 'every line has markers of its own');
    key('*', { ctrlKey: true, shiftKey: true, code: 'Digit8' }, '|one\ntwo|', '|- one\n- two|', 'lines become a list');
    key('*', { ctrlKey: true, shiftKey: true, code: 'Digit8' }, '- one\n- two|', '- one\ntwo|', 'and lines again');
    key('&', { ctrlKey: true, shiftKey: true, code: 'Digit7' }, '|- one\n- two|', '|1. one\n2. two|', 'dots become numbers');
    key('(', { ctrlKey: true, shiftKey: true, code: 'Digit9' }, 'one|', '- [ ] one|', 'a line becomes a task');
    put('1. one|\n2. two'); press('Enter', line); document.execCommand('undo');
    is(draft.value === '1. one\n2. two', 'one step of the undo takes it back', draft.value);

    // ---- the look
    var hold = draft.closest('.draft-hold'), sheet = hold.querySelector('.draft-look > div');
    put('Only words, 3 * 4, a_name and more' + '|');
    is(!hold.classList.contains('drawn'), 'words alone are drawn by the field');
    var text = ['# Ways to keep **a cache**', '', '- first, with `code` and *more* words that go on until the line has to be broken somewhere', '  - AVATAR **To** We',
      '    1. deep', '- [ ] open', '- [x] done', '12) twelve', '> said **loud**', '> - in it', 'a [link](https://example.com/a_b) and ~~gone~~ and $x^2$', '| a | b |', '| --- | --- |', '| `1` | 2 |', '```js',
      '- no list', '', '```', '---', 'ends with a space '].join('\n');
    draft.value = text;
    is(hold.classList.contains('drawn'), 'the look is there');
    is(sheet.children.length === text.split('\n').length, 'a row for every line', sheet.children.length);
    is(Array.from(sheet.children).every(function (row, n) { return row.textContent.replace(/\u200b/g, '') === text.split('\n')[n]; }), 'every character is there');
    var has = function (what) { return sheet.querySelectorAll(what).length; };
    is(['.dm-head', '.dm-dot', '.dm-dot.in1', '.dm-number', '.dm-box', '.dm-box.done', '.dm-quote', '.dm-link', '.dm-strike', '.dm-math', '.dm-block'].map(has).join() === '2,3,1,2,2,1,2,1,1,1,4', 'each kind is marked',
      ['.dm-head', '.dm-dot', '.dm-dot.in1', '.dm-number', '.dm-box', '.dm-box.done', '.dm-quote', '.dm-link', '.dm-strike', '.dm-math', '.dm-block'].map(has).join());
    // The same words in a node with no markers in it stand where the field has them. A web view that
    // tells places in whole pixels may be off by one.
    var bare = document.createElement('div'), like = getComputedStyle(draft);
    ['fontFamily', 'fontSize', 'fontWeight', 'lineHeight', 'letterSpacing', 'padding'].forEach(function (name) { bare.style[name] = like[name]; });
    bare.style.cssText += ';position:absolute;left:0;top:0;box-sizing:border-box;white-space:pre-wrap;overflow-wrap:break-word;font-kerning:none;font-variant-ligatures:none';
    document.body.appendChild(bare);
    function places(root) {
      var walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT), out = [], range = document.createRange(), home = root.getBoundingClientRect();
      while (walk.nextNode()) {
        for (var n = 0; n < walk.currentNode.length; n++) {
          if (/[\n\u200b]/.test(walk.currentNode.data[n])) { continue; }
          range.setStart(walk.currentNode, n); range.setEnd(walk.currentNode, n + 1);
          var at = range.getBoundingClientRect();
          out.push([at.left - home.left, at.top - home.top]);
        }
      }
      return out;
    }
    ['', '260px', '170px'].forEach(function (wide) {
      hold.style.flex = wide ? '0 0 ' + wide : '';
      draft.value = text;
      draft.style.height = 'auto';
      bare.style.width = draft.clientWidth + 'px'; bare.textContent = text + '\u200b';
      var one = places(bare), two = places(sheet), off = 0;
      one.forEach(function (at, n) { off = Math.max(off, Math.abs(at[0] - (two[n] || [1e4])[0]), Math.abs(at[1] - (two[n] || [0, 1e4])[1])); });
      is(one.length === two.length && off <= 1, 'every letter is where the field has it, ' + (wide || 'full width'), [one.length, two.length, off]);
      is(Math.abs(draft.scrollHeight - sheet.offsetHeight) <= 1, 'as tall as in the field, ' + (wide || 'full width'), [draft.scrollHeight, sheet.offsetHeight]);
    });
    hold.style.flex = ''; bare.remove();
    draft.value = ''; is(!hold.classList.contains('drawn'), 'an empty box has no look');

    // ---- a paste
    function paste(before, html, words) {
      put(before);
      var data = new DataTransfer();
      if (html) { data.setData('text/html', html); }
      data.setData('text/plain', words);
      var event = new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true });
      draft.dispatchEvent(event);
      return event.defaultPrevented ? now() : null;
    }
    var got = paste('|', '<meta charset="utf-8"><p>Buy:</p><ul><li>milk</li><li><b>good</b> bread<ol><li>rye</li><li>white</li></ol></li></ul><p>and <a href="https://a.example/x">this</a>.</p>', 'x');
    is(got === 'Buy:\n\n- milk\n- **good** bread\n  1. rye\n  2. white\n\nand [this](https://a.example/x).|', 'a list of a web page', got);
    got = paste('|', '<b style="font-weight:normal"><ol start="4"><li><p><span style="font-weight:700">four </span><span style="font-style:italic">x</span></p></li></ol><ul><li>a</li><ul><li>b</li></ul></ul></b>', 'x');
    is(got === '4. **four** *x*\n\n- a\n  - b|', 'a list of an office program', got);
    got = paste('- one\n- |', '<ul><li>a</li><li>b</li></ul>', 'x'); is(got === '- one\n- a\n- b|', 'into the item that waits for it', got);
    got = paste('See|', '<ul><li>a</li><li>b</li></ul>', 'x'); is(got === 'See\n- a\n- b|', 'on a line of its own', got);
    got = paste('|', '<ul><li><input type="checkbox" checked> a</li><li><input type="checkbox"> b</li></ul><h2>Head</h2><blockquote><p>q</p><p>r</p></blockquote><pre><code class="language-py">x = 1\n  y</code></pre><table><tr><th>a</th><th>b|c</th></tr><tr><td>1</td></tr></table>', 'x');
    is(got && got.replace(/\|$/, '') === '- [x] a\n- [ ] b\n\n## Head\n\n> q\n>\n> r\n\n```py\nx = 1\n  y\n```\n\n| a | b\\|c |\n| --- | --- |\n| 1 |  |', 'tasks, headings, quotes, code and tables', got);
    is(paste('|', '<div><span style="color:red">let a</span> = 1</div>', 'let a = 1') === null, 'the colours of an editor are no Markdown');
    is(paste('|', '<table><tr><td>1</td><td>2</td></tr></table>', '1\t2') === null, 'nor are the cells of a spreadsheet');
    is(paste('```\n|', '<ul><li>a</li></ul>', 'a') === null, 'code takes a paste as it is');
    draft.value = '';

    // ---- the words of the user in the chat
    var box = document.createElement('div');
    box.className = 'turn t-you'; box.style.cssText = 'position:absolute;left:0;top:0;width:600px';
    document.body.appendChild(box);
    function said(text) { box.innerHTML = '<div class="bubble"><div class="body"></div></div>'; saidInto(box.querySelector('.body'), text); return box.querySelector('.body'); }
    var raw = '  Why does <div> hide?\n\n\nIt costs 3 * 4, a lone ` too, see __file_name and #1';
    is(said(raw).childNodes.length === 1 && box.textContent === raw, 'words with no Markdown stay as they were written', box.innerHTML);
    said('Keep <b> and `<i>`:\n- **one** <u>\n- two\n  1. deep\n\nEnd ` here');
    is(box.querySelectorAll('li').length === 3 && box.querySelector('strong').textContent === 'one' && box.querySelector('code').textContent === '<i>', 'a list of the user is a list', box.innerHTML);
    is(box.textContent === 'Keep <b> and <i>:one <u>twodeepEnd ` here', 'nothing the user wrote is lost', box.textContent);
    said('- a\n- b\n1. c\n   - in\n2. d\n- e\n\n- f');
    is(Array.from(box.querySelectorAll('.body > *')).map(function (one) { return one.tagName + one.children.length; }).join() === 'UL2,OL2,UL2', 'dots and numbers do not run into one list', box.innerHTML);
    is(inlineWords(inlineParts('a <b>x</b> ` c')) === 'a x  c', 'the answers are read as before', inlineWords(inlineParts('a <b>x</b> ` c')));

    // ---- a copy
    function copy(from, start, to, end) {
      var range = document.createRange(), data = new DataTransfer(), chosen = window.getSelection();
      range.setStart(from, start); range.setEnd(to, end);
      chosen.removeAllRanges(); chosen.addRange(range);
      var event = new ClipboardEvent('copy', { clipboardData: data, bubbles: true, cancelable: true });
      (from.nodeType === 1 ? from : from.parentNode).dispatchEvent(event);
      return event.defaultPrevented ? { words: data.getData('text/plain'), html: data.getData('text/html') } : null;
    }
    function words(text) { var walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT); while (walk.nextNode()) { if (walk.currentNode.data.indexOf(text) >= 0) { return walk.currentNode; } } return null; }
    box.className = 'turn t-ai'; box.innerHTML = '<div class="answer-words"></div>';
    var answer = box.firstChild;
    blocks('Three ways:\n\n3. **Evict** the oldest\n4. Keep `n` of them\n   - small\n   - large\n5. Both\n\n- [x] read\n- [ ] write\n\n## Next\n\n```js\nlet a;\n```').forEach(function (one) { answer.appendChild(blockNode(one)); });
    var all = copy(answer, 0, answer, answer.childNodes.length);
    is(all && all.words === 'Three ways:\n\n3. Evict the oldest\n4. Keep n of them\n   - small\n   - large\n5. Both\n\n- [x] read\n- [ ] write\n\nNext\n\nlet a;', 'the whole answer as text', all && all.words);
    is(all && all.html === '<p>Three ways:</p><ol start="3"><li><strong>Evict</strong> the oldest</li><li>Keep <code>n</code> of them<ul><li>small</li><li>large</li></ul></li><li>Both</li></ol>'
      + '<ul><li><input type="checkbox" disabled="" checked=""> read</li><li><input type="checkbox" disabled=""> write</li></ul><h2>Next</h2><pre data-lang="js"><code>let a;</code></pre>'.replace(/<\/?code>(?=let|<\/pre)/g, ''), 'the whole answer as HTML', all && all.html);
    var some = copy(words('Keep'), 0, words('Both'), 4);
    is(some && some.words === '4. Keep n of them\n   - small\n   - large\n5. Both' && /^<ol start="4">/.test(some.html), 'a part of a list keeps its numbers', some);
    some = copy(words('small'), 0, words('large'), 5); is(some && some.words === '- small\n- large', 'an inner list alone is not set in', some);
    some = copy(words('the oldest'), 5, words('of them'), 4); is(some && some.words === '3. oldest\n4. Keep n of', 'an item that is cut is still an item', some);
    is(copy(words('Both'), 0, words('Both'), 4) === null, 'words of one item are words');
    is(copy(words('Three'), 0, words('Three'), 5) === null, 'a copy with no list in it is left to the browser');
    // What is copied out of the chat comes into the box as it was written.
    put('|'); var round = new DataTransfer(); round.setData('text/html', all.html); round.setData('text/plain', all.words);
    draft.dispatchEvent(new ClipboardEvent('paste', { clipboardData: round, bubbles: true, cancelable: true }));
    is(draft.value === 'Three ways:\n\n3. **Evict** the oldest\n4. Keep `n` of them\n   - small\n   - large\n5. Both\n\n- [x] read\n- [ ] write\n\n## Next\n\n```js\nlet a;\n```', 'out of the chat and into the box', draft.value);
    draft.value = ''; box.remove(); window.getSelection().removeAllRanges();
    return found;
  });
  await browser.close();
  if (faults.length) { console.error(faults.join('\n')); process.exit(1); }
  console.log('The Markdown of the chat composer and the copied lists are right.');
})();
