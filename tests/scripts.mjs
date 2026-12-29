// Does every script of the pages parse? `node tests/scripts.mjs` from the top folder.
// The tests in Rust do not read them, and one wrong word leaves a whole part of the page away.
import { readFileSync, readdirSync } from 'node:fs';
import { Script } from 'node:vm';

const all = readdirSync('frontend').filter(name => name.endsWith('.js')).map(name => ['frontend/' + name, readFileSync('frontend/' + name, 'utf8')]);
for (const page of ['frontend/index.html', 'web/page.html']) {
  const text = readFileSync(page, 'utf8');
  for (const one of text.matchAll(/<script(?![^>]*\bsrc=)([^>]*)>([\s\S]*?)<\/script>/g)) {
    if (!one[1].includes('type=') || one[1].includes('javascript')) {
      all.push([page + ' from line ' + text.slice(0, one.index).split('\n').length, one[2]]);
    }
  }
}
let bad = 0;
for (const [name, text] of all) {
  try { new Script(text, { filename: name }); } catch (fault) { bad++; console.error(name + ': ' + String(fault.stack).split('\n').slice(0, 5).join('\n')); }
}
console.log(all.length + ' scripts, ' + bad + ' that do not parse');
process.exit(bad || all.length < 20 ? 1 : 0);
