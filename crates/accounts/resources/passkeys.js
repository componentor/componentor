// Passkeys, which browsers only offer to scripts. The server says what to ask the device, and the
// device's answer goes back as an ordinary form. Everything else on these pages works without this.
//
// A form has `data-passkey` with the address to ask, a field `reply` for the answer, and an element with the
// role `alert`. Pages in other languages than English give their own words in `data-passkey-texts`, as JSON
// with the names in `texts`.
//
// A form that can be sent without a passkey too says in `data-way` whether it's asked for one now: `passkey`, or
// another word. The page changes that, and says what to do where there are no passkeys.
const texts = {
  NotAllowedError: 'Nothing was chosen, or it took too long. Please try again.',
  InvalidStateError: 'This device already has a passkey for your account.',
  SecurityError: 'Passkeys don’t work at this address.',
  unsupported: 'This browser can’t use passkeys. Please use another way.',
  other: 'That didn’t work. Please try again in a moment.',
};
const forms = document.querySelectorAll('form[data-passkey]');

if (window.PublicKeyCredential && navigator.credentials) {
  forms.forEach(ready);
  // Back from another page: the browser may show this one as it was left.
  addEventListener('pageshow', () => forms.forEach((form) => wait(form, false)));
} else {
  forms.forEach((form) => form.dataset.way || tell(form, say(form, 'unsupported')));
}

function ready(form) {
  wait(form, false);
  form.addEventListener('submit', async (event) => {
    if ((form.dataset.way ?? 'passkey') !== 'passkey') return;
    event.preventDefault();
    tell(form, '');
    wait(form, true);
    try {
      const answer = await fetch(form.dataset.passkey, { method: 'POST', body: new URLSearchParams(new FormData(form)) });
      if (!answer.ok) throw new Error(answer.status);
      const { go, problem, publicKey } = await answer.json();
      if (go) return void location.assign(go);
      if (problem) return stop(form, problem);
      form.elements.reply.value = JSON.stringify(await ask(publicKey));
      form.submit();
    } catch (error) {
      stop(form, say(form, error.name) || say(form, 'other'));
    }
  });
}

function say(form, name) {
  return { ...texts, ...JSON.parse(form.dataset.passkeyTexts ?? '{}') }[name];
}

/* Browsers want bytes where JSON has text. */
async function ask(options) {
  options.challenge = bytes(options.challenge);
  for (const one of [...(options.allowCredentials || []), ...(options.excludeCredentials || [])]) one.id = bytes(one.id);
  const isNew = Boolean(options.user);
  if (isNew) options.user.id = bytes(options.user.id);
  const made = await navigator.credentials[isNew ? 'create' : 'get']({ publicKey: options });
  const response = { clientDataJSON: text(made.response.clientDataJSON) };
  if (isNew) {
    response.attestationObject = text(made.response.attestationObject);
  } else {
    response.authenticatorData = text(made.response.authenticatorData);
    response.signature = text(made.response.signature);
    response.userHandle = made.response.userHandle ? text(made.response.userHandle) : null;
  }
  return { id: made.id, rawId: text(made.rawId), type: made.type, response };
}

function bytes(base64) {
  return Uint8Array.from(atob(base64.replace(/-/g, '+').replace(/_/g, '/')), (letter) => letter.charCodeAt(0));
}

function text(buffer) {
  const letters = Array.from(new Uint8Array(buffer), (byte) => String.fromCharCode(byte)).join('');
  return btoa(letters).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function stop(form, problem) {
  wait(form, false);
  tell(form, problem);
}

function wait(form, busy) {
  form.querySelector('button:not([type=button])').disabled = busy;
}

function tell(form, problem) {
  form.querySelector('[role=alert]').textContent = problem;
}
