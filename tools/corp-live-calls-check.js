// Verify that streamed Corporate tool calls appear as sub-blocks, while a cat command stays
// hidden until the tool starts and an active card follows its latest tool. A card of one call has
// no sub-block: its own heading is the heading of the call, and it opens on what the call did.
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
      function work(id, callId, head, command, extra) {
        return Object.assign({ id: id, call_id: callId, head: head,
          tool: 'run_terminal', command: command }, extra);
      }
      function message(id, role, body, extra) {
        return Object.assign({ id: id, role: role, body: body }, extra);
      }
      var preview = work('stream:check', 'check', 'Running wc -c test.txt', 'wc -c test.txt');
      var reading = work('read-result', 'read', 'Read test.txt', 'cat test.txt',
        { reading: true, done: true, output: 'shop' });
      var narration = message('progress', 'Assistant', 'I read **shop**. Now I will check the file.');
      var state = {
        messages: [message('user-1', 'You', 'Read and update the file.'),
          message('read-result', 'Tool', 'cat test.txt', { activity: reading })],
        live: narration.body,
        // This is the raw stream shape served to both pages. It also contains the cat draft,
        // which has no corresponding work record until it runs.
        live_tools: [
          { name: 'run_terminal', command: 'wc -c test.txt', done: false },
          { name: 'run_terminal', command: 'cat another/', done: false }
        ],
        tool_previews: [preview], live_work: [reading], live_work_head: 'Thinking',
        generating: true, summarising: false,
        chat: { id: 'synthetic', title: 'Corporate live tools' },
        chatting: { collapse_thinking: true, grow_thinking: true,
          tools_in_thinking: true, corporate: true }
      };
      function cards() { return Array.from(el.col.querySelectorAll('.work-turn .work')); }
      function rows() { return Array.from(el.col.querySelectorAll('.work > .wbody > .wblock')); }
      function sections() {
        const result = [];
        for (const run of el.col.querySelectorAll('.work-turn .corp-work-run')) {
          for (const node of run.children) {
            if (node.classList.contains('corporate-message')) {
              result.push(node.querySelector('.answer-words').textContent);
            } else if (node.classList.contains('work')) {
              result.push(Array.from(node.querySelectorAll('.wbtitle'), title => title.textContent));
            }
          }
        }
        // An answer that called nothing is an ordinary message.
        for (const node of el.col.querySelectorAll(':scope > .turn.t-ai > .corporate-message, :scope > .turn.t-ai > .plain')) {
          result.push((node.querySelector('.answer-words') || node).textContent);
        }
        return result;
      }
      function expectSections(expected) {
        var actual = sections();
        check(JSON.stringify(actual) === JSON.stringify(expected), JSON.stringify({ actual, expected,
          cards: cards().map(card => Array.from(card.querySelectorAll('.wbtitle'), title => title.textContent)) }));
      }
      readChatting(state);
      drawThread(state);
      var workTurn = el.col.querySelector('.work-turn');
      check(workTurn && workTurn.classList.contains('shut'), 'the main work block should start collapsed');
      workTurn.querySelector('.work-turn-head').click();
      var words = 'I read shop. Now I will check the file.';
      expectSections([['Read test.txt'], words, ['Running wc -c test.txt']]);
      check(cards().every(node => node.classList.contains('shut')), 'cards should start closed');
      function seen(node) { return Boolean(node && node.getClientRects().length); }
      var progress = el.col.querySelector('.answer-words');
      check(progress.querySelector('strong').textContent === 'shop' && progress.getBoundingClientRect().height > 0,
        'progress markdown must be visible with both cards closed');
      cards()[1].querySelector('.whead').click();
      check(!seen(rows()[1].querySelector('.wbhead')) && seen(rows()[1].querySelector('.wcmd')),
        'a card of one call must open on what it ran, without a second heading');
      var originalCard = cards()[1];
      var originalRow = rows()[1];
      var arrow = originalCard.querySelector('.whead .wfold').getBoundingClientRect();
      check(Math.abs(originalRow.getBoundingClientRect().left - (arrow.left + arrow.width / 2)) < 1,
        'the sub-block border must sit below the card arrow');
      drawThread(state);
      check(rows()[1] === originalRow, 'an unchanged snapshot replaced the tool row');

      var completed = work('check-result', 'check', 'Ran wc -c test.txt', 'wc -c test.txt',
        { done: true, output: '4 test.txt' });
      state.messages.push(narration, message('check-result', 'Tool', 'wc -c test.txt', { activity: completed }));
      state.live = '';
      state.live_work = [{ group: true, sub: [reading, completed, preview] }];
      state.tool_previews = [];
      state.live_work_head = completed.head;
      drawThread(state);
      expectSections([['Read test.txt'], words, ['Ran wc -c test.txt']]);
      check(cards()[1] === originalCard && rows()[1] === originalRow &&
        !originalCard.classList.contains('shut') && !originalRow.classList.contains('shut'),
        'the fold choice was lost while a call completed');
      check(originalRow.querySelector('.wout').textContent === '4 test.txt',
        'the tool output is missing');

      // A later call can run the exact same command. Keep both real calls.
      var repeated = work('stream:repeat', 'repeat', preview.head, preview.command);
      state.live = 'I will check again.';
      state.tool_previews = [repeated];
      drawThread(state);
      expectSections([['Read test.txt'], words, [completed.head], state.live, [repeated.head]]);
      check(rows()[1] === originalRow && !originalRow.classList.contains('shut'),
        'a new card reset the earlier tool fold');
      check(cards()[2].classList.contains('shut'), 'the new card inherited the earlier fold');

      state.messages.push(message('next-progress', 'Assistant', state.live,
        { work: [reading, completed], answer_head: 'Ran a command' }),
        message('repeat-result', 'Tool', repeated.command, { activity: Object.assign({}, completed, { id: 'repeat-result' }) }),
        message('final', 'Assistant', 'The file contains four bytes.', {
          work: [work('repeat-result', 'repeat', completed.head, completed.command,
            { done: true, output: '4 test.txt' })],
          answer_head: 'Ran a command'
        }));
      state.live_work = [];
      state.live_tools = [];
      state.generating = false;
      drawThread(state);
      expectSections([['Read test.txt'], words, [completed.head], state.live,
        [completed.head], 'The file contains four bytes.']);
      check(cards().slice(1).every(node => node.querySelector('.wtitle').textContent === completed.head),
        'a card of one call should be named by that call');

      // A search keeps its heading while the model reads the result in private.
      function heading() { return cards()[0].querySelector('.wtitle').textContent; }
      state.messages = [message('search-user', 'You', 'Search for the release notes.')];
      state.live = '';
      state.live_work_head = 'Thinking';
      state.generating = true;
      state.reasoning = 'Planning the search.';
      state.tool_previews = [];
      state.reasoning_phase_ms = 4000;
      drawThread(state);
      const thoughtBlock = el.col.querySelector('.work-turn');
      check(cards().length === 0 && thoughtBlock.classList.contains('thought-only')
        && thoughtBlock.querySelector('.work-turn-state').textContent.startsWith('Thinking'),
        'a turn that begins with a thought should begin as a thinking block');
      check(dotsVisible(),
        'thinking should show the main heading dots');

      const search = { id: 'search', tool: 'web_search', head: 'Searching the web for release notes' };
      state.tool_previews = [search];
      drawThread(state);
      check(el.col.querySelector('.work-turn') === thoughtBlock
        && !thoughtBlock.classList.contains('thought-only')
        && thoughtBlock.querySelector('.work-turn-state').textContent.startsWith('Working for'),
        'a call should turn the thinking block into a working one');
      if (thoughtBlock.classList.contains('shut')) {
        thoughtBlock.querySelector('.work-turn-head').click();
      }
      check(heading() === search.head && dotsVisible(),
        'writing a tool call should keep the main heading dots');

      const result = message('search', 'Tool', 'Release notes', {
        activity: { ...search, head: 'Searched the web for release notes', done: true, output: 'Release notes' },
        answer_head: 'Searched the web'
      });
      state.messages.push(result);
      state.tool_previews = [];
      state.reasoning = '';
      drawThread(state);
      check(heading() === result.activity.head, 'the card should wait for prose before showing the summary');
      function dotsVisible() {
        return getComputedStyle(el.col.querySelector('.work-turn-dots')).display !== 'none';
      }
      check(dotsVisible(),
        'the heading should show that the work goes on after the tool result');

      // One action has no row under the heading of its card, so that heading stays its own: long
      // thinking after it is named on a line below, whether the card is open or not.
      const names = () => cards().map(card => card.querySelector('.wtitle').textContent);
      const one = cards()[0];
      state.reasoning = 'Reading the results.';
      state.reasoning_phase_ms = 6000;
      drawThread(state);
      check(names().join('|') === result.activity.head + '|Thinking' && cards()[0] === one,
        'long thinking should leave the only action its heading: ' + names().join('|'));
      check(getComputedStyle(cards()[1].querySelector('.wfold')).display === 'none',
        'a heading of thinking alone has nothing to fold');
      check(!one.querySelector('.whead').classList.contains('busy')
        && cards()[1].querySelector('.whead').classList.contains('busy'),
        'the thinking goes on, not the action');
      one.querySelector('.whead').click();
      state.reasoning_phase_ms = 7000;
      drawThread(state);
      check(!one.classList.contains('shut') && names()[0] === result.activity.head,
        'an open action should keep its heading while the model thinks');
      one.querySelector('.whead').click();
      state.reasoning_phase_ms = 1000;
      drawThread(state);
      check(names().join('|') === result.activity.head,
        'the line of the thinking should go when it is over: ' + names().join('|'));

      const next = message('second-search', 'Tool', 'More results', {
        activity: { ...search, id: 'second-search', head: 'Searched the web for patch numbers', done: true },
        answer_head: 'Searched the web 2 times'
      });
      state.messages.push(next);
      state.reasoning = 'Reading the results.';
      state.reasoning_phase_ms = 6000;
      drawThread(state);
      check(heading() === 'Thinking' && cards().length === 1,
        'long thinking after an action should be named on its block');
      state.reasoning_phase_ms = 1000;
      drawThread(state);
      check(heading() === next.activity.head && dotsVisible(),
        'short reasoning after a search should keep the action heading');

      state.live = 'I found the release notes.';
      state.reasoning_done = true;
      drawThread(state);
      check(dotsVisible() && el.col.querySelector('.work-turn').textContent.includes(state.live),
        'the dots should remain until the turn finishes');
      state.reasoning = '';
      state.reasoning_done = false;
      state.generating = false;
      drawThread(state);
      check(!dotsVisible(),
        'the dots should stop when the turn finishes');

      state.messages = [message('text-only-user', 'You', 'Say hello.')];
      state.live = '';
      state.generating = true;
      state.reasoning = ' \n';
      state.reasoning_ms = 120;
      state.thought_offsets = [0];
      drawThread(state);
      check(cards().length === 0, 'waiting with only whitespace reasoning should not start a card');
      state.live = 'Hello!';
      drawThread(state);
      expectSections(['Hello!']);
      state.messages.push(message('text-only', 'Assistant', 'Hello!', {
        reasoning: state.reasoning, reasoning_ms: state.reasoning_ms, thought_offsets: [0]
      }));
      state.generating = false;
      drawThread(state);
      expectSections(['Hello!']);
      state.reasoning = '';
      state.reasoning_ms = 0;
      state.thought_offsets = [];

      // In a parallel request the engine withholds a cat path until execution.
      // A visible second preview must keep its own node and fold as the first appears.
      state.messages = [message('batch-user', 'You', 'Check both files.')];
      state.live = '';
      state.live_work = [];
      state.generating = true;
      state.tool_previews = [Object.assign({}, preview, { slot: 1 })];
      drawThread(state);
      el.col.querySelector('.work-turn-head').click();
      cards()[0].querySelector('.whead').click();
      var second = rows()[0];
      check(!seen(second.querySelector('.wbhead')) && seen(second.querySelector('.wcmd')),
        'the only call of a card is shown without a heading of its own');
      state.messages.push(message('batch-read', 'Tool', 'cat test.txt', { activity: reading }));
      state.tool_previews = [Object.assign({}, preview, { slot: 0 })];
      drawThread(state);
      expectSections([['Read test.txt', preview.head]]);
      check(rows()[1] === second && !second.classList.contains('shut') && rows()[0].classList.contains('shut'),
        'an earlier hidden read stole the visible command row');
      check(rows().every(row => seen(row.querySelector('.wbhead'))) && seen(second.querySelector('.wcmd')),
        'with a second call each has its heading, and what was being read stays open');
      state.messages.push(message('batch-check', 'Tool', preview.command, { activity: completed }));
      state.tool_previews = [];
      drawThread(state);
      expectSections([['Read test.txt', completed.head]]);
      check(rows()[1] === second, 'a batched call was replaced on completion');

      // One call that changed a file and failed: the heading of its card says all that the row would.
      state.messages = [message('solo-user', 'You', 'Write it.'), message('solo', 'Tool', 'notes.md', {
        answer_head: 'Edited a file', activity: { id: 'solo', tool: 'edit_file', head: 'Edited notes.md',
          file: 'notes.md', adds: 3, cuts: 1, done: true, failed: true } })];
      state.generating = false;
      drawThread(state);
      const alone = cards()[0].querySelector('.whead');
      check(Array.from(alone.querySelectorAll('.wtitle, .wplus, .wminus, .wbad'), node => node.textContent).join('|')
        === 'Edited notes.md|+3|-1|it failed' && alone.querySelector('.wname').textContent === 'notes.md',
        'the heading of a card of one call must say what the row would');
      // One that brought nothing back has nothing to open.
      state.messages[1] = message('solo', 'Tool', '', { activity: { id: 'solo', tool: 'web_search', head: 'Searched the web', done: true } });
      drawThread(state);
      const fold = cards()[0].className;
      alone.click();
      check(alone.tabIndex === -1 && !alone.hasAttribute('aria-expanded') && cards()[0].className === fold
        && !seen(cards()[0].lastElementChild) && !alone.querySelector('.wplus, .wbad'), 'a call with nothing under it must not open');

      // Which cards are open is kept for each turn: an open one opens none of the turns after it or of another chat,
      // and is still open when its chat is drawn again.
      const turn = (n) => [message('fold-user' + n, 'You', 'Again.'), message('fold-call' + n, 'Tool', 'Result',
        { activity: Object.assign({}, completed, { id: 'fold-call' + n }) }), message('fold-done' + n, 'Assistant', 'Done.')];
      const folds = () => cards().map(card => card.classList.contains('shut') ? 'shut' : 'open').join();
      state.messages = turn(1);
      drawThread(state);
      check(folds() === 'shut', 'a card opened in an earlier turn opened this one: ' + folds());
      cards()[0].querySelector('.whead').click();
      state.messages = state.messages.concat(turn(2));
      drawThread(state);
      check(folds() === 'open,shut', 'the card of the next turn must start closed: ' + folds());
      const first = state.chat;
      state.chat = { id: 'another chat', title: 'Another' };
      drawThread(state);
      check(folds() === 'shut,shut', 'a card opened in one chat opened one of another: ' + folds());
      state.chat = first;
      drawThread(state);
      check(folds() === 'open,shut', 'a card must be as it was left when its chat is read again: ' + folds());

      // While a summary is written its heading stands alone: no block of work without anything in it follows it,
      // in the main chat with a tool that still counts as running and in the side views (Computer use, a player).
      const summing = Object.assign({}, state, {
        messages: [message('sum-ask', 'You', 'Minimize it'), message('sum-call', 'Tool', '', { tool_name: 'pc_click',
          tool: 'ok', activity: { id: 'sum-call', tool: 'pc_click', head: 'Clicked', done: true, output: 'ok' } }),
          message('sum-note', 'Note', 'Space is being made'), message('sum', 'Summary', '')],
        chat: { id: 'summing', title: 'Summing' }, generating: true, summarising: true, running: { id: 'sum-call' },
        live: '', reasoning: '', tool_previews: [], live_tools: [], live_work: [], live_work_head: 'Thinking',
        handoffs: [{ id: 'sum', number: 1, state: 'writing', before: 48000, after: 0, short: false, why: '' }]
      });
      const lastOf = column => {
        const rows = Array.from(column.children).filter(node => node.id !== 'reading');
        return rows[rows.length - 1].querySelector('.work-turn-state')?.textContent || rows[rows.length - 1].textContent;
      };
      const side = document.createElement('div');
      document.body.appendChild(side);
      const column = side.appendChild(document.createElement('div'));
      drawThread(summing);
      check(/writing summary 1/i.test(lastOf(el.col)), 'a row stands under a summary being written: ' + lastOf(el.col));
      window.autumnSideThread({ col: column, thread: side, stick: true, corporate: true }, summing);
      check(/writing summary 1/i.test(lastOf(column)), 'a row stands under a summary in a side view: ' + lastOf(column));
      // The answer goes on after it, and so does the block of its work.
      const goesOn = Object.assign({}, summing, { summarising: false, running: null, live_work_head: 'Running ls',
        live_work: [{ id: 'on', call_id: 'on', head: 'Running ls', tool: 'run_terminal', command: 'ls' }],
        handoffs: [Object.assign({}, summing.handoffs[0], { state: 'done', after: 600 })] });
      window.autumnSideThread({ col: column, thread: side, stick: true, corporate: true }, goesOn);
      check(/^Working/.test(lastOf(column)), 'the work after a summary has no block: ' + lastOf(column));
      side.remove();
    });
    // Set AN_CORPORATE_FRAMES to the file written by the Rust lifecycle test.
    // Replay the persisted chat in a fresh document for the final frame.
    if (process.env.AN_CORPORATE_FRAMES) {
      const frames = JSON.parse(require('fs').readFileSync(process.env.AN_CORPORATE_FRAMES));
      const phases = ['streaming', 'running', 'finished', 'reopened'];
      await page.setViewport({ width: 1200, height: 800 });
      for (const [index, frame] of frames.entries()) {
        if (index === 3) { await page.reload({ waitUntil: 'domcontentloaded' }); }
        await page.evaluate(state => draw(state), frame);
        await page.$$eval('.work.shut > .whead', nodes => nodes.forEach(node => node.click()));
        const sections = await page.$$eval('.turn.t-ai > .work, .turn.t-ai > .corporate-message', nodes =>
          nodes.map(node => node.classList.contains('work') ?
            Array.from(node.querySelectorAll('.wbtitle'), n => n.textContent) :
            node.querySelector('.answer-words').textContent));
        const expected = ['I will read the file first.', ['Read test.txt'],
          'I will check the raw bytes.', [index < 2 ? 'Running xxd test.txt' : 'Ran xxd test.txt']];
        if (index >= 2) { expected.push('The file contains the four bytes for shop.'); }
        if (JSON.stringify(sections) !== JSON.stringify(expected)) {
          throw new Error(phases[index] + ' ' + JSON.stringify(sections));
        }
        await page.$$eval('.work .wblock.shut', nodes => nodes.forEach(node => {
          if (node.querySelector('.wcmd')) { node.querySelector('.wbhead').click(); }
        }));
        if (process.env.AN_CARD_SHOT) {
          const turn = await page.$('.work-turn');
          await turn.screenshot({ path: process.env.AN_CARD_SHOT + '-' + phases[index] + '.png' });
        }
      }
    }
    console.log('Corporate activity cards keep each call once, in order, and preserve their folds');
  } finally {
    await browser.close();
  }
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
