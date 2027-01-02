if (matchMedia("(prefers-reduced-motion: no-preference)").matches) {
  const PACES = { gentle: (part) => 0.5 - Math.cos(Math.PI * part) / 2, even: (part) => part };
  const seen = new IntersectionObserver((news) => {
    for (const { target, isIntersecting } of news) {
      if (!isIntersecting) continue;
      seen.unobserve(target);
      const start = performance.now();
      const turn = (now) => {
        const part = Math.min(Math.max(now - start, 0) / target.dataset.for / 1000, 1);
        if (part === 1) {
          delete target.dataset.now;
          return;
        }
        target.dataset.now = target.at(PACES[target.dataset.pace]?.(part) ?? 1 - (1 - part) ** 3);
        requestAnimationFrame(turn);
      };
      turn(start);
    }
  });
  for (const one of document.querySelectorAll("[data-count]")) {
    const { count, from = 0 } = one.dataset;
    const [, decimals = ""] = count.split(".");
    // What stands between the digits is that of the whole number, so it's written the same all the way.
    const marks = one.textContent.replace(/[\d-]/g, "");
    const point = one.dataset.point ?? marks.at(-1);
    const group = one.dataset.group ?? (decimals ? marks.slice(0, -1) : marks);
    one.at = (part) => {
      const [whole, rest] = (+from + (count - from) * part).toFixed(decimals.length).split(".");
      return whole.replace(/\B(?=(\d{3})+$)/g, group[0] ?? "") + (rest ? point + rest : "");
    };
    one.dataset.now = one.at(0);
    seen.observe(one);
  }
}
