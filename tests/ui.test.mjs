// SPDX-License-Identifier: AGPL-3.0-only
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { localizedSchema, display } from '../apps/admin/src/i18n/labels.ts';
import { render, output } from '../scripts/tokens.mjs';

const json = (path) => JSON.parse(readFileSync(new URL('../' + path, import.meta.url)));
test('generated theme matches tokens and dark variants', () => {
  const css = render();
  assert.equal(css, readFileSync(output, 'utf8'));
  for (const selector of [
    ':root {',
    ':root.dark {',
    ':root[data-palette="lagoon"]',
    ':root.dark[data-palette="lagoon"]',
  ]) {
    assert.ok(css.includes(selector));
  }
  assert.doesNotMatch(css, /undefined|\[object Object\]/);
});

test('translations preserve interpolation and fall back to the server', () => {
  const vars = (text) => (text.match(/{{.*?}}/g) ?? []).sort();
  function compare(zh, en) {
    assert.deepEqual(Object.keys(zh).sort(), Object.keys(en).sort());
    for (const [key, value] of Object.entries(zh)) {
      assert.ok(Object.hasOwn(en, key), key);
      if (typeof value !== 'string') compare(value, en[key]);
      else {
        assert.ok(value.trim(), key);
        assert.deepEqual(vars(value), vars(en[key]), key);
      }
    }
  }
  compare(json('packages/i18n/zh.json'), json('apps/admin/src/i18n/en.json'));
  assert.equal(display('Unknown value', 'zh'), 'Unknown value');
  assert.equal(display('toString', 'zh'), 'toString');
});

test('localized metadata preserves routes, payloads, enum IDs and field defaults', () => {
  const schema = {
    layouts: [
      {
        name: 'Management',
        items: [
          { container: { name: 'Accounts', items: [{ type: 'link', name: 'Users', viewName: 'x:Account/User' }] } },
        ],
      },
    ],
    lists: {
      accounts: {
        title: 'Accounts',
        columns: [{ label: 'Username', property: 'name' }],
        filters: [{ label: 'Domain', filter: { value: 'Domain' } }],
        itemActions: [{ label: 'Name', properties: { name: 'Users' } }],
      },
    },
    forms: { account: { sections: [{ title: 'Account', fields: [{ label: 'Username', default: 'Username' }] }] } },
    fields: { account: { properties: { name: { description: 'Name', default: 'Name' } } } },
    schemas: { type: { type: 'multiple', variants: [{ label: 'Users', value: 'Users' }] } },
    enums: { item: [{ label: 'Name', value: 'Name' }] },
  };
  const original = structuredClone(schema);
  const cn = localizedSchema(schema, 'zh-CN');
  assert.deepEqual(schema, original);
  assert.equal(localizedSchema(schema, 'en'), schema);
  assert.equal(cn.layouts[0].name, 'Management');
  assert.equal(cn.layouts[0].items[0].container.items[0].viewName, 'x:Account/User');
  assert.equal(cn.lists.accounts.title, '邮箱账号');
  assert.equal(cn.lists.accounts.itemActions[0].properties.name, 'Users');
  assert.equal(cn.lists.accounts.filters[0].filter.value, 'Domain');
  assert.equal(cn.forms.account.sections[0].fields[0].label, '用户名');
  assert.equal(cn.forms.account.sections[0].fields[0].default, 'Username');
  assert.equal(cn.fields.account.properties.name.default, 'Name');
  assert.equal(cn.enums.item[0].value, 'Name');
  assert.equal(cn.schemas.type.variants[0].value, 'Users');
});

test('locale fallback does not rewrite server values or fail on unfamiliar tags', () => {
  const source = {
    layouts: [],
    lists: {},
    forms: {},
    fields: {},
    schemas: {},
    enums: {
      Locale: [
        { name: 'es-ES', label: 'Spanish (Spain)' },
        { name: 'unknown_custom', label: 'Custom locale' },
      ],
    },
  };
  const result = localizedSchema(source, 'zh');
  assert.equal(result.enums.Locale[0].name, 'es-ES');
  assert.match(result.enums.Locale[0].label, /西班牙/);
  assert.deepEqual(result.enums.Locale[1], source.enums.Locale[1]);
});
