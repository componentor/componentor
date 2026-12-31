if (matchMedia("(prefers-reduced-motion: no-preference)").matches) {
  const all = document.querySelectorAll(".m-seen:not(.m-each, .m-rows), .m-each > *, .m-rows > :is(ul, ol) > *");
  const seen = new IntersectionObserver((news) => {
    const turns = new Map();
    for (const { target, isIntersecting } of news) {
      if (!isIntersecting) continue;
      seen.unobserve(target);
      const { parentElement: holder } = target;
      const turn = turns.get(holder) ?? 0;
      if (holder.matches(".m-each, .m-rows > *")) turns.set(holder, turn + 1);
      target.style.setProperty("--n", Math.min(turn, 7));
      target.classList.replace("m-waits", "m-plays");
    }
  });
  for (const one of [...all].filter((one) => one.getBoundingClientRect().top >= innerHeight)) {
    seen.observe(one);
    one.classList.add("m-waits");
  }
}
