// The drawings on the page of the bakery. They are drawn for it, so that the example needs no pictures from anyone.

const svg = (width, height, inside) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">${inside}</svg>`;

/** A blade of wheat that leans, with its grains in pairs. */
const wheat = (x, y, lean, size = 1) => {
  const grains = [...Array(7)].map((_, index) => {
    const up = -58 - index * 25;
    return `<ellipse cx="-11" cy="${up}" rx="8" ry="17" transform="rotate(-28 -11 ${up})"/><ellipse cx="11" cy="${up}" rx="8" ry="17" transform="rotate(28 11 ${up})"/>`;
  }).join('');
  return `<g transform="translate(${x} ${y}) rotate(${lean}) scale(${size})"><path d="M0 90V-60" fill="none" stroke="#b98a45" stroke-width="5" stroke-linecap="round"/><g fill="#d8a95c">${grains}<ellipse cx="0" cy="-238" rx="8" ry="18"/></g></g>`;
};

/** A round loaf with cuts across it, and flour in them. */
const loaf = (x, y, size = 1, [crust, light, dark] = ['#b8703a', '#d3935a', '#8d4f25']) => `<g transform="translate(${x} ${y}) scale(${size})">
  <ellipse cx="0" cy="118" rx="236" ry="26" fill="#3a2414" opacity=".16"/>
  <path d="M-230 62C-236-62-128-142 0-142S236-62 230 62C227 108 142 124 0 124S-227 108-230 62Z" fill="${crust}"/>
  <path d="M-196 6C-182-74-96-124 0-124c58 0 112 18 150 50C96-92 42-98-8-92-92-84-158-50-196 6Z" fill="${light}" opacity=".75"/>
  <path d="M-228 74c30 32 120 44 228 44s198-12 228-44c-6 34-92 50-228 50s-222-16-228-50Z" fill="${dark}" opacity=".6"/>
  <g fill="none" stroke-linecap="round"><path d="M-138 4C-98-52-52-88-8-108M-62 28C-28-34 18-76 66-98M22 40C50-16 90-54 132-72" stroke="${dark}" stroke-width="20"/><path d="M-136 0C-96-54-52-90-8-108M-60 24C-26-36 18-78 66-98M24 36C52-18 90-56 132-72" stroke="#f3dcb8" stroke-width="11"/></g></g>`;

const board = (y, width, color = '#c79a66') => `<rect x="0" y="${y}" width="${width}" height="22" fill="${color}"/><rect x="0" y="${y + 22}" width="${width}" height="7" fill="#7a4c26" opacity=".35"/>`;

/** A loaf on the table by the window in the morning. */
export const table = svg(1200, 1200, `
  <defs><linearGradient id="wall" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#f6e6cd"/><stop offset="1" stop-color="#e6c79d"/></linearGradient></defs>
  <rect width="1200" height="1200" fill="url(#wall)"/>
  <g transform="translate(140 110)"><rect width="420" height="500" rx="210" fill="#fff6e4"/><path d="M210 0V500M0 290H420" stroke="#e2c08f" stroke-width="12"/><circle cx="300" cy="180" r="58" fill="#f7cf86"/></g>
  <path d="M560 560 1200 300V0H820L540 240Z" fill="#fff8ea" opacity=".22"/>
  ${wheat(930, 700, 9, 1.35)}${wheat(1010, 720, 23, 1.2)}${wheat(860, 715, -8, 1.15)}
  <path d="M810 650h230l-24 226a26 26 0 0 1-26 23H860a26 26 0 0 1-26-23Z" fill="#8fa08a"/><path d="M826 700h198" stroke="#74866f" stroke-width="10"/>
  <rect y="880" width="1200" height="320" fill="#a8713f"/><rect y="880" width="1200" height="16" fill="#c08a55"/><path d="M0 990H1200M0 1100H1200" stroke="#8d5b30" stroke-width="5" opacity=".55"/>
  <path d="M90 960 700 930l180 170-650 60Z" fill="#fbf3e4"/><path d="M128 976 690 948M214 1130l640-54" stroke="#b9532f" stroke-width="7" opacity=".7"/>
  ${loaf(480, 850, 1.28)}
  <g fill="#e9c88f"><circle cx="930" cy="1010" r="9"/><circle cx="975" cy="1046" r="7"/><circle cx="1010" cy="1000" r="6"/></g>`);

const shelf = (inside, wall) => svg(1000, 750, `<rect width="1000" height="750" fill="${wall}"/>${board(600, 1000)}<rect y="629" width="1000" height="121" fill="#000" opacity=".05"/>${inside}`);

/** The rye loaf in its tin shape. */
export const rye = shelf(`<g><ellipse cx="500" cy="602" rx="330" ry="16" fill="#3a2414" opacity=".18"/>
  <path d="M190 600V372c0-86 64-128 122-128h376c58 0 122 42 122 128v228Z" fill="#6d4124"/><path d="M212 372c0-66 52-104 106-104h364c54 0 106 38 106 104-60-34-516-34-576 0Z" fill="#8f5a34"/>
  <g fill="#e8cfa3"><ellipse cx="320" cy="312" rx="12" ry="6"/><ellipse cx="386" cy="294" rx="12" ry="6"/><ellipse cx="452" cy="316" rx="12" ry="6"/><ellipse cx="520" cy="296" rx="12" ry="6"/><ellipse cx="590" cy="314" rx="12" ry="6"/><ellipse cx="660" cy="298" rx="12" ry="6"/></g></g>${wheat(890, 520, 16, .9)}`, '#ecd9bb');

/** The loaf that everyone wants. */
export const wheatLoaf = shelf(loaf(500, 484, 1.14, ['#c98445', '#e3aa6c', '#9a5a2a']), '#dfe3d3');

/** Buns with cinnamon in a row. */
export const buns = shelf([240, 500, 760].map((x) => `<g transform="translate(${x} 502)"><ellipse cx="0" cy="98" rx="128" ry="13" fill="#3a2414" opacity=".18"/><path d="M-122 40C-122-40-70-96 0-96S122-40 122 40c0 40-50 58-122 58S-122 80-122 40Z" fill="#cf8f50"/><path d="M78 22C78-28 40-58-4-58s-74 30-74 66 30 56 66 56 54-22 54-48-20-40-42-40-34 14-34 30 12 24 26 24" fill="none" stroke="#7b431f" stroke-width="15" stroke-linecap="round"/><g fill="#fff8ea"><rect x="-70" y="-62" width="15" height="11" rx="3" transform="rotate(-20 -62 -56)"/><rect x="18" y="-82" width="15" height="11" rx="3"/><rect x="74" y="-26" width="15" height="11" rx="3" transform="rotate(35 80 -20)"/><rect x="-28" y="-40" width="14" height="10" rx="3"/></g></g>`).join(''), '#f0d9c8');
