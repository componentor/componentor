const calm = matchMedia("(prefers-reduced-motion: reduce)");
for (const film of document.querySelectorAll(".b-film")) {
  const holder = film.closest(".b-on");
  const [ask, stop] = [".b-ask", ".b-stop"].map((name) => holder.querySelector(`:scope > ${name}`));
  const from = Number(film.dataset.from ?? 0);
  const to = Number(film.dataset.to ?? Infinity);
  const plays = (one) => one.classList.add("b-plays");
  if (film.play) {
    let isSeen = false;
    const act = () => isSeen && !stop.checked && !calm.matches ? film.play().catch(() => {}) : film.pause();
    // WebKit starts it again by itself when it's stopped while it jumps to its beginning.
    film.onplay = act;
    film.onloadedmetadata = () => film.currentTime = from;
    film.ontimeupdate = () => film.currentTime >= to || film.currentTime + .1 < from ? film.currentTime = from : film.paused || plays(film);
    film.onended = () => {
      film.currentTime = from;
      act();
    };
    stop.addEventListener("change", act);
    calm.addEventListener("change", act);
    new IntersectionObserver((news) => {
      isSeen = news.at(-1).isIntersecting;
      act();
    }).observe(film);
    continue;
  }
  const show = (isAsked) => {
    stop.checked = false;
    ask.classList.remove("is-on");
    const frame = document.createElement("iframe");
    const { origin } = new URL(film.dataset.src);
    const isTube = origin.includes("youtube");
    const say = (what) => frame.contentWindow?.postMessage(JSON.stringify(what), origin);
    const tell = (name, value) => say(isTube ? { event: "command", func: name + (value === undefined ? "Video" : "To"), args: value === undefined ? [] : [value, true] } : { method: value === undefined ? name : "setCurrentTime", value });
    addEventListener("message", ({ source, data }) => {
      if (source !== frame.contentWindow) return;
      const { info, data: more } = typeof data === "string" ? JSON.parse(data) : data;
      const time = info?.currentTime ?? more?.seconds;
      if (time >= to || info?.playerState === 0) tell("seek", from);
    });
    frame.onload = () => {
      say(isTube ? { event: "listening" } : { method: "addEventListener", value: "timeupdate" });
      plays(frame);
      if (isAsked) stop.focus();
    };
    stop.addEventListener("change", () => tell(stop.checked ? "pause" : "play"));
    frame.tabIndex = -1;
    if (!isAsked) frame.loading = "lazy";
    frame.allow = "autoplay";
    frame.referrerPolicy = "strict-origin-when-cross-origin";
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin");
    frame.src = film.dataset.src;
    film.append(frame);
  };
  const start = () => show(true);
  // One that is only for another width isn't there, and neither is its button. A phone that is turned has another width.
  new ResizeObserver(() => {
    if (!film.getClientRects().length) {
      film.replaceChildren();
      if (ask.onclick === start) ask.classList.remove("is-on");
    } else if (!film.firstChild) {
      ask.onclick = start;
      if ("byItself" in film.dataset && !stop.checked && !calm.matches) show();
      else ask.classList.add("is-on");
    }
  }).observe(film);
}
