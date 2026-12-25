// Motion that needs a script: the hero's sequence, light that follows the pointer, and rest for
// anything out of sight. Without scripts the pages are complete and still.
const root = document.documentElement;
const still = matchMedia('(prefers-reduced-motion: reduce)');

/* The hero: someone asks, the site changes piece by piece, and undo takes it back. */
const stage = document.querySelector('[data-stage]');
if (stage) {
  const undo = stage.querySelector('[data-undo]');
  const play = stage.querySelector('[data-play]');
  // Each step adds a class, and the stylesheet does the moving. Times are the wait before a step.
  const steps = [
    [900, 'is-asked'], [1600, 'is-opened'], [900, 'is-changed-hours'], [1200, 'is-noticed'],
    [1000, 'is-logged'], [3600, 'is-pressing'], [900, 'is-undone'], [4200, null],
  ];
  const names = steps.map(([, name]) => name).filter(Boolean);
  let next = 0;
  let timer = 0;
  let due = 0;
  let left = steps[0][0];
  let wanted = !still.matches;
  let visible = false;

  // Starts the wait for the next step, or keeps what is left of it while nobody can see the stage.
  const run = () => {
    if (timer) left = Math.max(0, due - performance.now());
    clearTimeout(timer);
    timer = 0;
    if (!wanted || !visible || document.hidden) return;
    due = performance.now() + left;
    timer = setTimeout(() => {
      timer = 0;
      const [, name] = steps[next];
      if (name) stage.classList.add(name);
      else stage.classList.remove(...names);
      next = (next + 1) % steps.length;
      left = steps[next][0];
      run();
    }, left);
  };
  const want = (value) => {
    wanted = value;
    root.classList.toggle('is-paused', !value);
    run();
  };
  const finish = () => {
    stage.classList.add(...names.slice(0, 5));
    stage.classList.remove('is-pressing');
    next = 5;
  };

  if (still.matches) finish();
  still.addEventListener('change', () => {
    want(!still.matches);
    if (still.matches) finish();
  });
  play.addEventListener('click', () => want(!wanted));
  undo.addEventListener('click', () => {
    // The visitor takes over: stop the sequence, and announce what the button did.
    const undone = !stage.classList.contains('is-undone');
    want(false);
    stage.querySelector('[data-status]').setAttribute('aria-live', 'polite');
    finish();
    stage.classList.toggle('is-undone', undone);
    // Play goes on from here: to the undo, or back to the start.
    next = undone ? 7 : 5;
    left = 600;
  });
  document.addEventListener('visibilitychange', run);
  new IntersectionObserver((entries) => {
    visible = entries.at(-1).isIntersecting;
    run();
  }, { threshold: 0.25 }).observe(stage);
}

/* Continuous motion rests while it is out of sight. */
const rest = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) target.classList.toggle('is-near', isIntersecting);
});
for (const element of document.querySelectorAll('[data-loop]')) rest.observe(element);

/* Browsers without scroll timelines play each entrance once, when it comes into view. */
if (!CSS.supports('animation-timeline: view()')) {
  // What starts outside a box that clips it is never seen there, so its container is watched instead.
  const watched = new Map();
  const arrive = new IntersectionObserver((entries) => {
    for (const { target, isIntersecting } of entries) {
      if (!isIntersecting) continue;
      for (const element of watched.get(target)) element.classList.add('is-in');
      arrive.unobserve(target);
    }
  }, { rootMargin: '0px 0px -12% 0px' });
  for (const element of document.querySelectorAll('.in')) {
    const seen = element.matches('.in-fly, .in-sun') ? element.parentElement : element;
    watched.set(seen, [...(watched.get(seen) ?? []), element]);
    arrive.observe(seen);
  }
}

/* Light under the pointer. */
if (matchMedia('(hover: hover)').matches) {
  const follow = document.querySelector('[data-follow]');
  const hero = follow?.closest('.hero');
  document.addEventListener('pointermove', (event) => {
    const lit = event.target.closest('.button, .ui, .doors li, .flow li');
    if (lit) {
      const box = lit.getBoundingClientRect();
      lit.style.setProperty('--x', `${event.clientX - box.left}px`);
      lit.style.setProperty('--y', `${event.clientY - box.top}px`);
    }
    if (hero?.contains(event.target) && !still.matches && !root.classList.contains('is-paused')) {
      const box = follow.parentElement.getBoundingClientRect();
      follow.style.transform = `translate(${event.clientX - box.left}px, ${event.clientY - box.top}px)`;
      const chat = stage?.querySelector('.chat');
      if (chat) chat.style.translate = `${(event.clientX / innerWidth - 0.5) * -14}px ${(event.clientY / innerHeight - 0.5) * -10}px`;
    }
  }, { passive: true });
}

const menu = document.getElementById('menu');
menu?.addEventListener('click', (event) => {
  if (event.target.closest('a')) menu.hidePopover();
});
