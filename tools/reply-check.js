// Verify a reply to the user in the middle of the work: it stands outside the block of the work, while it is written and
// afterwards, in both displays; the work goes on in a block below it; other words between the calls stay in the block;
// and what the answer leaves is put once, at its end.
//
// Run with AN_PAGE_URL pointing at frontend/index.html, for example through screenshot.sh's
// local HTTP server.
const puppeteer = require('puppeteer');

(async () => {
  const executable = process.env.AN_SHELL_BIN || process.env.AN_CHROME || '';
  const browser = await puppeteer.launch({
    headless: executable ? true : 'shell',
    executablePath: executable || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu']
  });
  try {
    const page = await browser.newPage();
    await page.setViewport({ width: 1000, height: 800 });
    await page.goto(process.env.AN_PAGE_URL, { waitUntil: 'networkidle0' });
    const run = corporate => page.evaluate(corporate => {
      function check(condition, message) {
        if (!condition) { throw new Error((corporate ? 'corporate: ' : 'plain: ') + message + '\n' + seen().join(' | ')); }
      }
      const said = (id, role, body, extra) => Object.assign({ id, role, body, when: '10:00', when_secs: 1000, tool: '', tool_name: '',
        reasoning: '', reasoning_ms: 0, thought_offsets: [], attachments: [], work: [], work_head: '' }, extra);
      const call = (id, head, extra) => said(id, 'Tool', 'ls', Object.assign({ tool: 'ok', tool_name: 'run_terminal', summary: head,
        activity: corporate ? { id, call_id: id, tool: 'run_terminal', head, done: true, output: 'ok', adds: 0, cuts: 0, lines: [], sub: [] } : null }, extra));
      const base = { live: '', reasoning: '', live_tools: [], tool_previews: [], live_work: [], live_work_head: '', generating: true,
        summarising: false, running: null, chat: { id: 'reply-' + corporate, title: 'Replies' }, messages: [],
        chatting: { collapse_thinking: true, grow_thinking: true, tools_in_thinking: true, collapse_tools: true, corporate } };
      const show = changes => { const state = Object.assign({}, base, changes); cur = state; readChatting(state); drawThread(state); };
      // What the user sees with every block shut, from the top.
      const seen = () => Array.from(el.col.children).filter(node => node.offsetHeight && node.id !== 'reading').map(node =>
        node.classList.contains('work-turn') ? 'WORK ' + node.dataset.active : node.innerText.replace(/\s+/g, ' ').trim());
      const words = () => seen().filter(text => !text.startsWith('WORK'));
      const works = () => seen().filter(text => text.startsWith('WORK'));
      const order = (...parts) => { let at = -1; return parts.every(part => { at = seen().findIndex((text, n) => n > at && text.includes(part)); return at >= 0; }); };

      const ask = said('u1', 'You', 'Fix the trainer.');
      const how = said('u2', 'You', 'How is the progress?');
      const look = call('t1', 'Read the log');
      const reply = said('a1', 'Assistant', 'Five of six are done.', { reply: true, reasoning: 'The user asks.', reasoning_ms: 900, thought_offsets: [0] });
      const note = said('a2', 'Assistant', 'Checking which edits applied.');
      const edit = call('t2', 'Edited the trainer', { downloads: [{ name: 'report', extension: 'md', kind: 'document', path: 'report.md', size: 3 }] });
      const test = call('t3', 'Ran the tests');

      // The reply while it is written, and with a call being written behind it.
      show({ messages: [ask, look, how, call('t0', 'Read the state')], live: 'Five of six', live_reply: true });
      check(order('How is the progress?', 'WORK false', 'Five of six'), 'the reply is seen while it is written');
      show({ messages: [ask, look, how, call('t0', 'Read the state')], live: 'Five of six are done.', live_reply: true,
        live_tools: [{ name: 'run_terminal', command: 'make', done: false }],
        tool_previews: corporate ? [{ id: 'p', tool: 'run_terminal', head: 'Building', lines: [], sub: [], adds: 0, cuts: 0 }] : [] });
      check(order('Five of six are done.', 'WORK true'), 'the call behind the reply is work that goes on below it');

      // Kept, and the work goes on. A note on the work stays in the block.
      show({ messages: [ask, look, how, call('t0', 'Read the state'), reply, note, edit], live: '' });
      check(order('How is the progress?', 'WORK false', 'Five of six are done.', 'WORK true'), 'the work goes on in a block below the reply');
      check(!words().join(' ').includes('Checking which'), 'a note on the work stays in the block');
      check(words().filter(text => text.includes('Five of six')).length === 1, 'the reply is there once');
      const block = Array.from(el.col.querySelectorAll('.work-turn')).pop();
      block.querySelector('.work-turn-head').click();
      show({ messages: [ask, look, how, call('t0', 'Read the state'), reply, note, edit, test], live: 'Now the last one.' });
      check(Array.from(el.col.querySelectorAll('.work-turn')).pop() === block && !block.classList.contains('shut'), 'the block below stays open');
      block.querySelector('.work-turn-head').click();
      check(!words().join(' ').includes('Now the last one'), 'words without the marker are not brought out');

      // The answer is over: its files stand once, under its last words.
      const end = said('a3', 'Assistant', 'All six are done.');
      show({ messages: [ask, look, how, call('t0', 'Read the state'), reply, note, edit, test, end], generating: false });
      check(order('Five of six are done.', 'WORK false', 'All six are done.'), 'the answer stands below the second block');
      check(works().every(text => text === 'WORK false'), 'nothing is at work any more');
      check(el.col.querySelectorAll('.answer-end').length === 1 && words().pop().includes('report'), 'the files are at the end of the answer, once');

      // A reply with the files before it, and nothing but words after it.
      show({ messages: [ask, how, edit, reply, end], generating: false });
      check(el.col.querySelectorAll('.answer-end').length === 1 && words().pop().includes('report'), 'the files made before the reply are at the end too');
      // It says that it will look first, and answers then: both are replies, with the look between them.
      const first = said('a0', 'Assistant', 'Let me read the log first.', { reply: true });
      show({ messages: [ask, look, how, first, call('t0', 'Read the state'), reply, note, edit], live: '' });
      check(order('How is the progress?', 'Let me read the log first.', 'WORK false', 'Five of six are done.', 'WORK true'), 'two replies to one question');
      // A reply that is the last of the answer is the answer.
      show({ messages: [ask, how, edit, reply], generating: false });
      check(order('WORK false', 'Five of six are done.') && works().length === 1 && el.col.querySelectorAll('.answer-end').length === 1, 'a reply at the end is the answer');
    }, corporate);
    await run(true);
    await run(false);
    console.log('replies in the middle of the work: ok');
  } finally {
    await browser.close();
  }
})().catch(problem => { console.error(problem); process.exit(1); });
