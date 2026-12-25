// The welcome screen, walked through on both pages with no engine behind them.
//
//   node welcome-check.js [folder for pictures]      AN_PAGE=../web/page.html for one page
//
// What is checked: the screen has a page for each dot and counts its steps right; it starts from the
// settings and the tools the program has, in Bark; every theme of the page has its picture, and a click
// puts it on; the names of the tools are those of the Tools menu; the commands are the ones the program
// gives; it opens by itself in a program that was never set up; what is chosen is what is written, and nothing is written when the setup is skipped; opened again
// from the settings it stays open and keeps the rain; and no page is wider than a phone or stands out of its panel.
const path = require('path');
const puppeteer = require('puppeteer');

const root = path.join(__dirname, '..');
const PAGES = process.env.AN_PAGE ? [path.resolve(__dirname, process.env.AN_PAGE)]
  : [path.join(root, 'frontend', 'index.html'), path.join(root, 'web', 'page.html')];
const shots = process.argv[2] || '';
let bad = 0;
const is = (what, got, want) => {
  if (JSON.stringify(got) !== JSON.stringify(want)) { bad++; console.log('  WRONG ' + what + ': ' + JSON.stringify(got) + ', not ' + JSON.stringify(want)); }
};

function setUp() {
  window.__sent = []; window.__kept = [];
  window.post = (name, body) => { window.__sent.push([name.replace('/api/', ''), body]); return Promise.resolve({}); };
  window.poll = () => {};
  // A page that changes its size draws its state again, and this check has only a part of one.
  window.draw = () => {};
  window.reduce = false;
  window.getConfig = () => Promise.resolve({ models_dir: '/m', theme: 'bark', chat_background: 'none', remote_port: 8723, other: 'kept' });
  const keep = (body) => { window.__kept.push(body.config); return Promise.resolve({}); };
  if (typeof window.ask === 'function') { window.ask = (name, body) => keep(body); } else { window.invoke = (name, body) => keep(body); }
  window.cur = { sandbox: true, sandbox_available: true, search: false, theme: 'bark',
    commands: [{ name: '/plan', short: 'Agree on a plan' }, { name: '/goal', short: 'Keep <working>' }],
    tool_switches: { commands: false, files: false, picture: false, ask: false, suggest: false, media: false, tasks: true, progress: true, title: true, hand_out: true, steps: true, browser_use: false, subchats: false } };
  showTheme('bark');
  window.__$ = (what) => Array.from(document.querySelectorAll('#welcome ' + what));
  window.__to = (n) => { while (window.__$('.wz-dots i').findIndex((dot) => dot.className === 'on') + 1 < n) { window.__$('.wz-btn.go')[0].click(); } };
  window.__pick = (what, words) => { const one = window.__$(what).find((node) => node.textContent.includes(words)); one.click(); };
}

async function walk(browser, file) {
  const page = await browser.newPage();
  const name = path.basename(file, '.html');
  page.on('pageerror', (e) => { bad++; console.log('  PAGE ' + e.stack.split('\n').slice(0, 5).join(' | ')); });
  await page.setViewport({ width: 900, height: 760 });
  await page.goto('file://' + file);
  if (name === 'page') { await page.addScriptTag({ path: path.join(root, 'frontend', 'welcome.js') }); }
  await page.evaluate(setUp);
  const show = async (options) => { await page.evaluate((o) => window.autumnWelcome.show(o), options); await page.evaluate(() => new Promise((r) => setTimeout(r, 30))); };

  await show();
  const subs = await page.evaluate(() => {
    const out = [];
    for (let n = 1; n <= window.__$('.wz-dots i').length; n++) { window.__to(n); out.push(window.__$('.wz-sub')[0].textContent.split('. ')[0]); }
    return out;
  });
  is('the steps', subs.slice(1, -1), subs.slice(1, -1).map((_, n) => `Step ${n + 1} of ${subs.length - 2}`));
  is('the first and the last page', [subs[0], subs[subs.length - 1]].some((one) => one.startsWith('Step')), false);

  // The state of a program that was never set up opens it by itself, and one that was closes it.
  is('opened by the state', await page.evaluate(() => {
    window.autumnWelcome.hide();
    return [false, false, true].map((welcomed) => { readChatting({ chatting: { welcomed } }); return !!document.getElementById('welcome'); });
  }), [true, true, false]);

  // Skipped: only the mark that the screen was seen is written.
  await show();
  await page.evaluate(() => window.__$('.wz-skip')[0].click());
  await page.waitForFunction(() => !document.getElementById('welcome'));
  is('opened by a state from before the end', await page.evaluate(() => { showWelcome(); return !!document.getElementById('welcome'); }), false);
  is('a skipped setup', await page.evaluate(() => [window.__kept.pop(), window.__sent]),
    [{ models_dir: '/m', theme: 'bark', chat_background: 'none', remote_port: 8723, other: 'kept', welcomed: true }, []]);

  // Walked through, with a few choices made. A screen that was done opens no more, so the script is read afresh.
  const again = () => page.addScriptTag({ path: path.join(root, 'frontend', 'welcome.js') });
  await again();
  await show();
  const seen = await page.evaluate(() => {
    const words = (what) => window.__$(what).map((node) => node.textContent);
    const out = {};
    window.__to(4);
    out.on = words('.wz-pick.on');
    out.tools = words('.wz-row .wz-l span').concat(words('.wz-pick'));
    out.menu = TOOL_LINES.map((line) => line[1]);
    window.__pick('.wz-pick', 'Track tasks'); window.__pick('.wz-pick', 'Ask questions');
    window.__$('.wz-tog')[0].click();
    window.__to(7);
    out.themes = words('.wz-theme'); out.chosen = words('.wz-theme.on'); out.all = THEMES;
    window.__pick('.wz-theme', 'Ledger');
    out.put = [themeWord, document.body.classList.contains('look-ledger')].concat(words('.wz-theme.on'));
    window.__pick('.wz-seg button', 'Rain');
    window.__to(8);
    out.password = window.__$('.wz-body')[0].textContent.includes('password');
    window.__to(9);
    out.commands = window.__$('.wz-cmd').map((line) => Array.from(line.children).map((node) => node.textContent));
    window.__to(10);
    out.chips = words('.wz-chips span');
    window.__$('.wz-btn.go')[0].click();
    return out;
  });
  is('the tools that start on', seen.on, ['Show progress', 'Track tasks', 'Name the chat', 'Offer files', 'Step-by-step list']);
  const known = seen.menu.concat(['Sandbox', 'Search', 'Browser use', 'Subchats', 'Step-by-step list']);
  is('names the Tools menu does not have', seen.tools.filter((one) => !known.includes(one)), []);
  is('tools of the menu that are missing', seen.menu.filter((one) => !seen.tools.includes(one)), ['Manually summarise', 'Offer step-by-step list']);
  is('the themes', seen.themes.map((one) => one.toLowerCase()), seen.all);
  is('the theme at the start', seen.chosen, ['Bark']);
  is('a theme that is clicked', seen.put, ['ledger', true, 'Ledger']);
  is('the commands', seen.commands, [['/plan', 'Agree on a plan'], ['/goal', 'Keep <working>']]);
  is('word of a password', seen.password, false);
  is('the last page', ['Commands sandboxed', 'Theme Ledger', 'Behind the chat Rain'].filter((one) => !seen.chips.map((c) => c.replace(/^(Commands|Theme|Behind the chat)/, '$1 ')).includes(one)), []);
  await page.waitForFunction(() => !document.getElementById('welcome'));
  const [kept, sent] = await page.evaluate(() => [window.__kept.pop(), window.__sent.splice(0)]);
  is('the settings', [kept.theme, kept.dark_mode, kept.chat_background, kept.default_ctx_size, kept.upnp_enabled, kept.welcomed, kept.other], ['ledger', false, 'rain', 8192, false, true, 'kept']);
  const switched = Object.fromEntries(sent.filter((one) => one[0] === 'tool_switch').map((one) => [one[1].part, one[1].on]));
  is('the tools', switched, { commands: true, files: false, browser_use: false, subchats: false, progress: true, tasks: false, title: true, hand_out: true, steps: true, suggest: false, ask: true, picture: false, media: false });

  // Opened again from the settings: what is set stays, the rain with it.
  await show({ revisit: true, config: { theme: 'ledger', chat_background: 'rain', chat_grid: false, models_dir: '/m' } });
  const held = await page.evaluate(() => { hideWelcome(); window.__to(7); const on = window.__$('.wz-seg .on').map((node) => node.textContent); window.__to(10); window.__$('.wz-btn.go')[0].click(); return on; });
  await page.waitForFunction(() => !document.getElementById('welcome'));
  is('the rain, opened again', [held, await page.evaluate(() => window.__kept.pop().chat_background)], [['Rain'], 'rain']);

  // Every page on a phone and in a window, pale and dark.
  await again();
  for (const [width, height, theme] of [[390, 780, 'bark'], [900, 760, 'light'], [900, 760, 'bark']]) {
    await page.setViewport({ width, height });
    await page.evaluate((word) => showTheme(word), theme);
    await show();
    for (let n = 1; n <= subs.length; n++) {
      const wide = await page.evaluate((at) => {
        window.__to(at);
        const panel = window.__$('.wz-panel')[0].getBoundingClientRect();
        return window.__$('.wz-body *').filter((node) => { const box = node.getBoundingClientRect(); return box.width && (box.right > panel.right || box.left < panel.left); }).map((node) => node.className || node.tagName)
          .concat(panel.right > innerWidth ? ['the panel'] : []);
      }, n);
      is(`page ${n} at ${width}, too wide`, wide, []);
      if (shots) { await page.screenshot({ path: path.join(shots, `welcome-${name}-${width}-${theme}-${String(n).padStart(2, '0')}.png`) }); }
    }
    await page.evaluate(() => window.autumnWelcome.hide());
  }
  console.log(name + ' done');
  await page.close();
}

(async () => {
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: process.env.AN_SHELL_BIN || undefined,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  await Promise.all(PAGES.map((file) => walk(browser, file)));
  await browser.close();
  console.log(bad ? `${bad} WRONG` : 'ok: the welcome screen asks and writes what it says');
  process.exit(bad ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
