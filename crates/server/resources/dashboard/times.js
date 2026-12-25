// Times in the person's own time zone. The server writes them in its own, for those without scripts.

const dayOf = (time) => time.toLocaleDateString('sv');

/** Write every time in `root` again. In a list, today is only the time. */
export function showTimes(root) {
  const { lang } = document.documentElement;
  for (const element of root.querySelectorAll('time[datetime]')) {
    const time = new Date(element.dateTime);
    const isShort = element.hasAttribute('data-day');
    const isToday = dayOf(time) === dayOf(new Date());
    const day = { day: 'numeric', month: isShort ? 'short' : 'long', year: 'numeric' };
    const clock = { hour: '2-digit', minute: '2-digit' };
    const format = new Intl.DateTimeFormat(lang, isShort ? (isToday ? clock : day) : { ...day, ...clock });
    element.textContent = format.format(time);
    if (isShort) element.title = new Intl.DateTimeFormat(lang, { ...day, month: 'long', ...clock }).format(time);
  }
}
