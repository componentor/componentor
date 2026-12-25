// Runs before the first paint. Tells the stylesheet that scripts work, and that a visitor who came
// from another page here already has the header, so it shouldn't make an entrance again.
document.documentElement.classList.add('js');
addEventListener('pagereveal', (event) => {
  if (event.viewTransition) document.documentElement.classList.add('from-here');
});
