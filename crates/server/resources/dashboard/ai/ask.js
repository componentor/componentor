// Asks the person whether a tool may do something that isn't only in a draft. It's our own dialog on our own page: what a browser or
// an AI asks is up to them.
const make = (tag, properties = {}, ...inside) => {
  const element = Object.assign(document.createElement(tag), properties);
  element.append(...inside);
  return element;
};

/** One after the other, also when several tools ask at once. */
let last = Promise.resolve();

/** Whether they agree. When nobody waits for the answer any more, the question goes away. */
export function ask(question, signal) {
  last = last.then(() => signal.aborted ? false : show(question, signal));
  return last;
}

function show({ title, text, yes, no }, signal) {
  // Somebody who is typing when it comes has the keyboard on no.
  const dialog = make('dialog', { className: 'dialog', id: 'ai-asks', role: 'alertdialog' }, make(
    'form', { method: 'dialog' },
    make('h2', { id: 'ai-asks-title' }, title),
    make('p', { id: 'ai-asks-text' }, text),
    make('div', { className: 'dialog-end' }, make('button', { className: 'button button-line', value: 'no', autofocus: true }, no), make('button', { className: 'button button-solid', value: 'yes' }, yes)),
  ));
  dialog.setAttribute('aria-labelledby', 'ai-asks-title');
  dialog.setAttribute('aria-describedby', 'ai-asks-text');
  dialog.dataset.stays = '';
  document.body.append(dialog);
  return new Promise((answered) => {
    const stop = () => dialog.close();
    signal.addEventListener('abort', stop);
    dialog.addEventListener('close', () => {
      signal.removeEventListener('abort', stop);
      dialog.remove();
      answered(dialog.returnValue === 'yes' && !signal.aborted);
    });
    dialog.showModal();
  });
}
