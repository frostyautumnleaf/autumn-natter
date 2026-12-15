'use strict';
// The link between two computers, as the page shows it.
//
// On the HOST (a program started with --remote, whose page may be open on any computer) a window pops up when
// another computer asks to use its models, and nothing is allowed until the user presses Allow. On the CLIENT
// (the desktop window that took the models of a host) the button that opened the connection shows that the link
// stands, and pressing it again ends the link. Both read the state the program gives every page.
(function () {
  var asked = '';
  var node = null;

  function post(path, body) {
    if (typeof window.post === 'function') { window.post(path, body); }
  }

  function close() {
    if (node && node.parentNode) { node.parentNode.removeChild(node); }
    node = null;
  }

  function show(request) {
    close();
    var overlay = document.createElement('div');
    overlay.className = 'overlay';
    overlay.id = 'linkRequest';
    var sheet = document.createElement('div');
    sheet.className = 'sheet';
    sheet.style.width = 'min(520px, 100%)';
    sheet.setAttribute('role', 'alertdialog');
    sheet.setAttribute('aria-modal', 'true');
    sheet.setAttribute('aria-labelledby', 'linkRequestTitle');
    var head = document.createElement('div');
    head.className = 'sheet-head';
    var title = document.createElement('strong');
    title.id = 'linkRequestTitle';
    title.textContent = 'A computer wants to use your models';
    head.appendChild(title);
    var body = document.createElement('div');
    body.className = 'sheet-body';
    var words = document.createElement('div');
    words.style.cssText = 'padding:6px 0 4px;line-height:1.5';
    var who = document.createElement('b');
    who.textContent = request.name || 'Another computer';
    words.appendChild(who);
    words.appendChild(document.createTextNode(' (' + (request.address || 'unknown address') + ') asks to run models on this computer. '
      + 'Its chats, files and tools stay on its own computer: only the models run here, and it can use the ones in your models folder. '
      + 'Allow it only if you started this connection yourself.'));
    body.appendChild(words);
    if (request.code) {
      var check = document.createElement('div');
      check.style.cssText = 'padding:8px 0 4px;line-height:1.5';
      check.appendChild(document.createTextNode('The connection is encrypted. Its code is '));
      var code = document.createElement('b');
      code.style.cssText = 'font-family:ui-monospace,monospace;letter-spacing:.06em';
      code.textContent = request.code;
      check.appendChild(code);
      check.appendChild(document.createTextNode('. The other computer shows the same code while it waits. If the two differ, '
        + 'something sits between the computers: refuse it.'));
      body.appendChild(check);
    }
    var foot = document.createElement('div');
    foot.className = 'sheet-foot';
    var refuse = document.createElement('button');
    refuse.className = 'btn';
    refuse.type = 'button';
    refuse.textContent = 'Refuse';
    var allow = document.createElement('button');
    allow.className = 'btn go';
    allow.type = 'button';
    allow.textContent = 'Allow';
    var answer = function (yes) {
      post('/api/link_answer', { id: request.id, allow: yes });
      close();
    };
    refuse.addEventListener('click', function () { answer(false); });
    allow.addEventListener('click', function () { answer(true); });
    foot.appendChild(refuse);
    foot.appendChild(allow);
    sheet.appendChild(head);
    sheet.appendChild(body);
    sheet.appendChild(foot);
    overlay.appendChild(sheet);
    document.body.appendChild(overlay);
    node = overlay;
    refuse.focus();
  }

  window.autumnLinkDraw = function (state) {
    var request = state && state.link_request;
    if (!request) {
      if (node) { close(); }
      asked = '';
    } else if (request.id !== asked) {
      asked = request.id;
      show(request);
    }
    var button = document.getElementById('remoteConnectBtn');
    if (button) {
      var host = state && state.link && state.link.host;
      button.classList.toggle('on', !!host);
      button.title = host ? 'Using the models of ' + host + '. Press to stop.' : 'Use the models of a remote computer';
      button.setAttribute('aria-label', button.title);
    }
  };
})();
