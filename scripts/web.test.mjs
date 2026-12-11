import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { startFixture } from './web-fixture.mjs';

let fixture;
before(async () => { fixture = await startFixture(); });
after(() => fixture?.close());

// Unlike isVisible(), this also detects clipping, overlays and off-screen controls.
function hitAtCenter(el) {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight &&
    el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
}

async function railState(page, expanded) {
  const toggle = page.locator('#btnToggleRail');
  await page.locator('#btnAudit').waitFor({ state: expanded ? 'visible' : 'hidden' });
  assert.equal(await toggle.getAttribute('aria-controls'), 'studioRailTools');
  assert.equal(await toggle.getAttribute('aria-expanded'), String(expanded));
  assert.ok(await toggle.evaluate(hitAtCenter), 'rail toggle must remain on screen and clickable');
}

async function moreState(page, expanded) {
  const more = page.locator('#btnMoreTools');
  assert.equal(await more.getAttribute('aria-controls'), 'railMoreTools');
  assert.equal(await more.getAttribute('aria-expanded'), String(expanded));
  await page.locator('#railMoreTools #btnBrush').waitFor({ state: expanded ? 'visible' : 'hidden' });
}

for (const advanced of [false, true]) {
  test(`rail restores the ${advanced ? 'open' : 'never-opened'} advanced group without closing its dock`, async t => {
    const page = await fixture.open(t);
    const toggle = page.locator('#btnToggleRail');
    const more = page.locator('#btnMoreTools');
    const tools = page.locator('#studioRailTools');
    await railState(page, true);
    await moreState(page, false);
    if (advanced) {
      await more.click();
      await moreState(page, true);
    }
    await page.locator(advanced ? '#btnBrush' : '#btnClip').click();
    const option = page.locator(advanced ? '#brushDock #brushRadSlider' : '#clipDock #clipYMax');
    await option.waitFor();
    const initial = await option.inputValue();
    await option.press(initial === await option.getAttribute('min') ? 'End' : 'Home');
    const chosen = await option.inputValue();
    assert.notEqual(chosen, initial);

    await toggle.click();
    await railState(page, false);
    await option.waitFor();
    await page.keyboard.press('Tab');
    assert.ok(!await tools.evaluate(el => el.contains(document.activeElement)), 'Tab entered the collapsed tools');
    assert.deepEqual(await tools.locator('button').evaluateAll(buttons => buttons.filter(b => {
      b.focus();
      return b === document.activeElement;
    }).map(b => b.id)), [], 'collapsed tools must not take focus');

    await toggle.press(advanced ? 'Enter' : 'Space');
    await railState(page, true);
    await moreState(page, advanced);
    if (advanced) {
      await more.click();
      await moreState(page, false);
      await option.waitFor();
      await more.press('Space');
      await moreState(page, true);
    }
    await toggle.dblclick();
    await railState(page, true);
    await moreState(page, advanced);
    await toggle.click({ clickCount: 3 });
    await railState(page, false);
    await option.waitFor();
    assert.equal(await option.inputValue(), chosen, 'the open dock must retain its chosen value');
  });
}

function twoColumns([a, b, c, d]) {
  assert.ok(a.x + a.width <= b.x + 1 && Math.abs(a.y - b.y) <= 2, 'first pair must be side by side');
  assert.ok(c.y >= a.y + a.height - 1 && Math.abs(c.y - d.y) <= 2, 'next pair must form a second row');
  assert.ok(Math.abs(a.x - c.x) <= 2 && Math.abs(b.x - d.x) <= 2, 'both rows must share two columns');
}

function overlaps(a, b) {
  return a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

test('short viewport: two columns, unobstructed toggle and last tool reachable by wheel', async t => {
  const page = await fixture.open(t, { viewport: { width: 1024, height: 400 }, reducedMotion: 'reduce', warnings: true });
  const box = selector => page.locator(selector).boundingBox();
  const footer = page.locator('#fallbackAtlasFooterBar');
  await footer.waitFor();
  await page.locator('#crashRecoveryBanner').waitFor();
  if (await page.locator('#clientJarBackdrop').isVisible()) await page.locator('#btnCloseClientJarModal').click();
  await page.locator('#btnMoreTools').click();
  await moreState(page, true);
  await railState(page, true);
  twoColumns(await Promise.all(['#btnAudit', '#btnClip', '#btnPartsHistory', '#btnArch'].map(box)));
  twoColumns(await Promise.all(['#btnBrush', '#btnPin', '#btnMeasure', '#btnPlan'].map(box)));
  const rail = await box('#studioToolRail');
  for (const bar of ['.topbar', '#crashRecoveryBanner', '#fallbackAtlasFooterBar']) {
    assert.ok(!overlaps(rail, await box(bar)), `rail overlaps ${bar}`);
  }

  const last = page.locator('#railMoreTools button').last();
  const before = await last.boundingBox();
  const more = await box('#btnMoreTools');
  await page.mouse.move(more.x + more.width / 2, more.y + more.height / 2);
  await page.mouse.wheel(0, 1000);
  await page.waitForFunction(hitAtCenter, await last.elementHandle());
  const end = await last.boundingBox();
  assert.ok(end.y < before.y, 'the wheel must actually scroll the tools');
  assert.ok(end.y + end.height <= (await footer.boundingBox()).y, 'last tool must clear the footer');
  await railState(page, true);
  await page.mouse.click(end.x + end.width / 2, end.y + end.height / 2);
  await page.locator('#perturbDock').waitFor();
});

async function iconOnly(button) {
  await button.waitFor();
  const text = (await button.innerText()).trim();
  assert.ok(!text || /^[x\u00d7\u2715-\u2718]$/iu.test(text), `unexpected visible button label: ${text}`);
  assert.ok(text || await button.locator('svg, img').first().isVisible(), 'missing visible button icon');
}

async function reducedMotion(locator) {
  const moving = await locator.evaluateAll(nodes => nodes.flatMap(el => {
    const css = getComputedStyle(el);
    const long = times => times.split(',').some(t => parseFloat(t) * (t.trim().endsWith('ms') ? 1 : 1000) > 1);
    const animated = css.animationName !== 'none' && long(css.animationDuration);
    const transitioning = /\b(all|transform|translate|scale|rotate|inset|top|left)\b/.test(css.transitionProperty) && long(css.transitionDuration);
    return animated || transitioning ? [el.id || el.className] : [];
  }));
  assert.deepEqual(moving, [], 'reduced motion must suppress panel and control movement');
}

for (const [opener, id] of [['#btnStudio', '#studioBackdrop'], ['#btnTaskWizard', '#taskWizardBackdrop']]) {
  test(`${id}: named icon-only close works with reduced motion`, async t => {
    const page = await fixture.open(t, { reducedMotion: 'reduce' });
    await page.locator(opener).click();
    const layer = page.locator(id);
    const close = layer.locator('.studio-head').getByRole('button', { name: /\u5173\u95ed|close/i });
    await iconOnly(close);
    await reducedMotion(page.locator(`${id}, ${id} .studio-modal, #btnToggleRail`));
    await close.click();
    await layer.waitFor({ state: 'hidden' });
  });
}

test('Studio loads under its strict CSP and records wizard progress only when selected', async t => {
  const page = await fixture.open(t);
  const progress = page.locator('#taskWizardProgressPill');
  assert.ok(!await progress.isVisible());
  await page.locator('#btnTaskWizard').click();
  await page.locator('#taskWizardCards button[data-template="single_building"]').click();
  await page.locator('#taskWizardDetail .tw-step-list').getByRole('checkbox').first().click();
  const layer = page.locator('#taskWizardBackdrop');
  await layer.click({ position: { x: 2, y: 2 } });
  await layer.waitFor({ state: 'hidden' });
  await progress.waitFor();
  assert.match(await progress.innerText(), /1\s*\/\s*\d+/);
});

test('file:// manual: sound icon has an accessible name and toggles both ways offline', async t => {
  const page = await fixture.open(t, { manual: true });
  assert.equal(new URL(page.url()).protocol, 'file:');
  const sound = page.getByRole('button', { name: /\u97f3\u6548|sound/i });
  await sound.focus();
  await iconOnly(sound);
  const off = await sound.ariaSnapshot();
  await sound.click();
  await iconOnly(sound);
  assert.notEqual(await sound.ariaSnapshot(), off, 'name or pressed state must announce the sound change');
  await sound.press('Space');
  await iconOnly(sound);
  assert.equal(await sound.ariaSnapshot(), off);
});

test('Studio language toggle switches UI between Chinese and English', async t => {
  const page = await fixture.open(t, { locale: 'zh-CN' });
  const langBtn = page.locator('#btnLangToggle');
  const langTxt = page.locator('#btnLangToggleText');
  const wizardBtn = page.locator('#btnTaskWizard');
  assert.equal((await langTxt.innerText()).trim(), 'EN');
  assert.equal(await page.evaluate(() => document.documentElement.lang), 'zh-CN');
  await langBtn.click();
  assert.equal((await langTxt.innerText()).trim(), '中文');
  assert.equal(await page.evaluate(() => document.documentElement.lang), 'en');
  assert.match(await wizardBtn.innerText(), /Wizard/i);
  await langBtn.click();
  assert.equal((await langTxt.innerText()).trim(), 'EN');
  assert.match(await wizardBtn.innerText(), /任务向导/);
});

test('Studio defaults to English under an en-US browser locale and toggles back to Chinese', async t => {
  const page = await fixture.open(t, { locale: 'en-US' });
  const langBtn = page.locator('#btnLangToggle');
  const langTxt = page.locator('#btnLangToggleText');
  const wizardBtn = page.locator('#btnTaskWizard');
  assert.equal((await langTxt.innerText()).trim(), '中文');
  assert.equal(await page.evaluate(() => document.documentElement.lang), 'en');
  assert.match(await wizardBtn.innerText(), /Wizard/i);
  await langBtn.click();
  assert.equal((await langTxt.innerText()).trim(), 'EN');
  assert.equal(await page.evaluate(() => document.documentElement.lang), 'zh-CN');
  assert.match(await wizardBtn.innerText(), /任务向导/);
});

test('tutorial_5min wizard template loads project and runs interactive step', async t => {
  const page = await fixture.open(t, { locale: 'zh-CN', reducedMotion: 'reduce' });
  await page.locator('#btnTaskWizard').click();
  await page.locator('#taskWizardCards button[data-template="tutorial_5min"]').click();
  await page.locator('#taskWizardDetail .tw-local-gen button.primary').click();
  // Wait for the async load and second renderWizard() pass to finish before clicking a step.
  await page.locator('#taskWizardDetail .tw-local-gen-stat').waitFor({ state: 'visible' });
  const firstStepBtn = page.locator('#taskWizardDetail .tw-step-list button:not([disabled])').first();
  await firstStepBtn.waitFor({ state: 'visible' });
  await firstStepBtn.click();
  await page.locator('#taskWizardDetail .tw-step-list input[type="checkbox"]:checked').first().waitFor({ state: 'attached' });
  await page.locator('#taskWizardDetail .tw-step-list button:not([disabled])').first().waitFor({ state: 'visible' });
  const layer = page.locator('#taskWizardBackdrop');
  await layer.click({ position: { x: 2, y: 2 } });
  await layer.waitFor({ state: 'hidden' });
  const progress = page.locator('#taskWizardProgressPill');
  await progress.waitFor();
  assert.match(await progress.innerText(), /1\s*\/\s*3/);
});
