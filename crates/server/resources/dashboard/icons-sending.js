// Bringing icons where one is chosen, for an item of a menu and for an element of a page. They go to the icon sets of the site
// like any others, and can be chosen as soon as they're there. The part of the page for it is `where_chosen` in `icons/parts.html`.

const $ = (selector, root) => root.querySelector(selector);

/** What came of it: what is in the sets now, and beside that what was left out. Only when nothing came in is it a problem. */
export function say(place, { text = '', left_out: leftOut, is_problem: isProblem = false } = {}) {
  const said = $('[data-icons-said]', place);
  const [came, but] = said.children;
  came.textContent = text;
  came.classList.toggle('error', isProblem);
  but.hidden = !leftOut;
  $('span', but).textContent = leftOut ?? '';
}

/** Send files with icons, and say what came of them. Gives the id of the set, when it was one. `inTurn` is for a page where
 * things are sent one after the other. */
export async function bring(place, files, inTurn = (send) => send()) {
  const { reading, failed } = $('[data-icons-said]', place).dataset;
  const fields = new FormData();
  for (const file of files) fields.append('files[]', file);
  say(place, { text: reading });
  const { set } = await inTurn(async () => {
    const answer = await fetch('/dashboard/icons/add', { method: 'POST', body: fields, headers: { accept: 'application/json' } }).catch(() => null);
    const isSaid = answer?.ok && answer.headers.get('content-type')?.includes('json');
    const came = isSaid ? await answer.json() : { text: failed, is_problem: true };
    say(place, came);
    return came;
  });
  return set;
}
