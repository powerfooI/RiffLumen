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
  for (const path of ['index.html', 'style.css', 'site.js', 'player.js', 'audio/waveforms.json']) {
    const expected = readFileSync(path, 'utf8');
    for (let attempt = 1; ; attempt++) {
      const response = await fetch(site + path + '?check=' + revision + '-' + attempt);
      if (response.ok && await response.text() === expected) break;
      assert(attempt < 36, 'Published file did not update: ' + path);
      await delay(6000);
    }
  }
}

async function checkLanguagePreference() {
  const page = await browser.newPage({ locale: 'fr-FR' });
  const check = async (query, expected) => {
    await page.goto(site + query);
    assert.equal(await page.getAttribute('html', 'lang'), expected);
    assert.equal(await page.textContent('#preset-title'), expected === 'en' ? 'Factory presets' : '出厂预设');
  };
  await check('', 'en');
  await page.click('#language');
  await check('', 'zh-CN');
  await check('?lang=en', 'en');
  await check('?lang=invalid', 'zh-CN');
  await page.close();
}

async function checkPicker(page, width, height, capture) {
  const preset = page.getByRole('combobox');
  const panel = page.locator('.preset-panel');
  if (width <= 600) await preset.tap();
  else await preset.click();
  assert.equal(await page.getByRole('option').count(), 10);
  const box = await panel.boundingBox();
  assert(box.x >= 0 && box.x + box.width <= width && box.y >= 0 && box.y + box.height <= height);
  assert.equal(await page.locator('#preset-options [aria-selected=true]').getAttribute('data-clip'), 'crunch');
  await capture('-presets');
  if (width === 1440) {
    const player = await page.locator('.player').boundingBox();
    await page.screenshot({ path: 'captures/presets.png', clip: {
      x: player.x - 20, y: box.y - 25, width: box.width + 220, height: player.y + player.height - box.y + 55,
    } });
  }
  await page.keyboard.press('End');
  assert.equal(await preset.getAttribute('aria-activedescendant'), 'preset-dual');
  await page.keyboard.press('Escape');
  assert(await panel.isHidden());
  assert.equal(await page.textContent('#preset-name'), 'CRUNCH');

  await preset.press('Enter');
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  assert(await panel.isHidden());
  assert.equal(await page.textContent('#preset-name'), 'LEAD');
  await preset.press('Space');
  await page.keyboard.type('cr');
  await page.keyboard.press('Space');
  assert.equal(await page.textContent('#preset-name'), 'CRUNCH');
  assert(await page.locator('#audio').evaluate(audio => audio.paused));
  await preset.click();
  await page.click('#wet');
  assert(await panel.isHidden());
  await preset.click();
  await page.keyboard.press('Tab');
  assert(await panel.isHidden());
}

async function checkTakes(page, width, lang) {
  const tracks = { lead: 13, riff: 14, bass: 18, rhythm: 11 };
  const seek = page.locator('#seek');
  const sources = new Set();
  const waves = new Set();
  await page.click('#dry');
  for (const [name, seconds] of Object.entries(tracks)) {
    await seek.press('ArrowRight');
    const button = page.locator('[data-take="' + name + '"]');
    if (width <= 600) await button.tap();
    else await button.click();
    assert.equal(await page.locator('.takes [aria-pressed=true]').getAttribute('data-take'), name);
    assert.equal(await page.textContent('#duration'), '0:' + seconds);
    assert.equal(await seek.getAttribute('max'), String(seconds));
    assert.equal(await seek.inputValue(), '0');
    assert.equal(await page.getAttribute('#audio', 'src'), 'audio/' + name + '/dry.mp3');
    assert.equal(await page.getAttribute('#preset', 'value'), 'crunch');
    assert(await page.locator('#audio').evaluate(audio => audio.paused));
    sources.add(await page.getAttribute('#source', 'href'));
    waves.add(await page.locator('canvas').evaluate(c => c.toDataURL()));
  }
  assert.equal(sources.size, 4);
  assert.equal(waves.size, 4);
  await page.click('#wet');
  if (width === 390 || width === 1440) {
    await page.click('[data-take="lead"]');
    await page.click('#preset');
    await page.click('[data-clip="strike"]');
    await page.click('#dry');
    await page.locator('.player').screenshot({ path: 'captures/' + width + '-' + lang + '-dry.png' });
    await page.click('[data-take="rhythm"]');
    await page.click('#preset');
    await page.click('[data-clip="crunch"]');
  }
}

async function check(width, height, locale) {
  const lang = locale.startsWith('zh') ? 'zh' : 'en';
  const page = await browser.newPage({
    viewport: { width, height }, locale, hasTouch: width <= 600, reducedMotion: 'reduce',
  });
  page.on('pageerror', error => errors.push(error.message));
  page.on('response', res => { if (res.status() >= 400) errors.push(res.url()); });
  page.setDefaultTimeout(12000);
  await page.goto(site + '?check=' + revision, { waitUntil: 'networkidle' });
  assert.equal(await page.getAttribute('html', 'lang'), lang === 'zh' ? 'zh-CN' : 'en');
  await page.locator('#screen').evaluate(img => img.decode());
  const capture = name => page.screenshot({ path: 'captures/' + width + '-' + lang + name + '.png' });
  await capture('');
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
  if (width === 1440 || width === 390) {
    await page.screenshot({ path: 'captures/' + width + '-full.png', fullPage: true });
  }
  await checkPicker(page, width, height, capture);
  await checkTakes(page, width, lang);
  if (width <= 600) {
    await page.click('#menu');
    await page.click('#links a[href="#features"]');
    assert.equal(await page.getAttribute('#menu', 'aria-expanded'), 'false');
  }
  const downloads = 'https://github.com/powerfooI/RiffLumen/releases/download/v0.4.0/';
  assert.equal(await page.getAttribute('.primary', 'href'), downloads + 'RiffLumen-0.4.0-macOS-arm64.dmg');
  assert.equal(await page.getAttribute('.release a', 'href'), 'https://github.com/powerfooI/RiffLumen/releases/tag/v0.4.0');
  assert.equal(await page.locator('.pack-download').count(), 2);
  for (const link of await page.locator('.pack-download').all()) {
    assert.equal(await link.getAttribute('href'), downloads + 'RiffLumen-Ampero-II-Stomp-99-Unofficial-v0.4.0.zip');
  }
  const guide = 'https://github.com/powerfooI/RiffLumen/blob/v0.4.0/docs/desktop-guide';
  const checkGuides = async language => {
    const href = guide + (language === 'zh' ? '.zh-CN.md' : '.md');
    assert.deepEqual(await page.locator('.guide').evaluateAll(links => links.map(a => a.href)), [href, href]);
  };
  await checkGuides(lang);
  assert((await page.textContent('.terminal code')).includes('git switch --detach v0.4.0'));
  for (const name of ['packs', 'region', 'ab', 'match', 'tuner', 'home']) {
    await page.click('[data-view="' + name + '"]');
    assert(await page.isVisible('#' + name));
    assert.equal(await page.isVisible('#packs .pack-download'), name === 'packs');
    await page.locator('#screen').evaluate(img => img.decode());
    assert.equal(await page.getAttribute('#screen', 'src'), 'assets/' + lang + '-' + name + '.webp');
  }
  await page.click('#preview');
  assert(await page.isVisible('#zoom'));
  await page.keyboard.press('Escape');
  await page.click('#language');
  assert.equal(await page.getAttribute('html', 'lang'), lang === 'zh' ? 'en' : 'zh-CN');
  await checkGuides(lang === 'zh' ? 'en' : 'zh');
  await page.click('#copy');
  await page.getByText(lang === 'zh' ? 'Copied' : '已复制', { exact: true }).waitFor();
  await page.click('#mute');
  await page.click('#play');
  await page.waitForFunction(() => document.querySelector('audio').currentTime > 0.3);
  // Test timeline continuity across Dry/Wet and a reset on a different performance.
  await page.locator('#audio').evaluate(audio => { audio.currentTime = 4; });
  await page.click('#dry');
  await page.waitForFunction(() => {
    const audio = document.querySelector('audio');
    return audio.currentSrc.endsWith('rhythm/dry.mp3') && !audio.paused && audio.currentTime >= 4;
  });
  await page.click('[data-take="bass"]');
  await page.waitForFunction(() => {
    const audio = document.querySelector('audio');
    return audio.currentSrc.endsWith('bass/dry.mp3') && !audio.paused && audio.currentTime > .1 && audio.currentTime < 3;
  });
  await page.locator('#audio').evaluate(audio => { audio.currentTime = 10.2; });
  await page.waitForFunction(() => document.querySelector('#elapsed').textContent === '0:10');
  await page.click('#wet');
  await page.waitForFunction(() => {
    const audio = document.querySelector('audio');
    return audio.currentSrc.endsWith('bass/crunch.mp3') && !audio.paused && audio.currentTime >= 10;
  });
  await page.click('[data-take="rhythm"]');
  await page.waitForFunction(() => {
    const audio = document.querySelector('audio');
    return audio.currentSrc.endsWith('rhythm/crunch.mp3') && !audio.paused && audio.currentTime > .1;
  });
  const initialPreset = await page.getAttribute('#preset', 'value');
  for (const name of ['dry', 'wet', 'clean', 'crunch', 'lead', 'space', 'strike', 'bass-di', 'glass', 'heavy', 'swell', 'dual']) {
    if (name === 'dry' || name === 'wet') await page.click('#' + name);
    else {
      await page.click('#preset');
      const option = page.locator('[data-clip="' + name + '"]');
      if (width <= 600) await option.tap();
      else await option.click();
      assert.equal(await page.getAttribute('#preset', 'value'), name);
      assert(await page.locator('.preset-panel').isHidden());
    }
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
  await checkLanguagePreference();
  for (const viewport of [[1440, 960, 'zh-CN'], [390, 844, 'zh-TW'], [1280, 800, 'en-US'], [768, 1024, 'zh-HK'], [320, 720, 'ja-JP']]) {
    await check(...viewport);
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
