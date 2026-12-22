// Takes the screenshots of docs/MANUAL.md from the demo of the built site.
//
//   (cd crates/heh-web && trunk build)
//   firmware/pack.sh crates/heh-web/dist/firmware
//   node e2e/manual.js [name of a picture ...]
const { chromium } = require('playwright');
const http = require('http');
const fs = require('fs');
const path = require('path');

const root = path.join(__dirname, '..');
const dist = path.join(root, 'crates/heh-web/dist');
const out = path.join(root, 'docs/images/manual');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.svg': 'image/svg+xml' };
const server = http.createServer((req, res) => {
  const file = path.join(dist, new URL(req.url, 'http://x').pathname.replace(/\/$/, '/index.html'));
  if (!file.startsWith(dist) || !fs.existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});

const wasd = (p) => p.click('text="W A S D"');
/// Page, height of the picture, and what to do before it is taken.
const pictures = {
  keys: ['Keys', 1130, (p) => p.click('#key-16')],
  actuation: ['Actuation', 1010, async (p) => { await wasd(p); await p.click('text="Rapid trigger"'); }],
  behaviour: ['Key behaviour', 1040, (p) => p.click('.presets >> text="Quick strafing"')],
  macros: ['Macros', 720, async (p) => {
    await p.click('text="Record"');
    for (const k of ['KeyH', 'KeyI']) { await p.keyboard.press(k, { delay: 60 }); await p.waitForTimeout(90); }
    await p.click('text="Stop recording"');
  }],
  controller: ['Controller', 1000, (p) => p.click('text="Walk with W A S D"')],
  lighting: ['Lighting', 900, (p) => p.click('.effects >> text="Rainbow wave"')],
  indicators: ['Indicators', 900, (p) => p.click('.indicators >> text="Caps Lock"')],
  switches: ['Switches', 1180, async (p) => {
    const pick = async (name) => { await p.fill('input[type=search]', name); await p.click('.switch'); await p.fill('input[type=search]', ''); };
    await pick('jade pro');
    for (const k of [16, 17, 18]) await p.click(`#key-${k}`);
    await pick('helios');
    await p.click('text="Clear"');
  }],
  calibration: ['Calibration', 900, async (p) => {
    await p.click('text="Start calibration"');
    await p.click('text="Press all keys for me"');
    await p.waitForSelector('text="All keys calibrated. Save to keep it."');
  }],
  test: ['Test', 900, async (p) => { for (const k of ['KeyH', 'KeyE', 'KeyL', 'KeyL', 'KeyO']) { await p.keyboard.press(k, { delay: 70 }); await p.waitForTimeout(110); } }],
  layout: ['Layout', 850, (p) => p.click('text="ISO"')],
  settings: ['Settings', 900, async () => {}],
  firmware: ['Firmware', 850, async () => {}],
  probe: ['Firmware', 1330, async (p) => { await p.click('summary'); await p.locator('.more').evaluate((e) => { for (const a of [...e.parentNode.children]) if (a !== e) a.remove(); }); }],
};

(async () => {
  await new Promise((r) => server.listen(0, r));
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch();
  const wanted = process.argv.slice(2);
  const queue = Object.entries(pictures).filter(([n]) => !wanted.length || wanted.includes(n));
  const take = async ([name, [page, height, prepare]]) => {
    const p = await browser.newPage({ viewport: { width: 1240, height }, deviceScaleFactor: 1.5 });
    await p.goto(`http://localhost:${server.address().port}/#demo`);
    await p.click(`nav >> text="${page}"`);
    await prepare(p);
    await p.mouse.move(0, 0);
    // The messages would cover something.
    await p.addStyleTag({ content: '.toast-area { display: none !important; }' });
    await p.evaluate(() => scrollTo(0, 0));
    await p.waitForTimeout(400);
    const box = await p.locator('main').boundingBox();
    const png = await p.screenshot({ clip: { x: box.x - 24, y: 65, width: box.width + 48, height: height - 65 } });
    // Playwright cannot write WebP, but the browser can.
    const webp = await p.evaluate(async (data) => {
      const image = new Image();
      image.src = `data:image/png;base64,${data}`;
      await image.decode();
      const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
      canvas.getContext('2d').drawImage(image, 0, 0);
      return canvas.toDataURL('image/webp', 0.82).split(',')[1];
    }, png.toString('base64'));
    fs.writeFileSync(path.join(out, `${name}.webp`), Buffer.from(webp, 'base64'));
    console.log(name, Math.round(webp.length * 0.75 / 1024), 'KB');
    await p.close();
  };
  await Promise.all([0, 1, 2].map(async () => { while (queue.length) await take(queue.shift()); }));
  await browser.close();
  server.close();
})();
