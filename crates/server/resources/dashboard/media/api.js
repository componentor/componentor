// Asks the API for something. Gives `{ ok, status, json }`, and `status` 0 when nobody answered.
export async function api(method, path, body) {
  const headers = { accept: 'application/json', ...(method === 'GET' ? {} : { 'content-type': 'application/json' }) };
  try {
    // It's sent also when the page is left meanwhile.
    const more = method === 'GET' ? {} : { body: JSON.stringify(body ?? {}), keepalive: true };
    const answer = await fetch(`/api/v1${path}`, { method, headers, ...more });
    return { ok: answer.ok, status: answer.status, json: answer.status === 204 ? null : await answer.json() };
  } catch {
    return { ok: false, status: 0, json: null };
  }
}
