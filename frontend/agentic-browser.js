(function () {
  'use strict';

  var style = document.createElement('style');
  style.textContent = `
    .chat-layout { position: relative; display: flex; flex: 1 1 auto; min-width: 0; min-height: 0; }
    .chat-layout-content { display: flex; flex: 1 1 auto; flex-direction: column; min-width: 0; min-height: 0; }
    .agentic-browser-panel { position: relative; z-index: 19; flex: 0 1 min(760px, 42vw);
      width: min(760px, 42vw); min-width: min(240px, 100%); max-width: 48%; height: 100%;
      display: flex; flex-direction: column; overflow: hidden; border-left: 1px solid var(--line);
      background: var(--bg); color: var(--text); }
    .agentic-browser-panel.hidden { display: none; }
    /* A width the user dragged it to. The chat keeps some room whatever that width was. */
    .agentic-browser-panel.sized { flex: 0 0 var(--gs-w); width: var(--gs-w);
      max-width: max(240px, calc(100% - 340px)); }
    .gs-grip { position: absolute; top: 0; bottom: 0; left: 0; width: 7px; z-index: 41;
      cursor: col-resize; touch-action: none; }
    .gs-grip::after { content: ''; position: absolute; top: 0; bottom: 0; left: 0; width: 2px;
      background: transparent; transition: background var(--t-move); }
    .gs-grip:hover::after, .gs-grip.drag::after { background: var(--accent); }
    /* A frame under the pointer would else take the movements of a drag for itself. */
    .gs-dragging iframe { pointer-events: none; }
    .chat-layout.gs-expanded .gs-grip { display: none; }
    .gs-head { flex: 0 0 auto; display: flex; align-items: center; gap: 4px; min-height: 44px;
      padding: 5px 8px; border-bottom: 1px solid var(--line); }
    .general-sidebar-tabs { flex: 0 1 auto; display: flex; align-items: center; gap: 4px; min-width: 0;
      overflow-x: auto; overflow-y: hidden; scrollbar-width: none; }
    .general-sidebar-tab-wrap { display: inline-flex; flex: 0 1 auto; align-items: center; min-width: 76px;
      max-width: 240px; height: 30px; padding-right: 4px; border-radius: 8px; color: var(--dim); }
    .general-sidebar-tab-wrap:hover { background: var(--hover); }
    .general-sidebar-tab-wrap.active { background: var(--surface-2); color: var(--ink); }
    .general-sidebar-tab { display: inline-flex; flex: 1 1 auto; align-items: center; gap: 7px; min-width: 0;
      height: 100%; padding: 0 4px 0 10px; border: 0; background: none; color: inherit; font: inherit;
      font-size: 12.5px; white-space: nowrap; cursor: pointer; }
    .general-sidebar-tab svg, .gs-icon svg { width: 14px; height: 14px; flex: 0 0 auto; fill: none;
      stroke: currentColor; stroke-width: 1.4; stroke-linecap: round; stroke-linejoin: round; }
    .general-sidebar-tab-label { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
    .general-sidebar-tab-wrap.preview .general-sidebar-tab-label { font-style: italic; }
    .general-sidebar-tab-close { flex: 0 0 auto; width: 20px; height: 20px; padding: 0; border: 0;
      border-radius: 5px; background: transparent; color: var(--dim); cursor: pointer; }
    .general-sidebar-tab-close:hover { background: var(--hover); color: var(--ink); }
    .general-sidebar-tab-close[hidden] { display: none; }
    .general-sidebar-spacer { flex: 1 0 8px; }
    .gs-icon { flex: 0 0 auto; display: grid; place-items: center; width: 30px; height: 30px; border: 0;
      border-radius: 999px; background: none; color: var(--text-2); cursor: pointer; }
    .gs-icon:hover, .gs-icon.on { background: var(--surface-2); color: var(--ink); }
    .chat-layout.gs-expanded > .chat-layout-content { display: none; }
    .chat-layout.gs-expanded > .agentic-browser-panel { flex: 1 1 100%; width: 100%; max-width: 100%;
      border-left: 0; }
    .general-sidebar-pane { min-width: 0; min-height: 0; flex: 1 1 auto; display: flex; flex-direction: column; }
    .general-sidebar-pane.hidden { display: none; }
    .general-sidebar-file-pane { overflow: hidden; }
    .agentic-browser-head { display: flex; align-items: center; gap: 6px; padding: 7px 8px;
      border-bottom: 1px solid var(--line); background: transparent; }
    .agentic-browser-label { flex: 0 0 auto; padding: 0 5px; color: var(--text-2); font-size: 12px; font-weight: 650; }
    .agentic-browser-address { min-width: 0; flex: 1 1 auto; height: 30px; padding: 0 9px;
      border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: var(--text);
      font: 12px ui-monospace, monospace; }
    .agentic-browser-action { flex: 0 0 auto; display: grid; place-items: center;
      width: 30px; height: 30px; border: 1px solid var(--line);
      border-radius: 7px; background: var(--surface); color: var(--text); cursor: pointer; }
    .agentic-browser-action:hover { border-color: var(--accent-line); background: var(--hover); }
    .agentic-browser-status { flex: 0 0 auto; margin: 0; padding: 7px 10px; color: var(--text-2);
      background: var(--surface-2); border-bottom: 1px solid var(--line); font-size: 12px; }
    .agentic-browser-tabs { display: flex; gap: 4px; overflow-x: auto; padding: 6px 8px;
      border-bottom: 1px solid var(--line); background: var(--surface); }
    .agentic-browser-tab { flex: 0 0 auto; max-width: 210px; overflow: hidden; text-overflow: ellipsis;
      white-space: nowrap; padding: 4px 9px; border: 1px solid transparent; border-radius: 7px;
      background: transparent; color: var(--text-2); font-size: 11.5px; cursor: pointer; }
    .agentic-browser-tab.active { border-color: var(--line); background: var(--surface-2); color: var(--ink); }
    .agentic-browser-tab-wrap { display: flex; flex: 0 0 auto; align-items: center; }
    .agentic-browser-tab-close { width: 20px; height: 25px; margin-left: -4px; border: 0; border-radius: 5px;
      background: transparent; color: var(--text-2); cursor: pointer; }
    .agentic-browser-tab-close:hover { background: var(--hover); color: var(--ink); }
    .agentic-browser-frame { width: 100%; min-height: 0; flex: 1 1 auto; border: 0; background: #fff; }
    .agentic-browser-reader { max-height: 36vh; overflow: auto; flex: 0 0 auto; border-top: 1px solid var(--line);
      background: var(--surface); color: var(--text); }
    .agentic-browser-reader summary { padding: 7px 10px; color: var(--text-2); font-size: 11.5px; cursor: pointer; }
    .agentic-browser-reader pre { margin: 0; padding: 4px 10px 10px; white-space: pre-wrap; overflow-wrap: anywhere;
      color: var(--text); font-size: 12px; line-height: 1.5; }
    .agentic-browser-links { display: flex; flex-wrap: wrap; gap: 6px; padding: 0 10px 9px; }
    .agentic-browser-links a { color: var(--ink); font-size: 11px; }
    .agentic-browser-empty { display: flex; align-items: center; justify-content: center; gap: 8px; flex: 1 1 auto;
      padding: 32px; color: var(--dim); text-align: center; font-size: 13px; }
    .general-sidebar-file-pane > .viewer { position: static; inset: auto; z-index: auto; min-width: 0; min-height: 0;
      flex: 1 1 auto; align-items: stretch; justify-content: stretch; padding: 0; background: transparent; }
    .general-sidebar-file-pane .look { width: 100%; height: 100%; max-height: none; border: 0; border-radius: 0;
      box-shadow: none; animation: none; }
    .general-sidebar-file-pane .look-close { display: none; }
    @media (max-width: 700px) { .agentic-browser-panel { flex-basis: min(360px, 44vw); min-width: min(200px, 44vw); } }
    @media (max-width: 540px) {
      .agentic-browser-label { display: none; }
      .agentic-browser-head { gap: 4px; padding: 6px; }
      .agentic-browser-action { width: 26px; height: 28px; }
    }
  `;
  document.head.appendChild(style);

  var toggle = document.getElementById('generalSidebarBtn');
  var root = document.createElement('aside');
  root.id = 'generalSidebar';
  root.className = 'agentic-browser-panel hidden';
  root.setAttribute('aria-label', 'General sidebar');
  var PLUS = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10"/></svg>';
  root.innerHTML = '<div class="gs-head">' +
    '<div class="general-sidebar-tabs" role="tablist" aria-label="Sidebar tabs"></div>' +
    '<button class="gs-icon" type="button" data-gs-new title="New tab" aria-label="New tab">' + PLUS + '</button>' +
    '<span class="general-sidebar-spacer"></span>' +
    '<button class="gs-icon" type="button" data-gs-expand title="Expand the sidebar" aria-label="Expand the sidebar" aria-pressed="false"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M9.5 3.5h3v3M6.5 12.5h-3v-3"/></svg></button>' +
    '<button class="gs-icon on" type="button" data-sidebar-close title="Close sidebar" aria-label="Close sidebar"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="2.8" width="12" height="10.4" rx="2.4"/><path d="M10 2.8v10.4"/></svg></button>' +
    '</div><section class="general-sidebar-pane hidden" id="generalSidebarBrowserPane" role="tabpanel" aria-labelledby="generalSidebarBrowserTab" data-sidebar-pane="browser"><div class="agentic-browser-head">' +
    '<span class="agentic-browser-label">Browser use</span>' +
    '<input class="agentic-browser-address" type="url" aria-label="Browser address" placeholder="Enter a public page address">' +
    '<button class="agentic-browser-action" type="button" data-browser-nav="reload" title="Reload" aria-label="Reload">↻</button>' +
    '<button class="agentic-browser-action" type="button" data-browser-newtab title="New tab" aria-label="New tab">＋</button>' +
    '<button class="agentic-browser-action" type="button" data-browser-go title="Open address in panel" aria-label="Open address in panel">↵</button>' +
    '<button class="agentic-browser-action" type="button" data-browser-open-external title="Open this page in a new browser tab" aria-label="Open this page in a new browser tab"><svg class="svg" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 12 12 4M6 4h6v6"/></svg></button>' +
    '</div><div class="agentic-browser-tabs" role="tablist"></div>' +
    '<p class="agentic-browser-status hidden" role="status"></p>' +
    '<div class="agentic-browser-empty"><span></span><button class="btn" type="button" data-browser-enable>Enable Browser use</button></div>' +
    '<iframe class="agentic-browser-frame hidden" title="Isolated page preview" sandbox="allow-scripts" referrerpolicy="no-referrer"></iframe>' +
    '<details class="agentic-browser-reader"><summary>Page text read by the model</summary><div class="agentic-browser-links"></div><pre></pre></details></section>';
  var area = document.getElementById('area');
  var layout = document.createElement('div');
  var chat = document.createElement('div');
  layout.className = 'chat-layout';
  chat.className = 'chat-layout-content';
  if (area && area.parentNode) {
    area.parentNode.insertBefore(layout, area);
    layout.appendChild(chat);
    chat.appendChild(area);
    layout.appendChild(root);
  } else {
    document.body.appendChild(root);
  }

  // The left edge of the sidebar, drawn out. A double click gives the sidebar its own width back.
  var grip = document.createElement('div');
  grip.className = 'gs-grip';
  grip.title = 'Drag to make the sidebar wider or narrower';
  root.appendChild(grip);
  var WIDTH_KEY = 'natter.gsw';
  var dragFrom = null;
  function sizeSidebar(width) {
    root.classList.toggle('sized', !!width);
    if (width) { root.style.setProperty('--gs-w', width + 'px'); }
    else { root.style.removeProperty('--gs-w'); }
  }
  function keepWidth(width) {
    try {
      if (width) { window.localStorage.setItem(WIDTH_KEY, String(width)); }
      else { window.localStorage.removeItem(WIDTH_KEY); }
    } catch (e) { /* A window that cannot remember, cannot remember. */ }
  }
  try { sizeSidebar(Math.max(0, parseInt(window.localStorage.getItem(WIDTH_KEY), 10) || 0)); } catch (e) {}
  grip.addEventListener('pointerdown', function (event) {
    if (event.button !== 0) { return; }
    // Where the edge is under the pointer, so it does not jump to the pointer.
    var box = root.getBoundingClientRect();
    dragFrom = { right: box.right, off: event.clientX - box.left, width: 0 };
    grip.classList.add('drag');
    layout.classList.add('gs-dragging');
    grip.setPointerCapture(event.pointerId);
    event.preventDefault();
  });
  grip.addEventListener('pointermove', function (event) {
    if (!dragFrom) { return; }
    var most = Math.max(240, layout.clientWidth - 340);
    dragFrom.width = Math.round(Math.max(240, Math.min(most, dragFrom.right - event.clientX + dragFrom.off)));
    sizeSidebar(dragFrom.width);
  });
  // Fires after a release and after a drag the system took away alike.
  grip.addEventListener('lostpointercapture', function () {
    if (dragFrom && dragFrom.width) { keepWidth(dragFrom.width); }
    dragFrom = null;
    grip.classList.remove('drag');
    layout.classList.remove('gs-dragging');
  });
  grip.addEventListener('dblclick', function () {
    sizeSidebar(0);
    keepWidth(0);
  });

  // The tabs of the sidebar, in the order of the strip. The pane of the browser is always in the
  // sidebar and has a tab only while it is wanted; every other pane goes with its tab.
  var sidebarTabs = root.querySelector('.general-sidebar-tabs');
  var browserPane = root.querySelector('[data-sidebar-pane="browser"]');
  var records = [];
  var activeSidebarTab = '';
  var sidebarSerial = 0;
  var sidebarViewer = document.getElementById('viewer');
  var ICONS = {
    globe: 'M8 2.2a5.8 5.8 0 1 0 0 11.6 5.8 5.8 0 1 0 0-11.6zM2.2 8h11.6M8 2.2c2.4 3.2 2.4 8.4 0 11.6M8 2.2c-2.4 3.2-2.4 8.4 0 11.6',
    file: 'M4 2.2h5l3 3v8.6H4zM9 2.2v3h3',
    // A folder in front of another.
    folder: 'M2.5 5.5h4l1 1.2h4v6.5h-9zM5 5.5V3h4l1 1.2h3.5v6.3h-2',
    plus: 'M8 3v10M3 8h10',
    // Two terminal windows, one at work behind the other.
    tasks: 'M5 4.5v-2h9v8h-2M2 5.5h10v8H2zM4.5 8 6.3 9.6 4.5 11.2M7.5 11.2h2.4',
    // A screen with a pointer in it.
    desk: 'M2.2 3h11.6v8H2.2zM6 13.4h4M6.4 5.2l3.8 1.5-1.6.6-.6 1.6z',
    // Two cards on a board, joined by a thread.
    board: 'M2.4 3h4.6v3.6H2.4zM9 9.4h4.6V13H9zM4.7 6.8v2.6c0 1 .6 1.8 1.8 1.8h2.2',
    // A sheet, and the copy in front of it.
    copy: 'M5.6 5.6h7.6v7.6H5.6zM3.6 10.4H2.8V2.8h7.6v.8',
    // Two speech bubbles, one inside the reach of the other.
    subchat: 'M2.6 3.2h7.2v5.2H6.4L4.2 10.4V8.4H2.6zM11.6 6.2h1.8v5.2h-1.6v1.9l-2.1-1.9H7.4V9.6',
    // One that leads, and the three it leads.
    palette: 'M8 2.2a5.8 5.8 0 1 0 0 11.6c1.2 0 1.5-.8 1.1-1.6-.5-1 .1-1.9 1.2-1.9h1.4c1.3 0 2.1-.9 2.1-2.2C13.8 4.7 11.2 2.2 8 2.2M5 7.6v.01M7 5.1v.01M10 5.1v.01M5.6 10.2v.01',
    players: 'M8 2.2a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4M8 5.6v4.8M3.2 10.4V8h9.6v2.4M3.2 10.4a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3M8 10.4a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3M12.8 10.4a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3'
  };
  function iconOf(name) {
    var svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    var path = document.createElementNS(svg.namespaceURI, 'path');
    path.setAttribute('d', ICONS[name] || ICONS.file);
    svg.appendChild(path);
    return svg;
  }
  function recordOf(id) { return records.find(function (one) { return one.id === id; }); }

  function makeRecord(spec) {
    var record = Object.assign({ id: 'gs-' + (++sidebarSerial) }, spec);
    var wrap = document.createElement('span');
    wrap.className = 'general-sidebar-tab-wrap';
    var button = document.createElement('button');
    button.type = 'button';
    button.className = 'general-sidebar-tab';
    button.id = record.id === 'browser' ? 'generalSidebarBrowserTab' : record.id + '-tab';
    button.setAttribute('role', 'tab');
    button.setAttribute('data-sidebar-tab', record.id);
    button.setAttribute('aria-selected', 'false');
    var text = document.createElement('span');
    text.className = 'general-sidebar-tab-label';
    // A tab with no icon asked for is drawn by its words alone.
    if (record.icon !== '') { button.appendChild(iconOf(record.icon)); }
    button.appendChild(text);
    button.addEventListener('click', function () { setSidebarTab(record.id, true); });
    button.addEventListener('dblclick', function () { record.pin(); });
    // A middle click closes the tab, as the button does; a tab that is not the user's to close ignores it. The press is
    // stopped from starting the scroll of the page that a middle button begins.
    // Where the middle button pastes the selection (Linux), the paste is made when the button is let go, into the box that
    // has the focus: the release is stopped as well, or the composer receives the clipboard of a tab that was closed.
    button.addEventListener('mousedown', function (event) { if (event.button === 1) { event.preventDefault(); } });
    button.addEventListener('mouseup', function (event) { if (event.button === 1) { event.preventDefault(); } });
    button.addEventListener('auxclick', function (event) {
      if (event.button !== 1) { return; }
      event.preventDefault();
      event.stopPropagation();
      if (record.closable !== false) { closeTab(record.id); }
    });
    var closeButton = document.createElement('button');
    closeButton.type = 'button';
    closeButton.className = 'general-sidebar-tab-close';
    closeButton.textContent = '×';
    closeButton.addEventListener('click', function (event) { event.stopPropagation(); closeTab(record.id); });
    // A tab that is not the user's to close - the New tab page, the tab of a subchat - has no button to close it. The
    // code that replaces it, or ends it, closes it as ever.
    if (record.closable === false) {
      closeButton.hidden = true;
      closeButton.tabIndex = -1;
      wrap.classList.add('fixed');
    }
    wrap.appendChild(button);
    wrap.appendChild(closeButton);
    if (!record.pane) {
      record.pane = document.createElement('section');
      record.pane.className = 'general-sidebar-pane hidden';
      record.pane.setAttribute('role', 'tabpanel');
      record.pane.id = record.id + '-pane';
      record.pane.setAttribute('aria-labelledby', button.id);
      record.pane.setAttribute('data-sidebar-pane', record.id);
    }
    button.setAttribute('aria-controls', record.pane.id);
    record.wrap = wrap;
    record.setLabel = function (label, title) {
      record.label = String(label || 'File');
      text.textContent = record.label;
      button.title = title || record.label;
      closeButton.title = 'Close ' + record.label;
      closeButton.setAttribute('aria-label', closeButton.title);
    };
    record.pin = function () { record.preview = false; wrap.classList.remove('preview'); };
    record.setLabel(record.label, record.title);
    wrap.classList.toggle('preview', !!record.preview);
    return record;
  }

  // A tab put at the end of the strip, or in the place of another.
  function addTab(spec, inPlaceOf) {
    var record = makeRecord(spec);
    var old = inPlaceOf && recordOf(inPlaceOf);
    if (old) {
      records.splice(records.indexOf(old), 0, record);
      sidebarTabs.insertBefore(record.wrap, old.wrap);
    } else {
      records.push(record);
      sidebarTabs.appendChild(record.wrap);
    }
    if (!record.pane.parentNode) { root.appendChild(record.pane); }
    if (old) { closeTab(old.id, record.id); }
    return record;
  }

  function browserTab() {
    return recordOf('browser') || addTab({ id: 'browser', label: 'Browser', icon: 'globe', pane: browserPane });
  }

  function setSidebarTab(id, notify) {
    var record = id === 'browser' ? browserTab() : recordOf(id);
    if (!record) { return; }
    activeSidebarTab = id;
    records.forEach(function (one) {
      var selected = one === record;
      one.wrap.classList.toggle('active', selected);
      one.wrap.firstChild.classList.toggle('active', selected);
      one.wrap.firstChild.setAttribute('aria-selected', String(selected));
    });
    root.querySelectorAll('.general-sidebar-pane').forEach(function (pane) {
      pane.classList.toggle('hidden', pane !== record.pane);
    });
    record.wrap.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    if (record.viewer && sidebarViewer && sidebarViewer.parentNode !== record.pane) {
      record.pane.appendChild(sidebarViewer);
    }
    if (notify) {
      window.dispatchEvent(new CustomEvent(record.viewer ? 'autumn-sidebar-file-select'
        : 'autumn-sidebar-tab-selected', { detail: { id: id } }));
    }
    if (record.onSelect) { record.onSelect(); }
    syncBrowserLayout();
  }

  // Close one tab. `then` is the tab to go to, where the caller has one in mind.
  function closeTab(id, then) {
    var record = recordOf(id);
    if (!record) { return; }
    var at = records.indexOf(record);
    records.splice(at, 1);
    record.wrap.remove();
    if (sidebarViewer && sidebarViewer.parentNode === record.pane) {
      sidebarViewer.classList.add('hidden');
      root.appendChild(sidebarViewer);
    }
    if (record.onClose) { record.onClose(); }
    if (record.viewer) {
      window.dispatchEvent(new CustomEvent('autumn-sidebar-file-close', { detail: { id: id } }));
    }
    if (id === 'browser') {
      record.pane.classList.add('hidden');
      if (invokeNative && latest) { syncNativeWindow(Number((latest.browser || {}).active) || 0, false); }
    } else {
      record.pane.remove();
    }
    if (activeSidebarTab !== id) { return; }
    activeSidebarTab = '';
    var next = then || (records[Math.min(at, records.length - 1)] || {}).id;
    if (next) { setSidebarTab(next, true); }
    else if (window.autumnFiles) { window.autumnFiles.newTab(); }
  }

  window.autumnSidebar = {
    add: addTab,
    select: function (id) { showSidebar(true); setSidebarTab(id, true); },
    close: closeTab,
    find: function (test) { return records.find(test); },
    active: function () { return recordOf(activeSidebarTab); },
    isOpen: function () { return !root.classList.contains('hidden'); },
    browse: function (url) { openAddress(url); },
    root: root
  };
  window.autumnOpenSidebarFile = function (label, onCreate) {
    var record = addTab({ label: label, icon: 'file', viewer: true });
    record.pane.classList.add('general-sidebar-file-pane');
    if (typeof onCreate === 'function') { onCreate(record.id); }
    showSidebar(true);
    setSidebarTab(record.id, true);
    return record.id;
  };
  window.autumnCloseActiveSidebarFile = function () {
    var record = recordOf(activeSidebarTab);
    if (record && record.viewer) { closeTab(record.id); }
  };

  var address = root.querySelector('.agentic-browser-address');
  var tabs = root.querySelector('.agentic-browser-tabs');
  var frame = root.querySelector('.agentic-browser-frame');
  var empty = root.querySelector('.agentic-browser-empty');
  var emptyText = empty.querySelector('span');
  var enableButton = empty.querySelector('[data-browser-enable]');
  var status = root.querySelector('.agentic-browser-status');
  var readerText = root.querySelector('.agentic-browser-reader pre');
  var readerLinks = root.querySelector('.agentic-browser-links');
  var invokeNative = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
  var currentKey = '';
  var newTab = false;
  var lastActiveUrl = '';
  var latest = null;
  var currentPending = null;
  var pagePort = null;
  var pageReady = false;
  var nativeSync = Promise.resolve(false);
  var nativeSyncKey = '';
  var sentActions = new Set();

  function showStatus(message) {
    status.textContent = message;
    status.classList.toggle('hidden', !message);
  }

  function expandSidebar(on) {
    var layout = root.parentNode;
    if (layout) { layout.classList.toggle('gs-expanded', on); }
    var button = root.querySelector('[data-gs-expand]');
    button.classList.toggle('on', on);
    button.setAttribute('aria-pressed', String(on));
    button.title = on ? 'Give the chat its room back' : 'Expand the sidebar';
    button.setAttribute('aria-label', button.title);
    syncBrowserLayout();
  }

  function showSidebar(visible) {
    if (!visible) { expandSidebar(false); }
    root.classList.toggle('hidden', !visible);
    toggle.setAttribute('aria-expanded', String(visible));
    toggle.classList.toggle('on', visible);
  }

  function open() {
    showSidebar(true);
    if (!records.length && window.autumnFiles) { window.autumnFiles.newTab(); }
    else if (recordOf(activeSidebarTab)) { setSidebarTab(activeSidebarTab, true); }
    render(latest || {}, false);
  }

  // An address written on the New tab page. Where Browser use is off the browser says so, and the
  // address waits in its box until it is switched on.
  var waitingAddress = '';
  function openAddress(url) {
    var safe = validUrl(url);
    if (!safe) { return; }
    showSidebar(true);
    setSidebarTab('browser', true);
    address.value = safe;
    if (((latest || {}).tool_switches || {}).browser_use) {
      navigate('browser_open', { url: safe, new_tab: true });
    } else {
      waitingAddress = safe;
    }
  }
  function close() {
    if (currentPending) {
      answerBrowserAction(currentPending.id, { ok: false, error: 'The user closed the browser panel and stopped this action.' });
      currentPending = null;
    }
    if (invokeNative && latest) {
      var tab = Number((latest.browser || {}).active) || 0;
      if (tab) { syncNativeWindow(tab, false); }
    }
    showSidebar(false);
    if (root.contains(document.activeElement)) { toggle.focus(); }
  }
  function validUrl(value) {
    try {
      var parsed = new URL(value);
      return (parsed.protocol === 'http:' || parsed.protocol === 'https:') ? parsed.href : '';
    } catch (_) { return ''; }
  }
  function render(state, autoOpen) {
    var enabled = !!(state.tool_switches || {}).browser_use;
    if (enabled && waitingAddress) {
      var asked = waitingAddress;
      waitingAddress = '';
      navigate('browser_open', { url: asked, new_tab: true });
    }
    var browser = enabled ? state.browser || {} : {};
    var list = Array.isArray(browser.tabs) ? browser.tabs : [];
    var active = Number(browser.active) || 0;
    var previousPending = currentPending;
    currentPending = browser.pending_action && typeof browser.pending_action.id === 'string'
      ? browser.pending_action : null;
    if (currentPending && root.classList.contains('hidden')) { showSidebar(true); }
    if (currentPending && (!previousPending || previousPending.id !== currentPending.id)) {
      if (activeSidebarTab !== 'browser') { setSidebarTab('browser', true); }
    }
    enableButton.classList.toggle('hidden', enabled);
    address.disabled = !enabled;
    tabs.replaceChildren();
    list.forEach(function (tab, index) {
      var url = validUrl((tab && tab.url) || '');
      if (!url) { return; }
      var wrap = document.createElement('span');
      wrap.className = 'agentic-browser-tab-wrap';
      var button = document.createElement('button');
      button.type = 'button';
      button.className = 'agentic-browser-tab' + (active === index + 1 ? ' active' : '');
      button.setAttribute('role', 'tab');
      button.textContent = (index + 1) + ' · ' + ((tab && tab.title) ? String(tab.title).slice(0, 80) + ' — ' : '') + url;
      button.title = ((tab && tab.title) ? String(tab.title) + '\n' : '') + url;
      button.addEventListener('click', function () {
        window.dispatchEvent(new CustomEvent('autumn-agentic-action', {
          detail: { path: 'browser_tab', body: { tab: index + 1 } }
        }));
      });
      var closeTab = document.createElement('button');
      closeTab.type = 'button';
      closeTab.className = 'agentic-browser-tab-close';
      closeTab.textContent = '×';
      closeTab.title = 'Close tab ' + (index + 1);
      closeTab.setAttribute('aria-label', closeTab.title);
      closeTab.addEventListener('click', function (event) {
        event.stopPropagation();
        window.dispatchEvent(new CustomEvent('autumn-agentic-action', {
          detail: { path: 'browser_close_tab', body: { tab: index + 1 } }
        }));
      });
      wrap.appendChild(button);
      wrap.appendChild(closeTab);
      tabs.appendChild(wrap);
    });
    var page = list[active - 1];
    var nextUrl = validUrl((page && page.url) || '');
    // A page the model opened gets the browser its tab, and one the user closed stays closed
    // until there is another page.
    if (nextUrl && nextUrl !== lastActiveUrl) { browserTab(); }
    readerText.textContent = (page && typeof page.text === 'string') ? page.text : '';
    readerLinks.replaceChildren();
    ((page && Array.isArray(page.links)) ? page.links : []).forEach(function (link) {
      var href = validUrl((link && link.url) || '');
      if (!href) { return; }
      var anchor = document.createElement('a');
      anchor.href = href;
      anchor.target = '_blank';
      anchor.rel = 'noopener noreferrer';
      anchor.textContent = ((link && link.label) || href).slice(0, 160);
      readerLinks.appendChild(anchor);
    });
    if (!nextUrl) {
      if (document.activeElement !== address) { address.value = ''; }
      currentKey = '';
      if (pagePort) { pagePort.close(); pagePort = null; }
      pageReady = false;
      if (frame.hasAttribute('srcdoc')) { frame.removeAttribute('srcdoc'); }
      frame.classList.add('hidden');
      empty.classList.remove('hidden');
      emptyText.textContent = enabled ? 'Enter a public web address or ask the model to open one.' : '';
      lastActiveUrl = '';
      if (invokeNative) { syncNativeWindow(active || 1, false); }
      return;
    }
    if (document.activeElement !== address) { address.value = nextUrl; }
    var nextKey = JSON.stringify([state.chat && state.chat.id, active, nextUrl, page && page.revision || 0]);
    if (nextKey !== currentKey) {
      setPage(nextUrl, active, nextKey);
      if (autoOpen) {
        showSidebar(true);
        if (activeSidebarTab !== 'browser') { setSidebarTab('browser', true); }
      }
    }
    if (invokeNative && !root.classList.contains('hidden')) {
      syncNativeWindow(active, true).then(function (ready) {
        if (ready && nextKey === currentKey) { sendPendingAction(); }
      });
    } else {
      sendPendingAction();
    }
    lastActiveUrl = nextUrl;
  }

  // The page agent of Unsloth Studio, which the page itself runs. It is fetched once and put into
  // each preview document ahead of the bridge that carries the program's commands to it.
  var agentSource = '';
  var agentReady = fetch('page-agent.js', { cache: 'no-store' }).then(function (response) {
    return response.ok ? response.text() : '';
  }).then(function (text) { agentSource = text; }).catch(function () {});


  // The network of a page, which runs in the frame: its requests to its own site go through the
  // panel to the program, which makes them as the same-origin requests they are (from Unsloth
  // Studio's routes/browser_network.py, AGPL-3.0-only, Copyright 2026-present the
  // Unsloth AI Inc. team), changed for this program since November 2026.
  function autumnFrameShim(cfg, post, resolve, listen) {
      const nativeFetch = window.fetch.bind(window);
      const NativeXHR = window.XMLHttpRequest;
      // Start times of the page's requests in flight, so the agent can wait for content still coming.
      // The wall clock, which the panel shares, captured before a page script can replace it.
      const clock = Date.now.bind(Date);
      const inflight = new Set();
      const track = () => { const entry = { at: clock() }; inflight.add(entry); return () => inflight.delete(entry); };
      // Only those started since the agent's action: a long poll the page already had open isn't its.
      Object.defineProperty(window, Symbol.for("unsloth.browser.pending"), {
        value: (since) => { let n = 0; for (const r of inflight) if (r.at >= since) n++; return n; },
      });
      // fetch() resolves at the headers; a list is drawn only once its body is read, so a read counts too.
      // The page calls it in the same microtask run as fetch resolves, before any agent command arrives.
      // A body streamed through response.body.getReader() is not counted.
      for (const name of ["arrayBuffer", "blob", "bytes", "formData", "json", "text"]) {
        const read = Response.prototype[name];
        if (typeof read !== "function") continue;
        Response.prototype[name] = function (...args) {
          const reading = read.apply(this, args);
          return reading.finally(track());
        };
      }

      // To the browser the sandbox's origin is opaque, so even the page's own site is another origin,
      // and an API of it that sends no CORS headers can't be read. Requests to the page's origin go
      // through the panel to Unsloth's backend (POST /api/browser/request), which makes them as the
      // same-origin requests they are. Requests to other sites stay the browser's. When the page's
      // site answers any origin (cfg.anyOrigin), its writes and XHRs stay the browser's too, streamed
      // and unbuffered, until the site has cookies; a fetch GET still falls back to the panel for an API that doesn't.
      const pageOrigin = (() => { try { return cfg.url ? new URL(cfg.url).origin : null; } catch { return null; } })();
      const ownSite = (url) => { try { return pageOrigin !== null && new URL(url).origin === pageOrigin; } catch { return false; } };
      const replies = new Map();
      let lastRequest = 0;
      // Newest store version seen, so an answer asked for earlier can't roll the routing back.
      let routedVersion = null;
      const routeBySiteCookies = (reply, writes) => {
        if (typeof reply.siteCookies !== "boolean") return;
        const version = Array.isArray(reply.cookiesVersion) ? reply.cookiesVersion : null;
        const stale = version !== null && routedVersion !== null && version[0] === routedVersion[0] && version[1] < routedVersion[1];
        if (version !== null && !stale) routedVersion = version;
        // Wrongly on only costs the browser's streaming; wrongly off sends requests without the session.
        if (reply.siteCookies || (!stale && writes === cfg.cookieWrites)) cfg.siteCookies = reply.siteCookies;
      };
      listen((data) => replies.get(data.id)?.(data));
      // The panel's { status, statusText, url, headers, body }. A failure rejects as fetch's network
      // error does; an abort rejects with the signal's reason, and the panel stops the request.
      const relay = (request, signal) => new Promise((resolve, reject) => {
        if (signal.aborted) { reject(signal.reason); return; }
        const id = "q" + ++lastRequest;
        const writes = cfg.cookieWrites;
        const settle = () => { replies.delete(id); signal.removeEventListener("abort", onAbort); };
        const onAbort = () => { settle(); post({ type: "requestAbort", id }); reject(signal.reason); };
        signal.addEventListener("abort", onAbort);
        replies.set(id, (reply) => {
          settle();
          routeBySiteCookies(reply, writes);
          if (reply.ok === true) resolve(reply);
          else reject(new TypeError("Failed to fetch"));
        });
        post({ type: "request", id, ...request });
      });
      const bodiless = (method) => method === "GET" || method === "HEAD";
      // The sandbox's own request would go without the cookies the panel holds for the site.
      const withCookies = (request) => cfg.siteCookies === true && request.credentials !== "omit";
      // A GET or HEAD tries the browser first: where the site already answers the sandbox's origin
      // (an API sending ACAO null or *), streams, long polls and large bodies stay as they were. One
      // the browser can't read goes to the panel, and that address goes there directly from then on.
      const needsRelay = new Set();
      const address = (url) => { const parts = new URL(url); return parts.origin + parts.pathname; };
      const fromBrowser = async (request) => {
        if (!bodiless(request.method) || withCookies(request) || needsRelay.has(address(request.url))) return null;
        try { return await nativeFetch(request); }
        catch (error) {
          if (request.signal.aborted) throw error;
          needsRelay.add(address(request.url));
          return null;
        }
      };
      const NULL_BODY_STATUSES = new Set([101, 103, 204, 205, 304]);
      // The panel's limit (frame-message.ts, routes/browser.py); strings counted at 3 bytes a unit.
      const MAX_RELAY_BODY = 1024 * 1024;
      const bodySize = (body) => typeof body === "string" ? body.length * 3
        : body instanceof Blob ? body.size
        : body instanceof ArrayBuffer || ArrayBuffer.isView(body) ? body.byteLength
        // Multipart adds a boundary and headers per entry: 512 bytes each, plus names, is ample.
        : body instanceof FormData ? [...body.entries()].reduce((total, [name, value]) => total + 512 + name.length * 3
          + (typeof value === "string" ? value.length * 3 : value.size + (value.name?.length ?? 0) * 3), 0)
        : body instanceof URLSearchParams ? body.toString().length * 3
        : body instanceof Document ? (body.documentElement?.outerHTML?.length ?? 0) * 3
        : 0;
      const withoutHash = (url) => url.split("#")[0];
      // What a fetched response has and a constructed one lacks, kept through clone(): "basic" on
      // the page's origin, "cors" once a redirect led through another site.
      const asFetched = (response, url, redirected, type) => {
        const clone = response.clone;
        return Object.defineProperties(response, {
          url: { value: url },
          redirected: { value: redirected },
          type: { value: type },
          clone: { value: () => asFetched(clone.call(response), url, redirected, type) },
        });
      };
      // The body of a copy, read only up to the relay's limit: undefined past it, so a large upload
      // is never buffered whole before it goes to the browser.
      const readCapped = async (request) => {
        const reader = request.clone().body?.getReader();
        if (!reader) return new ArrayBuffer(0);
        // The request's signal doesn't reach a copy's reader: an abort cancels it here, so a stalled
        // stream can't keep the fetch pending.
        const signal = request.signal;
        const onAbort = () => reader.cancel(signal.reason).catch(() => {});
        signal.addEventListener("abort", onAbort);
        const chunks = [];
        let size = 0;
        try {
          for (;;) {
            if (signal.aborted) throw signal.reason;
            const { done, value } = await reader.read();
            if (signal.aborted) throw signal.reason;
            if (done) break;
            size += value.byteLength;
            if (size > MAX_RELAY_BODY) { reader.cancel().catch(() => {}); return undefined; }
            chunks.push(value);
          }
        } finally {
          signal.removeEventListener("abort", onAbort);
        }
        const bytes = new Uint8Array(size);
        let at = 0;
        for (const chunk of chunks) { bytes.set(chunk, at); at += chunk.byteLength; }
        return bytes.buffer;
      };
      const relayFetch = async (request) => {
        const body = bodiless(request.method) ? null : await readCapped(request);
        // Past the relay's body limit a write stays the browser's, as before relaying existed.
        if (body === undefined) return nativeFetch(request);
        const reply = await relay(
          { url: request.url, method: request.method, headers: [...request.headers], body, redirect: request.redirect, integrity: request.integrity, credentials: request.credentials },
          request.signal,
        );
        // redirect: "manual" stopped at a redirect, which a page sees only as an opaque one.
        if (reply.opaqueRedirect === true) return asFetched(Response.error(), withoutHash(request.url), false, "opaqueredirect");
        const headers = new Headers();
        for (const [name, value] of reply.headers) try { headers.append(name, value); } catch {}
        const content = request.method === "HEAD" || NULL_BODY_STATUSES.has(reply.status) ? null : reply.body;
        let response;
        // A reason phrase a Response refuses is left out; HTTP/2 has none anyway.
        try { response = new Response(content, { status: reply.status, statusText: reply.statusText, headers }); }
        catch { response = new Response(content, { status: reply.status, headers }); }
        const url = withoutHash(reply.url);
        return asFetched(response, url, reply.redirected === true, reply.cors === true ? "cors" : "basic");
      };
      window.fetch = (input, init) => {
        const done = track();
        // Relative addresses resolve against the page's <base>, as the browser's would. Other inputs
        // (a Request from another frame) are left to the browser.
        let url = null;
        try {
          if (input instanceof Request) url = input.url;
          else if (typeof input === "string" || input instanceof URL) url = new URL(input, document.baseURI).href;
        } catch {}
        if (!ownSite(url)) return nativeFetch(input, init).finally(done);
        let request;
        try { request = new Request(input instanceof Request ? input : url, init); } catch (error) { done(); return Promise.reject(error); }
        if (cfg.anyOrigin && !bodiless(request.method) && !withCookies(request)) return nativeFetch(request).finally(done);
        return fromBrowser(request).then((response) => response ?? relayFetch(request)).finally(done);
      };

      // An XHR to the page's site stays OPENED while the panel makes it, then the browser loads the
      // answer from a blob: URL, so events, responseType and decoding are the browser's own; status,
      // headers and URL read as the site's. A synchronous XHR can't wait, so it stays the browser's.
      const relayed = new WeakMap();
      const headerMap = (list) => {
        const merged = new Map();
        for (const [name, value] of list) {
          const key = name.toLowerCase();
          merged.set(key, merged.has(key) ? merged.get(key) + ", " + value : value);
        }
        return merged;
      };
      const nativeReadyState = (xhr) => Reflect.get(NativeXHR.prototype, "readyState", xhr);
      // The site's answer, once the browser has loaded its headers.
      const answered = (xhr) => {
        const state = relayed.get(xhr);
        return state?.reply && nativeReadyState(xhr) >= 2 ? state.reply : null;
      };
      window.XMLHttpRequest = class extends NativeXHR {
        constructor() {
          super();
          // send() fires loadstart; the blob: load's own would be a second. Added before any of the
          // page's listeners, so stopping it here keeps it from all of them.
          this.addEventListener("loadstart", (event) => {
            if (event.isTrusted && relayed.get(this)?.reply) event.stopImmediatePropagation();
          }, true);
        }
        // open() ends a request in flight without a loadend, so its count ends here too.
        open(...args) {
          this._done?.();
          relayed.get(this)?.controller?.abort();
          relayed.delete(this);
          super.open(...args);
          const url = args.length > 1 ? resolve(String(args[1])) : null;
          const async = args.length < 3 || Boolean(args[2]);
          if (async && ownSite(url) && (!cfg.anyOrigin || cfg.siteCookies === true)) relayed.set(this, { method: String(args[0]).toUpperCase(), url, headers: [] });
        }
        setRequestHeader(name, value) {
          super.setRequestHeader(name, value);
          relayed.get(this)?.headers.push([String(name), String(value)]);
        }
        send(body) {
          const state = relayed.get(this);
          // As the browser's: one already sent, or ended, can't be sent again before open().
          if (state && (state.controller || state.readyState !== undefined)) {
            throw new DOMException("The object's state must be OPENED.", "InvalidStateError");
          }
          const done = track();
          // Listening first: a synchronous request fires loadend inside send().
          this.addEventListener("loadend", done, { once: true });
          if (state && bodySize(body) <= MAX_RELAY_BODY) this.#relay(state, body);
          else {
            relayed.delete(this);
            // A send the browser refuses (one already in flight) leaves that one counted.
            try { super.send(body); } catch (error) { this.removeEventListener("loadend", done); done(); throw error; }
          }
          if (this._done !== done) this._done?.();
          this._done = done;
        }
        #relay(state, body) {
          const controller = (state.controller = new AbortController());
          // XHR's request error steps: DONE, then readystatechange, the error's event and loadend; an
          // abort leaves it UNSENT.
          const fail = (type) => {
            if (relayed.get(this) !== state || state.reply || state.readyState !== undefined) return;
            clearTimeout(timer);
            controller.abort();
            state.readyState = 4;
            this.dispatchEvent(new Event("readystatechange"));
            this.dispatchEvent(new ProgressEvent(type));
            this.dispatchEvent(new ProgressEvent("loadend"));
            if (type === "abort") state.readyState = 0;
          };
          const timer = this.timeout > 0 ? setTimeout(() => fail("timeout"), this.timeout) : 0;
          state.fail = fail;
          this.dispatchEvent(new ProgressEvent("loadstart"));
          // The body as bytes, with the Content-Type the browser would give it.
          const bytes = bodiless(state.method) || body == null ? Promise.resolve(null) : (async () => {
            // XHR serializes a Document, which Fetch's bodies don't take, as UTF-8 HTML or XML.
            const html = body instanceof Document && body.contentType === "text/html";
            const content = !(body instanceof Document) ? body
              : html ? (body.doctype ? "<!DOCTYPE " + body.doctype.name + ">" : "") + (body.documentElement?.outerHTML ?? "")
              : new XMLSerializer().serializeToString(body);
            const request = new Request(state.url, { method: "POST", body: content });
            const type = !(body instanceof Document) ? request.headers.get("content-type")
              : (html ? "text/html" : "application/xml") + ";charset=UTF-8";
            const own = state.headers.filter(([name]) => name.toLowerCase() === "content-type");
            if (!own.length) { if (type) state.headers.push(["Content-Type", type]); }
            // Sent as UTF-8, so the browser relabels the page's charset as UTF-8, other parameters kept.
            else if (typeof content === "string" || content instanceof URLSearchParams) {
              for (const header of own) header[1] = header[1].replace(/(;\s*charset=)("?)[^;"]*/i, "$1$2UTF-8");
            }
            return request.arrayBuffer();
          })();
          // The browser's answer, when it can read one, is read whole like the panel's.
          const browserReply = async () => {
            let request;
            try { request = new Request(state.url, { method: state.method, headers: state.headers, signal: controller.signal }); } catch { return null; }
            const response = await fromBrowser(request);
            if (!response) return null;
            return { status: response.status, statusText: response.statusText, url: response.url, headers: [...response.headers], body: await response.arrayBuffer() };
          };
          bytes
            .then(async (content) => (content === null && (await browserReply()))
              || relay({ url: state.url, method: state.method, headers: state.headers, body: content, redirect: "follow" }, controller.signal))
            .then((reply) => {
              if (relayed.get(this) !== state || state.readyState !== undefined) return;
              clearTimeout(timer);
              const type = headerMap(reply.headers).get("content-type");
              const link = URL.createObjectURL(new Blob([reply.body], type ? { type } : {}));
              this.addEventListener("loadend", () => URL.revokeObjectURL(link), { once: true });
              state.reply = reply;
              super.open("GET", link);
              super.send();
            }, () => fail("error"));
        }
        abort() {
          const state = relayed.get(this);
          if (state?.fail && !state.reply) state.fail("abort");
          else super.abort();
        }
        get readyState() { return relayed.get(this)?.readyState ?? super.readyState; }
        get status() { return answered(this)?.status ?? super.status; }
        get statusText() { return answered(this)?.statusText ?? super.statusText; }
        get responseURL() { const reply = answered(this); return reply ? withoutHash(reply.url) : super.responseURL; }
        getResponseHeader(name) {
          const reply = answered(this);
          return reply ? (headerMap(reply.headers).get(String(name).toLowerCase()) ?? null) : super.getResponseHeader(name);
        }
        getAllResponseHeaders() {
          const reply = answered(this);
          if (!reply) return super.getAllResponseHeaders();
          return [...headerMap(reply.headers)]
            .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
            .map(([name, value]) => name + ": " + value + "\r\n")
            .join("");
        }
      };
  }

  // The storage a frame of an opaque origin lacks, kept in the frame: localStorage, sessionStorage
  // and document.cookie, with each cookie a page writes passed on so its site's requests carry it.
  function autumnFrameStorage(cfg, post) {
    for (var name of ['localStorage', 'sessionStorage']) {
      try { void window[name]; continue; } catch (_) {}
      (function (name) {
        var data = new Map();
        var methods = {
          get length() { return data.size; },
          key: function (i) { return Array.from(data.keys())[i] == null ? null : Array.from(data.keys())[i]; },
          getItem: function (k) { return data.has(String(k)) ? data.get(String(k)) : null; },
          setItem: function (k, v) { data.set(String(k), String(v)); },
          removeItem: function (k) { data.delete(String(k)); },
          clear: function () { data.clear(); }
        };
        methods[Symbol.toStringTag] = 'Storage';
        var named = function (key) { return typeof key === 'string' && !(key in methods) && data.has(key); };
        var storage = new Proxy(Object.create(methods), {
          get: function (_, key) { return named(key) ? data.get(key) : Reflect.get(methods, key); },
          set: function (_, key, value) { if (typeof key === 'string') { data.set(key, String(value)); } return true; },
          has: function (_, key) { return named(key) || key in methods; },
          deleteProperty: function (_, key) { if (named(key)) { data.delete(key); } return true; },
          ownKeys: function () { return Array.from(data.keys()); },
          getOwnPropertyDescriptor: function (_, key) {
            return named(key) ? { value: data.get(key), writable: true, enumerable: true, configurable: true } : undefined;
          }
        });
        try { Object.defineProperty(window, name, { value: storage, configurable: true }); } catch (_) {}
      })(name);
    }
    // "<name>=<path>" to "<deadline>|<value>": a cookie keeps its path and its Max-Age or Expires.
    var cookies = new Map();
    var pagePath = function () { try { return new URL(cfg.url).pathname; } catch (_) { return '/'; } };
    var defaultPath = function (path) { return path.startsWith('/') && path.lastIndexOf('/') > 0 ? path.slice(0, path.lastIndexOf('/')) : '/'; };
    var pathMatch = function (scope, path) { return path === scope || (path.startsWith(scope) && (scope.endsWith('/') || path[scope.length] === '/')); };
    function setCookie(raw) {
      var parts = String(raw).split(';'), pair = parts.shift();
      var at = pair.indexOf('=');
      var name = at < 0 ? '' : pair.slice(0, at).trim();
      var value = (at < 0 ? pair : pair.slice(at + 1)).trim();
      if ((!name && !value) || name.length + value.length > 4096) { return; }
      var maxAge = null, expires = null, path = null, domain = '', secure = false, sameSite = null;
      parts.forEach(function (attribute) {
        var eq = attribute.indexOf('=');
        var key = (eq < 0 ? attribute : attribute.slice(0, eq)).trim().toLowerCase();
        var setting = eq < 0 ? '' : attribute.slice(eq + 1).trim();
        if (key === 'max-age' && /^-?\d+$/.test(setting)) { maxAge = Number(setting); }
        else if (key === 'expires') { expires = Date.parse(setting); }
        else if (key === 'path' && setting.startsWith('/')) { path = setting; }
        else if (key === 'domain') { domain = setting.replace(/^\./, '').toLowerCase(); }
        else if (key === 'secure') { secure = true; }
        else if (key === 'samesite') { sameSite = setting.toLowerCase(); }
      });
      if (sameSite === 'none' && (!secure || !/^https:/i.test(cfg.url))) { return; }
      if (domain) {
        var host = '';
        try { host = new URL(cfg.url).hostname; } catch (_) {}
        if (host !== domain && !host.endsWith('.' + domain)) { return; }
      }
      var id = name + '=' + (path == null ? defaultPath(pagePath()) : path);
      var deadline = maxAge !== null ? Date.now() + maxAge * 1000 : expires !== null && !Number.isNaN(expires) ? expires : null;
      if (deadline !== null && deadline <= Date.now()) { cookies.delete(id); }
      else { cookies.set(id, (deadline == null ? '' : deadline) + '|' + value); }
      post({ type: 'cookie', cookie: String(raw) });
    }
    function liveCookies() {
      var path = pagePath(), live = [];
      Array.from(cookies.entries()).forEach(function (entry) {
        var id = entry[0], stored = entry[1], at = stored.indexOf('|');
        if (at > 0 && Number(stored.slice(0, at)) <= Date.now()) { cookies.delete(id); return; }
        var eq = id.indexOf('='), scope = id.slice(eq + 1);
        if (pathMatch(scope, path)) { live.push([scope.length, id.slice(0, eq) + '=' + stored.slice(at + 1)]); }
      });
      return live.sort(function (a, b) { return b[0] - a[0]; }).map(function (one) { return one[1]; }).join('; ');
    }
    try { Object.defineProperty(document, 'cookie', { get: liveCookies, set: setCookie, configurable: true }); } catch (_) {}
  }
  // The page of a file in the side bar is given the same storage: showMadePage.
  window.autumnFrameStorage = autumnFrameStorage;

  // Runs inside the preview. A command that holds an `agent` object goes to the page agent as it
  // is; a screenshot is drawn here, for a preview has no pixels to capture.
  function autumnFrameBridge(cfg, shim, storage) {
    var bridge = null, queued = [], listeners = [];
    function agent() { return window[Symbol.for('unsloth.agent')]; }
    function clean(s, max) { s = String(s || '').replace(/\s+/g, ' ').trim(); return s.length > (max || 160) ? s.slice(0, (max || 160) - 1) + '…' : s; }
    function send(id, result) { if (bridge) { bridge.postMessage({ type: 'autumn-browser-result', id: id, result: result }); } }
    // What the page's own code asks of the panel: a request to its site, or a cookie it wrote.
    function post(message) {
      var out = Object.assign({}, message, { type: 'autumn-browser-' + message.type });
      if (bridge) { bridge.postMessage(out); } else { queued.push(out); }
    }
    storage(cfg, post);
    shim(cfg, post, function (href) { try { return new URL(href, document.baseURI).href; } catch (_) { return null; } },
      function (listener) { listeners.push(listener); });
    function xml(s) { return String(s || '').replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, ' ').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;'); }
    function pageShot() {
      return new Promise(function (resolve) {
        var w = Math.max(1, Math.min(1600, innerWidth)), h = Math.max(1, Math.min(1200, innerHeight));
        var sx = innerWidth / w, sy = innerHeight / h;
        var out = ['<svg xmlns="http://www.w3.org/2000/svg" width="' + w + '" height="' + h + '" viewBox="0 0 ' + w + ' ' + h + '">'];
        out.push('<rect width="100%" height="100%" fill="' + xml(getComputedStyle(document.body).backgroundColor || '#fff') + '"/>');
        for (var el of document.querySelectorAll('body *')) {
          var r = el.getBoundingClientRect();
          if (r.width < 1 || r.height < 1 || r.right < 0 || r.bottom < 0 || r.left > w * sx || r.top > h * sy) { continue; }
          var s = getComputedStyle(el), x = Math.max(0, r.left / sx), y = Math.max(0, r.top / sy);
          var rw = Math.min(w - x, r.width / sx), rh = Math.min(h - y, r.height / sy), bg = s.backgroundColor;
          if (bg && bg !== 'rgba(0, 0, 0, 0)' && bg !== 'transparent') { out.push('<rect x="' + x + '" y="' + y + '" width="' + rw + '" height="' + rh + '" fill="' + xml(bg) + '"/>'); }
          var bw = parseFloat(s.borderBottomWidth) || 0;
          if (bw > 0 && s.borderBottomColor) { out.push('<path d="M' + x + ' ' + (y + rh) + 'h' + rw + '" stroke="' + xml(s.borderBottomColor) + '" stroke-width="' + Math.max(.5, bw / ((sx + sy) / 2)) + '"/>'); }
        }
        var walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT), node, count = 0;
        while ((node = walk.nextNode()) && count < 1200) {
          var raw = String(node.nodeValue || '').replace(/\s+/g, ' ').trim();
          if (!raw) { continue; }
          var parent = node.parentElement;
          if (!parent || /^(SCRIPT|STYLE|NOSCRIPT|TITLE)$/.test(parent.tagName)) { continue; }
          var range = document.createRange();
          range.selectNodeContents(node);
          var rect = range.getBoundingClientRect();
          if (rect.width < 1 || rect.height < 1 || rect.right < 0 || rect.bottom < 0 || rect.left > w * sx || rect.top > h * sy) { continue; }
          var st = getComputedStyle(parent), size = Math.max(7, Math.min(30, parseFloat(st.fontSize) || 14)) / ((sx + sy) / 2);
          var chars = Math.max(1, Math.floor(rect.width / Math.max(4, size * .55))), piece = raw.slice(0, Math.min(raw.length, chars * 2));
          var tx = Math.max(0, rect.left / sx), ty = Math.min(h - 1, Math.max(size, rect.top / sy + size));
          out.push('<text x="' + tx + '" y="' + ty + '" fill="' + xml(st.color || '#111') + '" font-family="' + xml(st.fontFamily || 'sans-serif') + '" font-size="' + size + '">' + xml(piece) + '</text>');
          count++;
        }
        out.push('</svg>');
        var url = URL.createObjectURL(new Blob([out.join('')], { type: 'image/svg+xml' })), img = new Image();
        img.onload = function () {
          try {
            var canvas = document.createElement('canvas');
            canvas.width = w; canvas.height = h;
            var ctx = canvas.getContext('2d');
            ctx.fillStyle = '#fff'; ctx.fillRect(0, 0, w, h); ctx.drawImage(img, 0, 0, w, h);
            resolve({ width: w, height: h, data: canvas.toDataURL('image/png') });
          } catch (e) { resolve(null); }
          URL.revokeObjectURL(url);
        };
        img.onerror = function () { URL.revokeObjectURL(url); resolve(null); };
        img.src = url;
      });
    }
    function receive(e) {
      if (e.data && e.data.type === 'autumn-browser-response') { listeners.forEach(function (listener) { listener(e.data); }); return; }
      if (!e.data || e.data.type !== 'autumn-browser-command') { return; }
      var id = e.data.id, a = e.data.action || {};
      try {
        if (a.agent) { send(id, agent().run(a.agent)); return; }
        if (a.action === 'screenshot') {
          pageShot().then(function (shot) {
            send(id, shot ? { ok: true, title: document.title, text: 'Visible browser page screenshot.', image: shot.data, width: shot.width, height: shot.height }
              : { ok: false, error: 'The browser page screenshot could not be captured.' });
          });
          return;
        }
        send(id, { ok: false, error: 'Unsupported browser action.' });
      } catch (error) { send(id, { ok: false, error: clean(error && error.message, 500) }); }
    }
    function revealPage() {
      var main = document.querySelector('main, [role=main]') || document.body;
      // Static previews have no site scripts to reveal content after a page animation.
      for (var heading of main.querySelectorAll('h1, h2, h3')) {
        var rect = heading.getBoundingClientRect();
        if (rect.width <= 1 || rect.height <= 1 || getComputedStyle(heading).visibility !== 'visible') { continue; }
        for (var node = heading; node; node = node.parentElement) {
          if (Number(getComputedStyle(node).opacity) !== 0) { continue; }
          node.style.setProperty('animation', 'none', 'important');
          node.style.setProperty('transition', 'none', 'important');
          node.style.setProperty('opacity', '1', 'important');
        }
      }
      return !!main.innerText.trim();
    }
    function connect(e) {
      if (e.source !== parent || !e.data || e.data.type !== 'autumn-browser-init' || !e.ports || !e.ports[0]) { return; }
      bridge = e.ports[0]; bridge.onmessage = receive; bridge.start(); removeEventListener('message', connect);
      queued.splice(0).forEach(function (message) { bridge.postMessage(message); });
      bridge.postMessage({ type: 'autumn-browser-ready', hasContent: revealPage() });
    }
    addEventListener('message', connect);
    // Tells the shell that this page can be handed the way to the panel.
    parent.postMessage({ type: 'autumn-inner-ready' }, '*');
    document.addEventListener('click', function (e) {
      var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
      if (!a) { return; }
      e.preventDefault(); e.stopPropagation();
      if (bridge) { bridge.postMessage({ type: 'autumn-browser-link', href: a.href }); }
    }, true);
  }

  // The page, as the frame is given it. Its scripts run, in a frame of an opaque origin: a
  // policy fixes what it may load, its requests to its own site and its cookies go through the
  // panel, and the page agent and the bridge to the panel come first, ahead of anything it says.
  function safeDocument(html, url) {
    var source = String(html || '')
      .replace(/<base\b[^>]*>/gi, '')
      .replace(/<meta\b[^>]*http-equiv\s*=\s*(["']?)(?:refresh|content-security-policy)\1[^>]*>/gi, '');
    var safeUrl = String(url || '').replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
    var policy = "default-src 'none'; img-src https: data: blob:; style-src https: 'unsafe-inline'; font-src https: data:; media-src https: blob:; " +
      "script-src 'unsafe-inline' 'unsafe-eval' https: blob:; connect-src https: blob: data:; frame-src 'none'; object-src 'none'; " +
      "form-action 'none'; base-uri https: http:; upgrade-insecure-requests";
    var config = { url: String(url || ''), anyOrigin: false, siteCookies: true, cookieWrites: 0 };
    var agent = '<script>' + String(agentSource).replace(/<\/script/gi, '<\\/script') +
      '\n(' + autumnFrameBridge.toString() + ')(' + JSON.stringify(config).replace(/</g, '\\u003c') + ',' +
      autumnFrameShim.toString() + ',' + autumnFrameStorage.toString() + ');</script>';
    var head = '<meta http-equiv="Content-Security-Policy" content="' + policy + '"><base href="' + safeUrl + '">';
    var page = '<!doctype html>' + head + agent + source;
    // The page is a child of a shell that then forbids frames of its own, so a script of the page
    // cannot send itself to another address: it keeps the policy it was given, and goes nowhere.
    var shell = '<!doctype html><meta charset="utf-8"><style>html,body{margin:0;height:100%;overflow:hidden}' +
      'iframe{display:block;width:100%;height:100%;border:0}</style><body><script>' +
      '(function(){var inner=document.createElement("iframe");inner.setAttribute("sandbox","allow-scripts");' +
      'inner.srcdoc=' + JSON.stringify(page).replace(/</g, '\\u003c') + ';document.body.appendChild(inner);' +
      'var held=null,ready=false;var pass=function(m){inner.contentWindow.postMessage(m.data,"*",[m.ports[0]]);};' +
      'addEventListener("message",function(e){' +
      'if(e.source===inner.contentWindow&&e.data&&e.data.type==="autumn-inner-ready"){ready=true;if(held){pass(held);held=null;}return;}' +
      'if(e.source===parent&&e.data&&e.data.type==="autumn-browser-init"&&e.ports&&e.ports[0]){if(ready){pass(e);}else{held=e;}}});' +
      'parent.postMessage({type:"autumn-browser-shell"},"*");' +
      'var m=document.createElement("meta");m.httpEquiv="Content-Security-Policy";m.content="frame-src \'none\'";' +
      'document.head.appendChild(m);})();</script>';
    return shell;
  }
  function requestPage(tab, url, key) {
    var invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
    var load = invoke
      ? invoke('get_browser_page', { tab: tab })
      : fetch('/api/browser_page?tab=' + encodeURIComponent(tab), { cache: 'no-store' }).then(function (response) {
          if (!response.ok) { throw new Error('page expired'); }
          return response.json();
        });
    Promise.all([load, agentReady]).then(function (loaded) {
      var page = loaded[0];
      if (currentKey !== key) { return; }
      if (!page || validUrl(page.url) !== url || !page.html) { throw new Error('page expired'); }
      shellWaiting = true;
      frame.srcdoc = safeDocument(page.html, url);
      empty.classList.add('hidden');
      frame.classList.remove('hidden');
    }).catch(function () {
      if (currentKey === key) {
        emptyText.textContent = 'The page preview is unavailable. Reload it or open the address in your browser.';
        empty.classList.remove('hidden');
        frame.classList.add('hidden');
      }
    });
  }
  function setPage(value, tab, key) {
    var safe = validUrl(value);
    if (!safe) { return; }
    currentKey = key;
    address.value = safe;
    showStatus('');
    if (pagePort) { pagePort.close(); pagePort = null; }
    pageReady = false;
    emptyText.textContent = 'Loading page preview…';
    empty.classList.remove('hidden');
    frame.classList.add('hidden');
    if (invokeNative) {
      empty.classList.add('hidden');
      frame.classList.remove('hidden');
    } else { requestPage(tab, safe, key); }
  }

  function syncNativeWindow(tab, visible) {
    if (!invokeNative || !tab) { return Promise.resolve(false); }
    var rect = frame.getBoundingClientRect();
    visible = visible && activeSidebarTab === 'browser' &&
      !root.classList.contains('hidden') && !frame.classList.contains('hidden') &&
      rect.width >= 1 && rect.height >= 1;
    var bounds = {
      tab: tab,
      visible: visible,
      x: visible ? Math.max(0, Math.round(rect.left)) : 0,
      y: visible ? Math.max(0, Math.round(rect.top)) : 0,
      width: visible ? Math.max(1, Math.round(rect.width)) : 1,
      height: visible ? Math.max(1, Math.round(rect.height)) : 1
    };
    var key = JSON.stringify([currentKey, bounds]);
    if (key === nativeSyncKey) { return nativeSync; }
    nativeSyncKey = key;
    nativeSync = nativeSync.then(function () {
      if (nativeSyncKey !== key) { return false; }
      return invokeNative('browser_window_sync', bounds).then(function () {
        return visible && nativeSyncKey === key;
      }).catch(function (error) {
        if (visible && nativeSyncKey === key) {
          showStatus('The native browser page could not open: ' + String(error && error.message || error));
          nativeSyncKey = '';
        }
        return false;
      });
    });
    return nativeSync;
  }

  function navigate(path, body) {
    showStatus('');
    window.dispatchEvent(new CustomEvent('autumn-agentic-action', {
      detail: { path: path, body: body, onResult: function (result) {
        if (result && result.ok === false) { showStatus(result.status || 'The browser could not complete this action.'); }
      } }
    }));
  }

  function navigateAddress() {
    var safe = validUrl(address.value.trim());
    if (!safe) { address.setCustomValidity('Enter a complete public http:// or https:// address.'); address.reportValidity(); return; }
    address.setCustomValidity('');
    navigate('browser_open', { url: safe, new_tab: newTab });
    newTab = false;
    address.placeholder = 'Enter a public page address';
  }

  function sendPendingAction() {
    if (!currentPending || activeSidebarTab !== 'browser' || root.classList.contains('hidden')) { return; }
    if (!invokeNative && !pageReady) { return; }
    if (sentActions.has(currentPending.id)) { return; }
    sentActions.add(currentPending.id);
    if (sentActions.size > 256) { sentActions.delete(sentActions.values().next().value); }
    if (invokeNative) {
      var tab = Number(((latest || {}).browser || {}).active) || 0;
      var id = currentPending.id;
      invokeNative('browser_window_action', { tab: tab, action: currentPending.action })
        .then(function (result) {
          answerBrowserAction(id, result || { ok: false, error: 'The native browser returned no action result.' });
        })
        .catch(function (error) {
          answerBrowserAction(id, { ok: false, error: String(error && error.message || error) });
        });
      return;
    }
    pagePort.postMessage({ type: 'autumn-browser-command', id: currentPending.id, action: currentPending.action });
  }

  function initializePageAgent() {
    if (pagePort) { pagePort.close(); }
    var channel = new MessageChannel();
    pagePort = channel.port1;
    pagePort.onmessage = handleBrowserPageMessage;
    pagePort.start();
    frame.contentWindow.postMessage({ type: 'autumn-browser-init' }, '*', [channel.port2]);
  }

  function answerBrowserAction(id, result) {
    window.dispatchEvent(new CustomEvent('autumn-agentic-action', {
      detail: { path: 'browser_action_result', body: { id: id, result: result } }
    }));
  }

  function showDownloadNotice(event) {
    var payload = event && event.payload;
    if (!payload || !payload.message) { return; }
    showStatus(String(payload.message) + (payload.path ? ' ' + String(payload.path) : ''));
  }
  var eventApi = window.__TAURI__ && window.__TAURI__.event;
  if (invokeNative && eventApi && eventApi.listen) {
    eventApi.listen('agentic-browser-download', showDownloadNotice);
  }
  toggle.addEventListener('click', function () {
    if (root.classList.contains('hidden')) { open(); }
    else { close(); }
  });
  enableButton.addEventListener('click', function () {
    navigate('tool_switch', { part: 'browser_use', on: true });
  });

  document.addEventListener('click', function (event) {
    var target = event.target && event.target.closest ? event.target.closest('[data-agentic-browser-open]') : null;
    if (target) {
      event.preventDefault();
      event.stopPropagation();
      setSidebarTab('browser', true);
      open();
      return;
    }
    var pressed = event.target && event.target.closest ? event.target.closest('.gs-icon') : null;
    if (pressed && pressed.hasAttribute('data-sidebar-close')) { close(); }
    if (pressed && pressed.hasAttribute('data-gs-new') && window.autumnFiles) { window.autumnFiles.newTab(); }
    if (pressed && pressed.hasAttribute('data-gs-expand')) {
      expandSidebar(pressed.getAttribute('aria-pressed') !== 'true');
    }
    if (event.target.closest && event.target.closest('[data-browser-open-external]')) {
      var safe = validUrl(address.value);
      if (safe) { window.open(safe, '_blank', 'noopener,noreferrer'); }
    }
    if (event.target === root.querySelector('[data-browser-newtab]')) {
      newTab = true;
      address.value = '';
      address.placeholder = 'Address for the new tab';
      address.focus();
    }
    if (event.target === root.querySelector('[data-browser-go]')) { navigateAddress(); }
    var nav = event.target && event.target.closest ? event.target.closest('[data-browser-nav]') : null;
    if (nav) { navigate('browser_history_step', { action: nav.getAttribute('data-browser-nav') }); }
  });
  address.addEventListener('keydown', function (event) {
    if (event.key === 'Enter') { event.preventDefault(); navigateAddress(); }
  });
  document.addEventListener('keydown', function (event) {
    if (event.key === 'Escape' && !event.defaultPrevented && !root.classList.contains('hidden')) {
      close();
    }
  });
  window.addEventListener('autumn-agentic-state', function (event) {
    if (!event.detail || typeof event.detail !== 'object') { return; }
    latest = event.detail;
    var browser = latest.browser || {};
    var page = Array.isArray(browser.tabs) ? browser.tabs[(Number(browser.active) || 0) - 1] : null;
    var nextUrl = validUrl((page && page.url) || '');
    render(latest, !!nextUrl && nextUrl !== lastActiveUrl && !!latest.generating);
  });
  var layoutPending = false;
  function syncBrowserLayout() {
    if (layoutPending || !invokeNative || root.classList.contains('hidden')) { return; }
    layoutPending = true;
    requestAnimationFrame(function () {
      layoutPending = false;
      if (root.classList.contains('hidden')) { return; }
      var tab = Number(((latest || {}).browser || {}).active) || 0;
      if (tab) {
        var key = currentKey;
        syncNativeWindow(tab, true).then(function (ready) {
          if (ready && key === currentKey) { sendPendingAction(); }
        });
      }
    });
  }
  window.addEventListener('resize', syncBrowserLayout, { passive: true });
  window.addEventListener('scroll', syncBrowserLayout, { passive: true, capture: true });
  if (typeof ResizeObserver === 'function') { new ResizeObserver(syncBrowserLayout).observe(frame); }
  function toBase64(buffer) {
    var bytes = new Uint8Array(buffer || new ArrayBuffer(0)), text = '';
    for (var at = 0; at < bytes.length; at += 8192) { text += String.fromCharCode.apply(null, bytes.subarray(at, at + 8192)); }
    return btoa(text);
  }
  function fromBase64(text) {
    var raw = atob(text || ''), bytes = new Uint8Array(raw.length);
    for (var at = 0; at < raw.length; at++) { bytes[at] = raw.charCodeAt(at); }
    return bytes.buffer;
  }
  // A request of the page to its own site, made by the program as the same-origin request it is.
  function relayPageRequest(message, port) {
    var answer = function (reply, body) {
      if (port !== pagePort) { return; }
      var out = Object.assign({ type: 'autumn-browser-response', id: message.id }, reply);
      if (body) { out.body = body; port.postMessage(out, [body]); } else { port.postMessage(out); }
    };
    fetch('/api/browser_request', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        url: message.url, method: message.method, headers: message.headers || [],
        body: message.body ? toBase64(message.body) : '', redirect: message.redirect,
        credentials: message.credentials, integrity: message.integrity
      })
    }).then(function (response) { return response.json(); }).then(function (reply) {
      if (reply && reply.ok === true) {
        var body = reply.body ? fromBase64(reply.body) : new ArrayBuffer(0);
        answer({ ok: true, status: reply.status, statusText: reply.statusText, url: reply.url, redirected: reply.redirected,
          cors: reply.cors, opaqueRedirect: reply.opaqueRedirect, headers: reply.headers || [], siteCookies: true,
          cookiesVersion: null }, body);
      } else { answer({ ok: false }); }
    }, function () { answer({ ok: false }); });
  }

  // The shell of a page says it is listening; then the way to the panel is handed in.
  var shellWaiting = false;
  window.addEventListener('message', function (event) {
    if (!shellWaiting || event.source !== frame.contentWindow || !event.data || event.data.type !== 'autumn-browser-shell') { return; }
    shellWaiting = false;
    initializePageAgent();
  });

  function handleBrowserPageMessage(event) {
    if (!event.data) { return; }
    if (event.data.type === 'autumn-browser-ready') {
      pageReady = true;
      if (!event.data.hasContent) {
        showStatus('This page has no readable preview. Use the open-in-browser button to view the full site.');
      }
      sendPendingAction();
      return;
    }
    if (event.data.type === 'autumn-browser-result') {
      answerBrowserAction(String(event.data.id || ''), event.data.result || { ok: false, error: 'The browser returned no result.' });
      return;
    }
    if (event.data.type === 'autumn-browser-request') { relayPageRequest(event.data, event.currentTarget || pagePort); return; }
    if (event.data.type === 'autumn-browser-cookie') {
      fetch('/api/browser_cookie', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ cookie: String(event.data.cookie || '').slice(0, 8192) }) }).catch(function () {});
      return;
    }
    if (event.data.type === 'autumn-browser-requestAbort') { return; }
    if (event.data.type !== 'autumn-browser-link') { return; }
    var safe = validUrl(event.data.href || '');
    if (safe) {
      navigate('browser_open', { url: safe, new_tab: false });
    }
  }
})();
