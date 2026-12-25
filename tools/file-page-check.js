// The page of an html file in the side bar, checked in both pages of the program with no engine behind it: showMadePage and
// the storage it gives a file.
//
// What is checked: a file that reads localStorage before it draws is drawn all the same, for its frame has no storage of
// its own and the reading stopped its script; what it stores can be read again while it is shown; it reaches neither the
// storage nor the document of the program; its html tag and title count as before; a bare piece of html is shown too; and
// a link to a place in the file still goes there.
//
//   node file-page-check.js        AN_PAGE=web/page.html node file-page-check.js
//   AN_FILE=<file.html> shows that file too and asks for a canvas that is drawn on; AN_OUT=<folder> keeps pictures
const fs = require('fs');
const path = require('path');
const puppeteer = require('puppeteer');

const PAGES = process.env.AN_PAGE
  ? [{ name: 'the page named', file: path.resolve(path.join(__dirname, '..'), process.env.AN_PAGE) }]
  : [
    { name: 'the window', file: path.join(__dirname, '..', 'frontend', 'index.html') },
    { name: 'the browser page', file: path.join(__dirname, '..', 'web', 'page.html') }
  ];
const shell = process.env.AN_SHELL_BIN || '';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const GAME = `<!-- a game --><!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8"><title>A game</title></head><body>
<canvas id="game" width="60" height="40"></canvas><script>
'use strict';
const best = +(localStorage.getItem('best') || 7);
localStorage.setItem('best', best + 1); localStorage.level = 3; sessionStorage.setItem('turn', 'one'); document.cookie = 'a=b';
const ctx = document.getElementById('game').getContext('2d'); ctx.fillStyle = '#f00'; ctx.fillRect(0, 0, 60, 40);
<\/script><p style="height:3000px"><a href="#below">below</a></p><p id="below">Below</p></body></html>`;
const FILES = { '/game.html': GAME, '/old.html': '<p>No first line</p><script>localStorage.x = 1; document.title = "ran";<\/script>' };
if (process.env.AN_FILE) { FILES['/given.html'] = fs.readFileSync(process.env.AN_FILE, 'utf8'); }

function bridges(files) {
  if (window !== window.top) { return; }
  const answer = (value) => Promise.resolve({ ok: true, json: () => Promise.resolve(value), text: () => Promise.resolve(String(value)) });
  window.fetch = (url) => answer(files[String(url)] || { ok: true });
  window.__TAURI__ = { core: { invoke: () => new Promise(() => {}) }, event: { listen: () => Promise.resolve(() => {}) } };
}

// How many of the points of the first canvas have been drawn on, out of a hundred.
function drawnOn() {
  const canvas = document.querySelector('canvas');
  if (!canvas) { return -1; }
  const held = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
  let drawn = 0;
  for (let n = 3; n < held.length; n += 4) { if (held[n]) { drawn++; } }
  return Math.round(400 * drawn / held.length);
}

async function main() {
  let trouble = 0;
  const browser = await puppeteer.launch({ headless: 'shell', executablePath: shell || undefined,
    args: ['--no-sandbox', '--disable-setuid-sandbox', '--disable-dev-shm-usage', '--disable-gpu'] });
  try {
    for (const [face, one] of PAGES.entries()) {
      const page = await browser.newPage();
      await page.setViewport({ width: 1400, height: 820 });
      const is = (good, what, got) => { if (!good) { trouble++; console.log('  ERROR ' + one.name + ': ' + what + ' ' + JSON.stringify(got)); } };
      await page.evaluateOnNewDocument(bridges, FILES);
      await page.goto('file://' + one.file, { waitUntil: 'domcontentloaded' });
      await sleep(700);
      await page.evaluate(() => { localStorage.setItem('kept', 'by the program'); });
      const show = async (url) => {
        await page.evaluate((url) => {
          const id = window.autumnOpenSidebarFile(url.slice(1));
          const pane = window.autumnSidebar.find((record) => record.id === id).pane;
          const body = document.createElement('div');
          body.id = 'under-check'; body.style.cssText = 'height:640px;display:flex;flex-direction:column';
          const before = document.getElementById('under-check'); if (before) { before.remove(); }
          pane.appendChild(body); showMadePage(body, url);
        }, url);
        await sleep(900);
        return (await page.waitForSelector('#under-check iframe')).contentFrame();
      };

      let file = await show('/game.html');
      is(await file.evaluate(drawnOn) === 100, 'a file that reads its storage first is drawn', await file.evaluate(drawnOn));
      const kept = await file.evaluate(() => {
        const reach = (what) => { try { return String(what()); } catch (e) { return e.name; } };
        return { best: reach(() => localStorage.getItem('best')), level: reach(() => localStorage.level), length: reach(() => localStorage.length),
          keys: reach(() => Object.keys(localStorage)), turn: reach(() => sessionStorage.turn), cookie: reach(() => document.cookie),
          other: reach(() => localStorage.getItem('kept')), above: reach(() => parent.document.title), origin: String(origin),
          mode: document.compatMode, lang: document.documentElement.lang, title: document.title };
      });
      is(kept.best === '8' && kept.level === '3' && kept.length === '2' && kept.keys === 'best,level' && kept.turn === 'one' && kept.cookie === 'a=b', 'what it stores is there again', kept);
      is(kept.other === 'null' && kept.above === 'SecurityError' && kept.origin === 'null', 'it does not reach the program', kept);
      is(kept.mode === 'CSS1Compat' && kept.lang === 'fr' && kept.title === 'A game', 'the html tag and the title of the file count', kept);
      await file.evaluate(() => document.querySelector('a').click()); await sleep(900);
      const at = await file.evaluate(() => scrollY).catch((e) => e.message);
      is(at > 1000, 'a link to a place in the file goes there', at);

      file = await show('/old.html');
      const old = await file.evaluate(() => [document.title, document.querySelector('p').textContent]);
      is(old.join() === 'ran,No first line', 'a bare piece of html is shown too', old);

      if (process.env.AN_FILE) {
        file = await show('/given.html');
        is(await file.evaluate(drawnOn) > 0, 'the file given is drawn', await file.evaluate(drawnOn));
        if (process.env.AN_OUT) { await page.screenshot({ path: process.env.AN_OUT + '/file-page-' + face + '.png' }); }
      }
      is(await page.evaluate(() => localStorage.getItem('best')) === null, 'nothing of a file is left with the program', '');
      await page.close();
    }
  } finally { await browser.close(); }
  if (trouble) { throw new Error(trouble + ' fault(s) across ' + PAGES.length + ' faces'); }
  console.log('an html file is drawn in the side bar with a storage of its own');
}

main().catch((e) => { console.error(e.stack || String(e)); process.exit(1); });
