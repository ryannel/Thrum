// The search of the book. Its index is one file of this site, fetched when somebody first turns to the box.
const box = document.querySelector('.search input');
const list = document.querySelector('.found');
const root = document.querySelector('.search').dataset.root;
let index;

const words = text => text.toLowerCase().match(/[\p{L}\p{N}_]+/gu) ?? [];
const load = () => (index ??= fetch(`${root}search.json`).then(reply => {
  if (!reply.ok) throw Error(reply.status);
  return reply.json();
}).catch(() => { index = undefined; return null; }));

// Every word asked for has to be in a section. One in the heading counts most, then a whole word, then a part of one.
function score(section, asked) {
  const [, , chapter, heading, text] = section;
  const [name, title, body] = [chapter, heading, text].map(part => part.toLowerCase());
  let sum = 0;
  for (const word of asked) {
    const at = body.indexOf(word);
    const here = title.includes(word) ? 12 : name.includes(word) ? 5 : 0;
    if (!here && at < 0) return 0;
    const whole = at >= 0 && !/[\p{L}\p{N}_]/u.test(body[at + word.length] ?? ' ') && !/[\p{L}\p{N}_]/u.test(body[at - 1] ?? ' ');
    sum += here + (whole ? 3 : at >= 0 ? 1 : 0) + Math.min(3, body.split(word).length - 1) / 2;
  }
  if (title === asked.join(' ')) sum += 20;
  return sum;
}

function excerpt(text, asked) {
  const at = Math.max(0, text.toLowerCase().indexOf(asked[0]));
  const from = at < 50 ? 0 : text.indexOf(' ', at - 50) + 1;
  return `${from ? '… ' : ''}${text.slice(from, from + 130).trim()} …`;
}

function marked(text, asked) {
  const line = document.createElement('span');
  const any = new RegExp(`(${asked.map(word => word.replace(/[^\p{L}\p{N}_]/gu, '')).join('|')})`, 'giu');
  text.split(any).forEach((part, at) => {
    if (at % 2) line.append(Object.assign(document.createElement('mark'), { textContent: part }));
    else line.append(part);
  });
  return line;
}

async function search() {
  const typed = box.value, asked = [...new Set(words(typed))];
  if (!asked.length) return list.replaceChildren();
  const sections = await load();
  if (box.value !== typed) return;
  if (!sections) return list.replaceChildren(Object.assign(document.createElement('li'), { textContent: 'The search could not be fetched. Try again in a moment.' }));
  const best = sections.map(section => [score(section, asked), section]).filter(([points]) => points > 0)
    .sort((a, b) => b[0] - a[0]).slice(0, 12);
  list.replaceChildren(...best.map(([, [page, anchor, chapter, heading, text]]) => {
    const link = document.createElement('a');
    link.href = `${root}${page}${anchor ? `#${anchor}` : ''}`;
    link.append(Object.assign(document.createElement('strong'), { textContent: heading }),
      ...(heading === chapter ? [] : [Object.assign(document.createElement('span'), { textContent: `${chapter}. ` })]),
      marked(excerpt(text, asked), asked));
    const item = document.createElement('li');
    item.append(link);
    return item;
  }));
  if (!best.length) list.replaceChildren(Object.assign(document.createElement('li'), { textContent: `The book has nothing about “${typed.trim()}”.` }));
}

box.addEventListener('focus', load, { once: true });
box.addEventListener('input', search);
box.addEventListener('keydown', event => {
  if (event.key === 'Escape') { box.value = ''; search(); }
  if (event.key === 'ArrowDown') { list.querySelector('a')?.focus(); event.preventDefault(); }
});
list.addEventListener('keydown', event => {
  const step = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[event.key];
  if (!step) return;
  event.preventDefault();
  (event.target.closest('li')[step]?.querySelector('a') ?? (event.key === 'ArrowUp' ? box : event.target)).focus();
});
addEventListener('keydown', event => {
  if (event.key === '/' && !/^(INPUT|TEXTAREA)$/.test(document.activeElement.tagName)) { box.focus(); event.preventDefault(); }
});
// On a wide screen the contents stand open beside the page.
const contents = document.querySelector('.contents details');
const wide = matchMedia('(min-width: 62rem)');
const open = () => { contents.open = wide.matches; };
wide.addEventListener('change', open);
open();
const nav = document.querySelector('.contents'), here = nav.querySelector('[aria-current]');
if (wide.matches && here) nav.scrollTop = here.offsetTop - nav.clientHeight / 2;
