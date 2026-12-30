// A field for a color: its code, and beside it the color itself, which opens what the browser has to choose one with. The code is what
// is stored, so what is chosen is written there.
const CODE = /^#(?:[\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/i;
const pickerOf = (input) => input.parentElement.querySelector('[data-picker]');

/** Show the color that the code in `input` is. Without one it's empty, because a browser would show black. */
export function showColor(input) {
  const picker = pickerOf(input);
  const code = input.value.trim();
  const isColor = CODE.test(code);
  picker.classList.toggle('is-none', !isColor);
  const digits = code.length < 6 ? [...code.slice(1, 4)].map((one) => one + one).join('') : code.slice(1, 7);
  if (isColor) picker.value = `#${digits.toLowerCase()}`;
}

// Before anybody else hears of it, so that the code is there when they look.
for (const type of ['input', 'change']) {
  document.addEventListener(type, ({ target }) => {
    if (target.matches?.('.color-field > [data-picker]')) {
      const input = target.parentElement.querySelector('.input');
      input.value = target.value;
      showColor(input);
    } else if (target.matches?.('.color-field > .input')) showColor(target);
  }, { capture: true });
}
