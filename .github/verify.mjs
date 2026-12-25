import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { chromium } from 'playwright-core';

const site = 'https://powerfooi.github.io/RiffLumen/';
const revision = process.env.GITHUB_SHA;
const browser = await chromium.launch({ channel: 'chrome' });
const errors = [];

async function waitForDeployment() {
  // Pages and this check start at the same time. Compare the actual static files.
  for (const path of ['index.html', 'style.css', 'site.js', 'player.js']) {
    const expected = readFileSync(path, 'utf8');
    for (let attempt = 1; ; attempt++) {
      const response = await fetch(site + path + '?check=' + revision + '-' + attempt);
      if (response.ok && await response.text() === expected) break;
      assert(attempt < 36, 'Published file did not update: ' + path);
      await delay(6000);
    }
  }
}

async function check(width, height, lang) {
  const page = await browser.newPage({ viewport: { width, height }, reducedMotion: 'reduce' });
  page.on('pageerror', error => errors.push(error.message));
  page.on('response', res => { if (res.status() >= 400) errors.push(res.url()); });
  page.setDefaultTimeout(12000);
  await page.goto(site + '?lang=' + lang + '&check=' + revision, { waitUntil: 'networkidle' });
  await page.locator('#screen').evaluate(img => img.decode());
  const capture = name => page.screenshot({ path: 'captures/' + width + '-' + lang + name + '.png' });
  await capture('');
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
  if (width === 1440 || width === 390) {
    await page.screenshot({ path: 'captures/' + width + '-full.png', fullPage: true });
  }
  if (width <= 600) {
    await page.click('#menu');
    await page.click('#links a[href="#features"]');
    assert.equal(await page.getAttribute('#menu', 'aria-expanded'), 'false');
  }
  for (const name of ['region', 'ab', 'tuner', 'home']) {
    await page.click('[data-view="' + name + '"]');
    assert(await page.isVisible('#' + name));
    await page.locator('#screen').evaluate(img => img.decode());
    assert.equal(await page.getAttribute('#screen', 'src'), 'assets/' + lang + '-' + name + '.webp');
  }
  await page.click('#preview');
  assert(await page.isVisible('#zoom'));
  await page.keyboard.press('Escape');
  await page.click('#language');
  assert.equal(await page.getAttribute('html', 'lang'), lang === 'zh' ? 'en' : 'zh-CN');
  await page.click('#copy');
  await page.getByText(lang === 'zh' ? 'Copied' : '已复制', { exact: true }).waitFor();
  await page.click('#mute');
  await page.click('#play');
  await page.waitForFunction(() => document.querySelector('audio').currentTime > 0.3);
  const initialPreset = await page.inputValue('#preset');
  for (const name of ['dry', 'wet', 'clean', 'crunch', 'lead', 'space', 'strike', 'bass-di', 'glass', 'heavy', 'swell', 'dual']) {
    if (name === 'dry' || name === 'wet') await page.click('#' + name);
    else await page.selectOption('#preset', name);
    await page.waitForFunction(src => {
      const audio = document.querySelector('audio');
      return audio.currentSrc.endsWith(src) && audio.readyState >= 2 && !audio.paused && audio.currentTime > .25;
    }, (name === 'wet' ? initialPreset : name) + '.mp3');
  }
  await page.click('#play');
  await page.locator('#seek').press('Home');
  await page.locator('#seek').press('ArrowRight');
  assert.equal(await page.inputValue('#seek'), '0.1');
  await page.close();
  console.log('Passed', { width, height, lang });
}

try {
  await waitForDeployment();
  for (const viewport of [[1440, 960, 'zh'], [390, 844, 'zh'], [1280, 800, 'en'], [768, 1024, 'zh'], [320, 720, 'en']]) {
    await check(...viewport);
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
