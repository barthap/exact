import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';

export async function publicClient({origin, open, manifest, source, until}) {
  let challenge, seed, exchanges = 0;
  const bookResource = 'https://example.org/books', editResource = 'https://example.org/edits';
  const requests = [], edits = [], leaked = [];
  const headers = {'Access-Control-Allow-Origin': origin, 'Access-Control-Allow-Headers': 'Authorization, Content-Type'};
  const json = data => Response.json(data, {headers});
  const serveAPI = reply => Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
    const url = new URL(request.url);
    if (request.headers.has('Exact-Login') || (url.pathname !== '/authorize' && request.headers.has('Cookie'))) {
      leaked.push(url.pathname);
    }
    if (request.method === 'OPTIONS') return new Response(null, {headers});
    return reply(url, request.headers.get('Authorization'), request);
  }});
  const editor = serveAPI((url, auth) => {
    assert.equal(url.pathname, '/api/edits');
    edits.push(auth);
    return json({subject: auth ? 'can edit' : 'public'});
  });
  const api = serveAPI(async ({pathname, searchParams: query}, auth, request) => {
    if (pathname === '/authorize') {
      const redirect = new URL(query.get('redirect_uri'));
      assert.equal(redirect.href, origin + '/exact-oauth.html');
      const editing = query.get('client_id') === 'editor';
      assert.equal(query.get('client_id'), editing ? 'editor' : 'public-browser');
      assert.equal(query.get('resource'), editing ? editResource : bookResource);
      assert.equal(query.get('code_challenge_method'), 'S256');
      assert.equal(query.get('prompt'), 'select_account');
      challenge = query.get('code_challenge');
      redirect.searchParams.set('state', seed === 'state' ? 'wrong' : query.get('state'));
      redirect.searchParams.set('iss', seed === 'issuer' ? origin : api.url.origin);
      redirect.searchParams.set('code', 'approved');
      const url = redirect.href.replaceAll('&', '&amp;'), name = editing ? 'Edit books' : 'Read books';
      return new Response(`<!doctype html><link rel="icon" href="data:,"><a href="${url}">${name}</a>`, {
        headers: {'Content-Type': 'text/html', 'Referrer-Policy': 'no-referrer'},
      });
    }
    if (pathname === '/token') {
      const body = new URLSearchParams(await request.text());
      assert.equal(body.get('code'), 'approved');
      const editing = body.get('client_id') === 'editor';
      assert.equal(body.get('resource'), editing ? editResource : bookResource);
      assert.equal(createHash('sha256').update(body.get('code_verifier')).digest('base64url'), challenge);
      exchanges++;
      return json({access_token: editing ? 'edit-only' : 'test-only', token_type: 'Bearer', expires_in: 300});
    }
    if (pathname === '/userinfo') {
      assert.ok(['Bearer test-only', 'Bearer edit-only'].includes(auth));
      return json({sub: seed === 'mismatch' && auth === 'Bearer edit-only' ? 'someone-else' : 'reader'});
    }
    assert.equal(pathname, '/api/me');
    requests.push(auth);
    return json({subject: auth ? 'private' : 'public'});
  });
  try {
    Object.assign(manifest.auth, {issuer: api.url.origin, authorizationEndpoint: api.url.origin + '/authorize',
      userInfoEndpoint: api.url.origin + '/userinfo', tokenEndpoint: api.url.origin + '/token',
      resource: bookResource, authorizationParameters: {prompt: 'select_account'},
      web: {kind: 'oauth2-pkce', origin: api.url.origin, clientId: 'public-browser',
        additionalClients: [{clientId: 'editor', origin: editor.url.origin, resource: editResource}]}});
    const page = await open(source
      .replace('source whoAmI', 'source edits() -> Profile:\n  url "' + editor.url.origin + '/api/edits"\n\nsource whoAmI')
      .replace('  resource hello', '  resource editsList = edits() as shape Profile\n  resource hello')
      .replace('      text profile.subject', '      text editsList.subject testId="edits"\n      text profile.subject')
      .replace('  origin serving\n  url "/api/me"', '  url "' + api.url.origin + '/api/me"'));
    async function guest() {
      await until(page, 'signed-out');
      for (const api of ['profile', 'edits']) await until(page, 'public', api);
      assert.deepEqual([requests.at(-1), edits.at(-1)], [null, null]);
    }
    async function signIn(both = true) {
      const [popup] = await Promise.all([page.waitForEvent('popup'), page.getByTestId('sign-in').click()]);
      for (const name of both ? ['Read books', 'Edit books'] : ['Read books']) {
        const consent = popup.getByRole('link', {name});
        await consent.waitFor();
        assert.deepEqual(await popup.evaluate(() => [location.origin, window.opener === null]), [api.url.origin, true]);
        await consent.click();
      }
      if (!popup.isClosed()) await popup.waitForEvent('close');
    }
    await guest();
    for (seed of ['mismatch', 'issuer', 'state']) {
      const both = seed === 'mismatch', before = exchanges;
      await signIn(both);
      await guest();
      assert.equal(exchanges - before, both ? 2 : 0);
      assert.ok([...requests, ...edits].every(a => a === null));
    }
    seed = '';
    await signIn();
    await until(page, 'reader', 'subject');
    await until(page, 'private', 'profile');
    await until(page, 'can edit', 'edits');
    assert.equal(exchanges, 4);
    assert.deepEqual([...new Set(requests)], [null, 'Bearer test-only']);
    assert.deepEqual([...new Set(edits)], [null, 'Bearer edit-only']);
    await page.getByTestId('sign-out').click();
    await guest();
    await signIn();
    await until(page, 'reader', 'subject');
    await page.reload();
    await guest();
    assert.deepEqual(leaked, []);
  } finally {
    api.stop(true);
    editor.stop(true);
  }
}
