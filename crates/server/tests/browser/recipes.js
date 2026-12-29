// The site that is set up, and those for templates, get a type of its own, as a plugin would add it. Once the servers run and before the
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
];

/** Administrators and editors may do with recipes what they may do with posts. */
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
  add('post_types', { name: 'recipe', labels: JSON.stringify({ plural: 'Recipes' }), settings: '{}', ...from });
  add('field_groups', { name: 'recipe', title: 'Recipe', locations: JSON.stringify([{ post_type: 'recipe' }]), definitions: JSON.stringify(FIELDS), ...from });
  const like = database.prepare(`select role_id, capability from role_capabilities join roles on roles.id = role_id where roles.name in ('administrator', 'editor') and capability like '%_posts'`);
  for (const { role_id, capability } of like.all()) add('role_capabilities', { role_id, capability: capability.replace(/posts$/, 'recipes') });
  database.exec('commit');
  database.close();
}
