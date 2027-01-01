// `at` is the slide that comes first in the row, and between two of them while it moves. Each slide says itself how many places it is
// from its own, so nothing is measured but how far a finger goes.
const calm = matchMedia("(prefers-reduced-motion: reduce)");
for (const track of document.querySelectorAll(".c-carousel > .track")) {
  const slides = [...track.children];
  const count = slides.length;
  const turns = track.nextElementSibling;
  const [halt, dots, back, on] = ["halt", "dots", "back", "on"].map((name) => turns?.querySelector(`.${name}`));
  const data = track.dataset;
  const [moves, speed, every] = [data.moves, data.speed, data.every].map(Number);
  const isEndless = !("ends" in data);
  const waits = {};
  let [at, goal, shown, copies, timer, frame, held] = [0, 0, 1, []];
  const last = () => Math.max(0, count - shown);
  const whole = (number) => ((number % count) + count) % count;
  const place = (position) => {
    at = position;
    const first = Math.floor(at);
    for (const [index, slide] of slides.entries()) {
      const cell = isEndless ? whole(index - first) - (at - first) : index - at;
      slide.style.setProperty("--at", cell - index);
      for (const [turn, set] of copies.entries()) set[index].style.setProperty("--at", cell - index);
    }
  };
  const mark = () => {
    const now = isEndless ? whole(goal) : goal;
    const all = [...dots?.children ?? []];
    const here = Math.min(Math.round(now / moves), all.length - 1);
    for (const [index, dot] of all.entries()) dot.setAttribute("aria-current", index === here);
    for (const [button, isOut] of [[back, goal <= 0], [on, goal >= last()]]) if (button) button.disabled = !isEndless && isOut;
  };
  const plan = () => {
    clearTimeout(timer);
    if (every && !calm.matches && !Object.values(waits).some(Boolean)) timer = setTimeout(() => go(!isEndless && goal >= last() ? 0 : goal + moves), every * 1000);
  };
  const wait = (why, is) => {
    waits[why] = is;
    if (why === "halted") halt?.setAttribute("aria-pressed", is);
    plan();
  };
  const go = (to) => {
    cancelAnimationFrame(frame);
    goal = isEndless ? Math.round(to) : Math.min(Math.max(Math.round(to), 0), last());
    mark();
    waits.moves = true;
    clearTimeout(timer);
    const from = at;
    // It has no element: it's only the clock and the curve that a browser has.
    const run = new Animation(new KeyframeEffect(null, null, { duration: calm.matches ? 0 : speed, easing: "ease", fill: "both" }));
    run.play();
    const step = () => {
      const { progress } = run.effect.getComputedTiming();
      place(from + (goal - from) * progress);
      if (run.playState !== "finished" && progress < 1) {
        frame = requestAnimationFrame(step);
        return;
      }
      if (isEndless) goal = whole(goal);
      place(goal);
      wait("moves", false);
    };
    step();
  };
  const choose = (to) => {
    wait("halted", true);
    go(to);
  };
  const width = () => slides[0].offsetWidth + parseFloat(getComputedStyle(track).columnGap || 0);
  const fit = () => {
    const now = parseFloat(getComputedStyle(track).getPropertyValue("--shown")) || 1;
    if (now === shown && track.classList.contains("is-on")) return;
    shown = now;
    const isStill = !isEndless && count <= shown;
    // While one goes out at one end, the same one can be on its way in at the other.
    const sets = isEndless ? Math.ceil((Math.ceil(shown) + 1) / count) - 1 : 0;
    while (copies.length > sets) for (const copy of copies.pop()) copy.remove();
    while (copies.length < sets) {
      copies.push(slides.map((slide) => {
        const copy = slide.cloneNode(true);
        copy.inert = true;
        copy.ariaHidden = "true";
        for (const one of [copy, ...copy.querySelectorAll("[id], [for]")]) for (const name of ["id", "for"]) one.removeAttribute(name);
        return copy;
      }));
      track.append(...copies.at(-1));
    }
    if (dots) {
      const steps = isStill ? 0 : isEndless ? Math.ceil(count / moves) : Math.ceil(last() / moves) + 1;
      dots.replaceChildren(...Array.from({ length: steps }, (_, index) => {
        const dot = document.createElement("button");
        dot.type = "button";
        dot.ariaLabel = `${data.slide} ${index + 1} / ${steps}`;
        dot.onclick = () => choose(index * moves);
        return dot;
      }));
    }
    turns?.classList.toggle("is-on", !isStill);
    track.classList.add("is-on");
    track.scrollLeft = 0;
    waits.still = isStill;
    if (!isEndless) goal = Math.min(goal, last());
    place(goal);
    mark();
    plan();
  };
  if (halt) halt.onclick = () => wait("halted", !waits.halted);
  if (back) back.onclick = () => choose(goal - moves);
  if (on) on.onclick = () => choose(goal + moves);
  const carousel = track.parentElement;
  if (!("goes" in data)) {
    carousel.addEventListener("pointerenter", ({ pointerType }) => pointerType === "mouse" && wait("pointed", true));
    carousel.addEventListener("pointerleave", () => wait("pointed", false));
  }
  carousel.addEventListener("focusin", ({ target }) => {
    if (target.matches(":focus-visible")) wait("focused", true);
    const index = slides.findIndex((slide) => slide.contains(target));
    const cell = isEndless ? whole(index - goal) : index - goal;
    if (index >= 0 && (cell < 0 || cell + 1 > shown)) go(goal + cell);
  });
  carousel.addEventListener("focusout", () => wait("focused", false));
  track.addEventListener("keydown", (event) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!by || event.target !== track) return;
    event.preventDefault();
    choose(goal + by * moves * way());
  });
  const way = () => getComputedStyle(track).direction === "rtl" ? -1 : 1;
  track.addEventListener("pointerdown", ({ pointerId, clientX, timeStamp, button, isPrimary }) => {
    if (button || !isPrimary || waits.still) return;
    held = { pointerId, x: clientX, since: timeStamp, isMoved: false };
    held.width = width();
    held.way = way();
  });
  addEventListener("pointermove", ({ pointerId, clientX }) => {
    if (held?.pointerId !== pointerId) return;
    const by = clientX - held.x;
    if (!held.isMoved && Math.abs(by) < 5) return;
    if (!held.isMoved) {
      held.isMoved = true;
      cancelAnimationFrame(frame);
      waits.moves = false;
      held.at = at;
      wait("held", true);
      track.classList.add("is-held");
    }
    const to = held.at - by / held.width * held.way;
    place(isEndless ? to : Math.min(Math.max(to, -.25), last() + .25));
  });
  const letGo = (event) => {
    if (held?.pointerId !== event.pointerId) return;
    const { isMoved, x, since, way: to } = held;
    const by = event.clientX - x;
    const from = held.at;
    held = null;
    if (!isMoved) return;
    track.classList.remove("is-held");
    waits.held = false;
    const isFlick = event.type === "pointerup" && event.timeStamp - since < 300 && Math.abs(by) > 20;
    go(isFlick ? Math.round(from) - Math.sign(by) * to * moves : at);
  };
  for (const name of ["pointerup", "pointercancel"]) addEventListener(name, letGo);
  // Whoever has moved the slides didn't press what was under the finger.
  track.addEventListener("click", (event) => {
    if (!wasMoved || !event.detail) return;
    event.preventDefault();
    event.stopPropagation();
  }, true);
  let wasMoved = false;
  track.addEventListener("pointerdown", () => { wasMoved = false; }, true);
  addEventListener("pointerup", () => { wasMoved = Boolean(held?.isMoved); }, true);
  track.addEventListener("dragstart", (event) => event.preventDefault());
  document.addEventListener("visibilitychange", () => wait("away", document.hidden));
  calm.addEventListener("change", plan);
  new IntersectionObserver((news) => {
    const { isIntersecting } = news.at(-1);
    // Those beside the window are wanted soon, and a browser can't know that.
    if (isIntersecting) for (const one of track.querySelectorAll("[loading]")) one.loading = "eager";
    wait("unseen", !isIntersecting);
  }).observe(track);
  waits.unseen = true;
  new ResizeObserver(fit).observe(track);
  fit();
}
