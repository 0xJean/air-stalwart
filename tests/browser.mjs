// SPDX-License-Identifier: AGPL-3.0-only
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { chromium, webkit } from 'playwright';
let fixture = '';
for await (const part of process.stdin) fixture += part;
const { origin, admin, reader, key } = JSON.parse(fixture);
assert.match(origin, /^https:\/\/127\.0\.0\.1:\d+$/);
const path = 'output/playwright/';
await mkdir(path, { recursive: true });
const desktop = { width: 1280, height: 800 },
  phone = { width: 390, height: 844 };
const button = (page, name) => page.getByRole('button', { name, exact: true });
async function capture(page, name) {
  assert.ok(
    await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--primary').trim()),
    'No theme applied',
  );
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: path + name + '.png', animations: 'disabled' });
}
async function fits(page, viewport) {
  await page.setViewportSize(viewport);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
  assert.ok(
    await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1),
    'overflow ' + viewport.width,
  );
}
async function signIn(page, route, account, password) {
  await page.goto(origin + route);
  const user = page.locator('#username');
  await user.waitFor();
  await page.locator('.air-wordmark').waitFor();
  assert.equal(await page.locator('.air-signin').evaluate((el) => getComputedStyle(el).display), 'grid');
  const downloads = page.locator('a.air-source, a[href$="air-source.zip"]');
  assert.equal(await downloads.count(), 0);
  if (route === '/admin/') {
    await capture(page, 'login');
    for (const width of [320, 390, 844, 1280]) await fits(page, { width, height: width === 844 ? 390 : 800 });
    await button(page, '主题配色').click();
    await page.getByRole('menuitemradio', { name: '湖水绿' }).click();
    await button(page, '深色模式').click();
    await page.reload();
    await user.waitFor();
    assert.ok(await page.locator('html.dark[data-palette="lagoon"]').count());
    await page.locator('.air-wordmark').waitFor();
    await capture(page, 'login-dark');
    await button(page, '浅色模式').click();
    await button(page, '主题配色').click();
    await page.getByRole('menuitemradio', { name: '晴空蓝' }).click();
  } else {
    await page.getByText('登录后管理个人账号').waitFor();
    await capture(page, 'account-login');
  }
  await user.fill(account + '@air.test');
  await button(page, '继续').click();
  const field = page.locator('input[type=password]');
  await field.waitFor();
  const target = new URL(page.url());
  assert.equal(target.origin, origin);
  assert.match(target.pathname, /^\/login/);
  const credential = page.locator('body[data-page="login"]');
  await page.locator('.brand-footer .powered-by').waitFor();
  await page.locator('link[href*="/assets/air-auth-"]').waitFor({ state: 'attached' });
  await page.mouse.move(1, 1);
  const submit = page.locator('#submit-btn');
  const primary = async () => submit.evaluate((el) => getComputedStyle(el).backgroundColor);
  assert.equal(await primary(), 'rgb(18, 109, 222)');
  assert.equal(await field.evaluate((el) => getComputedStyle(el).fontSize), '16px');
  assert.match(await page.locator('#title').innerText(), /Air Mail/);
  assert.equal(await page.locator('#app-tile').isVisible(), false);
  assert.ok(await credential.isVisible());
  const original = page.viewportSize();
  const label = route === '/admin/' ? 'admin' : 'account';
  for (const width of [320, 390, 844, 1280]) {
    await fits(page, { width, height: width === 844 ? 390 : 800 });
    if (width === 390 || width === 1280) await capture(page, 'auth-' + label + '-' + width);
  }
  await fits(page, original);
  const toggle = page.locator('#theme-toggle');
  await toggle.click();
  await page.locator('html.dark').waitFor();
  assert.equal(await primary(), 'rgb(130, 183, 255)');
  assert.equal(await field.evaluate((el) => getComputedStyle(el).backgroundColor), 'rgb(15, 28, 48)');
  assert.equal(await credential.evaluate((el) => getComputedStyle(el).getPropertyValue('--highlight').trim()), '#203e68');
  await capture(page, 'auth-' + label + '-dark');
  await toggle.click();
  await field.fill(password);
  await field.press('Enter');
  await page.locator('.air-header').waitFor();
  assert.equal(await downloads.count(), 0);
  assert.ok(new URL(page.url()).pathname.startsWith(route));
  console.log('OAuth returned', new URL(page.url()).pathname);
}

async function run(engine, isAdmin) {
  const browser = await engine.launch(
    engine === chromium ? { args: ['--ignore-certificate-errors-spki-list=' + key] } : {},
  );
  const context = await browser.newContext({
    ignoreHTTPSErrors: engine === webkit,
    locale: 'zh-CN',
    viewport: isAdmin ? desktop : phone,
    reducedMotion: 'reduce',
    hasTouch: !isAdmin,
    isMobile: !isAdmin,
  });
  await context.route('**/*', (route) =>
    new URL(route.request().url()).origin === origin ? route.continue() : route.abort(),
  );
  const page = await context.newPage();
  page.setDefaultTimeout(12000);
  const errors = [];
  const asset = (r) => ['stylesheet', 'script', 'font'].includes(r.resourceType());
  page.on('response', (response) => {
    if (response.status() >= 400 && asset(response.request())) errors.push('asset HTTP ' + response.status());
  });
  page.on('requestfailed', (req) => {
    if (asset(req) && req.failure()?.errorText !== 'net::ERR_ABORTED') errors.push(req.resourceType() + ' unavailable');
  });
  page.on('pageerror', (error) => errors.push(error.name));
  try {
    if (isAdmin) {
      await signIn(page, '/admin/', 'admin', admin);
      await page.getByRole('heading', { name: '邮箱账号' }).waitFor();
      await page.getByText('reader@air.test', { exact: true }).first().waitFor();
      await capture(page, 'accounts');
      for (const width of [320, 390, 844]) {
        await fits(page, { width, height: width === 844 ? 390 : 844 });
        if (width === 390) await capture(page, 'phone');
      }
      await fits(page, desktop);
      await button(page, '新建账号').click();
      const username = page.getByRole('textbox', { name: '用户名' });
      await username.fill('sample-user');
      await button(page, 'English').click();
      assert.equal(await page.getByRole('textbox', { name: 'Username' }).inputValue(), 'sample-user');
      assert.equal(
        await page
          .locator('.air-switch button span')
          .evaluateAll((items) => items.length === 3 && items.every((el) => el.scrollWidth <= el.clientWidth + 1)),
        true,
        'English section label clipped',
      );
      await capture(page, 'create-en');
      await button(page, '简体中文').click();
      assert.equal(await username.inputValue(), 'sample-user');
      await capture(page, 'create');
      await fits(page, phone);
      await capture(page, 'create-phone');
      await fits(page, desktop);
      await page.goto(origin + '/admin/Management/x:Domain');
      await page.getByText('air.test', { exact: true }).first().waitFor();
      await page.getByText('手动管理证书', { exact: true }).waitFor();
      await capture(page, 'domains');
      await fits(page, { width: 844, height: 390 });
      await page.locator('#app-sidebar').waitFor({ state: 'hidden' });
      await capture(page, 'domains-landscape');
      await button(page, '切换导航').click();
      await page.locator('#app-sidebar').waitFor();
      await page.keyboard.press('Escape');
      await page.locator('#app-sidebar').waitFor({ state: 'hidden' });
      await button(page, '账号菜单').click();
      await page.getByRole('menuitem', { name: '退出登录' }).click();
      await page.locator('#username').waitFor();
      assert.equal(await page.locator('.air-header').count(), 0);
    } else {
      await signIn(page, '/account/', 'reader', reader);
      await page.locator('h1').first().waitFor();
      await fits(page, phone);
      const details = page.getByRole('textbox', { name: /说明/ }).first();
      await details.waitFor();
      await capture(page, 'account');
      const description = 'Air reader ' + Date.now();
      await details.fill(description);
      await button(page, '保存').click();
      await page.getByText('已保存', { exact: true }).first().waitFor();
      await page.reload();
      await details.waitFor();
      assert.equal(await details.inputValue(), description);
      assert.equal(await button(page, '新建账号').count(), 0);
      await fits(page, desktop);
      await capture(page, 'account-desktop');
      console.log('Personal view', await page.locator('h1').first().textContent());
    }
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'passed');
  } catch (err) {
    console.error('Stopped at', new URL(page.url()).pathname, 'JS errors', errors);
    if (!(await page.locator('input[type=password]').count())) await capture(page, 'diagnostic-' + engine.name());
    throw err;
  } finally {
    await browser.close();
  }
}
await run(chromium, true);
await run(webkit, false);
