import {fixtureReady} from './browser.mjs';
import {expect, test} from 'bun:test';

export function registerPublishedRows({mode, page}) {
  test(`${mode} rows known at build appear once beside a pending resource`, async () => {
    const field = 'input aria-label=name testId=name';
    const names = '["a", "b", "c"]';
    const nested = {
      rows: `(reply.length == 0 ? ${names} : reply)`,
      row: 'for part in ["1", "2"] key=part:\n          input aria-label=part testId=`${name}${part}`',
      order: 'a1,a2,b1,b2,c1,c2',
    };
    const cases = {
      constants: {rows: names, order: 'a,b,c'},
      'rows until the reply': {rows: `(reply.length == 0 ? ${names} : reply)`, order: 'a,b,c', replied: 'c,x'},
      'initial state': {rows: 'items', order: 'a,b,c'},
      'repeated and quoted keys': {rows: '["a", "a", "\\"<&", ""]', order: 'a,a,"<&,'},
      numbers: {rows: '[0, -1.5, 1e21]', row: 'input aria-label="n" testId=`${name}`', order: '0,-1.5,1e+21'},
      'nested rows': {
        rows: '["a", "b"]', order: 'a1,a2,b1,b2',
        row: 'column:\n          for part in ["1", "2"] key=part:\n            input aria-label=part testId=`${name}${part}`',
      },
      'reordered outer rows': {...nested, reply: ['c', 'a', 'b'], replied: 'c1,c2,a1,a2,b1,b2'},
      'a list in a row': {...nested, replied: 'c1,c2,x1,x2'},
      'a list in a condition in a row': {
        rows: '["a", "b"]', order: 'a,a1,a2,b,b1,b2',
        row: `${field}\n        if name != "":\n          for part in ["1", "2"] key=part:\n            input aria-label=part testId=\`\${name}\${part}\``,
      },
      'three lists with repeated outer keys and indexed inner rows': {
        rows: '["a", "a"]', order: 'a10,a11,a20,a21,a10,a11,a20,a21',
        row: 'for part in ["1", "2"] key=part:\n          for mark, i in ["!", "!"] key=i:\n            input aria-label=mark testId=`${name}${part}${i}`',
      },
      'a list in a match in a row': {
        rows: '["a", "b", "c"]', order: 'a1,a2,b3,c3',
        row: `match (name == "a" ? some(name) : none):
          some(got):
            for part in ["1", "2"] key=part:
              input aria-label=part testId=\`\${got}\${part}\`
          none:
            for part in ["3"] key=part:
              input aria-label=part testId=\`\${name}\${part}\``,
      },
      'two placements without an inner list': {
        rows: names, order: 'a,a,b,b,c,c',
        row: `Pair():\n          ${field}\n        Pair():\n          text "-"`,
      },
      component: {rows: names, row: 'Item(label=name)', order: 'a,b,c'},
      Markdown: {rows: names, row: `column:\n          ${field}\n          text "*one* two" markup="markdown"`, order: 'a,b,c'},
    };
    const type = `<script>document.currentScript.remove();globalThis.fetch=()=>new Promise(resolve=>{
      globalThis.answer=body=>resolve(new Response(JSON.stringify(body)));});
      globalThis.published=[...document.querySelectorAll('[data-k]')];
      document.querySelectorAll('input').forEach((node,index)=>node.value='typed'+index);</script>`;
    for (const [name, {rows, row = field, order, reply = ['c', 'x'], replied = order}] of Object.entries(cases)) {
      const source = `source names() -> string[]:
  url "https://feed.example/names"

component App:
  state items = ${names}
  resource reply = names() as shape string[] else empty()
  view:
    column:
      for name in ${rows} key=name:
        ${row}
      text (pending(reply) ? "waiting" : "replied") testId="status"

component Pair:
  slot
  view:
    column:
      children
      children

component Item(label: string):
  view:
    column:
      input aria-label=label testId=label
`;
      await page(mode, source, async p => {
        const read = () => p.evaluate(`[[...document.querySelectorAll('[data-testid]')].map(node => node.dataset.testid).join(),
          [...document.querySelectorAll('input')].map(node => node.value).join(),
          published.filter(node => !node.isConnected).length, document.querySelectorAll('[data-k]').length - published.length]`);
        const typed = order.split(',').map((_, index) => `typed${index}`).join();
        const kept = [`${order},status`, typed, 0, 0];
        // A development page builds its rows again, so only their number and order are fixed there.
        const seen = mode === 'release' ? kept : [kept[0], expect.any(String), expect.any(Number), 0];
        expect(await read(), name).toEqual(seen);
        await p.evaluate(`answer(${JSON.stringify(reply)})`);
        await fixtureReady(p, name, "document.querySelector('[data-testid=status]').textContent === 'replied'");
        if (replied === order) expect(await read(), name).toEqual(seen);
        else {
          const before = mode === 'release' ? order.split(',') : [];
          const values = replied.split(',').map(id => before.includes(id) ? `typed${before.indexOf(id)}` : '').join();
          expect((await read()).slice(0, 2), name).toEqual([`${replied},status`, values]);
        }
      }, {seed: html => html.replace(/<script(?![\s\S]*<script)/, `${type}<script`)});
    }
  }, 60000);

  test(`${mode} children that a component shows in rows keep the typed text of their row`, async () => {
    const row = 'text name\n        children';
    const cases = {
      'a field': {},
      'two placements in each row': {row: row + '\n        children', each: 2},
      'a field in a condition': {row: 'if name != "":\n          text name\n          children'},
      'a list': {fill: 'for part in ["p", "q"] key=part:\n          input aria-label=part', each: 2},
      'a list in a list': {row: 'for part in ["p", "q"] key=part:\n          text part\n          children', each: 2},
      'an element around the children': {row: 'column:\n          text name\n          children'},
      // The first script of a page rendered for each request writes the short form of the keys.
      'a route rendered for each request': {routes: `routes nav:
  home "/" render=build
  item "/item/:id" render=request

`, guard: 'top(nav).name == "item"', open: {path: '/item/a', file: 'routes/1.html'}},
    };
    for (const [name, {fill = 'input aria-label="field"', row: shown = row, each = 1, routes = '', guard, open}] of Object.entries(cases)) {
      const lists = `      Rows(names=items):
        ${fill}
      Rows(names=["x"]):
        text "-"
`;
      const source = `${routes}component App:
  state items = ["a", "b", "c"]
  state count = 0
  action add:
    count = count + 1
  action change:
    items = ["c", "a"]
  view:
    column:
${guard ? `      link "Home" href="/"\n      if ${guard}:\n${lists.replace(/^/gm, '  ').trimEnd()}\n` : lists}      button "add" press=add
      button "change" press=change
      text \`\${count}\`

component Rows(names: string[]):
  slot
  view:
    column:
      for name in names key=name:
        ${shown}
`;
      await page(mode, source, async p => {
        const press = label => p.evaluate(`[...document.querySelectorAll('button')].find(node => node.textContent === '${label}').click()`);
        const read = () => p.evaluate("[...document.querySelectorAll('input')].map(node => node.value).join()");
        const typed = rows => rows.flatMap(at => Array.from({length: each}, (_, part) => `typed${at * each + part}`)).join();
        await p.evaluate("document.querySelectorAll('input').forEach((node, index) => node.value = 'typed' + index)");
        await press('add');
        expect(await read(), name).toBe(typed([0, 1, 2]));
        await press('change');
        expect(await read(), name).toBe(typed([2, 0]));
      }, open);
    }
  }, 60000);
}
