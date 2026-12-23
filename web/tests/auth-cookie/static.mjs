import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {serveStatic, staticPublication} from '../../serve/serve.mjs';
import {withLoopbackServer} from '../route-loading/publication-host.mjs';
import {publicClient} from './public.mjs';
import {login, session, withLogin} from './login.mjs';

export function staticCases(engine, {openTab, publish, MANIFEST, until}) {
  const hosted = (name, visit) => (context, violations) => {
    let serve;
    const leaks = [];
    return withLoopbackServer((req, res) => {
      const path = req.url.split('?')[0];
      const anonymous = path === '/api/greeting' || path === '/api/me';
      if (req.headers.authorization || req.headers['exact-login'] || (anonymous && req.headers.cookie)) leaks.push(path);
      if (anonymous) return res.writeHead(200, {'content-type': 'application/json'}).end('{"subject":"public"}');
      return serve(req, res);
    }, async root => {
      const manifest = structuredClone(MANIFEST);
      const source = readFileSync(join(import.meta.dir, 'routed.contract'), 'utf8');
      async function open(code = source) {
        const out = publish(name + '-' + engine, code, manifest);
        const pages = staticPublication(out);
        serve = (req, res) => serveStatic(out, req, res, null, null, pages);
        const page = await openTab(context, violations, root + 'profile');
        await until(page, 'public', 'greeting');
        return page;
      }
      await visit({origin: new URL(root).origin, manifest, until, source, open});
      assert.deepEqual(leaks, []);
    });
  };
  return {
    'static routed page uses a separate cookie backend': hosted('static', staticSite),
    'signs in to two APIs from one popup': hosted('public', publicClient),
  };
}

async function staticSite({origin, manifest, until, open}) {
  const user = login('alice');
  const api = Bun.serve({hostname: '127.0.0.1', port: 0, async fetch(request) {
    const path = new URL(request.url).pathname;
    if (path === '/logout') return new Response(request.headers.get('referer') ?? 'No referrer');
    if (request.headers.get('Origin') !== origin) return new Response(null, {status: 403});
    const current = request.headers.get('Cookie')?.includes('session=active') ? user : null;
    const response = request.method === 'OPTIONS' ? new Response(null, {status: 204})
      : path === '/auth/session' ? session(current) : await withLogin(request, current, () => {
        const name = request.headers.get('X-Exact-Account');
        if (request.method !== 'POST' || !((path === '/auth/sign-in' && name === 'exactSignIn')
            || (path === '/auth/sign-out' && name === 'exactSignOut'))) return new Response(null, {status: 403});
        const value = name === 'exactSignIn' ? 'active' : 'expired';
        const location = name === 'exactSignOut' ? '/logout' : undefined;
        return Response.json({ok: true, code: '', message: '', retryable: false, location},
          {headers: {'Set-Cookie': `session=${value}; HttpOnly; SameSite=Strict; Path=/`}});
      });
    for (const [key, value] of Object.entries({
      'Allow-Origin': origin, 'Allow-Credentials': 'true', 'Allow-Methods': 'GET, POST',
      'Allow-Headers': 'Exact-Login, X-Exact-Account, Content-Type', 'Expose-Headers': 'Exact-Login',
    })) response.headers.set('Access-Control-' + key, value);
    return response;
  }});
  try {
    manifest.auth.web.origin = api.url.origin;
    const page = await open();
    await until(page, 'signed-out');
    await page.getByTestId('sign-in').click();
    await until(page, 'alice', 'subject');
    await page.reload();
    await until(page, 'alice', 'subject');
    await until(page, 'public', 'profile');
    assert.equal(await page.evaluate(() => document.cookie), '');
    await page.getByTestId('sign-out').click();
    await page.waitForURL(api.url.origin + '/logout');
    assert.equal(await page.locator('body').innerText(), 'No referrer');
    await page.goBack();
    await until(page, 'signed-out');
  } finally {
    api.stop(true);
  }
}
