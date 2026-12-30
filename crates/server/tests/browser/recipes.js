// The site that is set up, and those for templates, get two types of their own, as a plugin would add them. Once the servers run and before the
// tests: someone may only invite people who may do no more than they may, so nobody can be invited in the middle.
import { DatabaseSync } from 'node:sqlite';
import { databaseOf, PORT, templatesPort } from './servers.js';

const FIELDS = [
  { name: 'intro', label: 'Intro', type: 'text', multiline: true, help: 'One or two sentences' },
  { name: 'minutes', label: 'Minutes', type: 'number', min: 1, whole: true },
  { name: 'kind', label: 'Kind', type: 'select', choices: [{ value: 'cake', label: 'Cake' }, { value: 'bread', label: 'Bread' }] },
  { name: 'for', label: 'Good for', type: 'select', multiple: true, choices: [{ value: 'party', label: 'A party' }, { value: 'trip', label: 'A trip' }] },
  { name: 'frozen', label: 'Can be frozen', type: 'true_false' },
  { name: 'months', label: 'Keeps for months', type: 'number', show_when: { field: 'frozen', is: [true] } },
  { name: 'day', label: 'First baked', type: 'date' },
  { name: 'color', label: 'Color', type: 'color' },
  { name: 'source', label: 'Source', type: 'link' },
  { name: 'photo', label: 'Photo', type: 'image' },
  { name: 'steps', label: 'What to do', type: 'rich_text', help: 'One step at a time' },
];

const text = (name, label, more) => ({ name, label, type: 'text', ...more });
const rows = (name, label, fields, more) => ({ name, label, type: 'repeater', fields, ...more });

/** A trip has every kind of field that holds others, and rows in rows, as deep as they go. */
const TRIP = [
  { name: 'meeting', label: 'Where we meet', type: 'group', fields: [text('street', 'Street'), { name: 'time', label: 'Time', type: 'date', time: true }] },
  rows('days', 'Days', [
    text('title', 'Title'),
    text('about', 'About the day', { multiline: true }),
    rows('stops', 'Stops', [
      text('place', 'Place'),
      { name: 'meal', label: 'We eat here', type: 'true_false' },
      rows('things', 'Things to see', [text('name', 'Name'), rows('tips', 'Tips', [text('tip', 'Tip'), rows('links', 'Links', [{ name: 'link', label: 'Link', type: 'link' }])])]),
    ], { max: 4 }),
    { name: 'notes', label: 'Notes', type: 'rich_text' },
  ], { help: 'One row for each day' }),
  {
    name: 'parts', label: 'More about the trip', type: 'flexible_content',
    layouts: [
      { name: 'words', label: 'Words from a traveler', fields: [text('words', 'Words', { multiline: true }), text('who', 'Who said it')] },
      { name: 'price', label: 'A price', fields: [text('what', 'What it’s for'), { name: 'price', label: 'Price', type: 'number' }] },
      { name: 'view', label: 'A view', fields: [{ name: 'picture', label: 'Picture', type: 'image' }, text('from', 'Seen from')] },
    ],
  },
  { name: 'pictures', label: 'Pictures', type: 'gallery' },
  { name: 'map', label: 'Map', type: 'file' },
  { name: 'like', label: 'Trips like this', type: 'relation', to: 'posts', only: ['trip'], multiple: true, max: 3 },
  { name: 'guide', label: 'Guide', type: 'relation', to: 'users' },
];

/** The types, each with its name in the menu. */
const TYPES = { recipe: ['Recipes', 'Recipe', FIELDS], trip: ['Trips', 'Trip', TRIP] };

/** Administrators and editors may do with these what they may do with posts. */
export default function addRecipes(config) {
  // A server that ran already has a database of its own.
  if (process.env.BROWSER_TEST_URL) return;
  for (const port of [PORT, ...config.projects.map((project) => templatesPort({ config, project }))]) addTo(port);
}

function addTo(port) {
  const database = new DatabaseSync(databaseOf(port), { timeout: 10_000 });
  const { version, clocks, created_at, updated_at } = database.prepare("select * from roles where name = 'editor'").get();
  const usual = { version, clocks, created_at, updated_at };
  const add = (table, row) => {
    // IDs start with the time, as the server's own.
    const id = crypto.randomUUID().replace(/^.{8}-.{4}-4/, Date.now().toString(16).padStart(12, '0').replace(/(.{8})/, '$1-') + '-7');
    const values = { ...usual, id, ...row };
    const names = Object.keys(values);
    database.prepare(`insert into ${table} (${names.join(', ')}) values (${names.map(() => '?').join(', ')})`).run(...Object.values(values));
  };
  const from = { source: 'site', schema_version: 1 };
  database.exec('begin immediate');
  const like = database.prepare(`select role_id, capability from role_capabilities join roles on roles.id = role_id where roles.name in ('administrator', 'editor') and capability like '%_posts'`).all();
  for (const [name, [plural, title, fields]] of Object.entries(TYPES)) {
    add('post_types', { name, labels: JSON.stringify({ plural }), settings: '{}', ...from });
    add('field_groups', { name, title, locations: JSON.stringify([{ post_type: name }]), definitions: JSON.stringify(fields), ...from });
    for (const { role_id, capability } of like) add('role_capabilities', { role_id, capability: capability.replace(/posts$/, `${name}s`) });
  }
  // Pages are built, so their fields are in the panel.
  add('field_groups', { name: 'facts', title: 'Facts', locations: JSON.stringify([{ post_type: 'page' }]), definitions: JSON.stringify([rows('facts', 'Facts', [text('fact', 'Fact')])]), ...from });
  database.exec('commit');
  database.close();
}
