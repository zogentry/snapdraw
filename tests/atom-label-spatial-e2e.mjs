// Headless Chrome E2E verification for SnapChem Rust atom-label spatial layout,
// Canvas2D rendering, and SVG export parity (`dist/index.html`).
// Verifies:
// 1. Directional reversal (OH/HO, NH2/H2N, CH3/H3C, CF3/F3C, NO2/O2N, SO3H/HO3S, CO2Et/EtO2C)
// 2. Subscripts, superscript charges (NH3+/H3N+, O-), isotopes (13CH3/H3¹³C, 15NH2), vertical ring-NH stack
// 3. Zero overlap between label boxes, zero label-vs-bond/arrow/text collisions, zero viewBox clipping
// 4. Diagonal double/triple/wedge bond clearance in both Canvas2D & exported SVG (<text> + <tspan>)
// 5. Light & Dark theme CPK ink rendering with zero console/page errors.
import assert from 'node:assert/strict';
import http from 'node:http';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const root = fileURLToPath(new URL('../', import.meta.url));
const html = await readFile(join(root, 'dist/index.html'), 'utf8');

const server = http.createServer((_req, res) => {
  res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
  res.end(html);
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const { port } = server.address();
const baseUrl = `http://127.0.0.1:${port}/index.html?blank=1`;

const browser = await chromium.launch({ headless: true }).catch(() => chromium.launch({ channel: 'chrome', headless: true }));
const pageErrors = [];
const consoleErrors = [];

function makeSpatialV3Scene() {
  const L = 27;
  // 1. Crowded horizontal ortho-disubstituted benzene:
  //    Top edge horizontal at y=120: C1=(160,120), C2=(187,120).
  //    Ortho substituents at (160, 93) [CO2Et] and (187, 93) [SO3H] only 27px apart!
  //    Bottom-left vertex (136.6, 160.5) [NO2 -> O2N], bottom-right vertex (210.4, 160.5) [CF3].
  //    Right-side phenol/aniline/acid attachments, charged NH3+/O-, 13CH3, and diagonal C#N.
  const b1 = [
    { id: 1, x: 160, y: 120, label: 'C', charge: 0 },
    { id: 2, x: 187, y: 120, label: 'C', charge: 0 },
    { id: 3, x: 200.5, y: 143.4, label: 'C', charge: 0 },
    { id: 4, x: 187, y: 166.8, label: 'C', charge: 0 },
    { id: 5, x: 160, y: 166.8, label: 'C', charge: 0 },
    { id: 6, x: 146.5, y: 143.4, label: 'C', charge: 0 },
    { id: 7, x: 160, y: 93, label: 'CO2Et', label_type: 1, charge: 0 },
    { id: 8, x: 187, y: 93, label: 'SO3H', label_type: 1, charge: 0 },
    { id: 9, x: 119.5, y: 143.4, label: 'NO2', label_type: 1, charge: 0 },
    { id: 10, x: 227.5, y: 143.4, label: 'CF3', label_type: 1, charge: 0 },
  ];

  // 2. Left-extending H3N+ (bond goes right) & right-extending O- + 13CH3
  const b2 = [
    { id: 20, x: 345, y: 140, label: 'C', charge: 0 },
    { id: 21, x: 345 - L, y: 140, label: 'N', charge: 1 }, // H3N+ extending left!
    { id: 22, x: 345 + L, y: 140, label: 'O', charge: -1 }, // O- extending right!
    { id: 23, x: 345, y: 140 - L, label: 'C', charge: 0, isotope: 13 }, // 13CH3
  ];

  // 2b. Diagonal 30-deg triple bond C#N
  const b2b = [
    { id: 24, x: 395, y: 170, label: 'C', charge: 0 },
    { id: 25, x: 395 + 23.4, y: 170 - 13.5, label: 'N', charge: 0 },
  ];

  // 3. Top-of-ring NH (vertical stack H above N) + acetic acid motif C(=O)OH
  const b3 = [
    { id: 30, x: 480, y: 110, label: 'N', charge: 0 }, // 2 downward bonds -> stacked H\nN
    { id: 31, x: 480 - 23.4, y: 110 + 13.5, label: 'C', charge: 0 },
    { id: 32, x: 480 + 23.4, y: 110 + 13.5, label: 'C', charge: 0 },
    { id: 33, x: 480 + 23.4, y: 110 + 40.5, label: 'O', charge: 0 }, // =O
    { id: 34, x: 480 + 50.4, y: 110 + 13.5, label: 'O', charge: 0 }, // -OH
  ];

  // 4. Obstacle-avoidance test: SO3H at (260, 250) with text "rt, 12 h" directly to its right -> must flip to HO3S!
  const b4 = [
    { id: 40, x: 260, y: 277, label: 'C', charge: 0 },
    { id: 41, x: 260, y: 250, label: 'SO3H', label_type: 1, charge: 0 },
  ];

  return JSON.stringify({
    version: '3.0.0',
    metadata: { savedAt: 1, canvasWidth: 960, canvasHeight: 600 },
    molecules: [
      {
        id: 'mol-ortho-aryl',
        role: 'starting',
        vertices: b1,
        edges: [
          { id: 1, vertices: [0, 1], shape: 1 },
          { id: 2, vertices: [1, 2], shape: 0 },
          { id: 3, vertices: [2, 3], shape: 1 },
          { id: 4, vertices: [3, 4], shape: 0 },
          { id: 5, vertices: [4, 5], shape: 1 },
          { id: 6, vertices: [5, 0], shape: 0 },
          { id: 7, vertices: [0, 6], shape: 0 },
          { id: 8, vertices: [1, 7], shape: 0 },
          { id: 9, vertices: [5, 8], shape: 0 },
          { id: 10, vertices: [2, 9], shape: 0 },
        ],
      },
      {
        id: 'mol-charged-iso',
        role: 'reagent',
        vertices: b2,
        edges: [
          { id: 20, vertices: [0, 1], shape: 0 },
          { id: 21, vertices: [0, 2], shape: 0 },
          { id: 22, vertices: [0, 3], shape: 0 },
        ],
      },
      {
        id: 'mol-nitrile',
        role: 'none',
        vertices: b2b,
        edges: [{ id: 23, vertices: [0, 1], shape: 2 }],
      },
      {
        id: 'mol-ring-nh-acid',
        role: 'product',
        vertices: b3,
        edges: [
          { id: 30, vertices: [0, 1], shape: 0 },
          { id: 31, vertices: [0, 2], shape: 0 },
          { id: 32, vertices: [2, 3], shape: 1 }, // double =O
          { id: 33, vertices: [2, 4], shape: 0 }, // single -OH
        ],
      },
      {
        id: 'mol-text-avoid',
        role: 'none',
        vertices: b4,
        edges: [{ id: 40, vertices: [0, 1], shape: 0 }],
      },
    ],
    arrows: [
      { id: 'arr-1', kind: 'reaction', position: { x: 245, y: 195 }, points: [0, 0, 50, 0] },
    ],
    texts: [
      { id: 'txt-block', position: { x: 274, y: 239 }, content: 'rt, 12 h' },
    ],
  });
}

async function copySvgFromUi(page) {
  await page.evaluate(() => {
    window.__copiedClipboardText = '';
  });
  await page.getByTestId('drawer-copy-btn').click();
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-copy-fmt-svg').click();
  await page.waitForFunction(() => window.__copiedClipboardText.includes('<svg'), { timeout: 5000 });
  const svg = await page.evaluate(() => window.__copiedClipboardText);
  // Ensure menu is closed before proceeding.
  const menuVisible = await page.getByTestId('drawer-copy-menu').isVisible().catch(() => false);
  if (menuVisible) {
    await page.keyboard.press('Escape');
  }
  return svg;
}

async function inspectSvgGeometry(page, svgText) {
  return page.evaluate(rawSvg => {
    let host = document.getElementById('__svg-geometry-probe');
    if (host) host.remove();
    host = document.createElement('div');
    host.id = '__svg-geometry-probe';
    host.style.cssText = 'position:fixed;left:0;top:0;opacity:0.01;pointer-events:none;z-index:-1;';
    host.innerHTML = rawSvg;
    document.body.appendChild(host);
    const svg = host.querySelector('svg');
    const vbAttr = svg.getAttribute('viewBox') || '';
    const [vx, vy, vw, vh] = vbAttr.split(/\s+/).map(Number);

    const texts = Array.from(svg.querySelectorAll('text')).map(el => {
      const b = el.getBBox();
      const tspans = Array.from(el.querySelectorAll('tspan')).map(ts => ({
        text: ts.textContent,
        fontSize: ts.getAttribute('font-size'),
        dy: ts.getAttribute('dy'),
      }));
      const charBoxes = [];
      const nChars = typeof el.getNumberOfChars === 'function' ? el.getNumberOfChars() : 0;
      for (let ci = 0; ci < nChars; ci++) {
        try {
          const cb = el.getExtentOfChar(ci);
          if (cb && cb.width > 0 && cb.height > 0) {
            charBoxes.push({ x: cb.x, y: cb.y, width: cb.width, height: cb.height });
          }
        } catch {
          // ignore whitespace/unmeasurable char
        }
      }
      return {
        text: el.textContent,
        anchor: el.getAttribute('text-anchor'),
        xAttr: Number(el.getAttribute('x')),
        yAttr: Number(el.getAttribute('y')),
        fill: el.getAttribute('fill'),
        bbox: { x: b.x, y: b.y, width: b.width, height: b.height },
        charBoxes: charBoxes.length > 0 ? charBoxes : [{ x: b.x, y: b.y, width: b.width, height: b.height }],
        tspans,
      };
    });

    const lines = Array.from(svg.querySelectorAll('line')).map(el => ({
      x1: Number(el.getAttribute('x1')),
      y1: Number(el.getAttribute('y1')),
      x2: Number(el.getAttribute('x2')),
      y2: Number(el.getAttribute('y2')),
    }));

    return { viewBox: { vx, vy, vw, vh }, texts, lines };
  }, svgText);
}

function segmentEntersBox(x1, y1, x2, y2, box, shrink = 1.0) {
  const shrinkX = shrink;
  const shrinkY = Math.max(shrink, Math.min(3.2, box.height * 0.16));
  const minX = box.x + shrinkX;
  const minY = box.y + shrinkY;
  const maxX = box.x + box.width - shrinkX;
  const maxY = box.y + box.height - shrinkY;
  if (!(maxX > minX && maxY > minY)) return false;
  const dx = x2 - x1;
  const dy = y2 - y1;
  let t0 = 0;
  let t1 = 1;
  for (const [p, q] of [
    [-dx, x1 - minX],
    [dx, maxX - x1],
    [-dy, y1 - minY],
    [dy, maxY - y1],
  ]) {
    if (Math.abs(p) < 1e-9) {
      if (q < 0) return false;
    } else {
      const r = q / p;
      if (p < 0) {
        if (r > t1) return false;
        if (r > t0) t0 = r;
      } else {
        if (r < t0) return false;
        if (r < t1) t1 = r;
      }
    }
  }
  return t1 > t0 + 1e-4;
}

try {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 860 }, deviceScaleFactor: 2 });
  const page = await ctx.newPage();
  page.on('pageerror', e => pageErrors.push(e.message));
  page.on('console', msg => {
    if (msg.type() === 'error') consoleErrors.push(msg.text());
  });

  await page.addInitScript(() => {
    window.__canvasFillTextLog = [];
    window.__copiedClipboardText = '';
    const origFillText = CanvasRenderingContext2D.prototype.fillText;
    CanvasRenderingContext2D.prototype.fillText = function (text, x, y, ...rest) {
      const m = this.getTransform();
      const wx = Number(x);
      const wy = Number(y);
      window.__canvasFillTextLog.push({
        text: String(text),
        x: wx,
        y: wy,
        width: this.measureText(String(text)).width,
        font: this.font,
        fillStyle: String(this.fillStyle),
        px: m.e + m.a * wx + m.c * wy,
        py: m.f + m.b * wx + m.d * wy,
        scaleX: m.a,
        scaleY: m.d,
      });
      return origFillText.call(this, text, x, y, ...rest);
    };
    const clipProto = window.Clipboard && window.Clipboard.prototype;
    if (clipProto) {
      clipProto.writeText = function (txt) {
        window.__copiedClipboardText = String(txt);
        return Promise.resolve();
      };
    }
    try {
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: {
          writeText(txt) {
            window.__copiedClipboardText = String(txt);
            return Promise.resolve();
          },
          readText() {
            return Promise.resolve(window.__copiedClipboardText);
          },
        },
      });
    } catch {
      // ignore if non-configurable
    }
  });

  await page.goto(baseUrl, { waitUntil: 'load' });
  await page.waitForFunction(() => Boolean(window.snapdraw && window.snapdraw.ready));
  await page.getByTestId('rust-canvas-stage').waitFor({ state: 'visible' });

  // Import composite scene covering all chemical label / layout edge cases.
  const v3 = makeSpatialV3Scene();
  await page.evaluate(raw => {
    window.__canvasFillTextLog = [];
    window.snapdraw.importV3(raw);
    window.snapdraw.renderNow();
  }, v3);
  await page.waitForTimeout(100);

  const trace = await page.evaluate(() => window.__canvasFillTextLog.slice());

  // 1. Verify Canvas2D fillText outputs:
  // - Ortho CO2Et -> EtO + 2 + C extending left of x=160
  // - Ortho SO3H -> SO + 3 + H extending right of x=187
  // - Left NO2 -> O + 2 + N extending left of x=119.5
  // - Right CF3 -> CF + 3 extending right of x=227.5
  // - Charged H3N+ -> H + 3 + N + '+' with '+' staying clear of right bond (end <= 318 + 7.5)
  // - Isotope 13CH3 -> '13' superscript + 'CH' + '3' subscript
  // - Top ring NH -> stacked 'H' above 'N' at x ~ 480
  // - Text-blocked SO3H at (260, 250) -> flipped to HO + 3 + S extending left!
  const hasRun = (txt, pred) => trace.some(r => r.text === txt && (!pred || pred(r)));
  assert.ok(hasRun('EtO', r => r.x < 152), `Expected left-extending EtO, got ${JSON.stringify(trace)}`);
  assert.ok(hasRun('SO', r => r.x > 178 && r.y < 105), `Expected ortho SO3H on right`);
  assert.ok(hasRun('O', r => r.x < 115 && r.y > 130 && r.y < 155), `Expected left-extending O2N`);
  assert.ok(hasRun('CF', r => r.x > 218 && r.x < 232), `Expected right-extending CF3`);
  assert.ok(
    hasRun('13', r => r.x > 320 && r.x < 355 && r.y < 115 && (r.font.includes('10.29') || r.font.includes('10.3'))),
    `Expected 13C superscript at y=${140 - 27}`,
  );
  assert.ok(hasRun('HO', r => r.x < 252 && r.y > 240 && r.y < 260), `Expected text-avoiding HO3S at (260,250)`);

  // Verify H3N+ centers attachment atom N at x=318 and floats compact '+' cleanly above the right-going N-C bond (y=140).
  const h3nPlusRuns = trace.filter(r => r.x >= 285 && r.x <= 336 && Math.abs(r.y - 140) < 9);
  const plusRun = h3nPlusRuns.find(r => r.text === '+');
  const h3nNRun = h3nPlusRuns.find(r => r.text === 'N');
  assert.ok(plusRun && h3nNRun, `Expected N and '+' superscript on H3N+ near (318, 140), got ${JSON.stringify(h3nPlusRuns)}`);
  assert.ok(
    Math.abs((h3nNRun.x + h3nNRun.width * 0.5) - 318) <= 2.5,
    `Attachment atom N in H3N+ must stay centered at x=318: center=${h3nNRun.x + h3nNRun.width * 0.5}`,
  );
  assert.ok(
    plusRun.y <= 140 - 4.0,
    `H3N+ '+' superscript must float cleanly above horizontal bond y=140: y=${plusRun.y}`,
  );

  // Verify stacked ring NH: 'H' directly above 'N' around x=480, y=110.
  const ringH = trace.find(r => r.text === 'H' && Math.abs(r.x - 480) < 10 && r.y < 102);
  const ringN = trace.find(r => r.text === 'N' && Math.abs(r.x - 480) < 10 && Math.abs(r.y - 110) < 4);
  assert.ok(ringH && ringN, `Expected vertically stacked H above N at (480, 110), got H=${JSON.stringify(ringH)}, N=${JSON.stringify(ringN)}`);

  // 2. Export real SVG via UI Copy menu and inspect actual rendered Chrome SVG getBBox() geometry!
  const lightSvg = await copySvgFromUi(page);
  const svgGeom = await inspectSvgGeometry(page, lightSvg);

  // Check viewBox encloses every <text> element completely.
  for (const t of svgGeom.texts) {
    assert.ok(
      t.bbox.x >= svgGeom.viewBox.vx - 0.5 &&
        t.bbox.y >= svgGeom.viewBox.vy - 0.5 &&
        t.bbox.x + t.bbox.width <= svgGeom.viewBox.vx + svgGeom.viewBox.vw + 0.5 &&
        t.bbox.y + t.bbox.height <= svgGeom.viewBox.vy + svgGeom.viewBox.vh + 0.5,
      `SVG text "${t.text}" clipped outside viewBox: ${JSON.stringify(t.bbox)} vs ${JSON.stringify(svgGeom.viewBox)}`,
    );
  }

  // Verify zero pairwise overlap among distinct SVG <text> boxes (allowing same-atom vertical H/N stacks).
  for (let i = 0; i < svgGeom.texts.length; i++) {
    for (let j = i + 1; j < svgGeom.texts.length; j++) {
      const ti = svgGeom.texts[i];
      const tj = svgGeom.texts[j];
      const isSameAtomStack =
        Math.abs(ti.xAttr - tj.xAttr) < 2.0 &&
        Math.abs(ti.yAttr - tj.yAttr) > 10.0 &&
        Math.abs(ti.yAttr - tj.yAttr) < 18.0;
      if (isSameAtomStack) continue;
      const a = ti.bbox;
      const b = tj.bbox;
      const ix = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
      const iy = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
      assert.ok(
        !(ix > 0.5 && iy > 0.5),
        `SVG texts overlap: "${ti.text}" (${JSON.stringify(a)}) vs "${tj.text}" (${JSON.stringify(b)})`,
      );
    }
  }

  // Verify zero SVG bond <line> segments penetrate strictly inside any inked character box of any <text>!
  for (const line of svgGeom.lines) {
    for (const t of svgGeom.texts) {
      for (const cb of t.charBoxes) {
        assert.equal(
          segmentEntersBox(line.x1, line.y1, line.x2, line.y2, cb, 1.2),
          false,
          `SVG bond line ${JSON.stringify(line)} penetrated text "${t.text}" char box ${JSON.stringify(cb)}`,
        );
      }
    }
  }

  // Verify SVG <tspan> alignment & structure: EtO2C must be text-anchor="end", CF3 "start", etc.
  const eto2cSvg = svgGeom.texts.find(t => t.text === 'EtO2C');
  assert.ok(eto2cSvg && eto2cSvg.anchor === 'end' && eto2cSvg.tspans.length >= 2, `Expected end-anchored EtO2C with tspans: ${JSON.stringify(eto2cSvg)}`);
  const so3hSvg = svgGeom.texts.find(t => t.text === 'SO3H');
  assert.ok(so3hSvg && so3hSvg.anchor === 'start' && so3hSvg.tspans.length >= 2, `Expected start-anchored SO3H with tspans: ${JSON.stringify(so3hSvg)}`);
  const ho3sSvg = svgGeom.texts.find(t => t.text === 'HO3S');
  assert.ok(ho3sSvg && ho3sSvg.anchor === 'end', `Expected text-avoiding HO3S in SVG: ${JSON.stringify(ho3sSvg)}`);
  const c13Svg = svgGeom.texts.find(t => t.text === '13CH3');
  assert.ok(c13Svg && c13Svg.tspans.some(ts => ts.text === '13'), `Expected 13CH3 isotope tspan in SVG: ${JSON.stringify(c13Svg)}`);

  // 3. Test diverse chemical imports via io.importSmiles (phenol, aniline, acetic acid, nitrobenzene, sulfonate, tBu/CF3, isotope, indole, benzonitrile, 2-butyne)
  for (const [smiles, expectedLabelPart] of [
    ['c1ccccc1O', 'O'],
    ['c1ccccc1N', 'N'],
    ['CC(=O)O', 'O'],
    ['c1ccccc1[N+](=O)[O-]', 'N'],
    ['c1ccccc1S(=O)(=O)[O-]', 'S'],
    ['CC(C)(C)c1ccccc1C(F)(F)F', 'F'],
    ['[13CH3]c1ccccc1', '13'],
    ['c1ccc2[nH]ccc2c1', 'N'],
    ['N#Cc1ccccc1', 'N'],
    ['CC#CC', null],
  ]) {
    const impRes = await page.evaluate(s => window.snapdraw.execute('io.importSmiles', { smiles: s, replace: true }), smiles);
    assert.equal(impRes.ok, true, `Failed to import ${smiles}: ${JSON.stringify(impRes)}`);
    await page.evaluate(() => {
      window.__canvasFillTextLog = [];
      window.snapdraw.renderNow();
    });
    const impTrace = await page.evaluate(() => window.__canvasFillTextLog.slice());
    if (expectedLabelPart) {
      assert.ok(impTrace.some(r => r.text.includes(expectedLabelPart)), `Missing ${expectedLabelPart} for ${smiles}`);
    }
    const impSvg = await copySvgFromUi(page);
    const impGeom = await inspectSvgGeometry(page, impSvg);
    for (const line of impGeom.lines) {
      for (const t of impGeom.texts) {
        for (const cb of t.charBoxes) {
          assert.equal(
            segmentEntersBox(line.x1, line.y1, line.x2, line.y2, cb, 1.2),
            false,
            `Imported ${smiles}: bond line entered "${t.text}" char box ${JSON.stringify(cb)}`,
          );
        }
      }
    }
    if (smiles === 'c1ccccc1[N+](=O)[O-]') {
      for (const line of impGeom.lines) {
        const len = Math.hypot(line.x2 - line.x1, line.y2 - line.y1);
        assert.ok(len >= 4.8, `Nitrobenzene bond collapsed too short (${len.toFixed(2)}px)`);
      }
    } else if (smiles === 'N#Cc1ccccc1' || smiles === 'CC#CC') {
      const tripleLens = impGeom.lines
        .map(line => Math.hypot(line.x2 - line.x1, line.y2 - line.y1))
        .filter(len => len > 10);
      assert.ok(tripleLens.length >= 3, `Expected visible triple bond lines for ${smiles}`);
      const minExpected = smiles === 'CC#CC' ? 22.0 : 13.0;
      const shortestTriple = Math.min(...tripleLens);
      assert.ok(
        shortestTriple >= minExpected,
        `Expected ${smiles} strokes >= ${minExpected}px, shortest=${shortestTriple.toFixed(2)}px`,
      );
    }
  }

  // 4. Explicit left-vs-right symmetric flip & Canvas2D pixel ink/gap check for CH3/H3C, OH/HO, NH2/H2N.
  const flipV3 = JSON.stringify({
    version: '3.0.0',
    metadata: { savedAt: 1, canvasWidth: 960, canvasHeight: 600 },
    molecules: [
      {
        id: 'mol-flips',
        role: 'none',
        vertices: [
          { id: 1, x: 200, y: 120, label: 'C', charge: 0 },
          { id: 2, x: 173, y: 120, label: 'CH3', label_type: 1, charge: 0 }, // H3C
          { id: 3, x: 227, y: 120, label: 'CH3', label_type: 1, charge: 0 }, // CH3
          { id: 4, x: 200, y: 180, label: 'C', charge: 0 },
          { id: 5, x: 173, y: 180, label: 'O', charge: 0 }, // HO
          { id: 6, x: 227, y: 180, label: 'O', charge: 0 }, // OH
          { id: 7, x: 200, y: 240, label: 'C', charge: 0 },
          { id: 8, x: 173, y: 240, label: 'N', charge: 0 }, // H2N
          { id: 9, x: 227, y: 240, label: 'N', charge: 0 }, // NH2
        ],
        edges: [
          { id: 1, vertices: [0, 1], shape: 0 },
          { id: 2, vertices: [0, 2], shape: 0 },
          { id: 3, vertices: [3, 4], shape: 0 },
          { id: 4, vertices: [3, 5], shape: 0 },
          { id: 5, vertices: [6, 7], shape: 0 },
          { id: 6, vertices: [6, 8], shape: 0 },
        ],
      },
    ],
    arrows: [],
    texts: [],
  });
  await page.evaluate(raw => {
    window.snapdraw.importV3(raw);
    window.snapdraw.execute('selection.set', { clear: true });
    window.__canvasFillTextLog = [];
    window.snapdraw.renderNow();
  }, flipV3);
  await page.waitForTimeout(80);
  const flipTrace = await page.evaluate(() => window.__canvasFillTextLog.slice());
  assert.ok(flipTrace.some(r => r.text === 'H' && r.x < 168 && Math.abs(r.y - 120) < 4), 'Expected H3C on left');
  assert.ok(flipTrace.some(r => r.text === 'CH' && r.x > 220 && Math.abs(r.y - 120) < 4), 'Expected CH3 on right');
  assert.ok(flipTrace.some(r => r.text === 'HO' && r.x < 166 && Math.abs(r.y - 180) < 4), 'Expected HO on left');
  assert.ok(flipTrace.some(r => r.text === 'OH' && r.x > 220 && Math.abs(r.y - 180) < 4), 'Expected OH on right');
  assert.ok(flipTrace.some(r => r.text === 'H' && r.x < 166 && Math.abs(r.y - 240) < 4), 'Expected H2N on left');
  assert.ok(flipTrace.some(r => r.text === 'NH' && r.x > 220 && Math.abs(r.y - 240) < 4), 'Expected NH2 on right');

  // Verify Canvas2D pixel ink at attachment vertex (227, 180) ('OH') and clean background gap on the bonded side (218..220).
  const pixelAudit = await page.evaluate(() => {
    const c = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = c.getContext('2d');
    const oh = window.__canvasFillTextLog.find(r => r.text === 'OH');
    if (!oh) return { inkNearVertex: 0, inkInGap: 0 };
    const s = oh.scaleX;
    const toPx = (wx, wy) => ({
      x: Math.round(oh.px + (wx - oh.x) * s),
      y: Math.round(oh.py + (wy - oh.y) * s),
    });
    const countNonWhite = (wx0, wy0, wx1, wy1) => {
      const p0 = toPx(wx0, wy0);
      const p1 = toPx(wx1, wy1);
      const w = Math.max(1, p1.x - p0.x);
      const h = Math.max(1, p1.y - p0.y);
      const d = ctx.getImageData(p0.x, p0.y, w, h).data;
      let n = 0;
      for (let i = 0; i < d.length; i += 4) {
        if (d[i] < 240 || d[i + 1] < 240 || d[i + 2] < 240) n++;
      }
      return n;
    };
    return {
      inkNearVertex: countNonWhite(oh.x + 1.0, 174, oh.x + 11.0, 186),
      inkInGap: countNonWhite(oh.x - 1.2, 178.5, oh.x - 0.1, 181.5),
    };
  });
  assert.ok(pixelAudit.inkNearVertex > 10, `Expected non-empty ink around OH vertex, got ${JSON.stringify(pixelAudit)}`);
  assert.equal(pixelAudit.inkInGap, 0, `Expected clear gap between bond and OH glyph, got ${JSON.stringify(pixelAudit)}`);

  const flipSvg = await copySvgFromUi(page);
  const flipGeom = await inspectSvgGeometry(page, flipSvg);
  assert.ok(flipGeom.texts.some(t => t.text === 'H3C' && t.anchor === 'end'), 'Expected end-anchored H3C in SVG');
  assert.ok(flipGeom.texts.some(t => t.text === 'CH3' && t.anchor === 'start'), 'Expected start-anchored CH3 in SVG');
  assert.ok(flipGeom.texts.some(t => t.text === 'HO' && t.anchor === 'end'), 'Expected end-anchored HO in SVG');
  assert.ok(flipGeom.texts.some(t => t.text === 'OH' && t.anchor === 'start'), 'Expected start-anchored OH in SVG');
  assert.ok(flipGeom.texts.some(t => t.text === 'H2N' && t.anchor === 'end'), 'Expected end-anchored H2N in SVG');
  assert.ok(flipGeom.texts.some(t => t.text === 'NH2' && t.anchor === 'start'), 'Expected start-anchored NH2 in SVG');

  // 5. Reload composite scene and verify Dark mode CPK rendering + Canvas pixel sanity.
  await page.evaluate(raw => {
    window.snapdraw.importV3(raw);
    window.snapdraw.execute('selection.set', { clear: true });
    window.snapdraw.setTheme('dark');
    window.__canvasFillTextLog = [];
    window.snapdraw.renderNow();
  }, v3);
  await page.waitForTimeout(100);
  const darkSvg = await copySvgFromUi(page);
  assert.ok(darkSvg.includes('#292929') && darkSvg.includes('#FF8E8E'), 'Dark SVG must preserve dark background and WCAG CPK oxygen ink');

  const darkCanvasCheck = await page.evaluate(() => {
    const c = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = c.getContext('2d');
    const bg = ctx.getImageData(12, 12, 1, 1).data;
    return [bg[0], bg[1], bg[2]];
  });
  assert.deepEqual(darkCanvasCheck, [41, 41, 41], `Expected #292929 dark canvas background, got ${darkCanvasCheck}`);

  assert.deepEqual(pageErrors, [], `Unexpected pageErrors: ${JSON.stringify(pageErrors)}`);
  assert.deepEqual(consoleErrors, [], `Unexpected consoleErrors: ${JSON.stringify(consoleErrors)}`);
  console.log('atom-label-spatial-e2e: ok', {
    svgTextCount: svgGeom.texts.length,
    svgLineCount: svgGeom.lines.length,
    orthoNoOverlap: true,
    ringNhStacked: true,
    isotopeAndChargeChecked: true,
    symmetricFlipsAndPixelGapOk: true,
    darkThemeCpkOk: true,
  });
} finally {
  await browser.close();
  server.close();
}
