// A corporate answer alternates between activity cards and assistant messages. Tool messages
// own executed calls, and drafts belong only to the active model step.
'use strict';

const corporateOpen = new Set();
const READ_MARK = 'M8 4.75C6.45 3.35 4.35 2.95 1.75 3.5V12'
  + 'c2.6-.55 4.7-.15 6.25 1.25 1.55-1.4 3.65-1.8 6.25-1.25V3.5'
  + 'c-2.6-.55-4.7-.15-6.25 1.25zM8 4.75v8.5';
const workFolded = new Map();
const workStarted = new Map();
const workElapsed = new Map();
let workClock = 0;

function corporateDisclosure(key, main) {
  const node = make('div', main ? 'work' : 'wblock');
  node.dataset.foldKey = key;
  const header = make('div', main ? 'whead' : 'wbhead');
  const arrow = make('span', 'wfold');
  arrow.textContent = '▾';
  header.append(arrow);
  const body = make('div', main ? 'wbody' : 'wbbody');
  node.append(header, body);
  function fold() {
    const open = corporateOpen.has(key);
    node.classList.toggle('shut', !open);
    header.setAttribute('aria-expanded', String(open));
  }
  node._fold = fold;
  function toggle(event) {
    // A heading with nothing under it has been taken out of the order of the Tab key.
    if (header.tabIndex < 0 || event.target.closest('a')) { return; }
    if (corporateOpen.has(key)) { corporateOpen.delete(key); }
    else { corporateOpen.add(key); }
    fold();
  }
  header.setAttribute('role', 'button');
  header.tabIndex = 0;
  header.onclick = toggle;
  header.onkeydown = function (event) {
    if (event.target === header && (event.key === 'Enter' || event.key === ' ')) {
      event.preventDefault();
      toggle(event);
    }
  };
  fold();
  return node;
}

// Words that come into sight from the first letter to the last, as the line through a finished item
// of the progress list is drawn. Words that only grew, as those of a call still being written do, go
// on where they were. A heading that is there when a chat is opened does not move; one that comes
// into a chat that stands open does (`headingsMove`).
let headingsMove = false;
function textAppears(node, words, moving = headingsMove, before = node.textContent) {
  if (node.textContent !== words) { node.textContent = words; }
  if (!words || before === words || (before ? words.startsWith(before) : !moving)) { return; }
  if (!node.animate || matchMedia('(prefers-reduced-motion: reduce)').matches) { return; }
  const at = place => ({ maskImage: 'linear-gradient(90deg, #000 47%, transparent 57%)',
    maskSize: '220% 100%', maskRepeat: 'no-repeat', maskPosition: place });
  node._appears?.cancel();
  node._appears = node.animate([at('100% 0'), at('0% 0')], { duration: 450, easing: 'ease' });
}

function corporateToolTitle(one) {
  if (one.seen) { return autumnViewed.title(one.seen).words; }
  return (one.head || 'Working').replace(/^Looked at (a picture|pictures)/,
    one.image_count > 1 || /^Looked at pictures/.test(one.head) ? 'Viewed images' : 'Viewed image');
}

// The line that stands for a whole script in a heading: the first one that says something, with a
// mark when more follow. The reason a model gave for its command is a line of its own at the end.
function commandHead(text) {
  const lines = String(text || '').replace(/\nreason: [^\n]*$/, '').split('\n')
    .map(function (line) { return line.trim(); }).filter(Boolean);
  const first = lines.findIndex(function (line) {
    return !/^(#!|(set|shopt) [-+][^;&|]*$|#[^\p{L}]*$)/u.test(line);
  });
  const at = Math.max(first, 0);
  return (lines[at] || '') + (at < lines.length - 1 ? ' …' : '');
}

// The time a command ran, as short as it can be said: 0.3 s, 12 s, 2 min 5 s.
function commandSpan(ms) {
  const seconds = ms / 1000;
  if (seconds < 9.95) { return Math.max(0.1, seconds).toFixed(1) + ' s'; }
  const whole = Math.round(seconds);
  return whole < 60 ? whole + ' s' : Math.floor(whole / 60) + ' min ' + (whole % 60) + ' s';
}

// The words of a row, with the name of the file it is about in a part of its own, so a theme can
// mark the name. The text that is read stays the same.
function corporateTitleWords(title, words, file) {
  const name = String(file || '').split('\n')[0].split('/').pop().trim();
  const at = name ? words.indexOf(name) : -1;
  if (at < 0) { title.textContent = words; return; }
  const part = make('span', 'wname');
  part.textContent = name;
  title.append(words.slice(0, at), part, words.slice(at + name.length));
}

function corporateEntry(node, one, inner) {
  node.classList.toggle('did', Boolean(one.done && !one.failed));
  const header = node.firstElementChild;
  const body = node.lastElementChild;
  const arrow = header.firstElementChild;
  // The heading is the same node for as long as the row stands, so its motion is not cut short.
  const title = header.querySelector('.wbtitle') || make('span', 'wbtitle');
  const before = title.textContent;
  title.replaceChildren();
  header.replaceChildren(arrow);
  body.replaceChildren();
  function detail(tag, style, text) {
    if (!text) { return; }
    const part = make(tag, style);
    part.textContent = text;
    body.append(part);
  }
  if (one.tool && one.tool !== 'work_log' && one.tool !== 'finish_answer') {
    header.append(mark(one.reading ? READ_MARK : toolShape(one.tool).mark, 'wtoolmark'));
  }
  corporateTitleWords(title, corporateToolTitle(one), one.seen ? autumnViewed.title(one.seen).name : one.file);
  header.append(title);
  // The rows inside a row are made again with it, so a heading among them is never new.
  textAppears(title, title.textContent, headingsMove && !inner, before);
  if ((one.tool === 'create_file' || one.tool === 'edit_file') && (one.adds || one.cuts)) {
    for (const [style, count] of [['wplus', '+' + (one.adds || 0)], ['wminus', '-' + (one.cuts || 0)]]) {
      const number = make('span', style);
      number.textContent = count;
      header.append(number);
    }
  }
  if (one.failed) {
    const failure = make('span', 'wbad');
    failure.textContent = 'it failed';
    header.append(failure);
  }
  if (one.took_ms && one.done) {
    const ran = make('span', 'wtook');
    ran.textContent = commandSpan(one.took_ms);
    header.append(ran);
  }
  if (one.seen) {
    autumnViewed.thumbs(header, one.seen.items);
    body.append(...autumnViewed.rows(one.seen));
  } else {
    for (const line of one.lines || []) { detail('div', 'wline', line); }
    detail('pre', 'wcmd', one.command);
    detail('div', 'wfile', one.file);
    detail('pre', 'wout', one.output);
  }
  for (const [index, child] of (one.sub || []).entries()) {
    const nested = corporateDisclosure(node.dataset.foldKey + '/' + index, false);
    corporateEntry(nested, child, true);
    body.append(nested);
  }
  arrow.style.visibility = body.childElementCount ? '' : 'hidden';
  header.tabIndex = body.childElementCount ? 0 : -1;
  header.style.cursor = body.childElementCount ? 'pointer' : 'default';
}

// `tool` is the tool that a heading over several actions is mainly about.
function corporateMainMark(header, body, title, tool) {
  let icon = null;
  if (title === 'Thinking' || title === 'Thought' || title.startsWith('Thought for ')) {
    icon = mark(THINK_MARK, 'wmainmark bulb');
  } else if (tool) {
    icon = mark(toolShape(tool).mark, 'wmainmark');
  } else {
    const marks = body.querySelectorAll('.wtoolmark');
    if (marks.length) {
      icon = marks[marks.length - 1].cloneNode(true);
      icon.classList.remove('wtoolmark');
      icon.classList.add('wmainmark');
    }
  }
  const current = header.querySelector('.wmainmark');
  const label = header.querySelector('.wtitle');
  if (!icon) {
    current?.remove();
    return;
  }
  if (current && current.className.baseVal === icon.className.baseVal
      && current.querySelector('path')?.getAttribute('d') === icon.querySelector('path')?.getAttribute('d')) {
    return;
  }
  current?.remove();
  header.insertBefore(icon, label);
}

function workingMainMark(header, body, enabled, tool) {
  const status = header.querySelector('.work-turn-state');
  const current = header.querySelector('.work-turn-mark');
  let source = null;
  if (enabled) {
    const marks = body.querySelectorAll('.work > .whead > .wmainmark');
    source = marks[marks.length - 1] || body.querySelector('.wtoolmark');
  }
  if (!source) {
    current?.remove();
    return;
  }
  const icon = tool ? mark(toolShape(tool).mark) : source.cloneNode(true);
  icon.classList.remove('wmainmark', 'wtoolmark');
  icon.classList.add('work-turn-mark');
  if (current && current.className.baseVal === icon.className.baseVal
      && current.querySelector('path')?.getAttribute('d') === icon.querySelector('path')?.getAttribute('d')) {
    return;
  }
  current?.remove();
  header.insertBefore(icon, status);
}

// A thought gets no block of its own. Only one that has gone on this long, and is still going
// on, is named: by the heading of the block of actions it follows. A block of one action has no
// other heading than the name of that action, so there it is named on a line below.
const NAMED_THINKING_MS = 5000;

function thinkingLong(run, state) {
  const live = run.find(m => m.id === 'live');
  return Boolean(live && state.generating && !state.summarising && !live.reasoning_done
    && String(live.reasoning || '').trim()
    && Number(live.reasoning_phase_ms) > NAMED_THINKING_MS
    // A call being written is the latest action, and names itself.
    && !(live.tools || []).length && !(state.tool_previews || []).length);
}

// Separate activity at each stretch of visible prose. Local ordinals keep the same nodes
// when a streamed message is saved or a tool draft receives a permanent message id.
function corporateAnswer(run, state) {
  const parts = [];
  const seen = new Set();
  const executions = run.some(m => m.role === 'Tool' && m.activity);
  let card = null;
  function activity() {
    if (!card) {
      card = { key: parts.length, tools: [], busy: false };
      parts.push(card);
    }
    return card;
  }
  function legacyHeading(one) {
    return { ...one, sub: (one.sub || []).filter(child => child.tool === 'work_log').map(legacyHeading) };
  }
  function legacy(work) {
    for (const one of work || []) {
      if (one.group) { legacy(one.sub); continue; }
      if (String(one.id || '').startsWith('stream:') || one.tool === 'finish_answer') { continue; }
      if (executions && one.tool !== 'work_log') { continue; }
      if (one.id && seen.has(one.id)) { continue; }
      if (one.id) { seen.add(one.id); }
      // Older chats can include the same executed calls inside work_log headings.
      activity().tools.push(executions ? legacyHeading(one) : one);
    }
  }
  function prose(text, m) {
    if (!text.trim()) { return null; }
    const one = { key: parts.length, text, message: m };
    parts.push(one);
    card = null;
    return one;
  }
  for (const m of run) {
    if (m.role === 'Tool') {
      // Computer use: an objective heads the actions that follow it.
      if (m.tool_name === 'pc_objective' && m.activity && !m.failed && !seen.has(m.id)) {
        seen.add(m.id);
        if (card?.tools.length || card?.objective) { card = null; }
        activity().objective = m.activity.head.replace(/^Objective: /, '');
        continue;
      }
      if (m.activity && !seen.has(m.id)) {
        seen.add(m.id);
        const one = activity();
        // Images that were viewed one call after another stand together, as those of one call do.
        const images = autumnViewed.of(m);
        const last = one.tools[one.tools.length - 1];
        const both = images && autumnViewed.joined(last?.seen, images);
        if (both) { one.tools[one.tools.length - 1] = { ...last, seen: both }; }
        else if (images) { one.tools.push({ ...m.activity, seen: images }); }
        else { one.tools.push(m.took_ms ? { ...m.activity, took_ms: m.took_ms } : m.activity); }
        if (m.tool?.startsWith('Running ') || m.activity.head?.startsWith('Running ')) { one.busy = true; }
        if (m.answer_head) { one.summary = m.answer_head; one.summaryTool = m.answer_tool; }
      }
      continue;
    }
    legacy(m.work);
    if (card && m.answer_head) { card.summary = m.answer_head; card.summaryTool = m.answer_tool; }
    if (card && m.work_head && !executions && card.tools.length) { card.legacyTitle = m.work_head; }

    // The places the model thought between its words still split them, as they did.
    const body = m.body || '';
    const offsets = m.reasoning?.trim() ? (m.thought_offsets?.length ? m.thought_offsets : [0]) : [];
    let start = 0, lastText = null;
    for (const end of offsets) {
      if (end < start || end > body.length) { continue; }
      lastText = prose(body.slice(start, end), m) || lastText;
      start = end;
    }
    lastText = prose(body.slice(start), m) || lastText;
    if (lastText) { lastText.actions = true; }

    if (m.id === 'live' && state.generating && !state.summarising && state.tool_previews?.length) {
      const one = activity();
      one.drafts = state.tool_previews;
      one.busy = true;
    }
  }
  if (thinkingLong(run, state)) {
    const last = parts[parts.length - 1];
    const only = last?.tools?.length === 1 && !last.objective && !last.tools[0].sub?.length;
    if (last && last.text === undefined && !only) { last.thinking = true; }
    // One action, nothing done since the last words, or nothing yet: a heading with nothing under
    // it, which goes when the next action joins the block or begins one.
    else { parts.push({ key: parts.length, tools: [], busy: true, thinking: true }); }
  }
  // The newest activity stays live while another action can still join it, which is until the
  // model writes to the user below it or the answer ends. Then its heading sums it up.
  const newest = parts[parts.length - 1];
  if (newest && newest.text === undefined && (state.generating || state.running || state.summarising)) {
    newest.active = true;
  }
  return parts;
}

// A card of one action is that action: its heading says all that the heading of the row would, so the row stands
// under it without one, and what the action did is what the card opens on. When another action joins it, each has its
// row again, and what was being read stays open. A row that holds rows of its own, as in older chats, is a heading over
// several actions and keeps its place. Returns the one row, or null.
function corporateSolo(card, body) {
  const only = body.childElementCount === 1 && !body.querySelector('.wbbody .wblock') ? body.firstElementChild : null;
  const before = card._solo;
  if (before && before !== only && before.parentNode === body) {
    if (!card.classList.contains('shut')) { corporateOpen.add(before.dataset.foldKey); }
    before._fold();
  }
  card._solo = only;
  card.classList.toggle('solo', Boolean(only));
  only?.classList.remove('shut');
  return only;
}

// What stands behind the title of the one row, for the heading of its card: the lines put in and taken out, that it
// failed, and how long it ran. The name of a file in the title is marked there as it is in the row.
// Behind a summary of several actions stand the lines all of them put in and took out: `lines`.
const ROW_ENDS = '.wplus, .wminus, .wbad, .wtook';
function lineCounts(adds, cuts) {
  if (!adds && !cuts) { return []; }
  return [['wplus', '+' + adds], ['wminus', '-' + cuts]].map(([style, count]) => {
    const number = make('span', style);
    number.textContent = count;
    return number;
  });
}

function corporateSoloHead(header, label, row, lines) {
  const from = row?.firstElementChild;
  const ends = from ? Array.from(from.querySelectorAll(ROW_ENDS)) : lines || [];
  const shown = Array.from(header.querySelectorAll(ROW_ENDS));
  const told = nodes => nodes.map(node => node.outerHTML).join('');
  if (told(ends) !== told(shown)) {
    shown.forEach(node => node.remove());
    header.append(...ends.map(node => node.cloneNode(true)));
  }
  const title = from?.querySelector('.wbtitle');
  if (title?.querySelector('.wname')) {
    if (!label.querySelector('.wname')) { label.replaceChildren(...title.cloneNode(true).childNodes); }
  } else if (label.childElementCount) { label.textContent = label.textContent; }
}

function updateCorporateCard(card, part) {
  const header = card.firstElementChild;
  header.classList.toggle('busy', Boolean(part.active));
  const body = card.lastElementChild;
  const old = new Map(Array.from(body.children, node => [node.dataset.foldKey, node]));
  function insert(work, slot, index) {
    const id = card.dataset.foldKey + '/tool/' + slot;
    const node = old.get(id) || corporateDisclosure(id, false);
    old.delete(id);
    const stamp = JSON.stringify(work);
    if (node._activity !== stamp) {
      corporateEntry(node, work);
      node._activity = stamp;
    }
    if (body.children[index] !== node) { body.insertBefore(node, body.children[index] || null); }
  }
  part.tools.forEach((work, index) => insert(work, index, index));
  // A hidden cat preview still occupies a slot in a batch of tool calls.
  (part.drafts || []).forEach((work, index) =>
    insert(work, part.tools.length + (work.slot ?? index), part.tools.length + index));
  for (const stale of old.values()) { stale.remove(); }
  // An objective is another thing than the one action under it.
  const solo = part.objective ? null : corporateSolo(card, body);
  // Use the last rendered row, so an active card with visible actions always names one.
  const latest = body.lastElementChild?.firstElementChild.querySelector('.wbtitle')?.textContent;
  const summary = [part.summary, part.legacyTitle].find(head => head && head !== 'Done' && head !== 'Thinking');
  // One action is named by its own title. Several are summed up once no other can join them.
  const sums = Boolean(summary && !solo && !part.active && !part.thinking && !part.objective);
  const does = part.thinking ? 'Thinking' : latest;
  const title = part.objective ? part.objective + (part.active && does ? ' · ' + does : '')
    : part.thinking ? 'Thinking' : sums ? summary : latest || 'Working';
  const label = header.querySelector('.wtitle');
  textAppears(label, title);
  const total = side => part.tools.reduce((sum, one) =>
    sum + (one.tool === 'create_file' || one.tool === 'edit_file' ? Number(one[side]) || 0 : 0), 0);
  corporateSoloHead(header, label, part.thinking ? null : solo,
    sums ? lineCounts(total('adds'), total('cuts')) : null);
  autumnViewed.thumbs(header, part.tools.flatMap(one => one.seen ? one.seen.items : []));
  corporateMainMark(header, body, title, sums && part.summaryTool);

  const hasDetails = (solo ? solo.lastElementChild : body).childElementCount > 0;
  body.hidden = !hasDetails;
  // A heading of thinking alone has nothing to fold, so its arrow takes no room: the bulb then
  // stands where the arrow of the cards around it stands. One action keeps the room of it, for
  // what it brings back is still to come.
  const arrow = header.querySelector('.wfold');
  arrow.style.display = hasDetails || solo ? '' : 'none';
  arrow.style.visibility = hasDetails ? '' : 'hidden';
  header.tabIndex = hasDetails ? 0 : -1;
  header.style.cursor = hasDetails ? '' : 'default';
  if (hasDetails) {
    header.setAttribute('role', 'button');
    header.setAttribute('aria-expanded', String(!card.classList.contains('shut')));
  } else {
    header.removeAttribute('role');
    header.removeAttribute('aria-expanded');
  }
}

function updateCorporateProse(node, part) {
  const text = node.firstElementChild;
  const m = part.message;
  text.dataset.mid = m.id;
  if (node._text !== part.text) {
    text.replaceChildren(...blocks(part.text).map(blockNode));
    node._text = part.text;
  }
  const stamp = part.actions && m.id !== 'live' &&
    JSON.stringify([m.id, m.body, m.when, m.can_continue]);
  if (node._actions !== stamp) {
    node.querySelector('.stamp')?.remove();
    const actions = stamp && actLine(m);
    if (actions) { node.append(actions); }
    node._actions = stamp;
  }
}

function updateCorporateAnswer(turn, run, state) {
  const old = new Map(Array.from(turn.children)
    .filter(node => node.dataset.part !== undefined)
    .map(node => [node.dataset.part, node]));
  corporateAnswer(run, state).forEach(function (part, index) {
    const text = part.text !== undefined;
    const key = (text ? 'words/' : 'activity/') + part.key;
    let node = old.get(key);
    old.delete(key);
    if (text) {
      if (!node) {
        node = make('div', 'corporate-message');
        node.append(make('div', 'plain answer-words'));
      }
      updateCorporateProse(node, part);
    } else {
      if (!node) {
        node = corporateDisclosure(turn.dataset.row + '/' + key, true);
        node.firstElementChild.append(make('span', 'wtitle'));
      }
      updateCorporateCard(node, part);
    }
    node.dataset.part = key;
    if (turn.children[index] !== node) { turn.insertBefore(node, turn.children[index] || null); }
  });
  for (const stale of old.values()) { stale.remove(); }
}

// Live turns use the time seen by this page. Older saved turns have no total duration field, so
// their available thinking intervals provide the best duration the chat record can report.
// Milliseconds the work of these messages took, from the moments the program stamped on them: a
// page opened again has no clock of its own to go by. The last piece of work adds its thinking.
function stampedSpan(messages, active) {
  const stamps = (messages || []).map(message => Number(message.when_secs) || 0).filter(Boolean);
  if (!stamps.length) { return null; }
  const first = Math.min(...stamps);
  if (active) { return Math.max(0, Date.now() - first * 1000); }
  const last = messages[messages.length - 1] || {};
  return Math.max(0, (Math.max(...stamps) - first) * 1000 + (Number(last.reasoning_ms) || 0));
}

function workingDuration(key, active, messages) {
  const now = performance.now();
  if (active) {
    if (!workStarted.has(key)) {
      // Seen first by a page that was opened or refreshed mid-work: the work began earlier.
      const earlier = stampedSpan(messages, true);
      if (earlier !== null && !workElapsed.has(key)) { workElapsed.set(key, earlier); }
      workStarted.set(key, now);
    }
    return (workElapsed.get(key) || 0) + now - workStarted.get(key);
  }
  if (workStarted.has(key)) {
    workElapsed.set(key, (workElapsed.get(key) || 0) + now - workStarted.get(key));
    workStarted.delete(key);
  }
  if (workElapsed.has(key)) { return workElapsed.get(key); }
  const stamped = stampedSpan(messages, false);
  if (stamped !== null) { return stamped; }
  return (messages || []).reduce((total, message) =>
    total + (Number(message.reasoning_ms) || 0), 0);
}

function workingLabel(key, active, messages) {
  return (active ? 'Working for ' : 'Worked for ')
    + spanWords(workingDuration(key, active, messages));
}

// The time in the heading goes on every second; only its words are news.
function workingState(status, label) {
  const words = text => text.replace(/ for .*$/, '');
  const before = status.textContent;
  textAppears(status, label, headingsMove, words(before) === words(label) ? label : before);
}

function updateWorkingClock() {
  let active = false;
  for (const node of document.querySelectorAll('.work-turn[data-active="true"]:not(.thought-only)')) {
    const key = node.dataset.workKey;
    if (!workStarted.has(key)) { continue; }
    active = true;
    const status = node.querySelector('.work-turn-state');
    const label = workingLabel(key, true, []);
    if (status.textContent !== label) {
      status.textContent = label;
      const head = node.querySelector('.work-turn-head');
      head.setAttribute('aria-label', label + (node.classList.contains('shut')
        ? ', expand work' : ', collapse work'));
    }
  }
  if (!active && workClock) {
    clearInterval(workClock);
    workClock = 0;
  }
}

function startWorkingClock() {
  if (!workClock) { workClock = setInterval(updateWorkingClock, 1000); }
}

function workingDisclosure(key) {
  const node = make('div', 'turn work-turn');
  node.dataset.viewKey = 'work:' + key;
  node.dataset.workKey = key;
  const header = make('button', 'work-turn-head');
  header.type = 'button';
  const fold = make('span', 'work-turn-fold');
  fold.textContent = '▾';
  const dots = make('span', 'dots work-turn-dots');
  dots.append(make('i'), make('i'), make('i'));
  header.append(fold, dots);
  const status = make('span', 'work-turn-state');
  // While the work goes on: the heading of its newest block, so a shut block still says what is
  // being done.
  header.append(status, make('span', 'work-turn-latest'));
  const body = make('div', 'work-turn-body');
  node.dataset.active = 'false';
  node.append(header, body);
  function apply() {
    const shut = workFolded.has(key) ? Boolean(workFolded.get(key)) : true;
    node.classList.toggle('shut', shut);
    header.setAttribute('aria-expanded', String(!shut));
    header.setAttribute('aria-label', status.textContent
      + (shut ? ', expand work' : ', collapse work'));
  }
  header.addEventListener('click', function () {
    if (node.classList.contains('thought-only')) { return; }
    const shutNow = !node.classList.contains('shut');
    workFolded.set(key, shutNow);
    apply();
    // Where the user shut the block, and what arrived in it while it was shut, once it is opened.
    if (shutNow) { newMarks.folded(key, node); } else { newMarks.opened(key, node); }
  });
  apply();
  return node;
}

// The entries of one stretch of the chat that no message of the user cuts. A handoff summary cuts it too: the heading of
// the summary stands on its own, outside any block, and what the model does after it - the work it goes on with, or
// the answer to the next thing - is a block of its own, and does not flow back into the block before the summary.
//
// A reply to the user in the middle of the work cuts it as well: the block above it is done, the reply stands under that
// block as an answer does, and the work goes on in a block below. What the answer leaves - files, steps, next paths -
// is put at its end, and not under such a reply.
function workingStretch(items, from, to, key, state, inFlight) {
  const plan = [];
  let start = from, since = from, replies = 0;
  const close = (end, tag, more) => {
    if (end <= start) { return; }
    const last = inFlight && end === items.length;
    plan.push(...workingEntry(items.slice(start, end), tag, start, end, last, state,
      more ? [] : items.slice(since, end)));
  };
  const tagOf = () => {
    const first = since === from ? key : 'after:' + (items[since] || items[to - 1]).id;
    return replies ? first + '/reply' + replies : first;
  };
  const goesOn = next => {
    while (next < to && items[next].role === 'Note') { next++; }
    return next < to && items[next].role !== 'Summary';
  };
  for (let at = from; at < to; at++) {
    if (items[at].reply && goesOn(at + 1)) {
      close(at + 1, tagOf(), true);
      start = at + 1;
      replies++;
      continue;
    }
    if (items[at].role !== 'Summary') { continue; }
    close(at, tagOf());
    plan.push({ kind: 'message', message: items[at], index: at });
    start = since = at + 1;
    replies = 0;
  }
  close(to, tagOf());
  return plan;
}

function workingPlan(items, state) {
  const plan = [];
  let at = 0;
  const inFlight = Boolean(state.generating || state.running || state.summarising);
  while (at < items.length) {
    const message = items[at];
    if (message.role !== 'You') {
      if (message.role !== 'Assistant' && message.role !== 'Tool'
          && message.role !== 'Summary' && message.role !== 'Note') {
        plan.push({ kind: 'message', message, index: at++ });
        continue;
      }
      const from = at;
      while (at < items.length && items[at].role !== 'You') { at++; }
      plan.push(...workingStretch(items, from, at, 'orphan:' + message.id, state, inFlight));
      continue;
    }
    plan.push({ kind: 'message', message, index: at++ });
    const from = at;
    while (at < items.length && items[at].role !== 'You') { at++; }
    plan.push(...workingStretch(items, from, at, 'turn:' + message.id, state, inFlight));
  }
  return plan;
}

function hasRecordedActivity(work) {
  return (work || []).some(one => one.group
    ? hasRecordedActivity(one.sub) : one.tool !== 'finish_answer');
}

// True once something has been called: a thought, however long, is not that.
function hasToolActivity(messages, state) {
  if (state.running || state.summarising || (state.tool_previews || []).length) { return true; }
  return messages.some(message => {
    const head = String(message.work_head || '').trim();
    return (message.role === 'Tool' && !message.quiet) || message.role === 'Summary'
      || (message.tools || []).length > 0
      || hasRecordedActivity(message.work)
      || (head && head !== 'Done' && head !== 'Thinking' && !head.startsWith('Thought for '));
  });
}

function hasWorkActivity(messages, state) {
  return hasToolActivity(messages, state)
    || messages.some(message => String(message.reasoning || '').trim()
      || String(message.work_head || '').startsWith('Thought for '));
}

function directEntry(messages, from) {
  const direct = [];
  for (let index = 0; index < messages.length; index++) {
    const message = messages[index];
    // A call of the progress list is seen in the list, which stands at the end of the chat.
    if (message.quiet) { continue; }
    if (message.id !== 'live' || String(message.body || '').length > 0
        || String(message.reasoning || '').trim()) {
      direct.push({ kind: 'message', message, index: from + index });
    }
  }
  return direct;
}

// The blocks an answer ends with, from all the messages of it. A part of an answer that goes on has none.
function endOf(whole) {
  return whole.length ? endPlan(whole, [{ from: 0, to: whole.length }], false)[0] : null;
}

// Words with no work above them, after a reply in the middle: what the work before the reply left goes under them.
function directEnd(messages, key, from, active, whole) {
  const direct = directEntry(messages, from);
  const ending = active || whole.length <= messages.length ? null : endOf(whole);
  return ending ? [...direct, { kind: 'end', key, ending }] : direct;
}

// The corporate display of a turn that has thought and called nothing: the block says only that
// the model is thinking, or how long it thought, and its words stand under it. A call turns the
// same block into the block of work.
function thoughtEntry(messages, key, from, to, active, whole) {
  const ending = active ? null : endOf(whole);
  const live = messages.find(message => message.id === 'live');
  const thinking = Boolean(active && live && !live.reasoning_done
    && String(live.reasoning || '').trim());
  const ms = messages.reduce((total, message) => total + (Number(message.reasoning_ms) || 0), 0);
  const entries = [{ kind: 'thought', key, active, thinking, ms, from, to: from }];
  let last = null;
  messages.forEach((message, index) => {
    if (message.quiet) { return; }
    if (message.role !== 'Assistant') {
      entries.push({ kind: 'message', message, index: from + index });
      return;
    }
    // The places the model thought between its words still split them.
    const body = String(message.body || '');
    const pieces = [];
    let start = 0;
    for (const end of [...(message.thought_offsets || []), body.length]) {
      if (end < start || end > body.length) { continue; }
      if (body.slice(start, end).trim()) { pieces.push(body.slice(start, end)); }
      start = end;
    }
    // A saved answer keeps its line of actions even when it never got as far as words.
    if (message.id === 'live' && !pieces.length) { return; }
    last = { kind: 'final', key: 'final:' + message.id, message, source: message,
      pieces: pieces.length ? pieces : [''], index: from + index, ending: null };
    entries.push(last);
  });
  if (last) { last.ending = ending; }
  return entries;
}

// A note from the program that opens or closes a turn is read whether the work is open or shut,
// so it stands outside the block. So does a summary that follows an answer with no calls, as one
// asked for with /summarise does: writing it is no work of that answer.
function workingEntry(messages, key, from, to, active, state, whole) {
  let head = 0, tail = messages.length, apart = false;
  while (head < tail && messages[head].role === 'Note') { head++; }
  while (tail > head) {
    const last = messages[tail - 1];
    if (last.role === 'Summary' && !hasToolActivity(messages.slice(head, tail - 1)
        .filter(message => message.role !== 'Summary'), {})) { apart = true; }
    else if (last.role !== 'Note') { break; }
    tail--;
  }
  if (apart) { active = false; }
  const note = (message, n) => ({ kind: 'message', message, index: from + n });
  return [
    ...messages.slice(0, head).map(note),
    ...(tail > head ? turnEntry(messages.slice(head, tail), key, from + head, from + tail,
      active, state, whole) : []),
    ...messages.slice(tail).map((message, n) => note(message, tail + n))
  ];
}

// The tools whose result is a block under the answer, and not a step of the work.
const ANSWER_END_TOOLS = new Set(['offer_files', 'offer_suggestions', 'show_steps', 'display_files']);

function turnEntry(messages, key, from, to, active, state, whole) {
  if (chatting.corporate) {
    // What is running now belongs to the turn being answered and to no earlier one.
    const now = active ? state : {};
    if (!hasToolActivity(messages, now)) {
      return messages.some(message => (message.role === 'Assistant' || message.quiet)
          && String(message.reasoning || '').trim())
        ? thoughtEntry(messages, key, from, to, active, whole)
        : directEnd(messages, key, from, active, whole);
    }
  } else if (!hasWorkActivity(messages, state)) {
    return directEnd(messages, key, from, active, whole);
  }
  const ending = active ? null : endOf(whole);
  let finalAt = -1;
  // The calls that put a block under the answer - the files offered, the steps, the next paths, the files shown - are
  // made after the words of the answer, as the last thing the model does. They are no work that comes after the answer,
  // so the answer is looked for behind them.
  const closing = [];
  if (!active) {
    for (let n = messages.length - 1; n >= 0; n--) {
      const one = messages[n];
      if (one.role !== 'Assistant' && one.role !== 'Tool') { continue; }
      if (one.role === 'Tool' && (one.quiet || ANSWER_END_TOOLS.has(one.tool_name))) { closing.unshift(one); continue; }
      if (one.role === 'Assistant' && one.id !== 'live' && !one.stopped
          && String(one.body || '').trim()) { finalAt = n; }
      break;
    }
  }
  let final = null;
  let split = null;
  if (finalAt >= 0) {
    const original = messages[finalAt];
    const body = String(original.body || '');
    const offsets = Array.isArray(original.thought_offsets) ? original.thought_offsets : [];
    const rawStart = offsets.length ? Number(offsets[offsets.length - 1]) || 0 : 0;
    const finalStart = Math.max(0, Math.min(body.length, rawStart));
    if (!body.slice(finalStart).trim()) { finalAt = -1; }
    else { split = { body, offsets, finalStart }; }
  }
  // The calls behind the answer stay in the block with the rest of the work, and the answer stands outside it.
  const work = messages.slice(0, finalAt >= 0 ? finalAt + 1 : messages.length)
    .concat(finalAt >= 0 ? closing : []);
  if (finalAt >= 0) {
    const original = messages[finalAt];
    work[finalAt] = Object.assign({}, original, {
      id: 'work:' + original.id,
      body: split.body.slice(0, split.finalStart),
      thought_offsets: split.offsets.filter(offset => Number(offset) <= split.finalStart),
      can_continue: false,
      downloads: [],
      displayed: [],
      suggestions: [],
      steps: null
    });
    final = Object.assign({}, original, {
      body: split.body.slice(split.finalStart),
      reasoning: '',
      reasoning_ms: 0,
      thought_offsets: [],
      work: [],
      work_head: ''
    });
  }
  // What Python drew is a result of the answer, so it is seen with the work shut as well.
  const figures = drawnFigures(messages);
  return [
    { kind: 'working', key, active, messages: work, from,
      to: finalAt >= 0 ? from + finalAt : to,
      ending: finalAt >= 0 ? null : ending },
    ...(figures.length ? [{ kind: 'figures', key: 'figures:' + key, figures }] : []),
    ...(final ? [{ kind: 'final', key: 'final:' + final.id, message: final,
      source: messages[finalAt], index: from + finalAt, ending,
      sources: answerSources(messages) }] : []),
    ...(finalAt >= 0 ? messages.slice(finalAt + 1).filter(message => !closing.includes(message))
      .map((message, index) => ({
        kind: 'message', message, index: from + finalAt + index + 1
      })) : [])
  ];
}

// The figures of the newest calls of Python. An answer that drew many keeps the older ones in its work.
function drawnFigures(messages) {
  const found = [];
  for (const one of messages) {
    if (one.role === 'Tool' && one.tool_name === 'python') { found.push(...(one.attachments || []).filter(held => held.image)); }
  }
  return found.slice(-6);
}

function figuresNode(parent, item) {
  let node = Array.from(parent.children).find(child => child.dataset.viewKey === item.key);
  if (!node) {
    node = make('div', 'turn figures');
    node.dataset.viewKey = item.key;
  }
  const stamp = item.figures.map(one => one.id).join(' ');
  if (node._figures !== stamp) {
    node.replaceChildren(viewedPics({ attachments: item.figures }));
    node._figures = stamp;
  }
  return node;
}

function moveChildren(parent, wanted, keepPlan) {
  const retained = new Set(wanted);
  for (const child of Array.from(parent.children)) {
    if (keepPlan && ['planask', 'reading', 'reading-gone', 'newmark', 'progresslist'].includes(child.id)) { continue; }
    if (!retained.has(child)) { child.remove(); }
  }
  for (let n = 0; n < wanted.length; n++) {
    const node = wanted[n];
    const others = Array.from(parent.children)
      .filter(child => !(keepPlan && ['planask', 'newmark', 'progresslist'].includes(child.id)));
    const anchor = others[n] || (keepPlan && (parent.querySelector(':scope > #planask')
      || parent.querySelector(':scope > #progresslist'))) || null;
    if (anchor !== node) { parent.insertBefore(node, anchor || null); }
  }
}

function workingSingleNode(parent, key, message, index) {
  let node = Array.from(parent.children).find(child => child.dataset.viewKey === key);
  if (!node) {
    node = make('div', 'turn');
    node.dataset.viewKey = key;
    // The lines beside the chat find the row of a message by this.
    node.dataset.mid = message.id;
    if (message.id === 'live') { fillLive(node, message); }
    else { fill(node, message); }
    if (message.role === 'You') { window.autumnSend.row(node, message); }
    node._workingStamp = JSON.stringify([roleStamp(message), message.role === 'Summary'
      && handoffOf(message.id)]);
  } else {
    if (message.id === 'live') {
      feedInk(message);
      node.dataset.from = String(index);
      node.dataset.to = String(index + 1);
      return node;
    }
    const stamp = JSON.stringify([roleStamp(message), message.role === 'Summary'
      && handoffOf(message.id)]);
    if (node._workingStamp !== stamp) {
      fill(node, message);
      node._workingStamp = stamp;
    }
  }
  node.dataset.from = String(index);
  node.dataset.to = String(index + 1);
  return node;
}

// A tool record keeps the thought that led to it, while the live answer can still carry the
// same text. Show that thought once, but keep any new reasoning the model writes after the run.
function plainMessagesWithoutRepeatedToolThoughts(messages) {
  let lastThought = '';
  let toolSinceThought = false;
  return messages.map(message => {
    const reasoning = String(message.reasoning || '');
    const thought = reasoning.replace(/\s+/g, ' ').trim();
    const repeated = thought && thought === lastThought
      && (message.role === 'Tool' || toolSinceThought);
    let shown = message;
    if (repeated) {
      shown = Object.assign({}, message, { reasoning: '' });
    } else if (thought) {
      lastThought = thought;
      toolSinceThought = false;
    }
    if (message.role === 'Tool') { toolSinceThought = true; }
    return shown;
  });
}

// The children of the body of a working block that are the block's own, which leaves out a "New"
// heading put in among them.
function bodyKids(body) {
  return Array.from(body.children).filter(child => !child.classList.contains('newmark-in'));
}

function plainWorkRows(body, messages) {
  messages = plainMessagesWithoutRepeatedToolThoughts(messages);
  const spans = thoughtSpans(messages);
  const rows = threadRows(messages, spans);
  const old = new Map(bodyKids(body).map(node => [node.dataset.workRow, node]));
  const oldRows = bodyKids(body);
  const keep = [];
  for (let n = 0; n < rows.length; n++) {
    const row = rows[n];
    const key = rowStamp(messages, row);
    let node = old.get(key);
    old.delete(key);
    if (!node) {
      node = oldRows.find(candidate => old.has(candidate.dataset.workRow)
        && workingRowsMatch(candidate.dataset.workRow, key));
      if (node) { old.delete(node.dataset.workRow); }
    }
    if (!node) {
      node = make('div', 'turn');
      drawRow(node, messages, row);
    } else {
      syncTurn(node, messages, row);
    }
    node.dataset.workRow = key;
    // The messages of the block this row shows, for a heading to be put in front of the right one.
    node.dataset.msgFrom = String(row.from);
    node.dataset.msgTo = String(row.to);
    keep.push(node);
  }
  for (const stale of old.values()) { stale.remove(); }
  for (let n = 0; n < keep.length; n++) {
    const kids = bodyKids(body);
    if (kids[n] !== keep[n]) { body.insertBefore(keep[n], kids[n] || null); }
  }
  const tail = messages[messages.length - 1];
  if (tail && tail.id === 'live') { feedInk(tail); }
}

function workingRowsMatch(before, after) {
  if (sameTalk(before, after)) { return true; }
  const oldIds = before.split('+');
  const newIds = after.split('+');
  return oldIds.includes('live') && newIds.some(id => id.startsWith('work:'));
}

// `turn` is the key of the turn in its chat. The runs are numbered anew in each turn, so what is kept of a block, which
// is whether it is open, is kept under both.
function corporateWorkRows(body, messages, state, turn) {
  const old = new Map(bodyKids(body).map(node => [node.dataset.workPart, node]));
  const keep = [];
  let answerIndex = 0;
  for (let at = 0; at < messages.length;) {
    const message = messages[at];
    if (message.role === 'Assistant' || message.role === 'Tool') {
      const from = at++;
      while (at < messages.length
          && (messages[at].role === 'Assistant' || messages[at].role === 'Tool')) { at++; }
      const run = messages.slice(from, at);
      const key = 'answer:' + answerIndex++;
      let node = old.get(key);
      old.delete(key);
      if (!node) { node = make('div', 'corp-work-run'); }
      node.dataset.workPart = key;
      node.dataset.row = turn + '/' + key;
      node.dataset.msgFrom = String(from);
      node.dataset.msgTo = String(at);
      updateCorporateAnswer(node, run, state);
      keep.push(node);
      continue;
    }
    const key = 'message:' + message.id;
    let node = old.get(key);
    old.delete(key);
    if (!node) { node = make('div', 'turn'); }
    node.dataset.mid = message.id;
    const stamp = JSON.stringify([roleStamp(message), message.role === 'Summary'
      && handoffOf(message.id)]);
    if (node._workingStamp !== stamp) {
      fill(node, message);
      node._workingStamp = stamp;
    }
    node.dataset.workPart = key;
    node.dataset.msgFrom = String(at);
    node.dataset.msgTo = String(at + 1);
    keep.push(node);
    at++;
  }
  for (const stale of old.values()) { stale.remove(); }
  for (let n = 0; n < keep.length; n++) {
    const kids = bodyKids(body);
    if (kids[n] !== keep[n]) { body.insertBefore(keep[n], kids[n] || null); }
  }
}

// Beside the time: the newest heading while the work goes on, and then what all of it did.
function workingLatest(header, body, shown, summary) {
  const titles = shown ? body.querySelectorAll('.work > .whead > .wtitle') : [];
  const latest = header.querySelector('.work-turn-latest');
  const words = titles.length ? titles[titles.length - 1].textContent : summary || '';
  if (latest.textContent !== words) {
    textAppears(latest, words);
    latest.title = words;
  }
}

function workingNode(box, item, state) {
  const key = item.key + ':' + (cur && cur.chat && cur.chat.id || '');
  const label = workingLabel(key, item.active, item.messages);
  if (item.active) { startWorkingClock(); }
  let node = Array.from(box.children).find(child => child.dataset.viewKey === 'work:' + key);
  if (!node) { node = workingDisclosure(key); }
  const status = node.querySelector('.work-turn-state');
  node.dataset.active = String(Boolean(item.active));
  if (node.classList.contains('thought-only')) {
    // The thought has led to a call: the heading becomes a block that can be opened.
    node.classList.remove('thought-only');
    node.firstElementChild.removeAttribute('tabindex');
    node.firstElementChild.setAttribute('aria-expanded',
      String(!node.classList.contains('shut')));
  }
  node.classList.toggle('corp-work-turn', Boolean(chatting.corporate));
  workingState(status, label);
  node.firstElementChild.setAttribute('aria-label', status.textContent +
    (node.classList.contains('shut') ? ', expand work' : ', collapse work'));
  node.dataset.from = String(item.from);
  node.dataset.to = String(item.to);
  node.dataset.settled = String(item.messages.filter(message => message.id !== 'live').length);
  const body = node.lastElementChild;
  if (chatting.corporate) { corporateWorkRows(body, item.messages, state, key); }
  else { plainWorkRows(body, item.messages); }
  const whole = chatting.corporate && !item.active
    ? item.messages.findLast(message => message.turn_head) : null;
  workingMainMark(node.firstElementChild, body, Boolean(chatting.corporate), whole?.turn_tool);
  workingLatest(node.firstElementChild, body, Boolean(chatting.corporate && item.active), whole?.turn_head);
  return node;
}

function thoughtNode(box, item) {
  const key = item.key + ':' + (cur && cur.chat && cur.chat.id || '');
  let node = Array.from(box.children).find(child => child.dataset.viewKey === 'work:' + key);
  if (!node) { node = workingDisclosure(key); }
  // Should a call follow, the time of the work counts the thought that led to it.
  if (item.active) {
    if (!workStarted.has(key)) {
      workElapsed.set(key, item.ms);
      workStarted.set(key, performance.now());
    }
  } else if (workStarted.delete(key)) {
    workElapsed.set(key, item.ms);
  }
  const label = (item.thinking ? 'Thinking' : 'Thought')
    + (item.ms ? ' for ' + spanWords(Math.max(1000, item.ms)) : '');
  node.classList.add('corp-work-turn', 'thought-only');
  node.dataset.active = String(item.thinking);
  node.dataset.from = String(item.from);
  node.dataset.to = String(item.to);
  const header = node.firstElementChild;
  header.tabIndex = -1;
  header.removeAttribute('aria-expanded');
  header.setAttribute('aria-label', label);
  workingState(header.querySelector('.work-turn-state'), label);
  node.lastElementChild.replaceChildren();
  workingLatest(header, node.lastElementChild, false);
  const current = header.querySelector('.work-turn-mark');
  if (item.thinking) { current?.remove(); }
  else if (!current?.classList.contains('bulb')) {
    current?.remove();
    header.insertBefore(mark(THINK_MARK, 'work-turn-mark bulb'),
      header.querySelector('.work-turn-state'));
  }
  return node;
}

// ------------------------------------------------------------ the sites an answer read
//
// The sites a search call brought to the model - the places of a search and the pages it read - are
// pills under the words of the final message, in the order the calls met them, a site once. The
// message of the call carries them (`sources`); the page draws them only once the answer is over.

const SOURCES_SHOWN = 8;

function answerSources(messages) {
  const found = [];
  const seen = new Set();
  for (const message of messages) {
    for (const one of message.sources || []) {
      if (!one || !one.url || seen.has(one.url)) { continue; }
      seen.add(one.url);
      found.push(one);
    }
  }
  return found;
}

function sourceHost(url) {
  try { return new URL(url).hostname.replace(/^www\./, ''); } catch (why) { return String(url); }
}

function sourcePill(one) {
  const host = sourceHost(one.url);
  const pill = make('a', 'source');
  pill.href = one.url;
  pill.target = '_blank';
  pill.rel = 'noopener noreferrer';
  // The full address, and what the engine said under the title, are in the tip.
  pill.title = [one.title || host, one.url, one.words || ''].filter(Boolean).join('\n');
  // A plate with the first letter of the site: no picture is asked from any other server.
  const plate = make('span', 'plate');
  plate.textContent = host.charAt(0).toUpperCase();
  pill.appendChild(plate);
  const name = make('span', 'nm');
  name.textContent = one.title || host;
  pill.appendChild(name);
  pill.addEventListener('click', (event) => {
    // The window hands the address to the browser of the computer, and never opens it itself.
    if (typeof inWindow !== 'undefined' && inWindow && typeof invoke === 'function') {
      event.preventDefault();
      invoke('open_link', { url: one.url }).catch(() => {});
    }
  });
  return pill;
}

function sourcesRow(list, open, again) {
  const row = make('div', 'sources');
  row.setAttribute('aria-label', 'Sites this answer used');
  const shown = open ? list : list.slice(0, SOURCES_SHOWN);
  for (const one of shown) { row.appendChild(sourcePill(one)); }
  if (!open && list.length > shown.length) {
    const more = make('button', 'source more');
    more.type = 'button';
    more.textContent = '+' + (list.length - shown.length) + ' more';
    more.title = 'Show all ' + list.length + ' sites';
    more.addEventListener('click', again);
    row.appendChild(more);
  }
  return row;
}

// Put the pills under the words of a message, above its line of actions, or take them away. What
// is on the page is checked as well as what the message stated last, for a message that was drawn
// again lost them with the rest of its content.
function placeSources(node, list, again) {
  if (!node) { return; }
  const held = Array.from(node.children).find(child => child.classList.contains('sources'));
  const key = JSON.stringify((list || []).map(one => [one.url, one.title]));
  if (!list || !list.length) {
    if (held) { held.remove(); }
    node._sourcesKey = '';
    return;
  }
  if (!again && held && node._sourcesKey === key) { return; }
  if (node._sourcesKey !== key) { node._sourcesOpen = false; }
  node._sourcesKey = key;
  if (held) { held.remove(); }
  const row = sourcesRow(list, node._sourcesOpen, () => {
    node._sourcesOpen = true;
    placeSources(node, list, true);
  });
  const before = Array.from(node.children).find(child =>
    child.classList.contains('stamp') || child.classList.contains('answer-end'));
  node.insertBefore(row, before || null);
}

function corporateFinalNode(box, item) {
  let node = Array.from(box.children).find(child => child.dataset.viewKey === item.key);
  if (!node) {
    node = make('div', 'turn t-ai');
    node.dataset.viewKey = item.key;
  }
  node.className = 'turn t-ai';
  node.dataset.from = String(item.index);
  node.dataset.to = String(item.index + 1);
  const pieces = item.pieces || [item.message.body || ''];
  const proses = Array.from(node.children)
    .filter(child => child.classList.contains('corporate-message'));
  while (proses.length > pieces.length) { proses.pop().remove(); }
  while (proses.length < pieces.length) {
    const prose = make('div', 'corporate-message');
    prose.append(make('div', 'plain answer-words'));
    node.insertBefore(prose, node.querySelector(':scope > .answer-end'));
    proses.push(prose);
  }
  pieces.forEach((text, n) => updateCorporateProse(proses[n], {
    text, message: item.source, actions: n === pieces.length - 1
  }));
  // The web sites the answer used are pills in the card of the last piece of its words.
  proses.forEach((prose, n) => placeSources(prose, n === proses.length - 1 ? item.sources : []));
  placeEnd(node, item.ending);
  return node;
}

function drawWorkingThread(state, items) {
  const box = el.col;
  const chat = state.chat && state.chat.id || '';
  const mode = chatting.corporate ? 'corporate' : 'plain';
  const fresh = box.dataset.chat !== chat || box.dataset.workingMode !== mode
    || box.dataset.key === '';
  const hasLive = items.some(message => message.id === 'live');
  if (fresh || !hasLive) { stopInk(); }
  if (fresh) {
    for (const child of Array.from(box.children)) { if (child.id !== 'planask') { child.remove(); } }
  }
  box.dataset.chat = chat;
  box.dataset.workingMode = mode;
  box.dataset.key = 'working:' + mode;
  const plan = workingPlan(items, state);
  const ordered = [];
  headingsMove = !fresh;
  for (const item of plan) {
    if (item.kind === 'message') {
      ordered.push(workingSingleNode(box, 'message:' + item.message.id,
        item.message, item.index));
    } else if (item.kind === 'thought') {
      ordered.push(thoughtNode(box, item));
    } else if (item.kind === 'working') {
      ordered.push(workingNode(box, item, state));
      if (item.ending) {
        ordered.push(answerEndNode(box, 'answer-end:' + item.key, item.ending));
      }
    } else if (item.kind === 'end') {
      ordered.push(answerEndNode(box, 'answer-end:' + item.key, item.ending));
    } else if (item.kind === 'figures') {
      ordered.push(figuresNode(box, item));
    } else if (item.kind === 'final') {
      if (chatting.corporate) {
        ordered.push(corporateFinalNode(box, item));
      } else {
        const visible = item.message;
        ordered.push(workingSingleNode(box, item.key, visible, item.index));
        const node = ordered[ordered.length - 1];
        const sourceStamp = JSON.stringify([roleStamp(item.source), item.source.body,
          item.source.when, item.source.can_continue]);
        if (node._workSourceStamp !== sourceStamp) {
          node.querySelector('.stamp')?.remove();
          const actions = actLine(item.source);
          if (actions) { node.append(actions); }
          node._workSourceStamp = sourceStamp;
        }
        placeSources(node, item.sources);
        placeEnd(node, item.ending);
      }
    }
  }
  headingsMove = false;
  moveChildren(box, ordered, true);
  newMarks.draw(state, items);
  // A chat is shown from its top, but not the one that the message just sent has opened.
  if (fresh && !window.autumnSend.opened(chat)) { el.thread.scrollTop = 0; stick = true; }
  else if (stick) { el.thread.scrollTop = el.thread.scrollHeight; stepHeadShown(); }
  toBottom.look();
}

function answerEndNode(parent, key, ending) {
  let node = Array.from(parent.children).find(child => child.dataset.viewKey === key);
  if (!node) {
    node = make('div', 'turn t-ai');
    node.dataset.viewKey = key;
  }
  placeEnd(node, ending);
  return node;
}

// ------------------------------------------------------------ the "New" heading
//
// A chat the user was away from for more than a few seconds - another chat was open, or the
// window was not in focus - and that has had messages since, is shown with a heading over the
// first of them. The heading fades away under the pointer, and goes when the chat is closed; a
// chat opened again within those few seconds has none. A look away from the window as short as that leaves it where it was.
const newMarks = (() => {
  const AWAY_MS = 5000;
  const KEY = 'natter.seen';
  // What the user last saw of each chat, and when they left it.
  let seen = {};
  try { seen = JSON.parse(localStorage.getItem(KEY)) || {}; } catch (error) {}
  let open = '';        // the chat that is drawn
  let viewing = '';     // the same while the window is in focus
  const marks = {};     // the headings that stand, by chat

  const style = document.createElement('style');
  const wave = "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='6'%3E"
    + "%3Cpath d='M0 3q3-3 6 0t6 0' fill='none' stroke='black' stroke-width='1.2'/%3E%3C/svg%3E\")";
  style.textContent = `
    #newmark, .newmark-in { display: flex; align-items: center; gap: 12px; margin: 14px 0; color: var(--dim);
      font-size: 13px; user-select: none; overflow: hidden; }
    /* Under the pointer the heading fades, then gives up its room, so what is below slides up. */
    #newmark.going, .newmark-in.going { pointer-events: none; opacity: 0; height: 0 !important; margin-top: 0; margin-bottom: 0;
      transition: opacity 260ms ease-out, height 260ms ease 180ms, margin 260ms ease 180ms; }
    @media (prefers-reduced-motion: reduce) { #newmark.going, .newmark-in.going { transition: none; } }
    #newmark::before, #newmark::after, .newmark-in::before, .newmark-in::after { content: ''; flex: 1 1 auto; height: 6px; background: var(--accent);
      opacity: .75; -webkit-mask: ${wave} left center repeat-x; mask: ${wave} left center repeat-x; }`;
  document.head.appendChild(style);

  const save = () => { try { localStorage.setItem(KEY, JSON.stringify(seen)); } catch (error) {} };
  const arriving = message => String(message.id).startsWith('live');
  const sent = items => items.filter(message => message.role === 'You').length;
  function lastSaved(items) {
    for (let n = items.length - 1; n >= 0; n--) {
      if (!arriving(items[n])) { return items[n].id; }
    }
    return '';
  }
  // The place of the first message after `after` that the user did not write, or -1.
  function firstNew(items, after) {
    let from = 0;
    if (after) {
      from = items.findIndex(message => message.id === after) + 1;
      if (!from) { return -1; }
    }
    for (let n = from; n < items.length; n++) {
      if (items[n].role !== 'You') { return n; }
    }
    return -1;
  }
  function leave() {
    if (viewing && seen[viewing]) { seen[viewing].at = Date.now(); save(); }
    viewing = '';
  }

  // Take note of what is drawn and of whether the user is looking.
  function look(chat, items, busy, focused) {
    if (open !== chat) {
      delete marks[open];
      leave();
      open = chat;
    }
    if (!focused) { leave(); return; }
    if (!chat) { return; }
    if (viewing !== chat) {
      const was = seen[chat];
      if (was && Date.now() - was.at > AWAY_MS) {
        const at = firstNew(items, was.last);
        // An answer that was already arriving when the user left is not news by itself.
        if (at >= 0 && !(was.busy && arriving(items[at]))) {
          marks[chat] = { after: was.last, sent: sent(items) };
        } else {
          delete marks[chat];
        }
      }
      viewing = chat;
    }
    // A message of the user's own means the new ones have been read.
    if (marks[chat] && sent(items) > marks[chat].sent) { delete marks[chat]; }
    const last = lastSaved(items);
    const changed = !seen[chat] || seen[chat].last !== last;
    seen[chat] = { last, busy, at: Date.now() };
    if (changed) { save(); }
  }

  // The pointer came over the heading: it has been seen, and goes.
  function dismiss(node) {
    if (node.classList.contains('going')) { return; }
    if (node.dataset.kind === 'fold') { delete inside[node.dataset.key]; } else { delete marks[open]; }
    // A height has to be a number for the change away from it to be drawn.
    node.style.height = node.offsetHeight + 'px';
    node.offsetHeight;
    node.classList.add('going');
    setTimeout(() => node.remove(), 480);
  }

  // Working blocks the user shut, with how many messages they held; and the places inside a block
  // where what came after the shut is told from what was there before.
  const shutAt = {};
  const inside = {};
  // The block that began before the user left and holds the first new message, with where in it.
  let awayInside = null;

  // The messages of a block that are in the chat; the answer still arriving at the end of it is not
  // one of them yet, and is new if the user shut the block before it was written.
  const countOf = node => Number(node.dataset.settled);
  function folded(key, node) {
    shutAt[key] = countOf(node);
    delete inside[key];
    node.querySelector(':scope > .work-turn-body > .newmark-in')?.remove();
  }
  function opened(key, node) {
    const was = shutAt[key];
    delete shutAt[key];
    if (was !== undefined && countOf(node) > was) { inside[key] = was; }
    placeInside();
  }

  // The headings inside working blocks: one for a block the user shut and opened again, one for a
  // block that began before the user left. A heading stays with the first message that came after.
  function placeInside() {
    const wanted = new Map();
    if (awayInside) { wanted.set(awayInside.key, { at: awayInside.at, kind: 'away' }); }
    for (const key of Object.keys(inside)) { wanted.set(key, { at: inside[key], kind: 'fold' }); }
    for (const block of Array.from(el.col.children)) {
      if (!block.classList.contains('work-turn') || !block.lastElementChild) { continue; }
      const body = block.lastElementChild;
      let node = body.querySelector(':scope > .newmark-in');
      const want = wanted.get(block.dataset.workKey);
      const before = want && bodyKids(body).find(child =>
        child.dataset.msgTo !== undefined && Number(child.dataset.msgTo) > want.at);
      if (!before) { if (!node?.classList.contains('going')) { node?.remove(); } continue; }
      if (node?.classList.contains('going') || (node && node.dataset.kind !== want.kind)) {
        node.remove();
        node = null;
      }
      if (!node) {
        node = document.createElement('div');
        node.className = 'newmark-in';
        node.dataset.kind = want.kind;
        node.dataset.key = block.dataset.workKey;
        node.setAttribute('role', 'separator');
        node.append('New');
        node.addEventListener('pointerenter', () => dismiss(node));
      }
      if (node.parentNode !== body || node.nextSibling !== before) { body.insertBefore(node, before); }
    }
  }

  // Put the heading before the block that holds the first new message, or take it away. A block
  // that began before the user left is partly old, so the heading goes inside it, over the first
  // new message; shut, it is seen when the block is opened.
  function place(items) {
    let node = document.getElementById('newmark');
    const mark = marks[open];
    const at = mark ? firstNew(items, mark.after) : -1;
    let before = at < 0 ? null : Array.from(el.col.children)
      .find(child => child.dataset.to !== undefined && Number(child.dataset.to) > at);
    awayInside = null;
    if (before && before.classList.contains('work-turn') && before.dataset.workKey
        && !before.classList.contains('thought-only')) {
      const seenAt = items.findIndex(message => message.id === mark.after);
      if (seenAt >= Number(before.dataset.from)) {
        awayInside = { key: before.dataset.workKey, at: at - Number(before.dataset.from) };
        before = null;
      }
    }
    placeInside();
    // One that is fading is left to finish, unless a new one is wanted.
    if (!before) { if (!node?.classList.contains('going')) { node?.remove(); } return; }
    if (node?.classList.contains('going')) { node.remove(); node = null; }
    if (!node) {
      node = document.createElement('div');
      node.id = 'newmark';
      node.setAttribute('role', 'separator');
      node.append('New');
      node.addEventListener('pointerenter', () => dismiss(node));
    }
    if (node.parentNode !== el.col || node.nextSibling !== before) { el.col.insertBefore(node, before); }
  }

  function draw(state, items) {
    look(state.chat && state.chat.id || '', items, !!state.generating,
      !document.hidden && document.hasFocus());
    place(items);
  }
  // Leaving and coming back change nothing of the state, so they are watched for themselves.
  const again = () => { if (cur && open) { draw(cur, threadItems()); } };
  window.addEventListener('blur', again);
  window.addEventListener('focus', again);
  document.addEventListener('visibilitychange', again);
  window.addEventListener('pagehide', leave);
  return { draw, folded, opened };
})();

// ------------------------------------------------------------ the button back to the end
//
// While the user is up in the chat and it is no longer followed, a button over the composer takes
// them to the end and takes the following up again. It stands over everything in the dock.
const toBottom = (() => {
  let button = null;
  const style = document.createElement('style');
  style.textContent = `
    .tobottom { position: absolute; left: 50%; bottom: calc(100% + 10px + var(--queue-h, 0px)); z-index: 5;
      display: flex; align-items: center; justify-content: center; width: 34px; height: 34px; padding: 0;
      border: 1px solid var(--line-strong); border-radius: 50%; background: var(--surface);
      color: var(--text-2); box-shadow: var(--shadow-2); cursor: pointer;
      opacity: 0; visibility: hidden; transform: translate(-50%, 6px);
      transition: opacity 180ms ease-out, transform 180ms ease-out, visibility 180ms; }
    .tobottom.on { opacity: 1; visibility: visible; transform: translate(-50%, 0); }
    .tobottom:hover { color: var(--accent); border-color: var(--accent); }
    /* An even size, so the arrow lies on whole pixels inside the border. */
    .tobottom svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1.8;
      stroke-linecap: round; stroke-linejoin: round; }
    @media (prefers-reduced-motion: reduce) { .tobottom { transition: none; } }`;
  document.head.appendChild(style);

  function show() {
    const box = el.thread;
    button.classList.toggle('on', !stick && box.scrollHeight - box.scrollTop - box.clientHeight > 4);
  }
  // The page's own listeners of the scroll settle `stick` first, so the look is a frame later.
  const look = () => {
    if (!button) { build(); }
    if (button) { requestAnimationFrame(show); }
  };
  function build() {
    const dock = document.getElementById('dock');
    if (!dock) { return; }
    button = document.createElement('button');
    button.type = 'button';
    button.className = 'tobottom';
    button.title = 'Go to the end of the chat';
    button.setAttribute('aria-label', button.title);
    button.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3.8 8.8 8 13l4.2-4.2"/></svg>';
    button.addEventListener('click', () => {
      stick = true;
      el.thread.scrollTo({ top: el.thread.scrollHeight, behavior: 'smooth' });
      button.classList.remove('on');
      // The chat may grow while it slides, so it is put on the true end once the slide is over.
      [450, 900].forEach(after => setTimeout(() => {
        if (stick) { el.thread.scrollTop = el.thread.scrollHeight; }
      }, after));
    });
    dock.appendChild(button);
    ['scroll', 'wheel', 'load'].forEach(name =>
      el.thread.addEventListener(name, look, { passive: true, capture: name === 'load' }));
    window.addEventListener('resize', look);
  }
  return { look };
})();
