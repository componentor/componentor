// The page of a small bakery, made of our own elements: what the tests and the pictures of the builder show. `pictures`
// has the ids of its drawings, and `words` its texts in the order of the page.
import { buns, rye, table, wheatLoaf } from './drawings.js';

export const DRAWINGS = { table, rye, wheatLoaf, buns };

/** The colors and the letters of the bakery, on top of the design that every site begins with. */
export const DESIGN = {
  color: {
    page: { light: '#fdf9f2', dark: '#1a1511' },
    surface: { light: '#f5ecdd', dark: '#271f18' },
    text: { light: '#2b2018', dark: '#f5ecdf' },
    soft: { light: '#66574a', dark: '#c4b5a3' },
    faint: { light: '#756556', dark: '#a89886' },
    rule: { light: '#e8dbc7', dark: '#3d3228' },
    line: { light: '#97836f', dark: '#8b7a69' },
    accent: { light: '#8c4420', dark: '#ecb380' },
    'on-accent': { light: '#fffaf2', dark: '#2b1a0e' },
  },
  font: { heading: 'serif' },
};

export const ENGLISH = {
  page: 'Our bakery',
  title: 'Bread that takes its time',
  intro: 'We bake on the corner by the harbour. The dough rests through the night, and the oven is warm from four in the morning.',
  order: 'Order for tomorrow', find: 'Find the way',
  shot: 'A round loaf on a table by the window, beside a jar of wheat',
  reasons: [
    ['wheat', 'Flour from the valley', 'Rye and wheat from two farms, milled the same week that we bake with it.'],
    ['clock', 'Eighteen hours', 'Slow dough keeps longer and tastes of more. That’s the whole secret.'],
    ['heart', 'Nothing left over', 'What’s on the shelf at closing time goes to the kitchen across the street.'],
  ],
  shelf: 'On the shelf today', all: 'See everything we bake',
  breads: [
    ['rye', 'Harbour rye', 'Dark and moist, with sunflower seeds.', 'A dark rye loaf with seeds on top'],
    ['wheatLoaf', 'Morning loaf', 'Sourdough wheat with a crust that sings.', 'A round loaf with three cuts across it'],
    ['buns', 'Cinnamon buns', 'Out of the oven at ten. Gone by noon.', 'Three cinnamon buns in a row'],
  ],
  quote: 'It tastes like the bread my grandmother cut for us on Sundays. I walk past two other bakeries to get here.',
  who: 'Ingrid, who lives up the hill',
  hours: 'Opening hours',
  days: [['Tuesday to Friday', '7–16'], ['Saturday', '8–14'], ['Sunday and Monday', 'Closed']],
  film: 'How we shape a loaf',
  end: 'Is it a big day?', endText: 'We bake cakes for weddings, birthdays and Tuesdays. Tell us two days ahead.', cake: 'Order a cake', call: 'Call us',
};

export const ARABIC = {
  page: 'مخبزنا',
  title: 'خبز يأخذ وقته',
  intro: 'نخبز في الزاوية بجانب الميناء. يرتاح العجين طوال الليل، ويكون الفرن دافئًا منذ الرابعة صباحًا.',
  order: 'اطلب للغد', find: 'كيف تصل إلينا',
  shot: 'رغيف مستدير على طاولة بجانب النافذة',
  reasons: [
    ['wheat', 'دقيق من الوادي', 'قمح وشعير من مزرعتين، يُطحنان في الأسبوع نفسه الذي نخبز فيه.'],
    ['clock', 'ثماني عشرة ساعة', 'العجين البطيء يدوم أطول وطعمه أغنى. هذا هو السر كله.'],
    ['heart', 'لا شيء يُهدر', 'ما يبقى على الرف عند الإغلاق يذهب إلى المطبخ المقابل.'],
  ],
  shelf: 'على الرف اليوم', all: 'شاهد كل ما نخبزه',
  breads: [
    ['rye', 'خبز الميناء', 'داكن وطري، مع بذور دوار الشمس.', 'رغيف داكن مع بذور'],
    ['wheatLoaf', 'رغيف الصباح', 'خبز بالخميرة الطبيعية وقشرة مقرمشة.', 'رغيف مستدير'],
    ['buns', 'لفائف القرفة', 'تخرج من الفرن في العاشرة وتنفد ظهرًا.', 'ثلاث لفائف قرفة'],
  ],
  quote: 'طعمه مثل الخبز الذي كانت جدتي تقطعه لنا يوم الجمعة. أمرّ بمخبزين آخرين لأصل إلى هنا.',
  who: 'مريم، من سكان الحي',
  hours: 'ساعات العمل',
  days: [['من الثلاثاء إلى الجمعة', '7–16'], ['السبت', '8–14'], ['الأحد والاثنين', 'مغلق']],
  film: 'كيف نشكّل الرغيف',
  end: 'هل هو يوم كبير؟', endText: 'نخبز الكعك للأعراس وأعياد الميلاد ولأيام الثلاثاء. أخبرنا قبل يومين.', cake: 'اطلب كعكة', call: 'اتصل بنا',
};

const element = (type, props, style, inside) => ({
  type: `core/${type}`, ...(props && { props }), ...(style && { style }), ...(inside && { slots: { default: inside } }),
});
const text = (words, base = {}, more = {}) => element('paragraph', { text: words }, { base, ...more });
const box = (base, inside, more = {}) => element('container', null, { base, ...more }, inside);

export function bakery(pictures, words = ENGLISH) {
  const picture = (name, description, base) => element('picture', { picture: pictures[name], description }, { base });
  return [
    element('section', {}, { base: { background: 'color.surface', paddingBlock: 'space.16' }, phone: { paddingBlockStart: 'space.10' } }, [
      element('grid', null, { base: { gap: 'space.16', align: 'center' }, tablet: { gap: 'space.8' } }, [
        box({ gap: 'space.6' }, [
          element('heading', { level: 1, text: words.title }),
          text(words.intro, { fontSize: 'size.l', color: 'color.soft' }),
          box({ direction: 'row', wrap: true, gap: 'space.3', marginBlockStart: 'space.2' }, [
            element('button', { text: words.order, link: '/order', icon: 'basket' }),
            element('button', { text: words.find, link: '/find-us', look: 'second' }),
          ]),
        ]),
        picture('table', words.shot, { ratio: '1:1', round: 'radius.l' }),
      ]),
    ]),
    element('section', {}, {}, [
      element('grid', null, { base: { columns: 3, gap: 'space.12' }, tablet: { gap: 'space.8' } }, words.reasons.map(([icon, title, about]) => box({ gap: 'space.2' }, [
        element('icon', { icon }, { base: { color: 'color.accent', marginBlockEnd: 'space.2' } }),
        element('heading', { level: 2, text: title }, { base: { fontSize: 'size.xl' } }),
        text(about, { color: 'color.soft' }),
      ]))),
    ]),
    element('section', {}, { base: { paddingBlockStart: '0', gap: 'space.8' } }, [
      box({ direction: 'row', wrap: true, justify: 'between', align: 'end', gap: 'space.4' }, [
        element('heading', { level: 2, text: words.shelf }),
        element('link', { text: words.all, link: '/bread', icon: 'arrow' }),
      ]),
      element('grid', null, { base: { columns: 3, gap: 'space.8' } }, words.breads.map(([name, title, about, shot]) => box({ gap: 'space.1' }, [
        picture(name, shot, { ratio: '4:3', round: 'radius.l', marginBlockEnd: 'space.3' }),
        element('heading', { level: 3, text: title }),
        text(about, { color: 'color.soft' }),
      ]))),
    ]),
    element('section', { width: 'text' }, { base: { scheme: 'dark', background: 'color.page', color: 'color.text', textAlign: 'center', align: 'center' } }, [
      element('icon', { icon: 'quote' }, { base: { color: 'color.accent' } }),
      element('quote', null, { base: { fontSize: 'size.2xl', font: 'font.heading', lineHeight: 1.35, color: 'color.text', borderWidth: '0', paddingInlineStart: '0' } }, [text(words.quote)]),
      text(words.who, { color: 'color.soft' }),
    ]),
    element('section', {}, {}, [
      element('grid', null, { base: { gap: 'space.16', align: 'center' }, tablet: { gap: 'space.8' } }, [
        box({ gap: 'space.3' }, [
          element('heading', { level: 2, text: words.hours }, { base: { marginBlockEnd: 'space.3' } }),
          ...words.days.flatMap(([day, hours], index) => [
            ...(index ? [element('divider')] : []),
            box({ direction: 'row', justify: 'between', gap: 'space.4' }, [text(day), text(hours, { color: 'color.soft' })]),
          ]),
        ]),
        element('video', { video: 'https://vimeo.com/76979871', title: words.film }),
      ]),
    ]),
    element('section', { width: 'text' }, { base: { background: 'color.surface', textAlign: 'center', align: 'center', gap: 'space.4' } }, [
      element('icon', { icon: 'cake' }, { base: { color: 'color.accent', fontSize: '2.5rem' } }),
      element('heading', { level: 2, text: words.end }),
      text(words.endText, { color: 'color.soft', fontSize: 'size.l' }),
      box({ direction: 'row', wrap: true, justify: 'center', gap: 'space.3', marginBlockStart: 'space.4' }, [
        element('button', { text: words.cake, link: '/cakes' }),
        element('button', { text: words.call, link: 'tel:+4755500000', look: 'quiet', icon: 'phone' }),
      ]),
    ]),
  ];
}
