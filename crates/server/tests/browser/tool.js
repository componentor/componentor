// An AI tool for the tests: it asks to be connected in the browser, and then uses the site.
import { createHash, randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { expect, heading, press } from './support.js';

/** Register a tool and give the address that it opens in the browser, with what it needs afterwards. */
export async function ask(request, baseURL, name, back) {
  const registered = await request.post('/oauth/register', { data: { client_name: name, redirect_uris: [back] } });
  expect(registered.status()).toBe(201);
  const { client_id } = await registered.json();
  const verifier = randomBytes(32).toString('base64url');
  const query = new URLSearchParams({
    response_type: 'code', client_id, redirect_uri: back, state: 'xyz', scope: 'site', resource: `${baseURL}/mcp`,
    code_challenge: createHash('sha256').update(verifier).digest('base64url'), code_challenge_method: 'S256',
  });
  return { address: `/oauth/authorize?${query}`, client_id, verifier };
}

/** The address that the browser is sent back to after `act`. Nobody is at the false tool's. */
export async function answered(page, back, act) {
  const sent = page.waitForRequest((sent) => sent.url().startsWith(back));
  await act();
  return new URL((await sent).url()).searchParams;
}

/** A program on this computer that waits for the browser to come back, as Claude Code does. */
export async function listening() {
  // Each answer closes its connection, so a browser never uses one again that is about to go away.
  const server = createServer((_, answer) => answer.setHeader('connection', 'close').setHeader('content-type', 'text/html').end('<!doctype html><title>Tool</title><h1>Back in the tool</h1>'));
  // By number, because `localhost` is two addresses, and another program can have the same port at the other one.
  await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
  return { back: `http://127.0.0.1:${server.address().port}/callback`, stop: () => server.close() };
}

/** What a tool does with its code, and a call of one of the site's tools. */
export async function use(request, { client_id, verifier }, back, code) {
  const form = { grant_type: 'authorization_code', client_id, code, redirect_uri: back, code_verifier: verifier };
  const answer = await request.post('/oauth/token', { form });
  expect(answer.status()).toBe(200);
  const { access_token } = await answer.json();
  const call = async (name, args) => {
    const response = await request.post('/mcp', {
      headers: { authorization: `Bearer ${access_token}`, 'mcp-protocol-version': '2025-11-25', accept: 'application/json, text/event-stream' },
      data: { jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } },
    });
    return response.status() === 200 ? (await response.json()).result.structuredContent : response.status();
  };
  return Object.assign(call, { token: access_token });
}

/** Connect a tool for whoever is signed in on this page, with these rights besides the usual ones. The answer calls one of
    the site's tools. */
export async function connect(page, request, baseURL, name, rights = []) {
  const { back, stop } = await listening();
  const tool = await ask(request, baseURL, name, back);
  await page.goto(tool.address);
  for (const right of rights) await page.getByRole('switch', { name: right }).check();
  const said = await answered(page, back, () => press(page, 'Connect'));
  await heading(page, 'Back in the tool');
  stop();
  return use(request, tool, back, said.get('code'));
}
