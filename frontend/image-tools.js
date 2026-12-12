// The tools for an image that is open in the general sidebar, shared by both pages.
//
//   - Clicking the image opens it in a pop-up where the wheel zooms in and out (around the pointer), a drag moves it, a double
//     click goes between "fits the window" and "one image pixel to one screen pixel", and Escape or a click outside closes it.
//   - "Select area" lets the user drag a rectangle over the image. When the button is let go a menu opens at the pointer with
//     "Crop & attach" (the cropped part joins the message being written, with its coordinates as a note the model is given) and
//     "Crop & enlarge" (the cropped part opens in the same pop-up).
//
// The coordinates are pixels of the original image counted from its top-left corner: the left and top edges are in the crop,
// the right and bottom edges are not, which is how the model's own crop tool counts them. The crop is cut from the picture as it
// is drawn, top row first, so it is upright.
//
// The page gives the way to attach a crop (`hooks.attach`) and is told when an image has been put up (`hooks.shown`).

(function () {
  'use strict';

  var css = '' +
    '.imt-pic { position: relative; display: table; max-width: 100%; margin: 0 auto; }' +
    '.imt-pic > img { display: block; max-width: 100%; height: auto; margin: 0; cursor: zoom-in; user-select: none;' +
    '  -webkit-user-drag: none; }' +
    '.imt-pic.selecting > img { cursor: crosshair; }' +
    '.imt-layer { position: absolute; inset: 0; display: none; cursor: crosshair; touch-action: none; }' +
    '.imt-pic.selecting > .imt-layer { display: block; }' +
    '.imt-rect { position: absolute; display: none; border: 1px solid #ff982e; background: rgba(255, 152, 46, .18);' +
    '  box-shadow: 0 0 0 9999px rgba(0, 0, 0, .35); pointer-events: none; }' +
    '.imt-menu { position: fixed; z-index: 10050; min-width: 168px; padding: 4px; border-radius: 8px;' +
    '  background: var(--surface, #fff); color: var(--ink, #222); border: 1px solid var(--line, rgba(128,128,128,.4));' +
    '  box-shadow: 0 8px 28px rgba(0, 0, 0, .35); font: 13px/1.3 inherit; }' +
    '.imt-menu button { display: block; width: 100%; text-align: left; padding: 7px 10px; border: 0; border-radius: 6px;' +
    '  background: transparent; color: inherit; font: inherit; cursor: pointer; }' +
    '.imt-menu button:hover, .imt-menu button:focus-visible { background: var(--hover, rgba(128,128,128,.2)); outline: 0; }' +
    '.imt-menu .imt-sub { padding: 4px 10px 6px; opacity: .65; font-size: 11.5px; }' +
    '.imt-zoom { position: fixed; inset: 0; z-index: 10000; background: rgba(0, 0, 0, .82); }' +
    '.imt-stage { position: absolute; inset: 0; overflow: hidden; cursor: grab; touch-action: none; }' +
    '.imt-stage.dragging { cursor: grabbing; }' +
    '.imt-stage > img { position: absolute; left: 0; top: 0; max-width: none; max-height: none; transform-origin: 0 0;' +
    '  user-select: none; -webkit-user-drag: none; box-shadow: 0 6px 40px rgba(0, 0, 0, .5); background: #fff; }' +
    '.imt-zoom .imt-title { position: absolute; left: 14px; top: 10px; max-width: 55%; color: #fff; font: 13px/1.3 inherit;' +
    '  white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-shadow: 0 1px 3px rgba(0,0,0,.6); }' +
    '.imt-bar { position: absolute; right: 12px; top: 8px; display: flex; gap: 4px; align-items: center; }' +
    '.imt-bar button, .imt-bar span { min-width: 30px; height: 30px; padding: 0 9px; border: 0; border-radius: 7px;' +
    '  background: rgba(255,255,255,.14); color: #fff; font: 13px/30px inherit; cursor: pointer; }' +
    '.imt-bar span { cursor: default; text-align: center; min-width: 52px; }' +
    '.imt-bar button:hover { background: rgba(255,255,255,.28); }' +
    '.imt-toast { position: fixed; left: 50%; bottom: 26px; transform: translateX(-50%); z-index: 10060; padding: 9px 14px;' +
    '  border-radius: 8px; background: rgba(30,30,30,.94); color: #fff; font: 13px/1.3 inherit; max-width: 80vw;' +
    '  box-shadow: 0 6px 24px rgba(0,0,0,.4); }';
  var style = document.createElement('style');
  style.textContent = css;
  document.head.appendChild(style);

  function make(tag, cls) {
    var one = document.createElement(tag);
    if (cls) { one.className = cls; }
    return one;
  }

  var toastTimer = 0;
  function toast(text) {
    var old = document.querySelector('.imt-toast');
    if (old) { old.remove(); }
    var box = make('div', 'imt-toast');
    box.setAttribute('role', 'status');
    box.textContent = text;
    document.body.appendChild(box);
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { box.remove(); }, 3400);
  }

  // ------------------------------------------------------------------------------------------- the pop-up with the zoom

  var zoomBox = null;

  function closeZoom() {
    if (!zoomBox) { return; }
    document.removeEventListener('keydown', zoomBox.keys, true);
    window.removeEventListener('resize', zoomBox.fit);
    zoomBox.node.remove();
    zoomBox = null;
  }

  function openZoom(url, title) {
    if (!url) { return; }
    closeZoom();
    var node = make('div', 'imt-zoom');
    node.setAttribute('role', 'dialog');
    node.setAttribute('aria-modal', 'true');
    node.setAttribute('aria-label', title || 'Image');
    var stage = make('div', 'imt-stage');
    var img = make('img');
    img.alt = title || '';
    img.draggable = false;
    stage.appendChild(img);
    node.appendChild(stage);
    var label = make('div', 'imt-title');
    label.textContent = title || '';
    node.appendChild(label);
    var bar = make('div', 'imt-bar');
    function button(text, tip, act) {
      var one = make('button');
      one.type = 'button';
      one.textContent = text;
      one.title = tip;
      one.setAttribute('aria-label', tip);
      one.addEventListener('click', function (event) { event.stopPropagation(); act(); });
      one.addEventListener('pointerdown', function (event) { event.stopPropagation(); });
      bar.appendChild(one);
      return one;
    }
    var percent = make('span');
    var view = { scale: 1, x: 0, y: 0, fit: 1 };
    var MOST = 64;

    function apply() {
      img.style.transform = 'translate(' + view.x + 'px,' + view.y + 'px) scale(' + view.scale + ')';
      img.style.imageRendering = view.scale >= 4 ? 'pixelated' : 'auto';
      percent.textContent = Math.round(view.scale * 100) + '%';
    }
    // The picture at the size that shows all of it with room round it, centred. A small picture is enlarged to fill the window
    // (as far as eight times), which is what a crop that is to be looked at wants.
    function fit() {
      if (!img.naturalWidth) { return; }
      var w = stage.clientWidth, h = stage.clientHeight;
      view.fit = Math.min((w * 0.92) / img.naturalWidth, (h * 0.86) / img.naturalHeight, 8);
      view.scale = view.fit;
      view.x = (w - img.naturalWidth * view.scale) / 2;
      view.y = (h - img.naturalHeight * view.scale) / 2 + 12;
      apply();
    }
    // Zoom to `scale`, keeping the point (cx, cy) of the window where it is on the picture.
    function zoomAt(scale, cx, cy) {
      var next = Math.max(Math.min(view.fit, 1) * 0.25, Math.min(MOST, scale));
      var ratio = next / view.scale;
      view.x = cx - (cx - view.x) * ratio;
      view.y = cy - (cy - view.y) * ratio;
      view.scale = next;
      apply();
    }
    function centre() { return { x: stage.clientWidth / 2, y: stage.clientHeight / 2 }; }
    button('−', 'Zoom out', function () { var c = centre(); zoomAt(view.scale / 1.25, c.x, c.y); });
    bar.appendChild(percent);
    button('+', 'Zoom in', function () { var c = centre(); zoomAt(view.scale * 1.25, c.x, c.y); });
    button('Fit', 'Fit the whole image in the window', fit);
    button('1:1', 'One image pixel to one screen pixel', function () { var c = centre(); zoomAt(1, c.x, c.y); });
    button('✕', 'Close (Escape)', closeZoom);
    node.appendChild(bar);

    stage.addEventListener('wheel', function (event) {
      event.preventDefault();
      var box = stage.getBoundingClientRect();
      var step = Math.exp(-event.deltaY * (event.deltaMode === 1 ? 0.05 : 0.0016));
      zoomAt(view.scale * step, event.clientX - box.left, event.clientY - box.top);
    }, { passive: false });

    var drag = null;
    stage.addEventListener('pointerdown', function (event) {
      if (event.button !== 0) { return; }
      drag = { x: event.clientX, y: event.clientY, vx: view.x, vy: view.y, moved: false, onPicture: event.target === img };
      stage.setPointerCapture(event.pointerId);
      stage.classList.add('dragging');
    });
    stage.addEventListener('pointermove', function (event) {
      if (!drag) { return; }
      var dx = event.clientX - drag.x, dy = event.clientY - drag.y;
      if (!drag.moved && Math.abs(dx) + Math.abs(dy) > 3) { drag.moved = true; }
      if (drag.moved) { view.x = drag.vx + dx; view.y = drag.vy + dy; apply(); }
    });
    function release(event) {
      if (!drag) { return; }
      var was = drag;
      drag = null;
      stage.classList.remove('dragging');
      // A press that went nowhere on the empty room round the picture puts the pop-up away.
      if (!was.moved && !was.onPicture && event.type === 'pointerup') { closeZoom(); }
    }
    stage.addEventListener('pointerup', release);
    stage.addEventListener('pointercancel', release);
    stage.addEventListener('dblclick', function (event) {
      var box = stage.getBoundingClientRect();
      var cx = event.clientX - box.left, cy = event.clientY - box.top;
      if (Math.abs(view.scale - 1) < 0.01) { fit(); } else { zoomAt(1, cx, cy); }
    });

    function keys(event) {
      if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); closeZoom(); return; }
      var c = centre();
      if (event.key === '+' || event.key === '=') { event.preventDefault(); zoomAt(view.scale * 1.25, c.x, c.y); }
      if (event.key === '-' || event.key === '_') { event.preventDefault(); zoomAt(view.scale / 1.25, c.x, c.y); }
      if (event.key === '0') { event.preventDefault(); fit(); }
    }
    document.addEventListener('keydown', keys, true);
    window.addEventListener('resize', fit);
    document.body.appendChild(node);
    zoomBox = { node: node, keys: keys, fit: fit };
    img.addEventListener('load', fit);
    img.src = url;
    if (img.complete) { fit(); }
  }

  // ----------------------------------------------------------------------------------- the picture with the area to select

  var current = null;

  function closeMenu() {
    var old = document.querySelector('.imt-menu');
    if (old) {
      document.removeEventListener('pointerdown', old.outside, true);
      document.removeEventListener('keydown', old.keys, true);
      old.remove();
    }
  }

  function stemOf(name) {
    var base = String(name || 'image').replace(/^.*[\\/]/, '');
    var dot = base.lastIndexOf('.');
    base = dot > 0 ? base.slice(0, dot) : base;
    base = base.replace(/[^A-Za-z0-9._-]+/g, '-').replace(/^[-.]+|[-.]+$/g, '');
    return base || 'image';
  }

  // The part of the picture inside the rectangle that was dragged, as a PNG data URL, with where it is in the original.
  function cropOf(img, box, layer) {
    var shown = layer.getBoundingClientRect();
    var sx = img.naturalWidth / shown.width, sy = img.naturalHeight / shown.height;
    var x0 = Math.max(0, Math.floor(box.left * sx)), y0 = Math.max(0, Math.floor(box.top * sy));
    var x1 = Math.min(img.naturalWidth, Math.ceil((box.left + box.width) * sx));
    var y1 = Math.min(img.naturalHeight, Math.ceil((box.top + box.height) * sy));
    var w = x1 - x0, h = y1 - y0;
    if (w < 1 || h < 1) { return null; }
    var canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    var ctx = canvas.getContext('2d');
    ctx.drawImage(img, x0, y0, w, h, 0, 0, w, h);
    var data;
    try { data = canvas.toDataURL('image/png'); } catch (problem) { return { error: true }; }
    return { data: data, x0: x0, y0: y0, x1: x1, y1: y1, w: w, h: h, wide: img.naturalWidth, high: img.naturalHeight };
  }

  function picture(body, url, name, hooks) {
    hooks = hooks || {};
    var wrap = make('div', 'imt-pic');
    var img = make('img');
    img.alt = name || '';
    img.draggable = false;
    img.src = url;
    var layer = make('div', 'imt-layer');
    var rect = make('div', 'imt-rect');
    layer.appendChild(rect);
    wrap.appendChild(img);
    wrap.appendChild(layer);
    body.appendChild(wrap);

    var controller = {
      name: name || '',
      selecting: false,
      setSelecting: function (on) {
        controller.selecting = !!on;
        wrap.classList.toggle('selecting', controller.selecting);
        rect.style.display = 'none';
        closeMenu();
        if (hooks.mode) { hooks.mode(controller.selecting); }
      },
      toggleSelect: function () { controller.setSelecting(!controller.selecting); return controller.selecting; },
      zoom: function () { openZoom(url, name); }
    };

    img.addEventListener('click', function () {
      if (!controller.selecting) { openZoom(url, name); }
    });

    var start = null;
    function inside(event) {
      var box = layer.getBoundingClientRect();
      return {
        x: Math.max(0, Math.min(box.width, event.clientX - box.left)),
        y: Math.max(0, Math.min(box.height, event.clientY - box.top))
      };
    }
    function show(a, b) {
      var left = Math.min(a.x, b.x), top = Math.min(a.y, b.y);
      var width = Math.abs(a.x - b.x), height = Math.abs(a.y - b.y);
      rect.style.display = 'block';
      rect.style.left = left + 'px';
      rect.style.top = top + 'px';
      rect.style.width = width + 'px';
      rect.style.height = height + 'px';
      return { left: left, top: top, width: width, height: height };
    }
    layer.addEventListener('pointerdown', function (event) {
      if (event.button !== 0) { return; }
      event.preventDefault();
      closeMenu();
      start = inside(event);
      layer.setPointerCapture(event.pointerId);
      show(start, start);
    });
    layer.addEventListener('pointermove', function (event) {
      if (start) { show(start, inside(event)); }
    });
    layer.addEventListener('pointerup', function (event) {
      if (!start) { return; }
      var box = show(start, inside(event));
      start = null;
      if (box.width < 5 || box.height < 5) { rect.style.display = 'none'; return; }
      menu(event.clientX, event.clientY, box);
    });
    layer.addEventListener('pointercancel', function () { start = null; rect.style.display = 'none'; });

    function menu(x, y, box) {
      closeMenu();
      var made = cropOf(img, box, layer);
      if (!made) { rect.style.display = 'none'; return; }
      var node = make('div', 'imt-menu');
      node.setAttribute('role', 'menu');
      if (!made.error) {
        var info = make('div', 'imt-sub');
        info.textContent = 'x ' + made.x0 + '–' + made.x1 + ', y ' + made.y0 + '–' + made.y1 + ' (' + made.w + ' × ' + made.h + ')';
        node.appendChild(info);
      }
      function item(text, act) {
        var one = make('button');
        one.type = 'button';
        one.setAttribute('role', 'menuitem');
        one.textContent = text;
        one.addEventListener('click', function () { closeMenu(); rect.style.display = 'none'; act(); });
        node.appendChild(one);
        return one;
      }
      var label = 'Crop of ' + (name || 'the image') + ' (x ' + made.x0 + '–' + made.x1 + ', y ' + made.y0 + '–' + made.y1 + ')';
      var first = item('Crop & attach', function () {
        if (made.error) { toast('This image cannot be cropped here: the browser will not let its pixels be read.'); return; }
        var note = 'Cropped from "' + (name || 'an image') + '" (' + made.wide + ' by ' + made.high + ' pixels): x ' + made.x0 + ' to ' +
          made.x1 + ', y ' + made.y0 + ' to ' + made.y1 + ' (' + made.w + ' by ' + made.h +
          ' pixels), counted from the top-left corner of the original image.';
        var entry = {
          name: stemOf(name) + '-crop-' + made.x0 + '-' + made.y0 + '-' + made.x1 + '-' + made.y1 + '.png',
          data: made.data, note: note
        };
        var done = hooks.attach ? hooks.attach(entry) : false;
        toast(done ? 'Attached ' + entry.name + ' to your message' : 'The crop could not be attached');
      });
      item('Crop & enlarge', function () {
        if (made.error) { toast('This image cannot be cropped here: the browser will not let its pixels be read.'); return; }
        openZoom(made.data, label);
      });
      item('Cancel', function () {});
      node.style.left = '0px';
      node.style.top = '0px';
      document.body.appendChild(node);
      var room = node.getBoundingClientRect();
      node.style.left = Math.max(6, Math.min(x + 4, window.innerWidth - room.width - 6)) + 'px';
      node.style.top = Math.max(6, Math.min(y + 4, window.innerHeight - room.height - 6)) + 'px';
      node.outside = function (event) { if (!node.contains(event.target)) { closeMenu(); rect.style.display = 'none'; } };
      node.keys = function (event) { if (event.key === 'Escape') { event.stopPropagation(); closeMenu(); rect.style.display = 'none'; } };
      document.addEventListener('pointerdown', node.outside, true);
      document.addEventListener('keydown', node.keys, true);
      first.focus();
    }

    current = controller;
    if (hooks.shown) { hooks.shown(controller); }
    return controller;
  }

  window.autumnImageTools = {
    picture: picture,
    zoom: openZoom,
    closeZoom: closeZoom,
    toast: toast,
    current: function () { return current; },
    forget: function () { closeMenu(); current = null; }
  };
})();
