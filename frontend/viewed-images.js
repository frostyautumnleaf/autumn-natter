// How the images the model looked at are shown in the chat, shared by both pages and both displays of the chat.
//
// The line of a finished call says how many images were viewed, or which one, and shows them small at its right end. Opened, it
// shows what the model was given: the picture, or the sheet with all of them, and the words of the result. Calls that follow
// each other share one line, and opened that line has one row for each call, however many files a call named. A press on a
// picture opens it as any other image of the chat opens.
//
// Many images go to the model together on one sheet. The engine tells where each stands on it (`parts` of the attachment), and
// the small pictures are cut out of the sheet here, so nothing more is stored for them. The sheets of an older chat do not tell
// what is where; they are shown whole.
//
// The bytes of an image are asked for once it comes into sight, and let go again soon after: a sheet is several megabytes.

(function () {
  'use strict';

  const css = `
    .vi-thumbs { display: inline-flex; align-items: center; gap: 5px; flex: 0 0 auto; order: 10; margin-left: auto; padding-left: 12px; }
    .vi-thumb { display: block; flex: 0 0 auto; width: 25px; height: 22px; border-radius: 5px; background: var(--surface-3); cursor: zoom-in;
      box-shadow: 0 0 0 1px var(--line); }
    .vi-more { color: var(--dim); font-size: 11.5px; font-weight: 500; font-variant-numeric: tabular-nums; }
    .work:not(.shut) > .whead > .vi-thumbs, .wblock:not(.shut) > .wbhead > .vi-thumbs, .tool:not(.closed) > .thead > .vi-thumbs,
    .vi-row.open > .vi-head > .vi-thumbs { display: none; }
    .tool.looks > .thead .cmd { flex: 0 1 auto; }
    .tool.looks > .vi-in { padding: 2px 12px 12px; }
    .tool.looks.closed > .vi-in { display: none; }
    body.flat .tool.looks > .vi-in { padding: 5px 0 8px 25px; }
    body.look-panels .t-tool > .tool.looks > .vi-in { padding: 10px 13px; border-top: 1px solid #343434; }
    .vi-list { --hair: color-mix(in srgb, var(--line) 60%, transparent); margin: 4px 0; border: 1px solid var(--hair); border-radius: 9px; overflow: hidden; }
    .vi-row + .vi-row { border-top: 1px solid var(--hair); }
    .vi-head { display: flex; align-items: center; gap: 7px; min-height: 36px; padding: 0 12px; color: var(--dim); font-size: 13px;
      line-height: 1.4; cursor: pointer; }
    .vi-head:hover { background: var(--hover); }
    .vi-head:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
    .vi-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
    .vi-arrow { flex: 0 0 auto; width: 5px; height: 5px; margin: 0 4px; border: solid currentColor; border-width: 0 1.4px 1.4px 0;
      transform: rotate(-45deg); }
    .vi-row.open .vi-arrow { transform: translateY(-2px) rotate(45deg); }
    .vi-row > .vi-body { padding: 2px 12px 12px; }
    .vi-pic { display: block; width: auto; height: auto; max-width: 100%; max-height: 380px; border-radius: 8px;
      background: var(--surface-3); box-shadow: 0 0 0 1px var(--line); cursor: zoom-in; }
    .vi-pic:not(.there) { width: 240px; height: 150px; }
    .vi-pic:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
    .vi-pics { display: flex; flex-wrap: wrap; gap: 10px; padding: 2px; }
    .vi-one { min-width: 0; max-width: 100%; }
    .vi-label { margin-top: 5px; color: var(--dim); font-size: 12px; }
    .vi-text { margin: 9px 0 0; max-height: 190px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--dim);
      font: 12px/1.55 ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace; }
    .vi-gone { color: var(--dim); font-size: 12px; }
    body.look-terminal .vi-thumbs .vi-thumb { width: 21px; height: 18px; }
    body.pixel .vi-list, body.pixel .vi-thumb, body.pixel .vi-pic { border-radius: 0; }`;
  document.head.appendChild(document.createElement('style')).textContent = css;

  const VERBS = { view_images: 'Viewed', view_image: 'Viewed', view_video: 'Viewed', view_html: 'Viewed', mockup_look: 'Viewed', crop_images: 'Cropped', virtual_screen: 'Used' };

  function node(tag, style, text) {
    const made = document.createElement(tag);
    if (style) { made.className = style; }
    if (text) { made.textContent = text; }
    return made;
  }

  // The last part of a path or of an address, which is what a file is known by.
  function short(name) {
    const whole = String(name || '').trim();
    return whole.replace(/[?#].*$/, '').replace(/[\\/]+$/, '').split(/[\\/]/).pop() || whole;
  }

  // ---------------------------------------------------------------- what a call looked at

  // The images of one finished call, or nothing for a call of another kind, one that failed and one that is still at work.
  // `items` are the images a user would count, `given` the pictures the model was given, which are sheets when there are many.
  function of(m) {
    const verb = m && VERBS[m.tool_name];
    if (!verb || m.failed || m.cancelled) { return null; }
    const held = (m.attachments || []).filter(one => one.image);
    if (!held.length) { return null; }
    const about = String(m.body || '').split('\n')[0];
    const looks = m.tool_name === 'view_images' || m.tool_name === 'view_image';
    const old = looks && !held.some(one => (one.parts || []).length) && /^Put (\d+) images? /.exec(m.tool || '');
    const items = [], given = [];
    for (const one of held) {
      const parts = one.parts || [];
      // The single picture of a video or of a page is known by the file, and not by the name the program gave the picture.
      const name = verb === 'Cropped' ? one.name.replace(/\.png$/, '') : !looks && held.length === 1 && about ? about : one.name;
      const whole = { key: one.id, id: one.id, name, sheet: Boolean(parts.length || old) };
      given.push(whole);
      if (parts.length) { parts.forEach((part, at) => items.push({ key: one.id + '/' + at, id: one.id, name: part.name, at: part.at })); }
      else { items.push(whole); }
    }
    const call = { verb, looks, about, items, given, count: old ? Number(old[1]) : items.length, text: String(m.tool || '') };
    return { ...call, calls: [call] };
  }

  // Two looks at images that follow each other share a line.
  function joined(a, b) {
    if (!a || !b || !a.looks || !b.looks) { return null; }
    return { ...a, items: a.items.concat(b.items), count: a.count + b.count, calls: a.calls.concat(b.calls) };
  }

  // The words of the line, and the name among them.
  function title(look) {
    const about = short(look.about);
    if (look.verb === 'Cropped') {
      return look.count === 1 ? { words: 'Cropped ' + about, name: about } : { words: 'Cropped ' + look.count + ' parts of ' + about, name: about };
    }
    if (look.verb === 'Used') { return { words: 'Used the virtual screen: ' + look.about, name: look.about }; }
    if (look.looks && look.count !== 1) { return { words: 'Viewed ' + look.count + ' images', name: '' }; }
    const name = look.looks && look.items.length ? short(look.items[0].name) : about;
    return { words: 'Viewed ' + name, name };
  }

  // ---------------------------------------------------------------- the pixels

  const KEPT_MS = 30000;
  const pictures = new Map();  // the images whose bytes are here, by the number of their attachment
  const drawn = new Map();     // the small pictures, by the key of the image

  function picture(id) {
    let held = pictures.get(id);
    if (!held) {
      held = { answer: attachmentWords(id).then(function (record) {
        const data = record && record.data ? String(record.data) : '';
        if (!data) { throw new Error('the image is not there'); }
        return new Promise(function (good, bad) {
          const image = new Image();
          image.onload = () => good(image);
          image.onerror = () => bad(new Error('the image cannot be drawn'));
          image.src = data;
        });
      }) };
      pictures.set(id, held);
      held.answer.catch(() => pictures.delete(id));
    }
    clearTimeout(held.clock);
    held.clock = setTimeout(() => pictures.delete(id), KEPT_MS);
    return held.answer;
  }

  // Draw an image, or its part of a sheet, on a canvas. `cover` fills the canvas and leaves out what is beyond its edges.
  function draw(canvas, image, at, cover) {
    let [x, y, w, h] = at || [0, 0, image.naturalWidth, image.naturalHeight];
    if (cover) {
      const scale = Math.max(canvas.width / w, canvas.height / h);
      const wide = canvas.width / scale, high = canvas.height / scale;
      x += (w - wide) / 2; y += (h - high) / 2; w = wide; h = high;
    } else { canvas.width = w; canvas.height = h; }
    const pen = canvas.getContext('2d');
    pen.imageSmoothingQuality = 'high';
    pen.drawImage(image, x, y, w, h, 0, 0, canvas.width, canvas.height);
  }

  const inSight = typeof IntersectionObserver === 'function' ? new IntersectionObserver(function (seen) {
    for (const one of seen) {
      if (one.isIntersecting) { inSight.unobserve(one.target); one.target._show(); }
    }
  }, { rootMargin: '200px' }) : null;
  function whenSeen(canvas, show) {
    canvas._show = show;
    if (inSight) { inSight.observe(canvas); } else { show(); }
  }

  function look(item) {
    // A part of a sheet has no file of its own in the chat, so its pixels go along.
    if (!item.at) { openViewer({ name: short(item.name), kind: 'image', id: item.id, url: '' }); return; }
    picture(item.id).then(function (image) {
      const canvas = document.createElement('canvas');
      draw(canvas, image, item.at);
      openViewer({ name: short(item.name), kind: 'image', url: canvas.toDataURL('image/png') });
    }, function () {});
  }

  function thumb(item) {
    const canvas = node('canvas', 'vi-thumb');
    canvas.width = 50; canvas.height = 44;
    canvas.setAttribute('data-tip', short(item.name) + ' - click to look at the picture');
    canvas.addEventListener('click', function (event) { event.stopPropagation(); event.preventDefault(); look(item); });
    const ready = drawn.get(item.key);
    if (ready) { canvas.getContext('2d').drawImage(ready, 0, 0); return canvas; }
    whenSeen(canvas, function () {
      picture(item.id).then(function (image) {
        draw(canvas, image, item.at, true);
        if (drawn.size > 600) { drawn.delete(drawn.keys().next().value); }
        drawn.set(item.key, canvas);
      }, function () {});
    });
    return canvas;
  }

  // Put the small pictures at the end of a line, or take them away. What is there already stays as it is.
  function thumbs(line, all) {
    const most = matchMedia('(max-width: 600px)').matches ? 3 : 6;
    const some = all.length > most ? all.slice(0, most) : all;
    const mark = some.map(one => one.key).join(' ') + '+' + (all.length - some.length);
    const now = line.querySelector(':scope > .vi-thumbs');
    if (now && now._mark === mark) { return; }
    now?.remove();
    if (!some.length) { return; }
    const made = node('span', 'vi-thumbs');
    made._mark = mark;
    made.append(...some.map(thumb));
    if (all.length > some.length) { made.append(node('span', 'vi-more', '+' + (all.length - some.length))); }
    line.append(made);
  }

  // ---------------------------------------------------------------- the rows

  // The rows that are open, by the key of the first picture of their call, so they are open again when the chat is drawn anew.
  const opened = new Set();

  function large(item) {
    const canvas = node('canvas', 'vi-pic');
    canvas.tabIndex = 0;
    canvas.setAttribute('role', 'button');
    canvas.setAttribute('aria-label', 'Look at ' + short(item.name));
    canvas.addEventListener('click', () => look(item));
    canvas.addEventListener('keydown', function (event) {
      if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); look(item); }
    });
    whenSeen(canvas, function () {
      picture(item.id).then(function (image) {
        draw(canvas, image, item.at);
        canvas.classList.add('there');
      }, function () { canvas.replaceWith(node('div', 'vi-gone', 'This image is no longer in the chat.')); });
    });
    return canvas;
  }

  // What a call gave the model. Several pictures stand beside each other, each with its name.
  function inside(call) {
    const all = node('div', 'vi-pics');
    for (const one of call.given) {
      const held = node('div', 'vi-one');
      held.append(large(one));
      if (call.given.length > 1 && !one.sheet) { held.append(node('div', 'vi-label', short(one.name))); }
      all.append(held);
    }
    return call.text ? [all, node('pre', 'vi-text', call.text)] : [all];
  }

  function row(call) {
    const key = call.given[0].key;
    const made = node('div', 'vi-row');
    const head = node('div', 'vi-head');
    head.tabIndex = 0;
    head.setAttribute('role', 'button');
    const said = title(call).words;
    const name = node('span', 'vi-name', said.slice(call.verb.length + 1));
    if (call.count === 1 && call.about) { name.title = call.about; }
    head.append(node('span', 'vi-verb', call.verb), name, node('span', 'vi-arrow'));
    thumbs(head, call.items);
    made.append(head);
    let body = null;
    function set(open) {
      made.classList.toggle('open', open);
      head.setAttribute('aria-expanded', String(open));
      if (open && !body) { body = node('div', 'vi-body'); body.append(...inside(call)); made.append(body); }
      if (body) { body.hidden = !open; }
    }
    function press() {
      const open = !opened.has(key);
      if (open) { opened.add(key); } else { opened.delete(key); }
      set(open);
    }
    head.addEventListener('click', press);
    head.addEventListener('keydown', function (event) {
      if (event.target === head && (event.key === 'Enter' || event.key === ' ')) { event.preventDefault(); press(); }
    });
    set(opened.has(key));
    return made;
  }

  // What is under the line: a row for each call, or what the call gave when it is the only one.
  function rows(look) {
    if (look.calls.length === 1) { return inside(look.calls[0]); }
    const list = node('div', 'vi-list');
    list.append(...look.calls.map(row));
    return [list];
  }

  // A chat that is followed to its end would push a picture out of sight the moment its block opens. So the end is followed on
  // only when the chat still stands at it.
  for (const kind of ['click', 'keydown']) {
    document.addEventListener(kind, function (event) {
      if (kind === 'keydown' && event.key !== 'Enter' && event.key !== ' ') { return; }
      const head = event.target.closest?.('.whead, .wbhead, .thead, .vi-head');
      if (!head || !el.thread.contains(head) || !head.parentElement.querySelector('.vi-pics, .vi-list')) { return; }
      stick = el.thread.scrollHeight - el.thread.scrollTop - el.thread.clientHeight < 3;
    });
  }

  window.autumnViewed = { of, joined, title, thumbs, rows };
}());
