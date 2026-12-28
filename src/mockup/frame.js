// The script in the page of every board (see page.rs). The canvas around the page cannot look into
// it, for the page has no origin, so the two speak in messages: the canvas sends the values of the
// settings and asks what is under the pointer, and the page says where a press leads. Between the
// two stands an empty frame that keeps the page from leaving for an address on the web (see
// mockup-canvas.js), so the canvas is the parent of the parent.
(function (cfg) {
  'use strict';
  var root = document.documentElement;
  var canvas = window.parent !== window ? window.parent.parent : null;
  function tell(what, more) {
    if (canvas) { canvas.postMessage(Object.assign({ natterBoard: cfg.id, what: what }, more), '*'); }
  }

  // A page with no origin has no storage, and one that reads it would be stopped at that line.
  ['localStorage', 'sessionStorage'].forEach(function (name) {
    try { if (window[name]) { return; } } catch (e) { /* It is given one below. */ }
    var held = {};
    var made = {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(held, key) ? held[key] : null; },
      setItem: function (key, value) { held[key] = String(value); },
      removeItem: function (key) { delete held[key]; },
      clear: function () { held = {}; },
      key: function (n) { return Object.keys(held)[n] || null; }
    };
    Object.defineProperty(made, 'length', { get: function () { return Object.keys(held).length; } });
    try { Object.defineProperty(window, name, { configurable: true, value: made }); } catch (e) { /* It stays without. */ }
  });

  // ---- the settings
  function set(values) {
    Object.keys(values || {}).forEach(function (name) {
      var value = String(values[name]);
      if (name.indexOf('--') === 0) { root.style.setProperty(name, value); }
      else { root.setAttribute('data-' + name, value); }
    });
    window.dispatchEvent(new CustomEvent('tweak', { detail: values || {} }));
  }
  set(cfg.values);

  // ---- from one board to another
  function boardOf(word) {
    var name = String(word || '').replace(/^#/, '').replace(/\.html?$/i, '').trim().toLowerCase();
    var found = (cfg.boards || []).filter(function (one) {
      return one.id.toLowerCase() === name || one.title.toLowerCase() === name;
    })[0];
    return found ? found.id : '';
  }
  function go(word) {
    var id = boardOf(word);
    if (id) { tell('go', { to: id }); }
    return !!id;
  }
  window.natter = { go: go, board: cfg.id };

  window.addEventListener('click', function (event) {
    var target = event.target && event.target.closest ? event.target : null;
    if (!target) { return; }
    var way = target.closest('[data-go]');
    if (way) { event.preventDefault(); go(way.getAttribute('data-go')); return; }
    var link = target.closest('a[href]');
    if (!link) { return; }
    var href = link.getAttribute('href') || '';
    var handled = event.defaultPrevented;
    // Every other address would take the frame away from its board.
    event.preventDefault();
    if (handled || /^javascript:/i.test(href)) { return; }
    if (href.charAt(0) === '#') {
      var name = href.slice(1);
      try { name = decodeURIComponent(name); } catch (e) { /* It is taken as it is. */ }
      var place = name && (document.getElementById(name) || document.getElementsByName(name)[0]);
      if (place) { place.scrollIntoView({ behavior: 'smooth', block: 'start' }); return; }
      if (go(name)) { return; }
      if (!name || name === 'top') { window.scrollTo({ top: 0, behavior: 'smooth' }); }
      return;
    }
    go(href);
  });
  window.addEventListener('submit', function (event) {
    event.preventDefault();
    var form = event.target;
    if (form && form.getAttribute && form.getAttribute('data-go')) { go(form.getAttribute('data-go')); }
  });
  window.addEventListener('keydown', function (event) {
    if (event.key === 'Escape' && !event.defaultPrevented) { tell('leave'); }
  });
  window.addEventListener('wheel', function (event) {
    if (!event.ctrlKey && !event.metaKey) { return; }
    event.preventDefault();
    tell('zoom', { by: event.deltaY, mode: event.deltaMode, x: event.clientX, y: event.clientY });
  }, { passive: false });

  // ---- faults
  window.addEventListener('error', function (event) {
    if (event.message) { tell('fault', { words: event.message + (event.lineno > cfg.lines ? ' (line ' + (event.lineno - cfg.lines) + ')' : '') }); }
  });
  window.addEventListener('unhandledrejection', function (event) {
    tell('fault', { words: String((event.reason && event.reason.message) || event.reason) });
  });

  // ---- what is under the pointer of the canvas
  var marks = null;
  function clean(words, most) {
    var text = String(words || '').replace(/\s+/g, ' ').trim();
    return text.length > most ? text.slice(0, most - 1) + '\u2026' : text;
  }
  function under(x, y) {
    if (marks) { marks.style.display = 'none'; }
    var found = document.elementFromPoint(x, y);
    if (marks) { marks.style.display = ''; }
    return found && found !== root && found !== document.body ? found : null;
  }
  function alike(node) {
    var name = node.getAttribute('class');
    if (!name || !name.trim()) { return []; }
    return Array.prototype.filter.call(document.getElementsByTagName(node.tagName), function (one) {
      return one !== node && one.getAttribute('class') === name;
    }).slice(0, 60);
  }
  function outline(node, main) {
    var box = node.getBoundingClientRect();
    if (box.bottom < 0 || box.right < 0 || box.top > innerHeight || box.left > innerWidth || !box.width) { return; }
    var line = document.createElement('div');
    line.style.cssText = 'position:absolute;box-sizing:border-box;left:' + box.left + 'px;top:' + box.top + 'px;width:' + box.width
      + 'px;height:' + box.height + 'px;border:' + (main ? 'calc(2px * var(--z)) solid #2f80ff;background:rgba(47,128,255,.12)'
        : 'calc(1px * var(--z)) solid rgba(47,128,255,.75)');
    marks.appendChild(line);
  }
  function show(node, scale) {
    if (!marks) {
      marks = document.createElement('div');
      marks.style.cssText = 'position:fixed;inset:0;margin:0;padding:0;z-index:2147483647;pointer-events:none;overflow:hidden;display:block';
      root.appendChild(marks);
    }
    marks.style.setProperty('--z', String(1 / (scale || 1)));
    marks.textContent = '';
    if (node) { alike(node).forEach(function (one) { outline(one, false); }); outline(node, true); }
  }
  // An element in words a model finds it by: its opening tag, and the text in it.
  function said(node) {
    var copy = node.cloneNode(false);
    var tag = String(copy.outerHTML || '').split('>')[0] + '>';
    return { tag: clean(tag, 160), text: clean(node.innerText || node.textContent || node.getAttribute('aria-label'), 70),
      name: node.tagName.toLowerCase(), alike: alike(node).length };
  }

  window.addEventListener('message', function (event) {
    var asked = event.data;
    if (event.source !== canvas || !asked || typeof asked !== 'object') { return; }
    if (asked.what === 'values') { set(asked.values); }
    else if (asked.what === 'over') { show(under(asked.x, asked.y), asked.scale); }
    else if (asked.what === 'off') { if (marks) { marks.remove(); marks = null; } }
    else if (asked.what === 'pick') {
      var node = under(asked.x, asked.y);
      show(node, asked.scale);
      tell('picked', { found: node ? said(node) : null });
    }
  });
  tell('here');
})
