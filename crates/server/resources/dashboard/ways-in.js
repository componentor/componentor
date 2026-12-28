// The choice between a passkey and a password, and showing a password while it's typed. Without this, the forms ask for
// a password.
//
// A form with `data-way` has both: `passkey` or `password` says which one it asks for now, and the styles show only that.
// `passkeys.js` leaves the form alone while it asks for a password. What was typed stays when someone changes their mind,
// because it's the same form.
const canUsePasskeys = Boolean(window.PublicKeyCredential && navigator.credentials);

for (const form of document.querySelectorAll('form[data-way]')) {
  if (!canUsePasskeys) {
    use(form, 'password');
    form.querySelector('.other-way').remove();
    continue;
  }
  use(form, form.dataset.way);
  let hasChosen = false;
  form.addEventListener('submit', () => { hasChosen = true; });
  form.addEventListener('click', (event) => {
    const way = event.target.closest('[data-use]')?.dataset.use;
    if (!way) return;
    hasChosen = true;
    form.querySelector('[role=alert]').textContent = '';
    use(form, way);
    (way === 'password' ? form.elements.password : form.querySelector('button:not([type=button])')).focus();
  });
  // A device without a lock of its own can still use a phone or a key for a passkey, but hardly anyone has one at hand.
  // So the password comes first there, and the passkey is a click away.
  if (form.dataset.way === 'passkey') {
    PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable?.().then((has) => {
      if (!has && !hasChosen) use(form, 'password');
    }, () => {});
  }
}

// Where a password is asked for beside the passkey, not below a button that can't work.
if (!canUsePasskeys && document.querySelector('.or')) {
  document.querySelectorAll('[data-with-passkeys], form[data-passkey]').forEach((part) => part.remove());
  document.querySelector('input[type=password]').form.querySelector('.button-line').classList.replace('button-line', 'button-solid');
}

function use(form, way) {
  form.dataset.way = way;
  // The browser must not ask for a password that nobody sees.
  form.elements.password.required = way === 'password';
}

document.addEventListener('change', ({ target }) => {
  if (target.matches('[data-show]')) show(target, target.checked);
});
// A password manager only keeps what was typed in a password field.
document.addEventListener('submit', ({ target }) => {
  target.querySelectorAll('[data-show]').forEach((box) => show(box, false));
}, true);
// Back from another page: the browser may show this one as it was left.
addEventListener('pageshow', () => document.querySelectorAll('[data-show]').forEach((box) => show(box, box.checked)));

function show(box, visible) {
  box.checked = visible;
  document.getElementById(box.dataset.show).type = visible ? 'text' : 'password';
}
