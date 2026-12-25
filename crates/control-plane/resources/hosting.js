// Says how it goes with a site, without anybody asking again: the server answers when something has changed, and then
// the page is loaded once more. Without this there is a link to press.
const waits = document.querySelector('[data-follow]');
if (waits) follow(waits.dataset.follow);

async function follow(address) {
  for (;;) {
    try {
      const reply = await fetch(address, { headers: { 'x-by-itself': 'true' } });
      // Someone who isn't signed in any more was sent to another page.
      if (reply.status === 200 || reply.redirected) return location.reload();
      if (reply.status !== 204) throw new Error(reply.status);
    } catch {
      await new Promise((next) => { setTimeout(next, 5000); });
    }
  }
}
