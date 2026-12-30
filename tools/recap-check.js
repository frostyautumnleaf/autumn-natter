// Verify the heading of a finished Corporate block: it follows the newest action while another
// action can still join it, and sums up all of them once the model writes below it or the answer
// ends. The whole work of the turn is summed up beside its time.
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
    await page.goto(process.env.AN_PAGE_URL, { waitUntil: 'networkidle0' });
    await page.evaluate(() => {
      function check(condition, message) {
        if (!condition) { throw new Error(message); }
      }
      function call(id, tool, head, extra) {
        return Object.assign({ id: id, role: 'Tool', body: 'ok', tool: head, tool_name: tool,
          activity: { id: id, call_id: id, tool: tool, head: head, done: true, output: 'ok', adds: 0, cuts: 0 } }, extra);
      }
      function lines(message, adds, cuts) {
        message.activity.adds = adds;
        message.activity.cuts = cuts;
        return message;
      }
      const ask = { id: 'ask', role: 'You', body: 'Fix the login page.' };
      const read = call('read', 'run_terminal', 'Read login.js');
      const edit = lines(call('edit', 'edit_file', 'Edited login.js'), 12, 3);
      const make = lines(call('make', 'create_file', 'Created login.test.js'), 40, 0);
      const base = {
        live: '', reasoning: '', live_tools: [], tool_previews: [], live_work: [], live_work_head: '',
        generating: true, summarising: false, running: null,
        chat: { id: 'recap', title: 'Summary headings' },
        chatting: { collapse_thinking: true, grow_thinking: true, tools_in_thinking: true, corporate: true }
      };
      const show = changes => {
        const state = Object.assign({}, base, changes);
        readChatting(state);
        drawThread(state);
      };
      const cards = () => Array.from(el.col.querySelectorAll('.work-turn .work'));
      const title = card => card.querySelector('.whead > .wtitle').textContent;
      const counts = card => Array.from(card.querySelectorAll('.whead > .wplus, .whead > .wminus'), one => one.textContent).join(' ');
      const icon = node => node.querySelector('path').getAttribute('d');
      const latest = () => el.col.querySelector('.work-turn-latest').textContent;
      const words = 'Edited login.js and created login.test.js';
      const summed = { answer_head: words, answer_tool: 'edit_file' };

      // The page is told the summary from the first, for no message follows the last call yet.
      show({ messages: [ask, read, edit, Object.assign({}, make, summed)] });
      check(cards().length === 1 && title(cards()[0]) === 'Created login.test.js', 'a block that goes on names its newest action: ' + title(cards()[0]));
      check(counts(cards()[0]) === '', 'the lines of a block that goes on stand on its actions');
      check(cards()[0].querySelector('.whead').classList.contains('busy'), 'a block that goes on is busy');

      // The model writes below it: no other action can join the block.
      show({ messages: [ask, read, edit, Object.assign({}, make, summed)], live: 'Both are in place. Now I will run the tests.' });
      check(title(cards()[0]) === words, 'a finished block sums its actions up: ' + title(cards()[0]));
      check(counts(cards()[0]) === '+52 -3', 'the lines of all actions: ' + counts(cards()[0]));
      check(!cards()[0].querySelector('.whead').classList.contains('busy'), 'a finished block is not busy');
      check(icon(cards()[0].querySelector('.wmainmark')) === toolShape('edit_file').mark, 'the mark of what the block is mainly about');
      check(latest() === words, 'the summary beside the time while the model writes: ' + latest());
      check(cards()[0].querySelectorAll('.wbody > .wblock').length === 3, 'every action keeps its row');

      // A second block, of one action, has the heading of that action.
      const said = { id: 'said', role: 'Assistant', body: 'Both are in place. Now I will run the tests.', answer_head: words, answer_tool: 'edit_file' };
      const test = call('test', 'run_terminal', 'Ran the tests');
      const own = { answer_head: 'Ran the tests', answer_tool: 'run_terminal' };
      show({ messages: [ask, read, edit, make, said, Object.assign({}, test, own)] });
      check(cards().length === 2 && title(cards()[0]) === words && title(cards()[1]) === 'Ran the tests', 'the first block keeps its summary');
      check(latest() === 'Ran the tests', 'the newest action beside the time');

      // The answer is over: the whole turn is summed up beside its time, open or shut.
      const whole = 'Edited login.js, created login.test.js and ran the tests';
      const end = Object.assign({ id: 'end', role: 'Assistant', body: 'The login page works again.',
        turn_head: whole, turn_tool: 'edit_file' }, own);
      show({ messages: [ask, read, edit, make, said, test, end], generating: false });
      check(cards().length === 2 && title(cards()[0]) === words && title(cards()[1]) === 'Ran the tests', 'the headings stay after the answer');
      check(latest() === whole, 'the work of the turn beside its time: ' + latest());
      check(icon(el.col.querySelector('.work-turn-mark')) === toolShape('edit_file').mark, 'the mark of the turn');

      // An objective of Computer use keeps its name.
      const goal = { id: 'goal', role: 'Tool', body: 'ok', tool: 'ok', tool_name: 'pc_objective',
        activity: { id: 'goal', tool: 'pc_objective', head: 'Objective: Open the settings', done: true } };
      const click = id => call(id, 'pc_click', 'Clicked “' + id + '”');
      show({ messages: [ask, goal, click('Menu'), Object.assign({}, click('Settings'), { answer_head: 'Clicked “Menu” and “Settings”',
        answer_tool: 'pc_click', turn_head: 'Clicked “Menu” and “Settings”', turn_tool: 'pc_click' })], generating: false });
      check(title(cards()[0]) === 'Open the settings', 'an objective heads its own block: ' + title(cards()[0]));
      check(latest() === 'Clicked “Menu” and “Settings”', 'what was done for it: ' + latest());
    });
    console.log('Summary headings of finished blocks passed.');
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
