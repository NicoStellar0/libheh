// Drives the built site in Chromium: the demo, and a USB keyboard played by the
// simulator behind a fake navigator.hid that loses and damages packets. Debug
// probes are played in the same way, behind a fake navigator.usb.
//
//   cargo build -p heh-sim --example pipe
//   cargo build -p heh-flash --features sim --example probe
//   (cd crates/heh-web && trunk build)
//   node e2e/check.js [dist folder] [folder for screenshots]
const { chromium } = require('playwright');
const { spawn } = require('child_process');
const assert = require('assert');
const http = require('http');
const fs = require('fs');
const path = require('path');

const root = path.join(__dirname, '..');
const dist = path.resolve(process.argv[2] || path.join(root, 'crates/heh-web/dist'));
const shots = process.argv[3] && path.resolve(process.argv[3]);
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.webp': 'image/webp' };

const crc32 = (data) => ~data.reduce((c, b) => {
  c ^= b;
  for (let i = 0; i < 8; i++) c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0);
  return c;
}, -1) >>> 0;
const bytes = (length, seed) => Buffer.from({ length }, (_, i) => ((i + seed) * 40503) >>> 7);
const loader = bytes(9000, 3);
loader.set([0, 0, 4, 0x20]);
const firmware = (board, version, image) => {
  const h = Buffer.alloc(36);
  h.write('HEHF', 0); h.write(board, 4); h.set(version, 24);
  h.writeUInt32LE(image.length, 28); h.writeUInt32LE(crc32(image), 32);
  return Buffer.concat([h, image]);
};
const image = bytes(40001, 9);

const server = http.createServer((req, res) => {
  // Not the real ones, so that the firmware does not have to be built first.
  if (req.url === '/firmware/heh87.heh') return res.writeHead(200).end(firmware('HEH87', [0, 3, 0], image));
  if (req.url === '/firmware/heh87-loader.bin') return res.writeHead(200).end(loader);
  const file = path.join(dist, new URL(req.url, 'http://x').pathname.replace(/\/$/, '/index.html'));
  if (!file.startsWith(dist) || !fs.existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': types[path.extname(file)] || 'text/plain' });
  fs.createReadStream(file).pipe(res);
});

const nav = (p, name) => p.click(`nav >> text="${name}"`);
const pages = (p) => p.locator('nav button').allTextContents();
const saveShown = (p) => p.locator('text="Save to keyboard"').isVisible();
const led = (p, id) => p.$eval(id, (e) => e.style.getPropertyValue('--led'));
const shot = async (p, name) => { if (shots) await p.screenshot({ path: `${shots}/${name}.png`, fullPage: true }); };
const setNumber = async (p, label, value) => {
  const field = p.locator('label.range', { hasText: label }).locator('input[type=text]');
  await field.fill(value);
  await field.press('Enter');
  await field.blur();
};

const tests = {
  async 'every page fits the window, light and dark, wide and narrow'(open) {
    for (const [colorScheme, width] of [['light', 1440], ['dark', 390]]) {
      const p = await open({ colorScheme, viewport: { width, height: 900 } });
      await p.waitForSelector('.key');
      const fits = async (name) => {
        const over = await p.evaluate(() => document.documentElement.scrollWidth - innerWidth);
        assert(over <= 0, `${name} is ${over} px too wide at ${width}`);
        await shot(p, `${name.toLowerCase().replace(' ', '-')}-${colorScheme}`);
      };
      await fits('Landing');
      await p.click('text="Open the demo"');
      await p.waitForSelector('nav');
      for (const name of await pages(p)) {
        await nav(p, name);
        if (name === 'Keys') await p.click('#key-16');
        if (name === 'Actuation') await p.click('text="W A S D"');
        if (name === 'Key behaviour') await p.click('text="Opposing keys"');
        await p.waitForTimeout(150);
        await fits(name);
      }
    }
  },

  async 'WKL leaves out both Win keys'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Layout');
    const warning = p.locator('text=/No key in this layout opens/');
    assert.equal(await p.locator('#key-22, #key-65').count(), 2);
    assert.equal(await warning.count(), 0);
    await p.click('text="WKL"');
    await p.waitForSelector('#key-22', { state: 'detached' });
    assert.equal(await p.locator('#key-65').count(), 0);
    await warning.waitFor();
    await shot(p, 'wkl');
    // Split right shift has a layer key of its own.
    await p.click('[role=radiogroup][aria-label="Right Shift"] >> text="Split"');
    await warning.waitFor({ state: 'detached' });
    await p.click('text="WK"');
    await p.waitForSelector('#key-22');
  },

  async 'keys are remapped, saved and discarded'(open) {
    const p = await open({}, '#demo');
    await p.click('#key-16');
    await p.click('.drawn >> text="F5"');
    await p.waitForSelector('#key-16 >> text="F5"');
    assert(await saveShown(p));
    await p.click('text="Discard"');
    await p.waitForSelector('#key-16 >> text="A"');
    assert(!(await saveShown(p)));

    // By typing it, then keep it.
    await p.click('text="Type to assign"');
    await p.keyboard.press('KeyM');
    await p.waitForSelector('#key-16 >> text="M"');
    await p.click('text="Stop typing"');
    await p.click('text="Save to keyboard"');
    await p.waitForSelector('text="Saved to the keyboard"');
    assert(!(await saveShown(p)));
  },

  async 'the actuation point decides when a key is pressed'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Actuation');
    await p.click('text="W A S D"');
    await setNumber(p, 'Actuation point', '2.35');
    for (const name of ['W', 'A', 'S', 'D']) await p.waitForSelector(`.key:has(.legend:text-is("${name}")) >> text="2.35"`);
    await p.click('text="Rapid trigger"');
    await setNumber(p, 'Press after moving down', '0.01');
    await setNumber(p, 'Actuation point', '0.20');
    await p.waitForSelector('text=finer than this sensor');
    await p.keyboard.down('KeyD');
    await p.waitForSelector('.key.down:has(.legend:text-is("D"))');
    await p.keyboard.up('KeyD');
    await p.waitForFunction(() => !document.querySelector('.key.down'));
  },

  async 'SOCD lets the last key win'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Key behaviour');
    await p.click('text="Opposing keys"');
    await p.waitForTimeout(200);
    const down = (k) => p.waitForSelector(`.key.down:has(.legend:text-is("${k}"))`);
    await p.keyboard.down('KeyA');
    await down('A');
    await p.keyboard.down('KeyD');
    await down('D');
    assert.equal(await p.locator('.key.down').count(), 1, 'both are down');
    await p.keyboard.up('KeyD');
    await down('A');
    await p.keyboard.up('KeyA');
  },

  async 'calibration measures every key'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Calibration');
    await p.click('text="Start calibration"');
    await p.waitForSelector('text=/Press every key to the bottom: 0 of 86/');
    await p.click('text="Press all keys for me"');
    await p.waitForSelector('text="All keys calibrated. Save to keep it."');
    assert.equal(await p.locator('.key.fault').count(), 0);
    assert(await saveShown(p));
  },

  async 'the board can have several kinds of switches'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Switches');
    const tiles = p.locator('.switch');
    const all = await tiles.count();
    assert(all > 130);
    await p.click('.chips >> text="Wooting"');
    assert.equal(await tiles.count(), 4);
    await p.click('text="Colour"');
    assert.equal(await tiles.count(), all, 'another filter starts with everything');
    await p.click('.chips >> text="Purple"');
    const purple = await tiles.count();
    assert(purple > 3 && purple < 30);
    await p.click('text="Travel"');
    await p.click('.chips >> text="Under 3.4 mm"');
    await p.fill('input[type=search]', 'star mini');
    await p.waitForSelector(`text="1 of ${all} switches"`);
    await p.fill('input[type=search]', '');
    await p.click('.chips >> text="All"');
    await shot(p, 'switches');

    await p.fill('input[type=search]', 'jade gaming');
    await tiles.click();
    await p.waitForSelector('.switch[aria-pressed="true"]');
    assert.equal(await p.locator('.mounted li').count(), 1);
    // W A S D get four others, one after the other. The keyboard keeps four kinds.
    for (const [i, name] of ['star mini', 'lekker l60', 'raptor he v2', 'helios'].entries()) {
      await p.click(`#key-${[16, 17, 18, 19][i]}`);
      await p.fill('input[type=search]', name);
      await tiles.click();
      if (i < 3) await p.waitForSelector('text=/^1 key uses/');
      else await p.waitForSelector('text=/can keep 4 kinds of switches apart/');
      await p.click('text="Clear"');
    }
    assert.equal(await p.locator('.mounted li').count(), 4);
    assert(await saveShown(p));
    await shot(p, 'switches-mixed');
    await p.click('text="Select 83 keys"');
    await p.fill('input[type=search]', 'helios');
    await tiles.click();
    await p.waitForSelector('text=/^83 keys use the TTC Helios/');
    assert.equal(await p.locator('.mounted li').count(), 4, 'the curve of the old one is free again');

    await p.click('text="My switch is not listed"');
    await p.fill('text=Maker and name', 'Example Switch & Co');
    const link = await p.getAttribute('text="Request on GitHub"', 'href');
    assert.equal(new URL(link).searchParams.get('title'), 'Switch request: Example Switch & Co');

    // The slider ends where the shortest switch of the chosen keys does.
    const longest = () => p.getAttribute('label.range >> nth=0 >> input[type=range]', 'max');
    await nav(p, 'Actuation');
    await p.click('#key-17');
    assert.equal(await longest(), '4');
    await p.click('#key-16');
    assert.equal(await longest(), '2.8');
  },

  async 'what is configured is what is typed'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Key behaviour');
    for (const name of ['Stop on release', 'Useful Caps Lock']) {
      await p.click(`.presets >> text="${name}"`);
      await p.click('text="Set it up"');
      await p.waitForSelector(`text="${name} is set up"`);
    }
    assert.equal(await p.locator('.list [aria-pressed]').count(), 5);
    await shot(p, 'presets');
    await nav(p, 'Test');
    const rows = () => p.locator('.presses tbody th').allTextContents();
    const newest = (name) => p.waitForSelector(`.presses tbody tr:first-child th:text-is("${name}")`);
    await p.keyboard.press('CapsLock', { delay: 120 });
    await newest('Esc');
    await p.keyboard.down('CapsLock');
    await newest('L Ctrl');
    await p.keyboard.up('CapsLock');
    await p.click('text="Clear"');
    await p.keyboard.press('KeyA', { delay: 200 });
    await newest('D');
    assert.deepEqual(await rows(), ['D', 'A']);
    await p.waitForSelector('.presses tbody tr:first-child td:text-is("40 ms")');
    await shot(p, 'typed');

    await p.click('text="Record this key"');
    await p.keyboard.press('KeyA', { delay: 200 });
    await p.waitForTimeout(200);
    const [file] = await Promise.all([p.waitForEvent('download'), p.click('text="Stop and save the file"')]);
    const lines = fs.readFileSync(await file.path(), 'utf8').trim().split('\n');
    assert.equal(lines[0], 'ms,raw,travel_mm,pressed');
    assert(lines.length > 10 && lines.some((l) => l.endsWith(',1')), `${lines.length} lines`);
  },

  async 'keys are found by what they do, and moved in sets'(open) {
    const p = await open({}, '#demo');
    await p.click('#key-16');
    await p.fill('.find', 'copy');
    await p.hover('.codes button >> nth=0');
    await p.waitForSelector('.explain >> text=/Copy/');
    await p.click('.codes >> text="Ctrl+C"');
    await p.waitForSelector('#key-16 >> text="Ctrl+C"');
    await p.fill('.find', 'nothing like this');
    await p.waitForSelector('text=/No key does that/');
    await p.click('[role=tab]:text-is("Mouse")');
    await p.click('.codes >> text="Wheel up"');
    await p.waitForSelector('#key-16 >> text="Wheel up"');
    await p.click('text="Discard"');
    await p.waitForSelector('#key-16 >> text="A"');

    await p.click('text="Dvorak"');
    await p.waitForSelector('text="Letters are Dvorak"');
    assert.equal(await p.locator('#key-17 .legend').textContent(), 'O');
    await p.click('text="QWERTY"');
    await p.waitForSelector('#key-17 >> text="S"');
    await p.click('text="Swap Alt and Win"');
    await p.waitForSelector('#key-22 >> text="L Alt"');
    await p.click('text="Arrows at the bottom right"');
    await p.waitForFunction(() => [...document.querySelectorAll('.key .legend')].filter((e) => e.textContent === 'Up').length === 2);
  },

  async 'the controller follows the depth of a key'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Controller');
    const level = (name) => p.$eval(`.pad [aria-label="${name}"]`, (e) => +e.style.getPropertyValue('--z'));
    await p.click('text="Walk with W A S D"');
    await p.waitForSelector('text="Walk with W A S D is set up"');
    assert.equal(await level('Left stick up'), 0);
    await p.keyboard.down('KeyW');
    await p.waitForFunction(() => +document.querySelector('.pad [aria-label="Left stick up"]').style.getPropertyValue('--z') > 0.95);
    await p.keyboard.up('KeyW');

    // One more key, by clicking a part and then the board.
    await p.click('.pad [aria-label="A"]');
    await p.click('.key:has(.legend:text-is("Space"))');
    await p.waitForSelector('.key.picked:has(.legend:text-is("Space")) >> text="A"');
    await p.keyboard.down('Space');
    await p.waitForFunction(() => +document.querySelector('.pad [aria-label="A"]').style.getPropertyValue('--z') === 1);
    await p.keyboard.up('Space');

    // Drag the first point of the curve.
    const line = await p.getAttribute('.curve .line', 'd');
    await p.locator('.curve').scrollIntoViewIfNeeded();
    const box = await p.locator('.curve circle').first().boundingBox();
    await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await p.mouse.down();
    await p.mouse.move(box.x + 30, box.y - 40, { steps: 4 });
    await p.mouse.up();
    assert.notEqual(await p.getAttribute('.curve .line', 'd'), line);
    await shot(p, 'controller-used');
    await p.click('text="Save to keyboard"');
    await p.waitForSelector('text="Save to keyboard"', { state: 'detached' });
  },

  async 'indicators show where they shine'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Indicators');
    await p.click('.indicators >> text="Macro running"');
    await p.click('.key:has(.legend:text-is("F9"))');
    await p.waitForSelector('.indicators li:has-text("Macro running") >> text="F9"');
    const key = await p.locator('.key:has(.legend:text-is("F9"))').getAttribute('id');
    await p.waitForFunction((id) => !['', 'rgb(0 0 0)'].includes(document.getElementById(id).style.getPropertyValue('--led')), key);
    for (const k of ['F10', 'F11', 'F12']) await p.click(`.key:has(.legend:text-is("${k}"))`);
    await p.click('.key:has(.legend:text-is("F8"))');
    await p.waitForSelector('text=/At most 4 keys/');
    await p.click('.key:has(.legend:text-is("F9"))');
    await p.waitForSelector('.indicators li:has-text("Macro running") >> text="F10, F11, F12"');
    assert(await saveShown(p));
  },

  async 'a preset shows what the computer will see'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Key behaviour');
    await p.click('.presets >> text="Quick strafing"');
    const spans = (i) => p.locator(`.preview .sent dd >> nth=${i} >> i`).count();
    assert.deepEqual([await spans(0), await spans(1)], [2, 1]);
    await p.click('.segmented >> text="Typing"');
    assert.equal(await p.locator('.presets >> text="Quick strafing"').count(), 0);
    await p.click('.presets >> text="Digits as F keys"');
    await p.click('text="Set it up"');
    assert.equal(await p.locator('.list [aria-pressed]').count(), 12);
  },

  async 'keys on the keyboard change what the page shows'(open) {
    const p = await open({}, '#demo');
    await p.click('#key-16');
    await p.click('[role=tab]:text-is("Keyboard")');
    await p.click('.codes >> text="Win lock"');
    await nav(p, 'Settings');
    const lock = p.locator('label.toggle', { hasText: 'Win' }).locator('input').first();
    assert.equal(await lock.isChecked(), false);
    // The key has no letter any more, so touch it.
    await nav(p, 'Test');
    const box = await p.locator('#key-16').boundingBox();
    await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await p.mouse.down();
    await p.waitForTimeout(200);
    await p.mouse.up();
    await p.waitForSelector('.presses >> text="Win lock"');
    await nav(p, 'Settings');
    await p.waitForFunction(() => [...document.querySelectorAll('label.toggle')].some((l) => /Win/.test(l.textContent) && l.querySelector('input').checked));
  },

  async 'influence between keys is measured'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Calibration');
    await p.click('text="Measure"');
    await p.waitForTimeout(400);
    await p.click('text="Press some keys for me"');
    await p.waitForSelector('text=/^[3-9] keys measured. The strongest is 0.0\\d+ mm. The keyboard ignores/');
    assert((await p.locator('.faults li').count()) > 0);
    await shot(p, 'influence');
  },

  async 'effects can be chosen, written and stored'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Lighting');
    await p.click('.effects >> text="Solid"');
    await p.click('text="Write your own"');
    await p.fill('textarea', 'rgb(1, 0, 0');
    await p.waitForSelector('[role=alert]');
    assert(await p.isDisabled('text="Store as effect 1"'));
    await p.fill('textarea', 'rgb(1, 0, 0)');
    await p.click('text="Store as effect 1"');
    await p.waitForSelector('text="Stored as effect 1"');
    await p.click('text="Effects"');
    await p.waitForSelector('button[aria-pressed=true] >> text="Own effect 1"');
    await p.waitForTimeout(100);
    assert.match(await led(p, '#key-16'), /^rgb\((?!0)\d+,? 0,? 0\)$/);
  },

  async 'options show what they do'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Lighting');
    // Every effect draws something, and no two the same.
    const picture = (e) => e.toDataURL();
    const effects = p.locator('.effects canvas');
    const drawn = await effects.evaluateAll((all) => all.map((c) => c.toDataURL()));
    assert(drawn.length >= 39);
    assert.equal(new Set(drawn).size, drawn.length);
    const wave = p.locator('.effect', { hasText: 'Rainbow wave' });
    const still = await wave.locator('canvas').evaluate(picture);
    await p.waitForTimeout(200);
    assert.equal(await wave.locator('canvas').evaluate(picture), still);
    await wave.hover();
    await p.waitForTimeout(200);
    assert.notEqual(await wave.locator('canvas').evaluate(picture), still);
    await p.click('.segmented >> text="Underglow"');
    await p.waitForTimeout(200);
    assert.notEqual(await wave.locator('canvas').evaluate(picture), still);

    await nav(p, 'Actuation');
    await p.click('text="W A S D"');
    for (const [name, presses] of [['Fixed point', 1], ['Rapid trigger', 2], ['Continuous', 3]]) {
      const choice = p.locator('.entry', { hasText: name }).first();
      assert.equal(await choice.locator('.sent').count(), presses, name);
      await choice.click();
      assert.equal(await choice.getAttribute('aria-checked'), 'true');
      assert.equal(await p.locator('.triple [aria-checked=true]').count(), 1);
    }

    await nav(p, 'Key behaviour');
    await p.click('text="Opposing keys"');
    await p.click('text="Neither"');
    await p.waitForSelector('.list [aria-pressed=true] >> text="Neither"');
    await p.keyboard.down('KeyA');
    await p.waitForSelector('.key.down:has(.legend:text-is("A"))');
    await p.keyboard.down('KeyD');
    await p.waitForFunction(() => !document.querySelector('.key.down'));
  },

  async 'games run on the keys'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Lighting');
    await p.click('text="Games"');
    await p.click('text="Play"');
    await p.waitForSelector('.status:text("Length 3")');
    await p.keyboard.press('ArrowDown');
    const before = await p.$$eval('.key', (k) => k.map((e) => e.style.getPropertyValue('--led')).join());
    await p.waitForTimeout(500);
    const after = await p.$$eval('.key', (k) => k.map((e) => e.style.getPropertyValue('--led')).join());
    assert.notEqual(before, after, 'the snake stands still');
    await shot(p, 'snake');
    await p.keyboard.press('Escape');
    await p.click('text="Minesweeper"');
    await p.click('text="Play"');
    await p.waitForSelector('.status:text("mines, 0 flags")');
    await p.keyboard.press('Shift+KeyQ');
    await p.waitForSelector('.status:text("mines, 1 flag")');
    await p.keyboard.press('KeyG');
    await p.waitForTimeout(300);
    await shot(p, 'mines');
    await p.click('text="Stop"');
  },

  async 'macros are recorded'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Macros');
    await p.click('text="Record"');
    await p.keyboard.press('KeyH');
    await p.keyboard.press('KeyI');
    await p.click('text="Stop recording"');
    const steps = await p.locator('.steps li').count();
    assert(steps >= 4, `${steps} steps`);
    assert(await saveShown(p));
  },

  async 'a group lets only the last key count'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Key behaviour');
    await p.click('text="Key group"');
    await p.click('.key:has(.legend:text-is("S"))');
    await p.waitForSelector('.key.picked:has(.legend:text-is("S")) >> text="3"');
    await p.waitForSelector('.list >> text="A, D, S"');
    await shot(p, 'group');
    const only = async (name) => {
      await p.waitForFunction((n) => {
        const down = [...document.querySelectorAll('.key.down .legend')].map((e) => e.textContent);
        return down.join() === n;
      }, name);
    };
    for (const k of ['A', 'S', 'D']) { await p.keyboard.down(`Key${k}`); await only(k); }
    await p.keyboard.up('KeyD');
    await only('S');
    await p.click('text="Take turns"');
    const seen = new Set();
    for (let i = 0; i < 60 && seen.size < 2; i++) {
      seen.add(await p.evaluate(() => [...document.querySelectorAll('.key.down .legend')].map((e) => e.textContent).join()));
      await p.waitForTimeout(10);
    }
    assert(seen.has('A') && seen.has('S'), [...seen].join(' | '));
  },

  async 'a macro repeats while its key is held'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Macros');
    await p.click('text="Add step"');
    await p.click('text="Until pressed again"');
    await p.click('text="While the key is held"');
    await p.waitForSelector('text="1 of 31 steps"');
    await shot(p, 'repeat');
    await nav(p, 'Keys');
    await p.click('#key-16');
    await p.click('[role=tab]:text-is("Macros")');
    await p.click('.codes >> text="Macro 1"');
    await nav(p, 'Test');
    const box = await p.locator('#key-16').boundingBox();
    await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await p.mouse.down();
    await p.waitForFunction(() => document.querySelectorAll('.presses tbody tr').length >= 5);
    await p.mouse.up();
    await p.waitForTimeout(300);
    const count = await p.locator('.presses tbody tr').first().textContent();
    await p.waitForTimeout(200);
    assert.equal(await p.locator('.presses tbody tr').first().textContent(), count, 'still running');
  },

  async 'keys and lights are painted'(open) {
    const p = await open({}, '#demo');
    await nav(p, 'Lighting');
    await p.click('text="Paint"');
    await p.click('text="Off"');
    await p.click('text="All keys"');
    await p.click('text="Red"');
    // Drag from A to D.
    const at = async (k) => { const b = await p.locator(`.key:has(.legend:text-is("${k}"))`).boundingBox(); return [b.x + b.width / 2, b.y + b.height / 2]; };
    await p.mouse.move(...(await at('A')));
    await p.mouse.down();
    await p.mouse.move(...(await at('D')), { steps: 12 });
    await p.mouse.up();
    await p.waitForTimeout(150);
    const colour = (k) => led(p, `.key:has(.legend:text-is("${k}"))`);
    for (const k of ['A', 'S', 'D']) assert.match(await colour(k), /^rgb\([1-9]\d+,? 0,? 0\)$/, k);
    assert.match(await colour('F'), /^rgb\(0,? 0,? 0\)$/);
    await shot(p, 'paint');
    await p.click('text="Effects"');
    await p.waitForSelector('button[aria-pressed=true] >> text="Painted"');
    await p.click('.segmented >> text="Underglow"');
    await p.click('text="Paint"');
    await p.click('text="Colour all lights"');
    await p.click('text="Blue"');
    await p.click('[aria-label="Light 3"]');
    await p.waitForTimeout(150);
    assert.match(await led(p, '#glow-2'), /^rgb\(0,? \d+,? [1-9]\d+\)$/);
    assert.match(await led(p, '#glow-3'), /^rgb\([1-9]\d+,? 0,? 0\)$/);
    await shot(p, 'paint-underglow');
  },

  async 'a profile gets a name and travels as a link'(open) {
    const p = await open({ permissions: ['clipboard-read', 'clipboard-write'] }, '#demo');
    await p.click('#key-16');
    await p.click('.drawn >> text="F5"');
    await nav(p, 'Settings');
    await p.fill('input[maxlength="20"]', 'Shooter');
    await p.press('input[maxlength="20"]', 'Enter');
    await p.waitForSelector('.bar option:text-is("Shooter")', { state: 'attached' });
    await p.click('text="Copy link"');
    await p.waitForSelector('text="Link copied"');
    const link = await p.evaluate(() => navigator.clipboard.readText());
    assert.match(link, /#profile=[\w-]{50,}$/);
    assert(link.length < 1500, `${link.length} characters`);

    const other = await open({}, new URL(link).hash);
    await other.waitForSelector('text="Load into this profile"');
    await shot(other, 'shared');
    await other.click('text="Load into this profile"');
    await other.waitForSelector('text="Profile imported"');
    await nav(other, 'Keys');
    await other.waitForSelector('#key-16 >> text="F5"');
    await nav(other, 'Settings');
    await other.fill('[placeholder="Paste it here"]', link.slice(0, -5));
    await other.click('text="Load into this profile"');
    await other.waitForSelector('text=/incomplete or damaged/');
  },

  async 'firmware is installed, and wrong files are refused'(open) {
    const p = await open({ hid: [] });
    await p.waitForSelector('.key');
    await p.click('text="Connect keyboard"');
    await nav(p, 'Firmware');
    await p.waitForSelector('text="Install version 0.3.0"');
    const file = (board) => ({
      name: 'firmware.heh', mimeType: 'application/octet-stream', buffer: firmware(board, [0, 2, 0], bytes(9000, 1)),
    });
    await p.setInputFiles('input[accept=".heh"]', file('HEH65'));
    await p.waitForSelector('text="This firmware is for HEH65, not for HEH87."');
    await p.setInputFiles('input[accept=".heh"]', file('HEH87'));
    await p.waitForSelector('text="Version 0.2.0, 9 KB. Installed is 0.1.0."');
    await shot(p, 'update');
    await p.click('text="Install"');
    await p.waitForSelector('text=/Installing firmware, \\d+ %/');
    await p.waitForSelector('text=/connects again within a minute/');
    assert.equal(await p.locator('.toast.error').count(), 0);

    // The keyboard comes back by itself.
    await p.waitForSelector('text="Open the demo"');
    await p.evaluate(() => window.replug());
    await nav(p, 'Firmware');
    await p.waitForSelector('text="Version 0.2.0 is installed."');
  },

  async 'a keyboard in recovery mode gets firmware with one click'(open) {
    const p = await open({ hid: ['recovery'] }, '#flash');
    await p.waitForSelector('text="Hold Esc and plug it in again"');
    await shot(p, 'recovery-how');
    await p.click('text="Choose the keyboard"');
    await p.waitForSelector('text="Your HEH87 is in recovery mode"');
    assert.deepEqual(await pages(p), ['Firmware', 'Manual']);
    await nav(p, 'Manual');
    await nav(p, 'Firmware');
    await p.waitForSelector('text="Install version 0.3.0"');
    await shot(p, 'recovery');
    await p.setInputFiles('input[accept=".heh"]', {
      name: 'other.heh', mimeType: 'application/octet-stream', buffer: firmware('HEH65', [0, 2, 0], bytes(900, 1)),
    });
    await p.waitForSelector('text="This firmware is for HEH65, not for HEH87."');
    await p.click('text="Install version 0.3.0"');
    await p.waitForSelector('text=/Installing firmware, \\d+ %/');
    await p.waitForSelector('text=/then choose Connect keyboard/');
    await p.click('text="Connect keyboard"');
    await p.waitForSelector('h1:text-is("Keys")');
    assert((await pages(p)).includes('Actuation'));
  },

  async 'recovery mode can be left without installing'(open) {
    const p = await open({ hid: ['recovery'] });
    await p.click('text="Connect keyboard"');
    await p.click('text="Start without installing"');
    await p.waitForSelector('text=/^The keyboard restarts/');
    await p.evaluate(() => window.unplug());
    await p.evaluate(() => window.replug());
    await p.waitForSelector('h1:text-is("Keys")');
    assert.equal(await p.locator('.toast.error').count(), 0);
  },

  async 'a new keyboard gets its first firmware through a probe'(open) {
    for (const kind of ['dap', 'stlink']) {
      const p = await open({ usb: kind });
      await p.click('text="Install firmware"');
      await p.click('summary');
      if (kind === 'stlink') await p.click('.segmented >> text="ST-Link"');
      await p.waitForSelector('text="Version 0.3.0 and the boot loader."');
      await p.click('text="Choose the probe and flash"');
      await p.waitForSelector('text=/^(Erasing|Writing|Checking).* \\d+ %/');
      await p.waitForSelector('.success');
      await shot(p, `flash-${kind}`);
      const flash = await p.evaluate(() => window.probeFlash());
      const holds = Buffer.from(flash, 'base64');
      assert(holds.subarray(0, loader.length).equals(loader), 'the boot loader differs');
      assert(holds.subarray(0x10000, 0x10000 + image.length).equals(image), 'the firmware differs');
      assert.equal(await p.evaluate(() => window.probeOpen()), false);
    }
  },

  async 'a loose wire is explained, and it can be tried again'(open) {
    const p = await open({ usb: 'loose' }, '#flash');
    await p.click('summary');
    for (let i = 0; i < 2; i++) {
      await p.click('text="Choose the probe and flash"');
      await p.waitForSelector('text=/no controller answers. Check SWDIO/');
      await p.waitForSelector('text="Choose the probe and flash"');
    }
  },

  async 'the manual opens where it is needed'(open) {
    const p = await open({}, '#demo');
    const top = (id) => p.waitForFunction((i) => {
      const y = document.getElementById(i)?.getBoundingClientRect().top;
      return y !== undefined && Math.abs(y) < 60;
    }, `manual-${id}`);
    await nav(p, 'Actuation');
    await p.click('text="Read the manual"');
    await top('actuation');
    await p.evaluate(() => { document.querySelector('.manual article').dataset.seen = 'yes'; });
    await p.click('.manual aside >> text="Macros"');
    await top('macros');
    assert.equal(await p.getAttribute('.manual article', 'data-seen'), 'yes', 'drawn anew');
    for (const image of await p.locator('.manual img').all()) {
      await image.scrollIntoViewIfNeeded();
      await p.waitForFunction((e) => e.complete && e.naturalWidth > 0, await image.elementHandle());
    }
    assert((await p.locator('.manual img').count()) > 8);
    const other = await open({}, '#manual-lighting');
    await other.waitForFunction(() => Math.abs(document.getElementById('manual-lighting').getBoundingClientRect().top) < 60);
  },

  async 'LEDs show on the lighting page, and on the start page when asked for'(open) {
    const p = await open({});
    const lit = () => p.locator('.board.lit .glows i').count();
    await p.waitForSelector('.key');
    assert.equal(await lit(), 0);
    await p.click('text="Lights"');
    await p.waitForSelector('.board.lit');
    assert.equal(await lit(), 20);
    await shot(p, 'landing-lights');
    await p.click('text="Open the demo"');
    await p.waitForSelector('nav');
    assert.equal(await lit(), 0);
    await nav(p, 'Lighting');
    assert.equal(await lit(), 20);
  },

  async 'the demo hides what a board does not have'(open) {
    const p = await open({}, '#demo');
    const choose = (label) => p.selectOption('.bar select', { label });
    await nav(p, 'Lighting');
    await choose('Underglow');
    assert.equal(await p.locator('.board.lit').count(), 0);
    assert.equal(await p.locator('text="Games"').count(), 0);
    assert((await p.locator('.glows i').count()) === 20);
    await choose('Per-key');
    assert.equal(await p.locator('.glows i').count(), 0);
    await choose('None');
    assert(!(await pages(p)).includes('Lighting'));
  },

  async 'a USB keyboard works over a bad cable'(open) {
    const p = await open({ hid: [] });
    await p.waitForSelector('.key');
    await p.click('text="Connect keyboard"');
    await p.waitForSelector('nav');
    assert.equal(await p.locator('text="Demo board with LEDs:"').count(), 0);
    await p.click('#key-16');
    await p.click('.drawn >> text="F5"');
    await p.waitForSelector('text="Save to keyboard"');
    await p.click('text="Save to keyboard"');
    await p.waitForSelector('text="Saved to the keyboard"');

    // Read it back over a new connection.
    await p.click('button.name');
    await p.waitForSelector('text="Open the demo"');
    await p.click('text="Connect keyboard"');
    await p.waitForSelector('#key-16 >> text="F5"');
    await nav(p, 'Controller');
    await p.click('text="Driving"');
    await p.waitForSelector('.key >> text="RT"');

    // The keyboard restarts when it becomes a controller, and the page waits for it.
    // The message of the first save may still be there.
    await p.waitForSelector('text="Saved to the keyboard"', { state: 'detached' });
    await p.click('text="Save to keyboard"');
    await p.waitForSelector('text="Saved to the keyboard"');
    await p.evaluate(() => window.unplug());
    await p.waitForSelector('text=/^Saved. The keyboard restarts/');
    await p.waitForSelector('text="Open the demo"');
    await p.evaluate(() => window.replug());
    await p.waitForSelector('h1:text-is("Controller")');

    await p.waitForTimeout(3000);
    await p.evaluate(() => window.unplug());
    await p.waitForSelector('text=The keyboard was unplugged');
    await p.waitForSelector('text="Open the demo"');
  },

  async 'a bare USB keyboard shows only what it has'(open) {
    const p = await open({ hid: ['bare'] });
    await p.waitForSelector('.key');
    await p.click('text="Connect keyboard"');
    await p.waitForSelector('nav');
    assert.deepEqual(await pages(p), ['Keys', 'Actuation', 'Calibration', 'Test', 'Layout', 'Settings', 'Firmware', 'Manual']);
    await nav(p, 'Actuation');
    await p.click('text="W A S D"');
    assert.equal(await p.locator('text="Rapid trigger"').count(), 0);
    await nav(p, 'Settings');
    assert.equal(await p.locator('[role=radiogroup] >> text="8 kHz"').count(), 0);
    assert.equal(await p.locator('text="N-key rollover"').count(), 0);
  },
};

/// A HID device whose far end is the simulator process.
async function fakeHid(page, args) {
  const board = spawn(path.join(root, 'target/debug/examples/pipe'), args, { stdio: ['pipe', 'pipe', 'inherit'] });
  let [buffer, waiting, count] = [Buffer.alloc(0), [], 0];
  board.stdout.on('data', (d) => {
    buffer = Buffer.concat([buffer, d]);
    for (; buffer.length >= 64; buffer = buffer.subarray(64)) waiting.shift()([...buffer.subarray(0, 64)]);
  });
  await page.exposeFunction('boardReport', async (bytes) => {
    board.stdin.write(Buffer.from(bytes));
    const reply = await new Promise((r) => waiting.push(r));
    count += 1;
    if (count % 41 === 0) return null;
    if (count % 53 === 0) reply[9] ^= 0x10;
    return reply;
  });
  await page.addInitScript(() => {
    const device = {
      opened: false,
      productName: 'HEH87',
      collections: [{ usagePage: 1, usage: 6 }, { usagePage: 0xff48, usage: 1 }],
      oninputreport: null,
      async open() { this.opened = true; },
      async close() { this.opened = false; },
      async sendReport(id, data) {
        if (!this.opened) throw new DOMException('The device is closed', 'InvalidStateError');
        const bytes = new Uint8Array(data.buffer ? data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength) : data);
        window.boardReport([...bytes]).then((r) => r && this.oninputreport?.({ reportId: id, device: this, data: new DataView(new Uint8Array(r).buffer) }));
      },
    };
    const hid = { ondisconnect: null, onconnect: null, getDevices: async () => [], requestDevice: async () => [device] };
    Object.defineProperty(Navigator.prototype, 'hid', { configurable: true, get: () => hid });
    window.replug = () => { device.opened = false; hid.getDevices = async () => [device]; hid.onconnect?.({ device }); };
    window.unplug = () => { device.opened = false; hid.ondisconnect?.({ device }); };
  });
  return board;
}

/// A debug probe, with a chip behind it unless it is `loose`.
async function fakeUsb(page, kind) {
  const probe = spawn(path.join(root, 'target/debug/examples/probe'), [kind], { stdio: ['pipe', 'pipe', 'inherit'] });
  let [buffer, waiting] = [Buffer.alloc(0), []];
  probe.stdout.on('data', (d) => {
    buffer = Buffer.concat([buffer, d]);
    while (buffer.length >= 4 && buffer.length >= 4 + buffer.readUInt32LE()) {
      const end = 4 + buffer.readUInt32LE();
      waiting.shift()(buffer.subarray(4, end).toString('base64'));
      buffer = buffer.subarray(end);
    }
  });
  const ask = (what, length, data = Buffer.alloc(0)) => {
    const head = Buffer.alloc(5, what);
    head.writeUInt32LE(length, 1);
    probe.stdin.write(Buffer.concat([head, data]));
  };
  const answer = (what, length) => new Promise((r) => { waiting.push(r); ask(what, length); });
  await page.exposeFunction('probeSend', (text) => { const d = Buffer.from(text, 'base64'); ask('o', d.length, d); });
  await page.exposeFunction('probeReceive', (length) => answer('i', length));
  await page.exposeFunction('probeFlash', () => answer('f', 0));
  await page.addInitScript((st) => {
    const bulk = (endpointNumber, direction) => ({ endpointNumber, direction, type: 'bulk', packetSize: 64 });
    const face = (interfaceNumber, interfaceClass, interfaceName, endpoints) => {
      const alternate = { alternateSetting: 0, interfaceClass, interfaceName, endpoints };
      return { interfaceNumber, claimed: false, alternate, alternates: [alternate] };
    };
    const debug = st
      ? face(0, 0xff, 'ST-Link Debug', [bulk(1, 'in'), bulk(1, 'out'), bulk(2, 'in')])
      : face(2, 0xff, 'CMSIS-DAP v2 Interface', [bulk(4, 'out'), bulk(5, 'in')]);
    const [send, receive] = st ? [1, 1] : [4, 5];
    let claimed = false;
    const ready = (e, right) => {
      if (!device.opened || !claimed || e !== right) throw new DOMException(`Endpoint ${e} is not ready`, 'NotFoundError');
    };
    const device = {
      opened: false,
      vendorId: st ? 0x0483 : 0x2e8a,
      productId: st ? 0x374b : 0x000c,
      productName: st ? 'STM32 STLink' : 'Debug Probe (CMSIS-DAP)',
      configuration: { configurationValue: 1, interfaces: st ? [debug] : [face(0, 2, 'CDC', []), debug] },
      async open() { this.opened = true; },
      async close() { this.opened = claimed = false; },
      async claimInterface(n) { claimed = n === debug.interfaceNumber; },
      async transferOut(endpoint, data) {
        ready(endpoint, send);
        await window.probeSend(btoa(String.fromCharCode(...data)));
        return { status: 'ok', bytesWritten: data.length };
      },
      async transferIn(endpoint, length) {
        ready(endpoint, receive);
        if (length % 64) throw new DOMException('babble', 'NetworkError');
        const text = atob(await window.probeReceive(length));
        if (!text) return new Promise(() => {});
        return { status: 'ok', data: new DataView(Uint8Array.from(text, (c) => c.charCodeAt()).buffer) };
      },
    };
    const usb = { requestDevice: async ({ filters }) => { if (!filters.length) throw new TypeError(); return device; } };
    Object.defineProperty(Navigator.prototype, 'usb', { configurable: true, get: () => usb });
    window.probeOpen = () => device.opened;
  }, kind === 'stlink');
  return probe;
}

(async () => {
  await new Promise((r) => server.listen(0, r));
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const browser = await chromium.launch();
  let failed = 0;
  const run = async ([name, test]) => {
    const [cleanup, noise] = [[], []];
    const open = async ({ hid, usb, ...options }, hash = '') => {
      const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, ...options });
      const page = await context.newPage();
      page.setDefaultTimeout(15000);
      // Chromium's remark about preloading says nothing about this page.
      page.on('console', (m) => ['error', 'warning'].includes(m.type()) && !/integrity. attribute/.test(m.text()) && noise.push(m.text()));
      page.on('pageerror', (e) => noise.push(e.message));
      cleanup.push(() => context.close());
      if (hid) { const board = await fakeHid(page, hid); cleanup.push(() => board.kill()); }
      if (usb) { const probe = await fakeUsb(page, usb); cleanup.push(() => probe.kill()); }
      await page.goto(`http://localhost:${server.address().port}/${hash}`);
      if (hash) await page.waitForSelector('nav');
      cleanup.page = page;
      return page;
    };
    try {
      await test(open);
      assert.deepEqual([...new Set(noise)], [], 'console output');
      console.log('ok   ', name);
    } catch (e) {
      failed += 1;
      console.log('FAIL ', name, '\n', e.message, [...new Set(noise)]);
      if (cleanup.page) await shot(cleanup.page, `failed-${name.replace(/\W+/g, '-')}`).catch(() => {});
    }
    for (const c of cleanup) await c();
  };
  // Three at a time: each page repaints a whole keyboard sixty times a second.
  const queue = Object.entries(tests).filter(([n]) => n.includes(process.env.ONLY || ''));
  await Promise.all([0, 1, 2].map(async () => { while (queue.length) await run(queue.shift()); }));
  await browser.close();
  server.close();
  process.exit(failed ? 1 : 0);
})();
