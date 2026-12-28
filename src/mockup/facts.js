// What a look at a board reports beside the picture: faults that are easy to miss in it, and that a
// model without eyes would not know of at all. It is run in the page by viewpage.py, which wants a list.
const out = [];
const wide = innerWidth, high = innerHeight;
const says = node => {
  const text = (node.innerText || node.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 40);
  const name = node.tagName.toLowerCase() + (typeof node.className === 'string' && node.className.trim() ? '.' + node.className.trim().split(/\s+/)[0] : '');
  return '<' + name + '>' + (text ? ' "' + text + '"' : '');
};
const seen = node => {
  const box = node.getBoundingClientRect(), look = getComputedStyle(node);
  return box.width > 0 && box.height > 0 && look.visibility !== 'hidden' && +look.opacity > 0.05;
};
const own = node => Array.from(node.childNodes).some(one => one.nodeType === 3 && one.textContent.trim());
const parts = colour => {
  const found = /^rgba?\(([^)]+)\)$/.exec(colour);
  if (!found) { return null; }
  const list = found[1].split(/[ ,/]+/).filter(Boolean).map(Number);
  return { c: list.slice(0, 3), a: list.length > 3 ? list[3] : 1 };
};
const all = Array.from(document.body ? document.body.querySelectorAll('*') : []).filter(node => !node.closest('svg,script,style,template')).slice(0, 4000);
const page = document.scrollingElement || document.documentElement;

if (page.scrollWidth > wide + 1) {
  let worst = null, far = wide + 1;
  for (const node of all) {
    const right = node.getBoundingClientRect().right;
    if (right > far && seen(node)) { far = right; worst = node; }
  }
  out.push('The page is ' + (page.scrollWidth - wide) + ' pixels wider than the board and scrolls sideways' + (worst ? '; ' + says(worst) + ' reaches furthest' : '') + '.');
}
if (page.scrollHeight > high + 1) {
  out.push('The content is ' + page.scrollHeight + ' pixels tall; the lowest ' + (page.scrollHeight - high) + ' are seen only by scrolling in the board.');
}
// A board that is far larger than what stands in it. A coloured part and a picture count as content, the ground of the page does not.
const bare = colour => { const found = parts(colour); return !found || found.a === 0; };
const filled = document.querySelector('canvas,video') ? [] : (document.body ? [document.body].concat(all) : []).concat(Array.from(document.querySelectorAll('svg'))).map(node => {
  if (!seen(node)) { return null; }
  const box = node.getBoundingClientRect(), look = getComputedStyle(node);
  const drawn = /^(img|svg|input|button|select|textarea|hr)$/i.test(node.tagName) || look.backgroundImage !== 'none' || !bare(look.backgroundColor) || parseFloat(look.borderTopWidth) > 0;
  if (drawn && node !== document.body && !(box.width >= wide * 0.95 && box.height >= high * 0.95)) { return box; }
  if (!own(node)) { return null; }
  // The letters themselves, for their block is as wide as the page.
  const letters = Array.from(node.childNodes).filter(one => one.nodeType === 3 && one.textContent.trim()).map(one => { const range = document.createRange(); range.selectNodeContents(one); return range.getBoundingClientRect(); });
  const left = Math.min(...letters.map(one => one.left)), top = Math.min(...letters.map(one => one.top));
  return { left, top, right: Math.max(...letters.map(one => one.right)), bottom: Math.max(...letters.map(one => one.bottom)) };
}).filter(Boolean);
if (filled.length) {
  const left = Math.min(...filled.map(box => box.left)), right = Math.max(...filled.map(box => box.right));
  const top = Math.min(...filled.map(box => box.top)), low = Math.max(...filled.map(box => box.bottom));
  const w = Math.ceil(right - left), h = Math.ceil(low - top);
  if (w * h < wide * high * 0.22 && w < wide * 0.7) {
    out.push('Most of the board is empty: its content takes ' + w + ' by ' + h + ' of ' + wide + ' by ' + high + ' pixels. Unless that is meant, make the board smaller with mockup_canvas: width ' + Math.max(160, w + 64) + ', height ' + Math.max(100, h + 64) + '.');
  }
}
const cut = [], faint = [], small = [];
const light = c => {
  const [r, g, b] = c.map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
// The plain colour behind a text, or nothing where a picture, a gradient or something half seen through is behind it.
const ground = node => {
  for (let one = node; one; one = one.parentElement) {
    const look = getComputedStyle(one);
    if (look.backgroundImage !== 'none' || (one !== node && look.position === 'absolute' && parts(look.backgroundColor)?.a === 0)) { return null; }
    if (+look.opacity < 1) { return null; }
    const here = parts(look.backgroundColor);
    if (!here) { return null; }
    if (here.a === 1) { return here.c; }
    if (here.a > 0) { return null; }
  }
  return [255, 255, 255];
};
for (const node of all) {
  if (!own(node) || !seen(node)) { continue; }
  const look = getComputedStyle(node), size = parseFloat(look.fontSize);
  const hides = value => value === 'hidden' || value === 'clip';
  if (look.textOverflow !== 'ellipsis' && !look.webkitLineClamp?.match(/\d/) &&
      ((hides(look.overflowX) && node.scrollWidth > node.clientWidth + 2) || (hides(look.overflowY) && node.scrollHeight > node.clientHeight + 4))) { cut.push(node); }
  if (size < 10) { small.push(node); }
  const ink = parts(look.color), back = ink && ink.a === 1 ? ground(node) : null;
  if (back) {
    const [a, b] = [light(ink.c), light(back)].sort((x, y) => y - x);
    const ratio = (a + 0.05) / (b + 0.05);
    if (ratio < (size >= 24 || (size >= 18.6 && +look.fontWeight >= 700) ? 2.6 : 3.6)) { faint.push([node, ratio]); }
  }
}
const some = (list, name) => list.slice(0, 3).map(name).join('; ') + (list.length > 3 ? '; and ' + (list.length - 3) + ' more' : '');
if (cut.length) { out.push('Text is cut off in ' + some(cut, says) + '.'); }
if (faint.length) { out.push('Text is hard to read on its ground: ' + some(faint, ([node, ratio]) => says(node) + ' (contrast ' + ratio.toFixed(1) + ')') + '.'); }
if (small.length) { out.push(small.length + (small.length === 1 ? ' text is' : ' texts are') + ' smaller than 10 pixels, such as ' + says(small[0]) + '.'); }
return out;
