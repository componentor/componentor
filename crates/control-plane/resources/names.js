// Says whether a site name is free while someone types. The server says it, in the same words as after "Reserve", and
// that button works without this.
const form = document.querySelector('form[data-check]');
const answer = document.getElementById('answer');
let latest;
let soon;

form.elements.name.addEventListener('input', ask);
// Its ideas are for the account that is chosen.
form.addEventListener('change', (event) => {
  if (event.target.name === 'account') ask();
});

function ask() {
  // What it says is about what was there before. Also an answer that is still on its way.
  latest?.abort();
  clearTimeout(soon);
  answer.replaceChildren();
  if (!form.elements.name.value.trim()) return;
  latest = new AbortController();
  // Not at every key: only so many checks are allowed in a minute.
  soon = setTimeout(check, 300, latest.signal);
}

async function check(signal) {
  let text;
  try {
    const reply = await fetch(form.dataset.check, { method: 'POST', body: new URLSearchParams(new FormData(form)), signal });
    // Someone who isn't signed in any more was sent to another page.
    if (!reply.ok || reply.redirected) throw new Error(reply.status);
    text = await reply.text();
  } catch {
    if (!signal.aborted) answer.textContent = form.dataset.unknown;
    return;
  }
  if (!signal.aborted) answer.innerHTML = text;
}
