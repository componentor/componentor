// Copies the commands in the guide. Without scripts there are no such buttons, and one click on a command selects all of it.
const text = document.querySelector('[data-guide]');
const said = document.getElementById('guide-said');
let last;

for (const button of text.querySelectorAll('button[data-copy]')) {
  const code = button.parentElement.querySelector('code');
  const label = button.querySelector('span');
  const name = label.textContent;
  button.hidden = false;
  button.addEventListener('click', async () => {
    let answer = text.dataset.copied;
    try {
      await navigator.clipboard.writeText(code.textContent);
    } catch {
      getSelection().selectAllChildren(code);
      answer = text.dataset.selected;
    }
    // Only the one that was copied last says so, because that's what is pasted.
    last?.();
    last = () => { label.textContent = name; };
    label.textContent = answer;
    // Emptied first, or a screen reader says nothing the second time.
    said.textContent = '';
    requestAnimationFrame(() => { said.textContent = answer; });
  });
}
