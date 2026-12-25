// A script of the terminal tool, on both pages: its heading is the line that says something, its
// lines stand one under another as they were written, and it is the same while it is being written.
//   node terminal-script-check.js [folder for pictures]
const path = require('path');
const puppeteer = require('puppeteer');

const SCRIPT = [
  '#!/bin/bash', 'set -euo pipefail', '', '# Count the lines of every script', 'total=0',
  'for f in src/*.rs; do', '  if [[ -s "$f" ]]; then', '    n=$(wc -l < "$f")',
  '    total=$((total + n))', '  else', '    echo "empty: $f" >&2', '  fi', 'done', 'echo "total: $total"'
].join('\n');

(async () => {
  const browser = await puppeteer.launch({
    headless: 'shell',
    executablePath: process.env.AN_SHELL_BIN || undefined,
    args: ['--no-sandbox', '--disable-dev-shm-usage', '--disable-gpu']
  });
  let bad = 0;
  for (const name of ['frontend/index.html', 'web/page.html']) {
    const page = await browser.newPage();
    await page.setViewport({ width: 900, height: 900 });
    await page.goto('file://' + path.join(__dirname, '..', name));
    const faults = await page.evaluate(async (script) => {
      const faults = [];
      const is = (what, got, wanted) => {
        if (got !== wanted) { faults.push(what + ': ' + JSON.stringify(got) + ', not ' + JSON.stringify(wanted)); }
      };
      const host = document.createElement('div');
      host.className = 'turn t-ai';
      host.id = 'script-check';
      host.style.cssText = 'position:fixed;inset:0;z-index:9999;overflow:auto;padding:20px;background:var(--bg,#111)';
      document.body.appendChild(host);
      const run = { id: 'a', role: 'Tool', tool_name: 'run_terminal', body: script, tool: 'total: 12\n(exit code 1)', failed: true };
      const box = toolBox(run);
      box.classList.remove('closed');
      host.appendChild(box);
      const head = '# Count the lines of every script …';
      is('the heading', box.querySelector('.cmd').textContent, head);
      is('the script', box.querySelector('.cmd-text').textContent, script);
      const text = box.querySelector('.cmd-text');
      const line = parseFloat(getComputedStyle(text).lineHeight) || 16;
      if (text.scrollHeight < line * 12) { faults.push('the lines of the script run together: ' + text.scrollHeight + ' px high'); }
      is('one command', toolBox({ ...run, body: 'ls -la' }).querySelector('.cmd').textContent, 'ls -la');
      is('a command with its reason', toolBox({ ...run, body: 'ls -la\nreason: to look' }).querySelector('.cmd').textContent, 'ls -la');
      is('another tool', toolBox({ ...run, tool_name: 'other_tool', body: 'a\nb' }).querySelector('.cmd').textContent.includes('…'), false);

      const half = script.slice(0, script.indexOf('else'));
      const writing = writeBox({ name: 'run_terminal', command: '' });
      host.appendChild(writing.panel);
      putWords(writing.writing, half);
      is('the heading while it is written', headWords(writing.shape, headName({ name: 'run_terminal', command: half }, writing.shape), false), head);
      writing.cmd.textContent = head;
      is('the script while it is written', writing.panel.querySelector('.cmd-text').textContent, half);
      is('the first line alone', headName({ name: 'run_terminal', command: '#!/bin/bash' }, writing.shape), '#!/bin/bash');

      is('a loop', commandHead('for i in 1 2; do\n  echo $i\ndone'), 'for i in 1 2; do …');
      return faults;
    }, SCRIPT);
    if (process.argv[2]) { await page.screenshot({ path: path.join(process.argv[2], name.split('/')[0] + '-script.png') }); }
    faults.forEach((one) => console.log('  ERROR ' + name + ': ' + one));
    bad += faults.length;
    await page.close();
  }
  await browser.close();
  if (bad) { console.log(bad + ' fault(s)'); process.exit(1); }
  console.log('a script reads line by line under a heading that says what it is, on both pages');
})().catch((error) => { console.error(error); process.exit(1); });
