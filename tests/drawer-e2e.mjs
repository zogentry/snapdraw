import assert from 'node:assert/strict';
import http from 'node:http';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const root = fileURLToPath(new URL('../', import.meta.url));
const html = await readFile(join(root, 'dist/index.html'), 'utf8');

const server = http.createServer((req, res) => {
  const pathname = new URL(req.url, 'http://127.0.0.1').pathname;
  if (pathname === '/' || pathname === '/index.html') {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
    res.end(html);
    return;
  }
  if (pathname === '/favicon.ico') {
    res.writeHead(204).end();
    return;
  }
  res.writeHead(404).end();
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const { port } = server.address();
const origin = `http://127.0.0.1:${port}`;

const browser = await chromium
  .launch({ headless: true })
  .catch(() => chromium.launch({ channel: 'chrome', headless: true }));

const pageErrors = [];
const consoleErrors = [];
const failedRequests = [];
const externalRequests = [];

try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 820 }, acceptDownloads: true });
  const page = await context.newPage();
  page.on('pageerror', err => pageErrors.push(err.message));
  page.on('console', msg => {
    if (msg.type() === 'error') consoleErrors.push(msg.text());
  });
  page.on('requestfailed', req => failedRequests.push(`${req.url()} (${req.failure()?.errorText || 'failed'})`));
  page.on('request', req => {
    const url = req.url();
    if (!url.startsWith(origin) && !url.startsWith('data:') && !url.startsWith('blob:')) {
      externalRequests.push(url);
    }
  });

  // 1. Default boot loads built-in Caffeine example cleanly at 100% zoom (NOT 200%)
  await page.goto(`${origin}/index.html`, { waitUntil: 'domcontentloaded' });
  await page.waitForFunction(() => Boolean(window.snapdraw && window.snapdraw.ready), { timeout: 10000 });
  const defaultSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(defaultSnap.atoms.length >= 10, `expected default caffeine example atoms, got ${defaultSnap.atoms.length}`);
  const bootZoom = await page.getByTestId('zoom-readout').innerText();
  assert.equal(bootZoom.trim(), '100%', `expected default boot zoom to be 100%, got ${bootZoom}`);

  // 1b. Fragment-row Export popover stays within viewport bounds, gives feedback, and saves real PNG
  const exportBtn = page.locator('[data-testid^="canvas-item-row-"] button[title="Export molecule"]').first();
  await exportBtn.click();
  const exportDropdown = page.getByTestId('export-menu-dropdown');
  await exportDropdown.waitFor({ state: 'visible', timeout: 5000 });
  const ddBox = await exportDropdown.boundingBox();
  assert.ok(ddBox && ddBox.x >= 0 && ddBox.x + ddBox.width <= 1280, `export popover clipped horizontally: ${JSON.stringify(ddBox)}`);
  assert.ok(ddBox && ddBox.y >= 0 && ddBox.y + ddBox.height <= 820, `export popover clipped vertically: ${JSON.stringify(ddBox)}`);

  const pngDownloadPromise = page.waitForEvent('download');
  await page.getByTestId('export-row-save-png').click();
  const pngDownload = await pngDownloadPromise;
  assert.equal(pngDownload.suggestedFilename(), 'snapdraw-structure.png');
  const pngPath = await pngDownload.path();
  const pngBytes = await readFile(pngPath);
  assert.ok(pngBytes.length > 500 && pngBytes[0] === 0x89 && pngBytes[1] === 0x50, 'exported PNG must be a valid non-empty PNG');
  await page.getByTestId('drawer-toast').waitFor({ state: 'visible', timeout: 5000 });
  // Dismiss fragment export popover by clicking outside
  await page.mouse.click(400, 120);
  await exportDropdown.waitFor({ state: 'hidden', timeout: 5000 });

  // 1c. Toolbar Copy/Export dropdown includes SDF + Copy & Save buttons + toast feedback
  await page.getByTestId('drawer-copy-btn').click();
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-copy-fmt-smiles').click();
  const toastAfterCopy = await page.getByTestId('drawer-toast').innerText();
  assert.ok(
    /Copied \d+ atoms? \(\d+ molecules?\) as SMILES/i.test(toastAfterCopy),
    `expected unified SMILES copy toast, got "${toastAfterCopy}"`,
  );
  const sdfDownloadPromise = page.waitForEvent('download');
  await page.getByTestId('drawer-save-fmt-sdf').click();
  const sdfDownload = await sdfDownloadPromise;
  assert.equal(sdfDownload.suggestedFilename(), 'snapdraw-structures.sdf');
  // Dismiss dropdown by clicking stage
  await page.mouse.click(400, 120);

  // 1d. Active selection underglow & transform toolbar clear immediately on first non-selection draw action
  const mod = process.platform === 'darwin' ? 'Meta' : 'Control';
  await page.evaluate(() => window.snapdraw.loadExample('caffeine'));
  const stageBox = await page.locator('[data-testid="rust-canvas-stage"] canvas').first().boundingBox();
  assert.ok(stageBox && stageBox.width > 300 && stageBox.height > 250, 'caffeine stage must be sized');

  const countUnderglowPixels = () => page.evaluate(() => {
    const canvas = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = canvas.getContext('2d');
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let count = 0;
    for (let i = 0; i < data.length; i += 4) {
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      // Light-theme selection underglow is #10b981 (rgb(16, 185, 129))
      if (g > 140 && r < 60 && g - r > 80 && b > 90) count++;
    }
    return count;
  });

  // Select Caffeine via Ctrl/Cmd+A and confirm non-zero selection, visible transform toolbar, and underglow pixels
  await page.mouse.move(stageBox.x + 20, stageBox.y + 20);
  await page.keyboard.press(`${mod}+a`);
  const selCaf = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(selCaf.selectedAtomIds.length, 14, `expected 14 selected caffeine atoms, got ${selCaf.selectedAtomIds.length}`);
  await page.getByTestId('transform-rotate').waitFor({ state: 'visible', timeout: 5000 });
  const glowBefore = await countUnderglowPixels();
  assert.ok(glowBefore > 50, `expected visible selection underglow pixels on caffeine, got ${glowBefore}`);

  // Switching drawing tool preserves selection until an actual draw action starts
  await page.locator('[data-tool="single"]').click();
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 14);
  await page.getByTestId('transform-rotate').waitFor({ state: 'visible', timeout: 5000 });

  // Hovering an already-selected caffeine atom in `single` tool shows `grab` (no ghost); dragging moves caffeine & preserves selection
  const targetAtom = selCaf.atoms[0];
  await page.mouse.move(targetAtom.screenX, targetAtom.screenY);
  assert.equal(await page.evaluate(() => document.querySelector('canvas[data-rust-viewport="true"]').style.cursor), 'grab');
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).mode, 'none');
  await page.mouse.down();
  assert.equal(await page.evaluate(() => document.querySelector('canvas[data-rust-viewport="true"]').style.cursor), 'grabbing');
  await page.mouse.move(targetAtom.screenX + 40, targetAtom.screenY + 20, { steps: 4 });
  await page.mouse.up();
  const snapAfterMove = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(snapAfterMove.selectedAtomIds.length, 14, 'dragging selected caffeine in single mode must keep selection');
  assert.ok(snapAfterMove.atoms[0].x > selCaf.atoms[0].x + 20, 'caffeine must translate on drag');
  await page.getByTestId('transform-rotate').waitFor({ state: 'visible', timeout: 5000 });
  assert.ok((await countUnderglowPixels()) > 50, 'underglow must stay visible after selected-item drag');
  await page.keyboard.press(`${mod}+z`);

  // Place a second ring at top-left (1st click on empty canvas clears selection ONLY with suppressed hover, 2nd click places ring),
  // re-select ONLY caffeine via sidebar row, and verify pressing an UNSELECTED atom clears selection on pointer-down
  await page.locator('[data-tool="ring-6"]').click();
  await page.mouse.move(stageBox.x + 90, stageBox.y + 90);
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).mode, 'none');
  await page.mouse.click(stageBox.x + 90, stageBox.y + 90);
  const afterClearRingClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterClearRingClick.selectedAtomIds.length, 0, '1st empty-canvas ring click while selected must clear selection');
  assert.equal(afterClearRingClick.atoms.length, 14, '1st empty-canvas click must clear selection ONLY without placing a ring');
  await page.mouse.click(stageBox.x + 90, stageBox.y + 90);
  const afterRingPlace = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterRingPlace.selectedAtomIds.length, 0, '2nd ring click places ring with cleared selection');
  assert.equal(afterRingPlace.atoms.length, 20, 'caffeine + cyclohexane = 20 atoms');

  await page.locator('[data-testid^="canvas-item-row-"]').first().click();
  await page.locator('[data-tool="single"]').click();
  await page.getByTestId('transform-rotate').waitFor({ state: 'visible', timeout: 5000 });
  assert.ok((await countUnderglowPixels()) > 50, 'expected underglow pixels after re-selecting caffeine');
  const mixedSnap = await page.evaluate(() => window.snapdraw.snapshot());
  const unselTarget = mixedSnap.atoms.find(a => !mixedSnap.selectedAtomIds.includes(a.id));
  assert.ok(unselTarget, 'expected an unselected atom on second ring');
  await page.mouse.move(unselTarget.screenX, unselTarget.screenY);
  assert.equal(await page.evaluate(() => document.querySelector('canvas[data-rust-viewport="true"]').style.cursor), 'crosshair');
  await page.mouse.down();
  const snapOnDown = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(snapOnDown.selectedAtomIds.length, 0, 'selection must clear immediately on unselected draw pointer-down');
  await page.getByTestId('transform-rotate').waitFor({ state: 'hidden', timeout: 5000 });
  const glowOnDown = await countUnderglowPixels();
  assert.equal(glowOnDown, 0, `expected selection underglow pixels to clear on unselected draw pointer-down, got ${glowOnDown}`);
  await page.mouse.move(unselTarget.screenX - 40, unselTarget.screenY, { steps: 4 });
  await page.mouse.up();
  const snapAfterDraw = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(snapAfterDraw.selectedAtomIds.length, 0, 'selection count must remain 0 after draw commit');
  assert.ok(snapAfterDraw.atoms.length > 20, 'bond draw should add atom');
  const glowParked = await countUnderglowPixels();
  if (glowParked > 0) {
    assert.equal(
      (await page.evaluate(() => window.snapdraw.hover())).mode,
      'cycle',
      `unexpected green pixels (${glowParked}) after draw commit outside cycle hover preview`,
    );
  }
  await page.mouse.move(stageBox.x + stageBox.width - 40, stageBox.y + stageBox.height - 40);
  assert.equal(await countUnderglowPixels(), 0, 'underglow pixels must stay cleared after draw commit');

  // 2. `?blank=1` starts completely empty
  await page.goto(`${origin}/index.html?blank=1`, { waitUntil: 'domcontentloaded' });
  await page.waitForFunction(() => Boolean(window.snapdraw && window.snapdraw.ready), { timeout: 10000 });
  const blankSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(blankSnap.atoms.length, 0, 'expected blank=1 to start with zero atoms');

  // 3. Mouse hover + single-bond drawing + ring vertex share + ring bond fusion + undo/redo
  const canvasBox = await page.locator('[data-testid="rust-canvas-stage"] canvas').first().boundingBox();
  assert.ok(canvasBox && canvasBox.width > 300 && canvasBox.height > 250, 'canvas stage must be sized');

  // Switch to 6-membered ring tool, hover preview, click blank stage -> 6 atoms, 6 bonds
  await page.locator('[data-tool="ring-6"]').click();
  await page.mouse.move(canvasBox.x + 280, canvasBox.y + 240);
  const hoverBlank = await page.evaluate(() => window.snapdraw.hover());
  assert.ok(hoverBlank && hoverBlank.segmentCount === 6, `expected 6 preview segments on cyclohexane hover, got ${JSON.stringify(hoverBlank)}`);

  await page.mouse.click(canvasBox.x + 280, canvasBox.y + 240);
  const afterRing1 = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterRing1.atoms.length, 6, 'first ring click creates 6 atoms');
  assert.equal(afterRing1.bonds.length, 6, 'first ring click creates 6 bonds');

  // Plain vertex click on an existing atom shares 1 atom (6 + 5 = 11 atoms, 12 bonds)
  const vertexPt = afterRing1.atoms[0];
  await page.mouse.move(vertexPt.screenX, vertexPt.screenY);
  await page.mouse.click(vertexPt.screenX, vertexPt.screenY);
  const afterSpiro = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterSpiro.atoms.length, 11, `expected spiro vertex share (11 atoms), got ${afterSpiro.atoms.length}`);
  assert.equal(afterSpiro.bonds.length, 12, `expected 12 bonds after spiro placement, got ${afterSpiro.bonds.length}`);

  // Bond-center click fuses a 6-ring along shared bond (11 + 4 = 15 atoms, 12 + 5 = 17 bonds)
  const bondMidPt = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    // Find a bond on the first ring away from the spiro atom
    const b = s.bonds.find(edge => edge.a !== s.atoms[0].id && edge.b !== s.atoms[0].id);
    const a1 = s.atoms.find(a => a.id === b.a);
    const a2 = s.atoms.find(a => a.id === b.b);
    return { x: 0.5 * (a1.screenX + a2.screenX), y: 0.5 * (a1.screenY + a2.screenY) };
  });
  await page.mouse.move(bondMidPt.x, bondMidPt.y);
  await page.mouse.click(bondMidPt.x, bondMidPt.y);
  const afterFused = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterFused.atoms.length, 15, `expected bond-center ring fusion (15 atoms), got ${afterFused.atoms.length}`);
  assert.equal(afterFused.bonds.length, 17, `expected 17 bonds after bond fusion, got ${afterFused.bonds.length}`);

  // Undo twice (back to 6 atoms), then redo once (11 atoms)
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 11);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 6);
  await page.keyboard.press(`${mod}+Shift+Z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 11);

  // 3b. Empty-canvas drag in bond mode selects atoms; keyboard Ctrl+C + Ctrl+V duplicates them with toast
  await page.locator('[data-tool="single"]').click();
  await page.mouse.move(canvasBox.x + 120, canvasBox.y + 100);
  await page.mouse.down();
  await page.mouse.move(canvasBox.x + 480, canvasBox.y + 420, { steps: 6 });
  await page.mouse.up();
  const selAfterDrag = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(selAfterDrag.atoms.length, 11, 'empty-canvas drag in single tool must select without drawing');
  await page.keyboard.press(`${mod}+c`);
  const copyToast = await page.getByTestId('drawer-toast').innerText();
  assert.ok(
    /Copied \d+ atoms? \(\d+ molecules?\) as (SMILES|SnapDraw)/i.test(copyToast),
    `expected unified keyboard copy toast, got "${copyToast}"`,
  );
  await page.keyboard.press(`${mod}+v`);
  const afterPaste = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterPaste.atoms.length, 22, `expected Ctrl+C / Ctrl+V to duplicate 11 -> 22 atoms, got ${afterPaste.atoms.length}`);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 11);

  // 4. Selection, 15-degree rotation & flip transform preserve bond connectivity
  const xformRes = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const ids = s.atoms.map(a => a.id);
    const r0 = window.snapdraw.execute('selection.set', { atomIds: ids });
    const r1 = window.snapdraw.execute('transform.rotate', { degrees: 15 });
    const r2 = window.snapdraw.execute('transform.flip', { axis: 'horizontal' });
    return [r0.ok, r1.ok, r2.ok];
  });
  assert.deepEqual(xformRes, [true, true, true]);
  const afterXform = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterXform.atoms.length, 11);
  assert.equal(afterXform.bonds.length, 12);

  // 4b. Hypervalence validation + persistent red canvas error underglow + Undo/charge clear
  await page.evaluate(() => window.snapdraw.execute('canvas.clear', {}));
  await page.locator('[data-tool="single"]').click();
  const baseX = canvasBox.x + 300;
  const baseY = canvasBox.y + 240;
  await page.mouse.click(baseX, baseY);
  const centerAtom = await page.evaluate(() => window.snapdraw.snapshot().atoms[0]);
  for (let i = 0; i < 3; i += 1) {
    await page.mouse.click(centerAtom.screenX, centerAtom.screenY);
  }
  await page.mouse.move(canvasBox.x + 24, canvasBox.y + 24);
  const snapFourBonds = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(snapFourBonds.invalidValenceAtomIds, [], '4-bond carbon must be valid');

  const countRedPixelsAround = async (sx, sy) => page.evaluate(({ screenX, screenY }) => {
    const canvas = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = canvas.getContext('2d');
    const rect = canvas.getBoundingClientRect();
    const dpr = canvas.width / rect.width;
    const cx = Math.round((screenX - rect.left) * dpr);
    const cy = Math.round((screenY - rect.top) * dpr);
    const rad = Math.max(8, Math.round(10 * dpr));
    const x0 = Math.max(0, cx - rad);
    const y0 = Math.max(0, cy - rad);
    const w = Math.min(canvas.width - x0, rad * 2);
    const h = Math.min(canvas.height - y0, rad * 2);
    const data = ctx.getImageData(x0, y0, w, h).data;
    let redCount = 0;
    for (let i = 0; i < data.length; i += 4) {
      if (data[i] >= 190 && data[i + 1] <= 75 && data[i + 2] <= 75) {
        redCount += 1;
      }
    }
    return redCount;
  }, { screenX: sx, screenY: sy });

  assert.equal(await countRedPixelsAround(centerAtom.screenX, centerAtom.screenY), 0, '4-bond carbon must have no red underglow');

  // Add 5th bond -> invalidValenceAtomIds + persistent red error underglow
  await page.mouse.click(centerAtom.screenX, centerAtom.screenY);
  await page.mouse.move(canvasBox.x + 24, canvasBox.y + 24);
  const snapFiveBonds = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(snapFiveBonds.invalidValenceAtomIds, [centerAtom.id], '5-bond carbon must be flagged hypervalent');
  const redFive = await countRedPixelsAround(centerAtom.screenX, centerAtom.screenY);
  assert.ok(redFive >= 15, `expected persistent red error underglow pixels around 5-bond C, got ${redFive}`);

  // Undo clears hypervalence & red pixels
  await page.keyboard.press(`${mod}+z`);
  const snapAfterUndoValence = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(snapAfterUndoValence.invalidValenceAtomIds, [], 'Undo must clear invalidValenceAtomIds');
  assert.equal(await countRedPixelsAround(centerAtom.screenX, centerAtom.screenY), 0, 'Undo must clear red error underglow');

  // 4-bond neutral N -> invalid + red pixels; N+ charge fix -> clears both; Undo -> restores error
  await page.evaluate(aid => window.snapdraw.execute('atom.setElement', { atomId: aid, element: 'N' }), centerAtom.id);
  const snapNeutralN4 = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(snapNeutralN4.invalidValenceAtomIds, [centerAtom.id], '4-bond neutral N must be invalid');
  const redN4 = await countRedPixelsAround(centerAtom.screenX, centerAtom.screenY);
  assert.ok(redN4 >= 15, `expected red error underglow pixels around 4-bond neutral N, got ${redN4}`);

  await page.evaluate(aid => window.snapdraw.execute('atom.incrementCharge', { atomId: aid, delta: 1 }), centerAtom.id);
  const snapNPlus4 = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(snapNPlus4.invalidValenceAtomIds, [], '4-bond N+ must clear invalidValenceAtomIds');
  assert.equal(await countRedPixelsAround(centerAtom.screenX, centerAtom.screenY), 0, '4-bond N+ must clear red error underglow');

  await page.keyboard.press(`${mod}+z`);
  const snapNReverted = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(snapNReverted.invalidValenceAtomIds, [centerAtom.id], 'Undo from N+ must restore invalidValenceAtomIds');

  // 4c. Bond-type cycle + hover ghost bond preview (all 3 double orientations -> triple -> single)
  await page.evaluate(() => window.snapdraw.execute('canvas.clear', {}));
  await page.locator('[data-tool="single"]').click();
  const bondOriginX = canvasBox.x + 280;
  const bondOriginY = canvasBox.y + 220;
  await page.mouse.click(bondOriginX, bondOriginY);
  const bondGeom = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const b = s.bonds[0];
    const a1 = s.atoms.find(a => a.id === b.a);
    const a2 = s.atoms.find(a => a.id === b.b);
    const dx = a2.screenX - a1.screenX;
    const dy = a2.screenY - a1.screenY;
    const len = Math.hypot(dx, dy);
    return {
      bondId: b.id,
      midX: 0.5 * (a1.screenX + a2.screenX),
      midY: 0.5 * (a1.screenY + a2.screenY),
      nx: -dy / len,
      ny: dx / len,
      a2X: a2.screenX,
      a2Y: a2.screenY,
    };
  });

  const hasPreviewGreenAt = async (x, y, radius = 1) => {
    return page.evaluate(({ px, py, rad }) => {
      const c = document.querySelector('canvas[data-rust-viewport="true"]');
      const rect = c.getBoundingClientRect();
      const scaleX = c.width / rect.width;
      const scaleY = c.height / rect.height;
      const cx = Math.round((px - rect.left) * scaleX);
      const cy = Math.round((py - rect.top) * scaleY);
      const r = rad === 0 ? 0 : Math.max(1, Math.round(scaleX * rad));
      const d = c.getContext('2d').getImageData(cx - r, cy - r, 2 * r + 1, 2 * r + 1).data;
      for (let i = 0; i < d.length; i += 4) {
        if ((d[i + 1] - d[i]) >= 55 && (d[i + 1] - d[i + 2]) >= 15) return true;
      }
      return false;
    }, { px: x, py: y, rad: radius });
  };

  const minLumaAt = async (x, y, radius = 0) => {
    return page.evaluate(({ px, py, rad }) => {
      const c = document.querySelector('canvas[data-rust-viewport="true"]');
      const rect = c.getBoundingClientRect();
      const scaleX = c.width / rect.width;
      const scaleY = c.height / rect.height;
      const cx = Math.round((px - rect.left) * scaleX);
      const cy = Math.round((py - rect.top) * scaleY);
      const r = rad === 0 ? 0 : Math.max(1, Math.round(scaleX * rad));
      const d = c.getContext('2d').getImageData(cx - r, cy - r, 2 * r + 1, 2 * r + 1).data;
      let minLuma = 255;
      for (let i = 0; i < d.length; i += 4) {
        const luma = 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2];
        if (luma < minLuma) minLuma = luma;
      }
      return Math.round(minLuma);
    }, { px: x, py: y, rad: radius });
  };

  // Before hovering bond, no ghost preview green pixels exist at +/-3px or +/-6px, and center stroke is full-opacity dark
  await page.mouse.move(canvasBox.x + 60, canvasBox.y + 60);
  assert.equal(await hasPreviewGreenAt(bondGeom.midX + bondGeom.nx * 3, bondGeom.midY + bondGeom.ny * 3), false);
  const fullStrokeLuma = await minLumaAt(bondGeom.midX, bondGeom.midY, 1);
  assert.ok(fullStrokeLuma < 85, `expected full-opacity dark single bond stroke (<85), got luma=${fullStrokeLuma}`);

  // Hover single bond -> ghost preview shows Double(Center) (shape=1, doubleOrient=2) & mutes disappearing centerline
  await page.mouse.move(bondGeom.midX, bondGeom.midY);
  const hoverBefore1 = await page.evaluate(() => window.snapdraw.hover());
  assert.equal(hoverBefore1.mode, 'cycle');
  assert.equal(hoverBefore1.targetBondId, bondGeom.bondId);
  assert.equal(hoverBefore1.segmentCount, 1);
  assert.deepEqual(hoverBefore1.cyclePreview, { order: 2, stereo: 0, doubleOrient: 2, shape: 1 });
  assert.equal(await hasPreviewGreenAt(bondGeom.midX - bondGeom.nx * 3, bondGeom.midY - bondGeom.ny * 3), true, 'expected Double(Center) ghost on -3px side');
  assert.equal(await hasPreviewGreenAt(bondGeom.midX + bondGeom.nx * 3, bondGeom.midY + bondGeom.ny * 3), true, 'expected Double(Center) ghost on +3px side');
  assert.equal(await hasPreviewGreenAt(bondGeom.midX - bondGeom.nx * 6, bondGeom.midY - bondGeom.ny * 6, 0), false);
  assert.equal(await hasPreviewGreenAt(bondGeom.midX - bondGeom.nx * 7.5, bondGeom.midY - bondGeom.ny * 7.5), false);
  const mutedSingleCenterLuma = await minLumaAt(bondGeom.midX, bondGeom.midY, 0);
  assert.ok(
    mutedSingleCenterLuma > fullStrokeLuma + 60 && mutedSingleCenterLuma < 245,
    `expected disappearing centerline muted (> ${fullStrokeLuma + 60}..245) on Single->Double(Center), got luma=${mutedSingleCenterLuma} (full=${fullStrokeLuma})`,
  );

  // Click 1 -> Double(Center); hover updates to preview Double(Left) (doubleOrient=0)
  await page.mouse.click(bondGeom.midX, bondGeom.midY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot().bonds[0])).doubleOrient, 2);
  const hoverBefore2 = await page.evaluate(() => window.snapdraw.hover());
  assert.deepEqual(hoverBefore2.cyclePreview, { order: 2, stereo: 0, doubleOrient: 0, shape: 1 });
  assert.equal(await hasPreviewGreenAt(bondGeom.midX - bondGeom.nx * 6, bondGeom.midY - bondGeom.ny * 6), true, 'expected Double(Left) ghost at -6px');
  assert.equal(await hasPreviewGreenAt(bondGeom.midX + bondGeom.nx * 6, bondGeom.midY + bondGeom.ny * 6), false);

  // Click 2 -> Double(Left); hover updates to preview Double(Right) (doubleOrient=1) & mutes disappearing -6px left stroke
  await page.mouse.click(bondGeom.midX, bondGeom.midY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot().bonds[0])).doubleOrient, 0);
  const hoverBefore3 = await page.evaluate(() => window.snapdraw.hover());
  assert.deepEqual(hoverBefore3.cyclePreview, { order: 2, stereo: 0, doubleOrient: 1, shape: 1 });
  assert.equal(await hasPreviewGreenAt(bondGeom.midX + bondGeom.nx * 6, bondGeom.midY + bondGeom.ny * 6), true, 'expected Double(Right) ghost at +6px');
  assert.equal(await hasPreviewGreenAt(bondGeom.midX - bondGeom.nx * 6, bondGeom.midY - bondGeom.ny * 6), false);
  const mutedOldLeftLuma = await minLumaAt(bondGeom.midX - bondGeom.nx * 6, bondGeom.midY - bondGeom.ny * 6, 1);
  assert.ok(
    mutedOldLeftLuma > fullStrokeLuma + 80 && mutedOldLeftLuma < 245,
    `expected disappearing -6px left stroke muted (> ${fullStrokeLuma + 80}..245) on Double(Left)->Double(Right), got luma=${mutedOldLeftLuma} (full=${fullStrokeLuma})`,
  );

  // Click 3 -> Double(Right); hover updates to preview Triple (order=3, shape=2)
  await page.mouse.click(bondGeom.midX, bondGeom.midY);
  const bondAfter3 = await page.evaluate(() => window.snapdraw.snapshot().bonds[0]);
  assert.equal(bondAfter3.order, 2);
  assert.equal(bondAfter3.doubleOrient, 1);
  const hoverBefore4 = await page.evaluate(() => window.snapdraw.hover());
  assert.deepEqual(hoverBefore4.cyclePreview, { order: 3, stereo: 0, shape: 2 });
  assert.equal(await hasPreviewGreenAt(bondGeom.midX - bondGeom.nx * 4.32, bondGeom.midY - bondGeom.ny * 4.32), true, 'expected Triple ghost at -4.32px');
  assert.equal(await hasPreviewGreenAt(bondGeom.midX + bondGeom.nx * 4.32, bondGeom.midY + bondGeom.ny * 4.32), true, 'expected Triple ghost at +4.32px');

  // Click 4 -> Triple; hover updates to preview Single (order=1, shape=0) & mutes BOTH disappearing outer triple bars
  await page.mouse.click(bondGeom.midX, bondGeom.midY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot().bonds[0])).order, 3);
  const hoverBefore5 = await page.evaluate(() => window.snapdraw.hover());
  assert.deepEqual(hoverBefore5.cyclePreview, { order: 1, stereo: 0, shape: 0 });
  assert.equal(await hasPreviewGreenAt(bondGeom.midX, bondGeom.midY), true, 'expected Single ghost along centerline');
  assert.equal(await hasPreviewGreenAt(bondGeom.midX - bondGeom.nx * 4.32, bondGeom.midY - bondGeom.ny * 4.32, 0), false);
  const mutedOuterNegLuma = await minLumaAt(bondGeom.midX - bondGeom.nx * 4.32, bondGeom.midY - bondGeom.ny * 4.32, 0);
  const mutedOuterPosLuma = await minLumaAt(bondGeom.midX + bondGeom.nx * 4.32, bondGeom.midY + bondGeom.ny * 4.32, 0);
  assert.ok(
    mutedOuterNegLuma > fullStrokeLuma + 60 && mutedOuterNegLuma < 245 && mutedOuterPosLuma > fullStrokeLuma + 60 && mutedOuterPosLuma < 245,
    `expected both outer triple bars muted (> ${fullStrokeLuma + 60}..245) on Triple->Single, got (${mutedOuterNegLuma}, ${mutedOuterPosLuma}) (full=${fullStrokeLuma})`,
  );

  // Click 5 -> Single; hover wraps cleanly back to Double(Center)
  await page.mouse.click(bondGeom.midX, bondGeom.midY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot().bonds[0])).order, 1);
  const hoverWrapped = await page.evaluate(() => window.snapdraw.hover());
  assert.deepEqual(hoverWrapped.cyclePreview, { order: 2, stereo: 0, doubleOrient: 2, shape: 1 });

  // Verify label clearance: set endpoint 2 to Oxygen, hover bond -> ghost bond does not paint over O glyph
  await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('atom.setElement', { atomId: s.atoms[1].id, element: 'O' });
  });
  await page.mouse.move(bondGeom.midX + 0.5, bondGeom.midY);
  assert.equal(await hasPreviewGreenAt(bondGeom.a2X, bondGeom.a2Y), false, 'ghost preview must clip away from O atom label');

  // Ring bond cycles all 3 double orientations starting inward (Left or Right) -> Triple -> Single
  await page.evaluate(() => window.snapdraw.execute('canvas.clear', {}));
  await page.locator('[data-tool="ring-6"]').click();
  await page.mouse.click(canvasBox.x + 280, canvasBox.y + 220);
  await page.locator('[data-tool="single"]').click();
  const ringMid = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const b = s.bonds[0];
    const a1 = s.atoms.find(a => a.id === b.a);
    const a2 = s.atoms.find(a => a.id === b.b);
    return { bondId: b.id, x: 0.5 * (a1.screenX + a2.screenX), y: 0.5 * (a1.screenY + a2.screenY) };
  });
  await page.mouse.move(ringMid.x, ringMid.y);
  const ringOrients = [];
  for (let step = 0; step < 5; step++) {
    const hv = await page.evaluate(() => window.snapdraw.hover());
    await page.mouse.click(ringMid.x, ringMid.y);
    const b = await page.evaluate(id => window.snapdraw.snapshot().bonds.find(e => e.id === id), ringMid.bondId);
    assert.equal(hv.cyclePreview.order, b.order, `step ${step} preview order mismatch`);
    if (step < 3) {
      assert.equal(b.order, 2);
      assert.equal(hv.cyclePreview.doubleOrient, b.doubleOrient);
      ringOrients.push(b.doubleOrient);
    } else if (step === 3) {
      assert.equal(b.order, 3);
    } else {
      assert.equal(b.order, 1);
    }
  }
  assert.equal(new Set(ringOrients).size, 3, `ring bond must visit all 3 orientations before triple, got ${ringOrients}`);
  assert.notEqual(ringOrients[0], 2, 'ring bond must start on inward Left/Right orientation, not Center');

  // 4d. Non-carbon element tools preview valence H-capped labels and place on blank canvas (Carbon stays no-op)
  await page.evaluate(() => window.snapdraw.execute('canvas.clear', {}));
  const countTintedPixels = async (sx, sy, channelFn) =>
    page.evaluate(({ px, py, kind }) => {
      const c = document.querySelector('canvas[data-rust-viewport="true"]');
      const rect = c.getBoundingClientRect();
      const dpr = c.width / rect.width;
      const cx = Math.round((px - rect.left) * dpr);
      const cy = Math.round((py - rect.top) * dpr);
      const rx = Math.round(28 * dpr);
      const ry = Math.round(14 * dpr);
      const d = c.getContext('2d').getImageData(cx - rx, cy - ry, rx * 2, ry * 2).data;
      let count = 0;
      let minLuma = 255;
      for (let i = 0; i < d.length; i += 4) {
        const [r, g, b] = [d[i], d[i + 1], d[i + 2]];
        const match = kind === 'red' ? r - g >= 35 && r - b >= 35 : b - r >= 35 && b - g >= 20;
        if (match) {
          count++;
          const luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
          if (luma < minLuma) minLuma = luma;
        }
      }
      return { count, minLuma: Math.round(minLuma) };
    }, { px: sx, py: sy, kind: channelFn });

  // Oxygen tool -> previews translucent H2O on blank canvas, click places solid H2O, Undo/Redo works
  await page.locator('[data-tool="atom-O"]').click();
  const ox = canvasBox.x + 220;
  const oy = canvasBox.y + 220;
  await page.mouse.move(ox, oy);
  const oHover = await page.evaluate(() => window.snapdraw.hover());
  assert.equal(oHover.kind, 'atom');
  assert.equal(oHover.mode, 'blank');
  assert.equal(oHover.previewLabel, 'H2O');
  const oPreviewPx = await countTintedPixels(ox, oy, 'red');
  assert.ok(oPreviewPx.count >= 20, `expected translucent CPK red H2O preview pixels, got ${JSON.stringify(oPreviewPx)}`);

  await page.mouse.click(ox, oy);
  await page.mouse.move(canvasBox.x + 60, canvasBox.y + 60);
  const afterO = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterO.atoms.length, 1);
  assert.equal(afterO.atoms[0].element, 'O');
  const oSolidPx = await countTintedPixels(ox, oy, 'red');
  assert.ok(
    oSolidPx.count >= 20 && oSolidPx.minLuma < oPreviewPx.minLuma - 20,
    `committed solid H2O must render strictly darker than 0.55-alpha preview: preview=${JSON.stringify(oPreviewPx)} solid=${JSON.stringify(oSolidPx)}`,
  );

  // Undo removes placed H2O; Redo restores it
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 0);
  await page.keyboard.press(`${mod}+Shift+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 1);

  // Nitrogen tool -> previews NH3 and places N
  await page.locator('[data-tool="atom-N"]').click();
  const nx = canvasBox.x + 310;
  const ny = canvasBox.y + 220;
  await page.mouse.move(nx, ny);
  const nHover = await page.evaluate(() => window.snapdraw.hover());
  assert.equal(nHover.mode, 'blank');
  assert.equal(nHover.previewLabel, 'NH3');
  const nPreviewPx = await countTintedPixels(nx, ny, 'blue');
  assert.ok(nPreviewPx.count >= 20, `expected translucent CPK blue NH3 preview pixels, got ${JSON.stringify(nPreviewPx)}`);
  await page.mouse.click(nx, ny);
  const afterN = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterN.atoms.length, 2);
  assert.equal(afterN.atoms[1].element, 'N');

  // Carbon tool -> previews CH4 and places C on empty canvas
  await page.locator('[data-tool="atom-C"]').click();
  await page.mouse.move(canvasBox.x + 400, canvasBox.y + 220);
  const cHover = await page.evaluate(() => window.snapdraw.hover());
  assert.equal(cHover.mode, 'blank');
  assert.equal(cHover.previewLabel, 'CH4');
  await page.mouse.click(canvasBox.x + 400, canvasBox.y + 220);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 3, 'atom-C must place CH4 on empty canvas');
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 2);

  // Empty-canvas drag in atom-O mode selects enclosed O & N without placing a new atom
  await page.locator('[data-tool="atom-O"]').click();
  await page.mouse.move(ox - 55, oy - 45);
  await page.mouse.down();
  await page.mouse.move(nx + 55, ny + 45, { steps: 6 });
  await page.mouse.up();
  const afterElemDrag = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterElemDrag.atoms.length, 2, 'empty-canvas drag with atom-O must not place an atom');
  assert.equal(afterElemDrag.selectedAtomIds.length, 2, 'empty-canvas drag with atom-O must box-select enclosed O and N');



  // 5. All standalone header controls are uniform 28x28 Phosphor icon buttons (matching PR #4),
  //    and the icon Examples menu replaces <select>, stays unclipped, dismisses cleanly, and loads Aspirin at 100% zoom.
  assert.equal(
    await page.getByTestId('snapdraw-examples').count(),
    0,
    'legacy <select data-testid="snapdraw-examples"> must be removed',
  );
  const headerButtonAudit = await page.evaluate(() => {
    const ids = [
      'snapdraw-examples-btn',
      'snapdraw-open-btn',
      'snapdraw-save-btn',
      'snapdraw-theme-btn',
      'snapdraw-github-link',
    ];
    return ids.map(id => {
      const el = document.querySelector(`[data-testid="${id}"]`);
      if (!el) return { id, missing: true };
      const r = el.getBoundingClientRect();
      const svg = el.querySelector('svg');
      const sr = svg ? svg.getBoundingClientRect() : null;
      return {
        id,
        missing: false,
        w: Math.round(r.width),
        h: Math.round(r.height),
        text: (el.textContent || '').trim(),
        title: el.getAttribute('title') || '',
        ariaLabel: el.getAttribute('aria-label') || '',
        hasSvg: Boolean(svg),
        svgFill: svg?.getAttribute('fill') || '',
        svgW: sr ? Math.round(sr.width) : 0,
        svgH: sr ? Math.round(sr.height) : 0,
      };
    });
  });
  for (const b of headerButtonAudit) {
    assert.equal(b.missing, false, `header control ${b.id} must exist`);
    assert.equal(b.w, 28, `header control ${b.id} must be 28px wide, got ${b.w}`);
    assert.equal(b.h, 28, `header control ${b.id} must be 28px tall, got ${b.h}`);
    assert.equal(b.text, '', `header control ${b.id} must be icon-only (no text), got "${b.text}"`);
    assert.ok(b.title.length > 0 && b.ariaLabel.length > 0, `header control ${b.id} must have title and aria-label`);
    assert.ok(b.hasSvg && b.svgFill === 'currentColor', `header control ${b.id} must render a currentColor SVG icon`);
    assert.ok(b.svgW >= 16 && b.svgW <= 20 && b.svgH >= 16 && b.svgH <= 20, `header control ${b.id} icon must be ~18px, got ${b.svgW}x${b.svgH}`);
  }

  const examplesBtn = page.getByTestId('snapdraw-examples-btn');
  const examplesMenu = page.getByTestId('snapdraw-examples-menu');
  const selectExample = async exampleId => {
    await examplesBtn.click();
    await examplesMenu.waitFor({ state: 'visible', timeout: 5000 });
    await page.getByTestId(`snapdraw-example-option-${exampleId}`).click();
    await examplesMenu.waitFor({ state: 'hidden', timeout: 5000 });
  };

  assert.equal(await examplesBtn.getAttribute('aria-haspopup'), 'menu');
  assert.equal(await examplesBtn.getAttribute('aria-expanded'), 'false');
  await examplesMenu.waitFor({ state: 'hidden', timeout: 5000 });

  await examplesBtn.click();
  await examplesMenu.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await examplesBtn.getAttribute('aria-expanded'), 'true');
  const exMenuBox = await examplesMenu.boundingBox();
  assert.ok(
    exMenuBox && exMenuBox.width > 0 && exMenuBox.height > 0 && exMenuBox.x >= 0 && exMenuBox.y >= 0 && exMenuBox.x + exMenuBox.width <= 1280 && exMenuBox.y + exMenuBox.height <= 820,
    `examples menu must not be clipped by header or viewport: ${JSON.stringify(exMenuBox)}`,
  );
  for (const exId of ['caffeine', 'aspirin', 'nitro-triples-sulfonate', 'ibuprofen', 'blank']) {
    const opt = page.getByTestId(`snapdraw-example-option-${exId}`);
    await opt.waitFor({ state: 'visible', timeout: 5000 });
    assert.equal(await opt.getAttribute('role'), 'menuitem');
    assert.ok((await opt.locator('svg path').getAttribute('d'))?.length > 10, `expected SVG icon on example option ${exId}`);
  }
  // Opening Theme menu closes Examples menu (mutual exclusion)
  await page.getByTestId('snapdraw-theme-btn').click();
  await examplesMenu.waitFor({ state: 'hidden', timeout: 5000 });
  await page.getByTestId('snapdraw-theme-menu').waitFor({ state: 'visible', timeout: 5000 });
  // Opening Examples closes Theme menu, then Escape closes Examples
  await examplesBtn.click();
  await page.getByTestId('snapdraw-theme-menu').waitFor({ state: 'hidden', timeout: 5000 });
  await examplesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');
  await examplesMenu.waitFor({ state: 'hidden', timeout: 5000 });

  await selectExample('aspirin');
  const aspirinZoom = await page.getByTestId('zoom-readout').innerText();
  assert.equal(aspirinZoom.trim(), '100%', `expected Aspirin zoom to stay 100%, got ${aspirinZoom}`);
  const aspirinSmiles = await page.evaluate(() => window.snapdraw.exportSmiles());
  assert.ok(aspirinSmiles.includes('C(=O)') || aspirinSmiles.includes('O=C'), `unexpected aspirin SMILES: ${aspirinSmiles}`);
  assert.equal(await examplesBtn.getAttribute('title'), 'Examples: Aspirin');

  // External paste (benzene SMILES) right after selecting an example must append 6 atoms and show toast
  const atomsBeforeExtPaste = (await page.evaluate(() => window.snapdraw.snapshot())).atoms.length;
  await page.evaluate(() => {
    const dt = new DataTransfer();
    dt.setData('text/plain', 'c1ccccc1');
    window.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  });
  const atomsAfterExtPaste = (await page.evaluate(() => window.snapdraw.snapshot())).atoms.length;
  assert.equal(atomsAfterExtPaste, atomsBeforeExtPaste + 6, 'external SMILES paste must add 6 benzene atoms');
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, atomsBeforeExtPaste);

  // 6. Icon theme menu replaces <select>, stays unclipped, closes on outside click / Escape, and cycles themes
  assert.equal(
    await page.getByTestId('snapdraw-theme-select').count(),
    0,
    'legacy <select data-testid="snapdraw-theme-select"> must be removed',
  );
  const themeBtn = page.getByTestId('snapdraw-theme-btn');
  const themeMenu = page.getByTestId('snapdraw-theme-menu');
  await themeBtn.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await themeBtn.getAttribute('aria-haspopup'), 'menu');
  assert.equal(await themeBtn.getAttribute('aria-expanded'), 'false');
  await themeMenu.waitFor({ state: 'hidden', timeout: 5000 });

  const initialIconInfo = await page.evaluate(() => {
    const svg = document.querySelector('[data-testid="snapdraw-theme-btn"] svg');
    if (!svg) return null;
    const r = svg.getBoundingClientRect();
    return {
      fill: svg.getAttribute('fill'),
      w: r.width,
      h: r.height,
      path: svg.querySelector('path')?.getAttribute('d') || '',
    };
  });
  assert.ok(initialIconInfo, 'snapdraw-theme-btn must render an SVG icon');
  assert.equal(initialIconInfo.fill, 'currentColor');
  assert.ok(
    initialIconInfo.w >= 16 && initialIconInfo.w <= 20 && initialIconInfo.h >= 16 && initialIconInfo.h <= 20,
    `expected theme trigger SVG 16-20px, got ${JSON.stringify(initialIconInfo)}`,
  );

  // Open menu and verify all 5 options render unclipped inside viewport
  await themeBtn.click();
  await themeMenu.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await themeBtn.getAttribute('aria-expanded'), 'true');
  const menuBox = await themeMenu.boundingBox();
  assert.ok(
    menuBox && menuBox.width > 0 && menuBox.height > 0 && menuBox.x >= 0 && menuBox.y >= 0 && menuBox.x + menuBox.width <= 1280 && menuBox.y + menuBox.height <= 820,
    `theme menu must not be clipped by header or viewport: ${JSON.stringify(menuBox)}`,
  );

  const optionSvgPaths = {};
  for (const optId of ['auto', 'light', 'dark', 'nord', 'mocha']) {
    const opt = page.getByTestId(`snapdraw-theme-option-${optId}`);
    await opt.waitFor({ state: 'visible', timeout: 5000 });
    assert.equal(await opt.getAttribute('role'), 'menuitem');
    const optBox = await opt.boundingBox();
    assert.ok(
      optBox && optBox.width > 0 && optBox.height > 0 && optBox.x >= 0 && optBox.y >= 0 && optBox.x + optBox.width <= 1280 && optBox.y + optBox.height <= 820,
      `theme option ${optId} clipped: ${JSON.stringify(optBox)}`,
    );
    optionSvgPaths[optId] = await opt.locator('svg path').getAttribute('d');
    assert.ok(optionSvgPaths[optId]?.length > 10, `expected SVG path on theme option ${optId}`);
  }
  assert.equal(
    await page.getByTestId('snapdraw-theme-option-light').getAttribute('data-active'),
    'true',
  );

  // Outside click (on header brand) closes menu without mutating the canvas
  await page.locator('.sd-brand').click();
  await themeMenu.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal(await themeBtn.getAttribute('aria-expanded'), 'false');

  // Reopen and press Escape closes menu
  await themeBtn.click();
  await themeMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');
  await themeMenu.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal(await themeBtn.getAttribute('aria-expanded'), 'false');

  // Cycle through dark -> nord -> auto -> mocha via UI dropdown options
  for (const themeId of ['dark', 'nord', 'auto', 'mocha']) {
    await themeBtn.click();
    await themeMenu.waitFor({ state: 'visible', timeout: 5000 });
    await page.getByTestId(`snapdraw-theme-option-${themeId}`).click();
    await themeMenu.waitFor({ state: 'hidden', timeout: 5000 });
    const stateAfter = await page.evaluate(() => ({
      dataTheme: document.documentElement.getAttribute('data-theme'),
      triggerPath: document.querySelector('[data-testid="snapdraw-theme-btn"] svg path')?.getAttribute('d') || '',
      stored: localStorage.getItem('snapdraw.theme'),
    }));
    assert.equal(stateAfter.stored, themeId, `expected localStorage theme=${themeId}`);
    assert.equal(stateAfter.triggerPath, optionSvgPaths[themeId], `trigger icon must match ${themeId}`);
    if (themeId === 'auto') {
      assert.ok(stateAfter.dataTheme === 'light' || stateAfter.dataTheme === 'dark');
    } else {
      assert.equal(stateAfter.dataTheme, themeId, `expected data-theme=${themeId}`);
    }
  }

  // Verify ICON_COFFEE path specifically on mocha + active highlight in menu
  const ICON_COFFEE_PATH_PREFIX = 'M80 56V24a8 8 0 0 1 16 0v32';
  const mochaTriggerPath = await page.locator('[data-testid="snapdraw-theme-btn"] svg path').getAttribute('d');
  assert.ok(
    mochaTriggerPath?.startsWith(ICON_COFFEE_PATH_PREFIX),
    `expected mocha trigger SVG to be ICON_COFFEE, got ${mochaTriggerPath}`,
  );
  await themeBtn.click();
  await themeMenu.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await page.getByTestId('snapdraw-theme-option-mocha').getAttribute('data-active'), 'true');
  assert.equal(await page.getByTestId('snapdraw-theme-option-light').getAttribute('data-active'), 'false');
  await page.keyboard.press('Escape');
  await themeMenu.waitFor({ state: 'hidden', timeout: 5000 });

  // 6b. Mocha selection underglow keeps crisp WCAG contrast against both #cdd6f4 bond strokes and #1e1e2e background
  const selectTheme = async themeId => {
    await themeBtn.click();
    await themeMenu.waitFor({ state: 'visible', timeout: 5000 });
    await page.getByTestId(`snapdraw-theme-option-${themeId}`).click();
    await themeMenu.waitFor({ state: 'hidden', timeout: 5000 });
  };
  await selectTheme('mocha');
  const mochaCssUnderglow = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue('--accent-underglow').trim().toLowerCase(),
  );
  assert.equal(mochaCssUnderglow, '#4c518d', `expected Mocha --accent-underglow=#4c518d, got ${mochaCssUnderglow}`);
  await themeBtn.evaluate(el => el.blur());
  await page.mouse.move(canvasBox.x + 16, canvasBox.y + 16);
  await page.keyboard.press(`${mod}+a`);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));

  const mochaPixelCheck = await page.evaluate(() => {
    const snap = window.snapdraw.snapshot();
    const c = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = c.getContext('2d');
    const rect = c.getBoundingClientRect();
    const dpr = c.width / rect.width;
    const scale = snap.viewport.scale || 1;
    const atomById = new Map(snap.atoms.map(a => [a.id, a]));
    const ccSingle = snap.bonds.find(b => {
      if (b.order !== 1) return false;
      const a1 = atomById.get(b.a);
      const a2 = atomById.get(b.b);
      return a1 && a2 && a1.element === 'C' && a2.element === 'C' && !a1.label && !a2.label;
    });
    if (!ccSingle) return { error: 'no C-C single bond found' };
    const a1 = atomById.get(ccSingle.a);
    const a2 = atomById.get(ccSingle.b);
    const mx = 0.5 * (a1.screenX + a2.screenX);
    const my = 0.5 * (a1.screenY + a2.screenY);
    const dx = a2.screenX - a1.screenX;
    const dy = a2.screenY - a1.screenY;
    const len = Math.hypot(dx, dy);
    const nx = -dy / len;
    const ny = dx / len;
    const readPx = (sx, sy) => {
      const px = Math.round((sx - rect.left) * dpr);
      const py = Math.round((sy - rect.top) * dpr);
      const d = ctx.getImageData(px, py, 1, 1).data;
      return [d[0], d[1], d[2]];
    };
    const relLum = rgb => {
      const lin = v => {
        const s = v / 255;
        return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
      };
      return 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
    };
    const contrast = (c1, c2) => {
      const l1 = relLum(c1);
      const l2 = relLum(c2);
      return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    };

    const bgRaw = ctx.getImageData(12, 12, 1, 1).data;
    const bgRgb = [bgRaw[0], bgRaw[1], bgRaw[2]];

    let bondRgb = readPx(mx, my);
    for (const off of [-1.0, -0.5, 0.0, 0.5, 1.0]) {
      const cand = readPx(mx + nx * off * scale, my + ny * off * scale);
      if (relLum(cand) > relLum(bondRgb)) bondRgb = cand;
    }

    const haloPlus = readPx(mx + nx * 3.0 * scale, my + ny * 3.0 * scale);
    const haloMinus = readPx(mx - nx * 3.0 * scale, my - ny * 3.0 * scale);

    return {
      selectedCount: snap.selectedAtomIds.length,
      bgRgb,
      bondRgb,
      haloPlus,
      haloMinus,
      bondVsHaloPlus: contrast(bondRgb, haloPlus),
      bondVsHaloMinus: contrast(bondRgb, haloMinus),
      haloPlusVsBg: contrast(haloPlus, bgRgb),
      haloMinusVsBg: contrast(haloMinus, bgRgb),
    };
  });

  assert.ok(!mochaPixelCheck.error, mochaPixelCheck.error);
  assert.ok(mochaPixelCheck.selectedCount >= 10, `expected Aspirin selected, got ${mochaPixelCheck.selectedCount}`);
  assert.deepEqual(mochaPixelCheck.bgRgb, [30, 30, 46], `expected Mocha #1e1e2e background, got ${mochaPixelCheck.bgRgb}`);
  assert.ok(
    mochaPixelCheck.bondRgb[0] >= 190 && mochaPixelCheck.bondRgb[1] >= 200 && mochaPixelCheck.bondRgb[2] >= 230,
    `expected bright #cdd6f4 Mocha bond stroke pixel, got ${mochaPixelCheck.bondRgb}`,
  );
  for (const [side, rgb, vsBond, vsBg] of [
    ['+3px', mochaPixelCheck.haloPlus, mochaPixelCheck.bondVsHaloPlus, mochaPixelCheck.haloPlusVsBg],
    ['-3px', mochaPixelCheck.haloMinus, mochaPixelCheck.bondVsHaloMinus, mochaPixelCheck.haloMinusVsBg],
  ]) {
    assert.ok(
      Math.abs(rgb[0] - 76) <= 4 && Math.abs(rgb[1] - 81) <= 4 && Math.abs(rgb[2] - 141) <= 4,
      `expected Mocha #4c518d selection halo at ${side}, got ${rgb}`,
    );
    assert.ok(
      vsBond >= 4.5,
      `expected Mocha bond-vs-underglow contrast >= 4.5:1 at ${side}, got ${vsBond.toFixed(2)}:1`,
    );
    assert.ok(
      vsBg >= 2.0,
      `expected Mocha underglow-vs-bg contrast >= 2.0:1 at ${side}, got ${vsBg.toFixed(2)}:1`,
    );
  }
  await page.keyboard.press('Escape');


  // 7. Export API, Named Save `.snapdraw` dialog, and full file roundtrip (Save -> Blank -> Open)
  const [svg, mol, v3] = await page.evaluate(() => [
    window.snapdraw.exportSvg(),
    window.snapdraw.exportMol(),
    window.snapdraw.exportV3(),
  ]);
  assert.ok(svg.includes('<svg') && svg.includes('</svg>'), 'valid SVG expected');
  assert.ok(mol.includes('M  END'), 'valid MOL block expected');
  assert.ok(JSON.parse(v3).molecules.length >= 1, 'valid V3 JSON expected');

  // Enrich Aspirin with stereo bond, double-left bond, reaction arrow, styled text, and visual rect
  const beforeSave = await page.evaluate(() => {
    const s0 = window.snapdraw.snapshot();
    window.snapdraw.execute('bond.setStyle', { bondId: s0.bonds[0].id, style: 'wedge' });
    window.snapdraw.execute('bond.setStyle', { bondId: s0.bonds[1].id, style: 'double-left' });
    window.snapdraw.execute('arrow.insertDefault', { x: 560, y: 250 });
    window.snapdraw.execute('draw.text', {
      content: 'Pd(OAc)2, 80 °C',
      x: 565,
      y: 220,
      fontSize: 18,
      fill: '#2563eb',
    });
    window.snapdraw.execute('draw.addRect', { label: 'Step 1' });
    window.snapdraw.execute('selection.set', { clear: true });
    return {
      snap: window.snapdraw.snapshot(),
      v3: JSON.parse(window.snapdraw.exportV3()),
    };
  });

  // Verify Save dialog opens with default filename focused, and cancels on Escape, Cancel button, and backdrop
  const saveDialog = page.getByTestId('snapdraw-save-dialog');
  const saveInput = page.getByTestId('snapdraw-save-filename-input');
  await page.getByTestId('snapdraw-save-btn').click();
  await saveDialog.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await saveInput.inputValue(), 'snapdraw-scene.snapdraw');
  assert.equal(await saveInput.evaluate(el => document.activeElement === el), true, 'save filename input must be auto-focused');
  await page.keyboard.press('Escape');
  await saveDialog.waitFor({ state: 'hidden', timeout: 5000 });

  await page.getByTestId('snapdraw-save-btn').click();
  await saveDialog.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('snapdraw-save-cancel-btn').click();
  await saveDialog.waitFor({ state: 'hidden', timeout: 5000 });

  await page.getByTestId('snapdraw-save-btn').click();
  await saveDialog.waitFor({ state: 'visible', timeout: 5000 });
  const dlgBox = await saveDialog.boundingBox();
  await page.mouse.click(dlgBox.x + 8, dlgBox.y + 8);
  await saveDialog.waitFor({ state: 'hidden', timeout: 5000 });

  // Named Save via Enter key preserves explicit .json extension
  await page.getByTestId('snapdraw-save-btn').click();
  await saveDialog.waitFor({ state: 'visible', timeout: 5000 });
  await saveInput.fill('custom-enter.json');
  const enterDownloadPromise = page.waitForEvent('download');
  await page.keyboard.press('Enter');
  const enterDownload = await enterDownloadPromise;
  assert.equal(enterDownload.suggestedFilename(), 'custom-enter.json');
  await saveDialog.waitFor({ state: 'hidden', timeout: 5000 });

  // Named Save: enter "my-reaction", submit with Save button, capture real Playwright download
  await page.getByTestId('snapdraw-save-btn').click();
  await saveDialog.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await saveInput.inputValue(), 'custom-enter.json');
  await saveInput.fill('my-reaction');
  const downloadPromise = page.waitForEvent('download');
  await page.getByTestId('snapdraw-save-confirm-btn').click();
  const download = await downloadPromise;
  assert.equal(download.suggestedFilename(), 'my-reaction.snapdraw');
  await saveDialog.waitFor({ state: 'hidden', timeout: 5000 });
  const saveToast = await page.getByTestId('drawer-toast').innerText();
  assert.ok(saveToast.includes('Saved my-reaction.snapdraw'), `expected save toast, got "${saveToast}"`);
  const savedFilePath = await download.path();

  // Reopening Save dialog remembers last_save_filename ("my-reaction.snapdraw")
  await page.getByTestId('snapdraw-save-btn').click();
  await saveDialog.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await saveInput.inputValue(), 'my-reaction.snapdraw');
  await page.getByTestId('snapdraw-save-cancel-btn').click();
  await saveDialog.waitFor({ state: 'hidden', timeout: 5000 });

  // Switch to Blank, then upload the saved `.snapdraw` file via snapdraw-file-input
  await selectExample('blank');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 0);

  await page.getByTestId('snapdraw-file-input').setInputFiles(savedFilePath);
  await page.waitForFunction(
    expectedCount => window.snapdraw.snapshot().atoms.length === expectedCount,
    beforeSave.snap.atoms.length,
    { timeout: 5000 },
  );
  const afterOpen = await page.evaluate(() => ({
    snap: window.snapdraw.snapshot(),
    v3: JSON.parse(window.snapdraw.exportV3()),
  }));

  assert.equal(afterOpen.snap.selectedAtomIds.length, 0, 'opened file should start with clean selection');
  assert.equal(afterOpen.v3.molecules.length, beforeSave.v3.molecules.length);
  assert.deepEqual(afterOpen.v3.molecules, beforeSave.v3.molecules, 'all atoms & bonds must roundtrip identically');
  assert.deepEqual(afterOpen.v3.arrows, beforeSave.v3.arrows, 'arrows must roundtrip identically');
  assert.deepEqual(afterOpen.v3.texts, beforeSave.v3.texts, 'texts must roundtrip identically');
  assert.deepEqual(afterOpen.v3.rects, beforeSave.v3.rects, 'rects must roundtrip identically');
  assert.equal(afterOpen.snap.bonds[0].stereo, 1, 'wedge stereo preserved');
  assert.equal(afterOpen.snap.bonds[1].doubleOrient, 0, 'double-left orientation preserved');
  assert.equal(afterOpen.snap.texts[0].content, 'Pd(OAc)2, 80 °C');
  assert.equal(afterOpen.snap.texts[0].fontSize, 18);
  assert.equal(afterOpen.snap.texts[0].fill, '#2563eb');
  assert.equal(afterOpen.snap.arrowCount, 1);
  assert.equal(afterOpen.snap.rectCount, 1);

  // 8. localStorage persistence across reload (without ?blank=1) keeps the opened `.snapdraw` scene AND mocha theme
  await page.goto(`${origin}/index.html`, { waitUntil: 'domcontentloaded' });
  await page.waitForFunction(() => Boolean(window.snapdraw && window.snapdraw.ready), { timeout: 10000 });
  const reloadedSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(reloadedSnap.atoms.length, beforeSave.snap.atoms.length, 'localStorage should persist opened file across reload');
  assert.equal(reloadedSnap.texts.length, 1, 'localStorage should persist opened file annotations across reload');
  assert.equal(reloadedSnap.texts[0].content, 'Pd(OAc)2, 80 °C');
  assert.equal(reloadedSnap.rects.length, 1, 'localStorage should persist opened file rects across reload');
  const reloadedTheme = await page.evaluate(() => ({
    dataTheme: document.documentElement.getAttribute('data-theme'),
    triggerPath: document.querySelector('[data-testid="snapdraw-theme-btn"] svg path')?.getAttribute('d') || '',
    mochaActive: document.querySelector('[data-testid="snapdraw-theme-option-mocha"]')?.getAttribute('data-active'),
  }));
  assert.equal(reloadedTheme.dataTheme, 'mocha', 'mocha theme must persist across reload');
  assert.equal(reloadedTheme.mochaActive, 'true', 'mocha option must stay highlighted after reload');
  assert.ok(
    reloadedTheme.triggerPath.startsWith(ICON_COFFEE_PATH_PREFIX),
    'mocha trigger ICON_COFFEE must persist across reload',
  );

  // 9. Open Help modal & verify standalone copy (no notebook/cloud sync copy)
  await page.getByTestId('drawer-help-btn').click();
  await page.getByTestId('drawer-help-modal').waitFor({ state: 'visible', timeout: 5000 });
  const helpText = await page.getByTestId('drawer-help-modal').innerText();
  assert.ok(helpText.includes('SnapDraw Help'), 'help modal should title SnapDraw Help');
  assert.ok(!/notebook|cloud sync|contact support/i.test(helpText), `help text must stay standalone: ${helpText}`);
  await page.keyboard.press('Escape');
  await page.getByTestId('drawer-help-modal').waitFor({ state: 'hidden', timeout: 5000 });

  // 10. Copy -> PNG in Mocha theme writes a real synchronous Promise-backed image/png
  //     of ONLY the selected subset in light-mode strokes on a transparent background.
  await selectTheme('mocha');
  assert.equal(await page.evaluate(() => document.documentElement.getAttribute('data-theme')), 'mocha');
  await selectExample('caffeine');
  const cafSetup = await page.evaluate(() => {
    window.snapdraw.execute('draw.text', { content: 'EXCLUDED_NOTE', x: 560, y: 390 });
    window.snapdraw.execute('selection.set', { clear: true });
    const snap = window.snapdraw.snapshot();
    const oAtom = snap.atoms.find(a => a.element === 'O');
    const oBond = snap.bonds.find(b => b.a === oAtom.id || b.b === oAtom.id);
    const neighborId = oBond.a === oAtom.id ? oBond.b : oBond.a;
    return { atomCount: snap.atoms.length, pair: [oAtom.id, neighborId] };
  });
  assert.ok(cafSetup.atomCount >= 14, `expected caffeine >= 14 atoms, got ${cafSetup.atomCount}`);

  await page.evaluate(() => {
    const NativeClipboardItem = window.ClipboardItem;
    window.__pngClipboardWrites = [];
    window.__unexpectedWriteTexts = [];
    window.__rejectNextClipboardWrite = false;
    window.__syncClickActive = false;
    document.addEventListener(
      'click',
      () => {
        window.__syncClickActive = true;
        setTimeout(() => {
          window.__syncClickActive = false;
        }, 0);
      },
      true,
    );
    window.ClipboardItem = class TrackedClipboardItem extends NativeClipboardItem {
      constructor(items, options) {
        super(items, options);
        this.__rawItems = items;
      }
    };
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: {
        write: async items => {
          window.__pngClipboardWrites.push({
            syncInClick: window.__syncClickActive,
            items,
          });
          if (window.__rejectNextClipboardWrite) {
            throw new DOMException('Clipboard write denied', 'NotAllowedError');
          }
          // Await Promise-backed ClipboardItem entries just as the browser clipboard does.
          for (const it of items) {
            for (const t of it.types) {
              await it.getType(t);
            }
          }
        },
        writeText: async txt => {
          window.__unexpectedWriteTexts.push(String(txt));
        },
      },
    });
  });

  const decodeLatestClipboardPng = () =>
    page.evaluate(async () => {
      const entry = window.__pngClipboardWrites[window.__pngClipboardWrites.length - 1];
      const item = entry.items[0];
      const types = Array.from(item.types);
      const rawValue = item.__rawItems?.['image/png'];
      const isPromiseBacked = rawValue instanceof Promise;
      const blob = await item.getType('image/png');
      const magic = Array.from(new Uint8Array(await blob.slice(0, 8).arrayBuffer()));
      const bmp = await createImageBitmap(blob);
      const canvas = document.createElement('canvas');
      canvas.width = bmp.width;
      canvas.height = bmp.height;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(bmp, 0, 0);
      const data = ctx.getImageData(0, 0, bmp.width, bmp.height).data;
      const pxAt = (x, y) => {
        const idx = (y * bmp.width + x) * 4;
        return [data[idx], data[idx + 1], data[idx + 2], data[idx + 3]];
      };
      const corners = [
        pxAt(0, 0),
        pxAt(bmp.width - 1, 0),
        pxAt(0, bmp.height - 1),
        pxAt(bmp.width - 1, bmp.height - 1),
      ];
      let transparentCount = 0;
      let opaqueCount = 0;
      let darkStrokePixels = 0;
      let lightCpkRedPixels = 0;
      let mochaLavenderPixels = 0;
      let mochaBgPixels = 0;
      for (let i = 0; i < data.length; i += 4) {
        const [r, g, b, a] = [data[i], data[i + 1], data[i + 2], data[i + 3]];
        if (a === 0) {
          transparentCount++;
          continue;
        }
        if (a >= 180) {
          opaqueCount++;
          if (r < 60 && g < 60 && b < 60) darkStrokePixels++;
          if (r > 180 && g < 80 && b < 80) lightCpkRedPixels++;
          if (r > 180 && g > 180 && b > 210) mochaLavenderPixels++;
          if (Math.abs(r - 30) <= 2 && Math.abs(g - 30) <= 2 && Math.abs(b - 46) <= 2) mochaBgPixels++;
        }
      }
      return {
        syncInClick: entry.syncInClick,
        itemCount: entry.items.length,
        isNativeClipboardItem: item instanceof window.ClipboardItem,
        types,
        isPromiseBacked,
        blobType: blob.type,
        blobSize: blob.size,
        magic,
        width: bmp.width,
        height: bmp.height,
        corners,
        transparentCount,
        opaqueCount,
        darkStrokePixels,
        lightCpkRedPixels,
        mochaLavenderPixels,
        mochaBgPixels,
      };
    });

  // 10a. Full scene baseline PNG size (unselected)
  await page.getByTestId('drawer-copy-btn').click();
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-copy-fmt-png').click();
  await page.waitForFunction(() => window.__pngClipboardWrites.length === 1, { timeout: 5000 });
  const fullPng = await decodeLatestClipboardPng();
  assert.ok(fullPng.width > 300 && fullPng.height > 250, `expected full scene PNG dimensions > 300x250, got ${fullPng.width}x${fullPng.height}`);

  // 10b. Select ONLY 2 bonded atoms (C=O) in Caffeine, excluding the rest of caffeine & EXCLUDED_NOTE
  await page.evaluate(pair => {
    window.__pngClipboardWrites = [];
    window.snapdraw.execute('selection.set', { atomIds: pair });
  }, cafSetup.pair);
  if (!(await page.getByTestId('drawer-copy-menu').isVisible())) {
    await page.getByTestId('drawer-copy-btn').click();
    await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  }
  await page.getByTestId('drawer-copy-fmt-png').click();
  await page.waitForFunction(() => window.__pngClipboardWrites.length === 1, { timeout: 5000 });
  await page.waitForFunction(
    () =>
      /Copied \d+ atoms? \(\d+ molecules?\) as PNG/i.test(
        document.getElementById('snapdraw-toast')?.textContent || '',
      ),
    { timeout: 5000 },
  );

  const selPng = await decodeLatestClipboardPng();
  assert.equal(selPng.syncInClick, true, 'navigator.clipboard.write must run synchronously inside the click gesture');
  assert.equal(selPng.itemCount, 1);
  assert.equal(selPng.isNativeClipboardItem, true);
  assert.equal(selPng.isPromiseBacked, true, 'ClipboardItem must receive a Promise<Blob> for image/png');
  assert.ok(selPng.types.includes('image/png'), `expected image/png type, got ${JSON.stringify(selPng.types)}`);
  assert.equal(selPng.blobType, 'image/png');
  assert.ok(selPng.blobSize > 200, `expected non-empty PNG blob, got ${selPng.blobSize}`);
  assert.deepEqual(selPng.magic.slice(0, 4), [0x89, 0x50, 0x4e, 0x47], `expected PNG magic bytes, got ${selPng.magic}`);
  for (const corner of selPng.corners) {
    assert.equal(corner[3], 0, `expected transparent corner pixel alpha=0, got ${JSON.stringify(corner)}`);
  }
  assert.ok(selPng.transparentCount > selPng.opaqueCount, 'transparent background must dominate cropped PNG');
  assert.ok(selPng.darkStrokePixels > 20, `expected dark light-mode #18181b stroke pixels, got ${selPng.darkStrokePixels}`);
  assert.ok(selPng.lightCpkRedPixels > 10, `expected light-mode CPK red oxygen pixels, got ${selPng.lightCpkRedPixels}`);
  assert.equal(selPng.mochaLavenderPixels, 0, 'Mocha #cdd6f4 stroke must NOT leak into light-mode PNG');
  assert.equal(selPng.mochaBgPixels, 0, 'Mocha #1e1e2e background must NOT leak into transparent PNG');
  assert.ok(
    selPng.width < fullPng.width * 0.5 && selPng.height < fullPng.height * 0.5,
    `selected 2-atom PNG (${selPng.width}x${selPng.height}) must crop far tighter than full scene (${fullPng.width}x${fullPng.height})`,
  );
  assert.equal(await page.evaluate(() => window.__unexpectedWriteTexts.length), 0, 'Copy -> PNG must never write base64/text to clipboard');

  // 10c. Rejected clipboard write must show an error toast without base64 or download fallback
  let fallbackDownloadTriggered = false;
  const onUnexpectedDownload = () => {
    fallbackDownloadTriggered = true;
  };
  page.on('download', onUnexpectedDownload);
  await page.evaluate(() => {
    window.__pngClipboardWrites = [];
    window.__rejectNextClipboardWrite = true;
  });
  await page.getByTestId('drawer-copy-fmt-png').click();
  await page.waitForFunction(
    () => /Copy PNG failed/i.test(document.getElementById('snapdraw-toast')?.textContent || ''),
    { timeout: 5000 },
  );
  await page.waitForTimeout(150);
  page.off('download', onUnexpectedDownload);
  assert.equal(fallbackDownloadTriggered, false, 'Copy -> PNG rejection must NOT trigger silent download fallback');
  assert.equal(await page.evaluate(() => window.__unexpectedWriteTexts.length), 0, 'Copy -> PNG rejection must NOT fall back to text/base64 clipboard write');
  await page.mouse.click(canvasBox.x + 80, canvasBox.y + 300);
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'hidden', timeout: 5000 });

  // 11. ChemDraw CDXML compatibility, unified "Copied ... as CDXML" toast & top-left auto-selected paste
  const cdxmlRes = await page.evaluate(() => {
    const cdxmlFixture = `<?xml version="1.0" encoding="UTF-8"?>
<CDXML CreationProgram="ChemDraw 22.2" BondLength="14.40">
<page id="1" BoundingBox="0 0 600 400">
  <fragment id="2">
    <n id="3" p="220.00 200.00"/>
    <n id="4" p="234.40 200.00"/>
    <n id="5" p="248.80 200.00" Element="8"/>
    <b id="6" B="3" E="4" Order="2" DoublePosition="Left"/>
    <b id="7" B="4" E="5" Order="1"/>
  </fragment>
  <arrow id="8" BoundingBox="265 200 305 200" Tail3D="265 200 0" Head3D="305 200 0" ArrowheadHead="Full"/>
  <graphic id="9" GraphicType="Rectangle" BoundingBox="208 182 260 218" LineType="Dashed"/>
</page>
</CDXML>`;
    window.snapdraw.execute('io.importCdxml', { cdxml: cdxmlFixture, replace: true });
    window.snapdraw.execute('selection.set', { clear: true });
    window.snapdraw.execute('view.reset', {});
    const snap = window.snapdraw.snapshot();
    const exported = window.snapdraw.execute('io.exportCdxml', {});
    return { snap, exported };
  });
  assert.equal(cdxmlRes.snap.atoms.length, 3);
  assert.equal(cdxmlRes.snap.arrowCount, 1);
  assert.equal(cdxmlRes.snap.rectCount, 1);
  assert.equal(cdxmlRes.snap.bonds[0].doubleOrient, 0, 'DoublePosition="Left" preserved on CDXML import');
  assert.ok(cdxmlRes.exported.ok && /CreationProgram="SnapDraw"/.test(cdxmlRes.exported.result));
  assert.ok(/GraphicType="Rectangle"/.test(cdxmlRes.exported.result));

  await page.getByTestId('drawer-copy-btn').click();
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-copy-fmt-cdxml').click();
  const cdxmlToast = await page.getByTestId('drawer-toast').innerText();
  assert.ok(
    /Copied 3 atoms \(1 molecule\) as CDXML/i.test(cdxmlToast),
    `expected unified CDXML copy toast, got "${cdxmlToast}"`,
  );

  // Move original toward bottom-right, copy, paste -> lands consistently at top-left viewport & auto-selects
  await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('selection.set', { atomIds: s.atoms.map(a => a.id) });
    window.snapdraw.execute('transform.nudge', { dx: 340, dy: 200 });
  });
  await page.keyboard.press(`${mod}+c`);
  await page.evaluate(() => {
    window.snapdraw.execute('selection.set', { clear: true });
  });
  await page.keyboard.press(`${mod}+v`);
  const afterTopLeftPaste = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const selSet = new Set(s.selectedAtomIds);
    const selAtoms = s.atoms.filter(a => selSet.has(a.id));
    const minScreenX = Math.min(...selAtoms.map(a => a.screenX));
    const minScreenY = Math.min(...selAtoms.map(a => a.screenY));
    const canvasRect = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return {
      totalAtoms: s.atoms.length,
      selectedCount: s.selectedAtomIds.length,
      relX: minScreenX - canvasRect.left,
      relY: minScreenY - canvasRect.top,
    };
  });
  assert.equal(afterTopLeftPaste.totalAtoms, 6);
  assert.equal(afterTopLeftPaste.selectedCount, 3, 'pasted molecule must be auto-selected');
  assert.ok(
    afterTopLeftPaste.relX >= 25 && afterTopLeftPaste.relX <= 95 && afterTopLeftPaste.relY >= 40 && afterTopLeftPaste.relY <= 110,
    `expected top-left viewport paste near (48, 64), got (${afterTopLeftPaste.relX.toFixed(1)}, ${afterTopLeftPaste.relY.toFixed(1)})`,
  );

  // 12. Context-aware transforms: ring/pendant pivots, 1-atom substituent, chiral flip parity & bond drag
  await page.evaluate(() => window.snapdraw.execute('io.importSmiles', { smiles: 'CCc1ccccc1', replace: true }));
  const ethylSetup = await page.evaluate(() => {
    const snap = window.snapdraw.snapshot();
    const deg = new Map(snap.atoms.map(a => [a.id, 0]));
    const adj = new Map(snap.atoms.map(a => [a.id, []]));
    for (const b of snap.bonds) {
      deg.set(b.a, (deg.get(b.a) || 0) + 1);
      deg.set(b.b, (deg.get(b.b) || 0) + 1);
      adj.get(b.a).push(b.b);
      adj.get(b.b).push(b.a);
    }
    const ch3 = snap.atoms.find(a => deg.get(a.id) === 1).id;
    const ch2 = adj.get(ch3)[0];
    const ipso = adj.get(ch2).find(id => id !== ch3);
    window.snapdraw.execute('selection.set', { atomIds: [ch3, ch2, ipso] });
    const ipsoAtom = snap.atoms.find(a => a.id === ipso);
    const ch2Atom = snap.atoms.find(a => a.id === ch2);
    return {
      ch3,
      ch2,
      ipso,
      ipsoPos: { x: ipsoAtom.x, y: ipsoAtom.y },
      bondLen: Math.hypot(ch2Atom.x - ipsoAtom.x, ch2Atom.y - ipsoAtom.y),
    };
  });
  await page.getByTestId('transform-rotate').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('transform-rotate').click();
  await page.getByTestId('transform-flip-h').click();
  const ethylAfter = await page.evaluate(info => {
    const snap = window.snapdraw.snapshot();
    const ipsoAtom = snap.atoms.find(a => a.id === info.ipso);
    const ch2Atom = snap.atoms.find(a => a.id === info.ch2);
    return {
      ipsoDx: Math.abs(ipsoAtom.x - info.ipsoPos.x),
      ipsoDy: Math.abs(ipsoAtom.y - info.ipsoPos.y),
      bondLenAfter: Math.hypot(ch2Atom.x - ipsoAtom.x, ch2Atom.y - ipsoAtom.y),
    };
  }, ethylSetup);
  assert.ok(ethylAfter.ipsoDx < 1e-4 && ethylAfter.ipsoDy < 1e-4, `ring ipso atom must stay pinned, moved ${JSON.stringify(ethylAfter)}`);
  assert.ok(Math.abs(ethylAfter.bondLenAfter - ethylSetup.bondLen) < 1e-3, `attachment bond length must stay preserved: ${ethylSetup.bondLen} vs ${ethylAfter.bondLenAfter}`);

  // 1-atom substituent (-Cl on chlorobenzene) shows transform toolbar & rotates around ring C
  await page.evaluate(() => window.snapdraw.execute('io.importSmiles', { smiles: 'Clc1ccccc1', replace: true }));
  const clId = await page.evaluate(() => {
    const snap = window.snapdraw.snapshot();
    const cl = snap.atoms.find(a => a.element === 'Cl').id;
    window.snapdraw.execute('selection.set', { atomIds: [cl] });
    return cl;
  });
  await page.getByTestId('transform-rotate').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('transform-flip-h').waitFor({ state: 'visible', timeout: 5000 });
  const clBefore = await page.evaluate(id => window.snapdraw.snapshot().atoms.find(a => a.id === id), clId);
  await page.getByTestId('transform-rotate').click();
  const clAfter = await page.evaluate(id => window.snapdraw.snapshot().atoms.find(a => a.id === id), clId);
  assert.ok(Math.hypot(clAfter.x - clBefore.x, clAfter.y - clBefore.y) > 1.0, '1-atom pendant must rotate around ring carbon');

  // Chiral center whole-molecule flip preserves (R) stereo label & wedge/dash parity; bond drag translates selection
  const chiralV3 = JSON.stringify({
    version: '3.0.0',
    molecules: [
      {
        id: 'mol-1',
        vertices: [
          { id: 1, x: 240, y: 240, label: 'C', element: 'C' },
          { id: 2, x: 213, y: 240, label: 'F', element: 'F' },
          { id: 3, x: 253.5, y: 216.6, label: 'Cl', element: 'Cl' },
          { id: 4, x: 267, y: 240, label: 'Br', element: 'Br' },
          { id: 5, x: 253.5, y: 263.4, label: 'C', element: 'C' },
        ],
        edges: [
          { id: 1, vertices: [0, 1], shape: 3 },
          { id: 2, vertices: [0, 2], shape: 4 },
          { id: 3, vertices: [0, 3], shape: 0 },
          { id: 4, vertices: [0, 4], shape: 0 },
        ],
      },
    ],
    arrows: [],
    texts: [],
  });
  const importedChiral = await page.evaluate(raw => window.snapdraw.importV3(raw), chiralV3);
  assert.equal(importedChiral, true, 'chiralV3 must import cleanly');
  await page.evaluate(() => window.snapdraw.execute('selection.set', { all: true }));
  const stereoBefore = await page.locator('[data-testid="stereo-label-atom-1"]').innerText();
  await page.getByTestId('transform-flip-h').click();
  const stereoAfter = await page.locator('[data-testid="stereo-label-atom-1"]').innerText();
  assert.equal(stereoAfter, stereoBefore, 'horizontal flip of chiral molecule must preserve (R)/(S) stereochemistry');
  const flippedSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(flippedSnap.bonds[0].stereo, 2, 'wedge bond must swap to dash on flip');
  assert.equal(flippedSnap.bonds[1].stereo, 1, 'dash bond must swap to wedge on flip');

  // Drag-clicking a bond in select mode translates the whole selected molecule
  await page.evaluate(() => window.snapdraw.setTool('select'));
  const dragTarget = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const b = s.bonds[2];
    const a1 = s.atoms.find(a => a.id === b.a);
    const a2 = s.atoms.find(a => a.id === b.b);
    return {
      mx: 0.5 * (a1.screenX + a2.screenX),
      my: 0.5 * (a1.screenY + a2.screenY),
      a1x: a1.x,
      a1y: a1.y,
      a1id: a1.id,
    };
  });
  await page.mouse.move(dragTarget.mx, dragTarget.my);
  await page.mouse.down();
  await page.mouse.move(dragTarget.mx + 30, dragTarget.my + 20, { steps: 5 });
  await page.mouse.up();
  const afterBondDrag = await page.evaluate(id => {
    const s = window.snapdraw.snapshot();
    return { count: s.selectedAtomIds.length, atom: s.atoms.find(a => a.id === id) };
  }, dragTarget.a1id);
  assert.equal(afterBondDrag.count, 5, 'dragging by selected bond must keep all 5 atoms selected');
  assert.ok(Math.abs(afterBondDrag.atom.x - (dragTarget.a1x + 30)) < 2.0);
  assert.ok(Math.abs(afterBondDrag.atom.y - (dragTarget.a1y + 20)) < 2.0);

  // 13. Hover Delete/Backspace + non-reflowing floating GHS tooltip on ethane
  await page.evaluate(() => {
    window.snapdraw.execute('io.importSmiles', { smiles: 'CC', replace: true });
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('selection.set', { atomIds: s.atoms.map(a => a.id) });
  });
  const infoPanel = page.getByTestId('molecular-info-overlay');
  await infoPanel.waitFor({ state: 'visible', timeout: 5000 });
  const ghsFlammable = infoPanel.locator('[data-ghs-code="GHS02"]');
  await ghsFlammable.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await ghsFlammable.getAttribute('title'), null, 'native title attribute must be absent so OS tooltip does not conflict');
  const boxBeforeHover = await infoPanel.boundingBox();
  await ghsFlammable.hover();
  const ghsTip = page.getByTestId('molecular-info-ghs-tooltip');
  await ghsTip.waitFor({ state: 'visible', timeout: 3000 });
  const tipText1 = await ghsTip.textContent();
  assert.ok(/H220|Flammable/i.test(tipText1 || ''), `expected flammable hazard tip, got "${tipText1}"`);
  const boxDuringHover = await infoPanel.boundingBox();
  assert.ok(Math.abs(boxDuringHover.x - boxBeforeHover.x) < 0.5, 'panel x must not shift on GHS hover');
  assert.ok(Math.abs(boxDuringHover.width - boxBeforeHover.width) < 0.5, 'panel width must not expand on GHS hover');
  assert.ok(Math.abs(boxDuringHover.height - boxBeforeHover.height) < 0.5, 'panel height must not expand on GHS hover');
  const ghsCompressed = infoPanel.locator('[data-ghs-code="GHS04"]');
  if (await ghsCompressed.count()) {
    await ghsCompressed.hover();
    const tipText2 = await ghsTip.textContent();
    assert.ok(/H280|Gas Under Pressure/i.test(tipText2 || ''), `expected compressed gas tip, got "${tipText2}"`);
  }
  await page.mouse.move(40, 200);
  await page.waitForFunction(
    () => getComputedStyle(document.querySelector('[data-testid="molecular-info-ghs-tooltip"]')).display === 'none',
    { timeout: 3000 },
  );

  // 13b. Hovering an atom or bond with empty selection deletes it on Delete/Backspace (+ Undo)
  await page.evaluate(() => {
    window.snapdraw.execute('io.importSmiles', { smiles: 'CCC', replace: true });
    window.snapdraw.execute('selection.set', { clear: true });
    window.snapdraw.execute('tool.set', { tool: 'single' });
  });
  await page.waitForTimeout(80);
  const propaneSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(propaneSnap.selectedAtomIds.length, 0);
  assert.equal(propaneSnap.atoms.length, 3);
  assert.equal(propaneSnap.bonds.length, 2);
  const firstAtom = propaneSnap.atoms[0];
  await page.mouse.move(firstAtom.screenX, firstAtom.screenY);
  await page.keyboard.press('Delete');
  const afterAtomDel = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterAtomDel.atoms.length, 2, 'Delete while hovering atom removes hovered atom');
  await page.evaluate(() => window.snapdraw.execute('history.undo', {}));
  const afterUndoAtom = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterUndoAtom.atoms.length, 3);

  const b0 = afterUndoAtom.bonds[0];
  const ba = afterUndoAtom.atoms.find(a => a.id === b0.a);
  const bb = afterUndoAtom.atoms.find(a => a.id === b0.b);
  await page.mouse.move(0.5 * (ba.screenX + bb.screenX), 0.5 * (ba.screenY + bb.screenY));
  await page.keyboard.press('Backspace');
  const afterBondDel = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterBondDel.bonds.length, 1, 'Backspace while hovering bond deletes hovered edge');
  await page.evaluate(() => window.snapdraw.execute('history.undo', {}));
  const afterUndoBond = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterUndoBond.bonds.length, 2);

  // 14. Bold, collision-aware stereochemistry label placement & SVG export parity
  await page.evaluate(() => {
    window.snapdraw.execute('io.importSmiles', { smiles: 'C[C@H](O)[C@@H](O)/C=C/F', replace: true });
    window.snapdraw.execute('view.setStereoLabels', { enabled: true });
    window.snapdraw.renderNow();
  });
  await page.waitForTimeout(80);
  const stereoCheck = await page.evaluate(() => {
    const snap = window.snapdraw.snapshot();
    const labels = snap.stereoLabels || [];
    const byId = new Map(snap.atoms.map(a => [a.id, a]));
    const boxesOverlap = (a, b) => a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
    const segHitsBox = (x1, y1, x2, y2, b) => {
      for (let i = 0; i <= 32; i++) {
        const t = i / 32;
        const px = x1 + (x2 - x1) * t;
        const py = y1 + (y2 - y1) * t;
        if (px >= b[0] && px <= b[2] && py >= b[1] && py <= b[3]) return true;
      }
      return false;
    };
    let bondCollisions = 0;
    let peerCollisions = 0;
    let atomCollisions = 0;
    for (let i = 0; i < labels.length; i++) {
      const s = labels[i];
      const bx = [s.x - s.width * 0.5, s.y - s.height * 0.5, s.x + s.width * 0.5, s.y + s.height * 0.5];
      for (const bond of snap.bonds) {
        const a1 = byId.get(bond.a);
        const a2 = byId.get(bond.b);
        if (a1 && a2 && segHitsBox(a1.x, a1.y, a2.x, a2.y, bx)) bondCollisions++;
      }
      for (const a of snap.atoms) {
        if (a.label && a.label !== 'C') {
          const abox = [a.x - 7, a.y - 7, a.x + 7, a.y + 7];
          if (boxesOverlap(bx, abox)) atomCollisions++;
        }
      }
      for (let j = i + 1; j < labels.length; j++) {
        const p = labels[j];
        const pb = [p.x - p.width * 0.5, p.y - p.height * 0.5, p.x + p.width * 0.5, p.y + p.height * 0.5];
        if (boxesOverlap(bx, pb)) peerCollisions++;
      }
    }
    const svg = window.snapdraw.exportSvg();
    return {
      count: labels.length,
      texts: labels.map(l => l.label),
      bondCollisions,
      peerCollisions,
      atomCollisions,
      svg,
    };
  });
  assert.ok(stereoCheck.count >= 2, `expected >= 2 stereo labels, got ${stereoCheck.count}`);
  assert.equal(stereoCheck.bondCollisions, 0, 'stereo labels must not overlap any bond segments');
  assert.equal(stereoCheck.peerCollisions, 0, 'adjacent stereo labels must not overlap each other');
  assert.equal(stereoCheck.atomCollisions, 0, 'stereo labels must not overlap heteroatom labels');
  assert.ok(/font-weight="700"/.test(stereoCheck.svg), 'exported SVG must preserve bold stereo font weight');
  assert.ok(/paint-order="stroke fill"/.test(stereoCheck.svg), 'exported SVG must preserve thickened stroke paint-order');
  await page.evaluate(() => {
    window.snapdraw.execute('view.setStereoLabels', { enabled: false });
    window.snapdraw.renderNow();
  });
  const stereoOff = await page.evaluate(() => window.snapdraw.snapshot().stereoLabels || []);
  assert.equal(stereoOff.length, 0, 'disabling stereo labels clears telemetry and canvas descriptors');

  // 15. First-class shape system: Visual Shapes toolbar popover, sidebar rows & visibility, border-vs-interior hit-testing, transforms & SVG export
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
  });
  const shapesBtn = page.getByTestId('visual-shapes-btn');
  const shapesMenu = page.getByTestId('visual-shapes-menu');
  await shapesBtn.waitFor({ state: 'visible', timeout: 5000 });
  await shapesMenu.waitFor({ state: 'hidden', timeout: 5000 });

  await shapesBtn.click();
  await shapesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('shape-insert-arrow').click();
  await shapesMenu.waitFor({ state: 'hidden', timeout: 5000 });

  await shapesBtn.click();
  await shapesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('shape-insert-rect').click();
  await shapesMenu.waitFor({ state: 'hidden', timeout: 5000 });

  const afterPopoverShapes = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterPopoverShapes.arrowCount, 1, 'Visual Shapes -> Reaction Arrow must insert arrow');
  assert.equal(afterPopoverShapes.rectCount, 1, 'Visual Shapes -> Highlight Box must insert rect');

  // Verify sidebar shows Highlight Box and visibility eye button toggles cleanly
  const projectTable = page.getByTestId('project-table');
  const sidebarText = await projectTable.innerText();
  assert.ok(sidebarText.includes('Highlight Box'), `expected Highlight Box in sidebar, got "${sidebarText}"`);
  const rectId0 = afterPopoverShapes.rects[0].id;
  const rectVisBtn = page.getByTestId(`visibility-item-${rectId0}`);
  await rectVisBtn.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await rectVisBtn.getAttribute('title'), 'Hide from canvas');
  await rectVisBtn.click();
  assert.equal(await rectVisBtn.getAttribute('title'), 'Show on canvas');
  await rectVisBtn.click();
  assert.equal(await rectVisBtn.getAttribute('title'), 'Hide from canvas');

  // Draw benzene inside a wrapping Highlight Box + Reaction Arrow and verify border-vs-interior selection & transforms
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
  });
  await page.locator('[data-tool="ring-6"]').click();
  await page.mouse.click(canvasBox.x + 280, canvasBox.y + 220);
  await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('selection.set', { atomIds: s.atoms.map(a => a.id) });
  });
  await shapesBtn.click();
  await shapesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('shape-insert-rect').click();
  await shapesBtn.click();
  await shapesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('shape-insert-arrow').click();

  const schemeSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(schemeSnap.atoms.length, 6);
  assert.equal(schemeSnap.rectCount, 1);
  assert.equal(schemeSnap.arrowCount, 1);
  const innerAtomPt = schemeSnap.atoms[0];
  const rectObj = schemeSnap.rects[0];
  const arrObj = schemeSnap.arrows[0];

  await page.locator('[data-action="selection"]').click();
  // Interior click on inner atom hits atom, NOT enclosing rect
  await page.mouse.click(innerAtomPt.screenX, innerAtomPt.screenY);
  const afterInnerClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(afterInnerClick.selectedAtomIds, [innerAtomPt.id], 'interior click must select atom');
  assert.deepEqual(afterInnerClick.selectedRectIds, [], 'interior click must not select enclosing rect');

  // Border click on left edge of Highlight Box selects rect and shows Delete button
  const vp = afterInnerClick.viewport;
  const borderScreenX = canvasBox.x + rectObj.x * vp.scale + vp.panX;
  const borderScreenY = canvasBox.y + (rectObj.y + rectObj.height * 0.5) * vp.scale + vp.panY;
  await page.mouse.click(borderScreenX, borderScreenY);
  const afterBorderClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(afterBorderClick.selectedRectIds, [rectObj.id], 'border click must select rect');
  assert.deepEqual(afterBorderClick.selectedAtomIds, [], 'border click must deselect inner atom');

  // Keyboard nudge shifts selected rect; Shift-click arrow + rotate + Delete + Undo restores both
  await page.keyboard.press('ArrowRight');
  const afterRectNudge = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(afterRectNudge.rects[0].x > rectObj.x, 'ArrowRight must nudge selected rect');

  const vp2 = afterRectNudge.viewport;
  const arrMidScreenX = canvasBox.x + 0.5 * (arrObj.x1 + arrObj.x2) * vp2.scale + vp2.panX;
  const arrMidScreenY = canvasBox.y + 0.5 * (arrObj.y1 + arrObj.y2) * vp2.scale + vp2.panY;
  await page.keyboard.down('Shift');
  await page.mouse.click(arrMidScreenX, arrMidScreenY);
  await page.keyboard.up('Shift');
  const afterShiftArrow = await page.evaluate(() => window.snapdraw.snapshot());
  assert.deepEqual(afterShiftArrow.selectedRectIds, [rectObj.id]);
  assert.deepEqual(afterShiftArrow.selectedArrowIds, [arrObj.id]);
  await page.getByTestId('transform-rotate').waitFor({ state: 'visible', timeout: 5000 });

  await page.keyboard.press('Delete');
  const afterShapeDelete = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterShapeDelete.rectCount, 0);
  assert.equal(afterShapeDelete.arrowCount, 0);
  await page.keyboard.press(`${mod}+z`);
  const afterShapeUndo = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterShapeUndo.rectCount, 1);
  assert.equal(afterShapeUndo.arrowCount, 1);

  const shapeExportSvg = await page.evaluate(() => {
    window.snapdraw.execute('selection.set', { clear: true });
    return window.snapdraw.exportSvg();
  });
  assert.ok(shapeExportSvg.includes('<rect '), 'full SVG export must include VisualRectNode');
  assert.ok(shapeExportSvg.includes('<polygon '), 'full SVG export must include arrow head polygon');

  // === 16. Centered lower-toolbar Shape Tuning Bar + handle resize + text separation (PR #17) ===
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
  });
  await shapesBtn.click();
  await shapesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('shape-insert-rect').click();
  await shapesMenu.waitFor({ state: 'hidden', timeout: 5000 });

  const afterInsertRect = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterInsertRect.rectCount, 1);
  assert.equal(afterInsertRect.rects[0].label ?? null, null, 'UI highlight box must have separate empty label');
  assert.deepEqual(
    afterInsertRect.selectedRectIds,
    [afterInsertRect.rects[0].id],
    'newly inserted Highlight Box must auto-select',
  );

  const shapeBar = page.getByTestId('shape-tuning-bar');
  await shapeBar.waitFor({ state: 'visible', timeout: 5000 });
  const layoutCheck = await page.evaluate(() => {
    const barEl = document.querySelector('[data-testid="shape-tuning-bar"]');
    const toolsEl = document.querySelector('[data-canvas-tools]');
    const parentEl = toolsEl.parentElement;
    const bar = barEl.getBoundingClientRect();
    const tools = toolsEl.getBoundingClientRect();
    const parent = parentEl.getBoundingClientRect();
    return {
      barCenter: bar.left + bar.width * 0.5,
      parentCenter: parent.left + parent.width * 0.5,
      barTop: bar.top,
      toolsTop: tools.top,
      barLeft: bar.left,
      toolsRight: tools.right,
    };
  });
  assert.ok(
    Math.abs(layoutCheck.barCenter - layoutCheck.parentCenter) < 12,
    `Shape tuning bar must be horizontally centered: bar=${layoutCheck.barCenter}, parent=${layoutCheck.parentCenter}`,
  );
  assert.ok(
    layoutCheck.barTop >= layoutCheck.toolsTop - 1 && layoutCheck.barTop - layoutCheck.toolsTop <= 10,
    `Shape tuning bar must align with lower toolbar row: barTop=${layoutCheck.barTop}, toolsTop=${layoutCheck.toolsTop}`,
  );
  assert.ok(
    layoutCheck.barLeft > layoutCheck.toolsRight + 8,
    `Shape tuning bar must not overlap left canvas tools: barLeft=${layoutCheck.barLeft}, toolsRight=${layoutCheck.toolsRight}`,
  );

  // Separate TextNode selection hides the shape tuning bar and shows the text tuning bar.
  await page.evaluate(() => {
    window.snapdraw.execute('draw.text', {
      content: 'Independent Text',
      x: 420,
      y: 120,
      fontSize: 13,
    });
  });
  await page.locator('[data-action="selection"]').click();
  const textClickPt = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const t = s.texts[0];
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return { x: cb.left + (t.x + 12) * vp.scale + vp.panX, y: cb.top + (t.y + 6) * vp.scale + vp.panY };
  });
  await page.mouse.click(textClickPt.x, textClickPt.y);
  const afterTextClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterTextClick.selectedTextIds.length, 1, 'clicking text must select TextNode');
  await shapeBar.waitFor({ state: 'hidden', timeout: 5000 });
  await page.getByTestId('text-tuning-bar').waitFor({ state: 'visible', timeout: 5000 });

  // Re-selecting rect border opens the shape bar (and hides text bar); tune fill/clear/stroke/width/W/H/solid-dashed + SVG export.
  const rectPt = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const r = s.rects[0];
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return { x: cb.left + r.x * vp.scale + vp.panX, y: cb.top + (r.y + r.height * 0.5) * vp.scale + vp.panY };
  });
  await page.mouse.click(rectPt.x, rectPt.y);
  await shapeBar.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('text-tuning-bar').waitFor({ state: 'hidden', timeout: 5000 });
  await page.getByTestId('shape-size-rect-group').waitFor({ state: 'visible', timeout: 3000 });
  await page.getByTestId('shape-size-arrow-group').waitFor({ state: 'hidden', timeout: 3000 });

  await page.getByTestId('shape-fill-input').fill('#3b82f6');
  await page.getByTestId('shape-stroke-input').fill('#ef4444');
  await page.getByTestId('shape-stroke-width-inc').click();
  await page.getByTestId('shape-size-w').fill('240');
  await page.getByTestId('shape-size-w').press('Enter');
  await page.getByTestId('shape-size-h').fill('130');
  await page.getByTestId('shape-size-h').press('Enter');
  await page.getByTestId('shape-dashed-toggle').click();

  const tunedRectSnap = await page.evaluate(() => window.snapdraw.snapshot());
  const tunedRect = tunedRectSnap.rects[0];
  assert.equal(tunedRect.fill, '#3b82f6');
  assert.equal(tunedRect.stroke, '#ef4444');
  assert.equal(tunedRect.strokeWidth, 2);
  assert.equal(tunedRect.width, 240);
  assert.equal(tunedRect.height, 130);
  assert.equal(tunedRect.dashed, false);

  const tunedSvg = await page.evaluate(() => window.snapdraw.exportSvg());
  assert.ok(tunedSvg.includes('fill="#3b82f6" fill-opacity="0.14"'), 'SVG must preserve translucent rect fill');
  await page.getByTestId('shape-fill-clear').click();
  const clearedRectSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(clearedRectSnap.rects[0].fill ?? null, null);

  // Live SE corner handle drag resize + Undo restore + Redo reapplies cleanly.
  const seHandle = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const r = s.rects[0];
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return {
      x: cb.left + (r.x + r.width) * vp.scale + vp.panX,
      y: cb.top + (r.y + r.height) * vp.scale + vp.panY,
    };
  });
  await page.mouse.move(seHandle.x, seHandle.y);
  await page.mouse.down();
  await page.mouse.move(seHandle.x + 40, seHandle.y + 25, { steps: 5 });
  await page.mouse.up();
  const resizedRectSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(resizedRectSnap.rects[0].width > 270 && resizedRectSnap.rects[0].height > 150, 'corner handle drag must resize rect');

  await page.keyboard.press(`${mod}+z`);
  const undoRectSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(Math.abs(undoRectSnap.rects[0].width - 240) < 1 && Math.abs(undoRectSnap.rects[0].height - 130) < 1, 'Undo must restore rect size in 1 step');

  // Visual Arrow insert auto-selects, switches Size to L, tunes stroke/fill/width/L & resizes via endpoint handle.
  await shapesBtn.click();
  await shapesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('shape-insert-arrow').click();
  await shapesMenu.waitFor({ state: 'hidden', timeout: 5000 });

  await page.getByTestId('shape-size-arrow-group').waitFor({ state: 'visible', timeout: 3000 });
  await page.getByTestId('shape-size-rect-group').waitFor({ state: 'hidden', timeout: 3000 });
  await page.getByTestId('shape-dashed-group').waitFor({ state: 'hidden', timeout: 3000 });

  await page.getByTestId('shape-stroke-input').fill('#2563eb');
  await page.getByTestId('shape-fill-input').fill('#f59e0b');
  await page.getByTestId('shape-stroke-width').fill('3.5');
  await page.getByTestId('shape-stroke-width').press('Enter');
  await page.getByTestId('shape-size-len').fill('180');
  await page.getByTestId('shape-size-len').press('Enter');

  const tunedArrowSnap = await page.evaluate(() => window.snapdraw.snapshot());
  const ta = tunedArrowSnap.arrows[0];
  assert.equal(ta.stroke, '#2563eb');
  assert.equal(ta.fill, '#f59e0b');
  assert.equal(ta.strokeWidth, 3.5);
  assert.ok(Math.abs(Math.hypot(ta.x2 - ta.x1, ta.y2 - ta.y1) - 180) < 1, 'arrow length must match L input');

  const headPt = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const a = s.arrows[0];
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return { x: cb.left + a.x2 * vp.scale + vp.panX, y: cb.top + a.y2 * vp.scale + vp.panY };
  });
  await page.mouse.move(headPt.x, headPt.y);
  await page.mouse.down();
  await page.mouse.move(headPt.x + 50, headPt.y - 30, { steps: 5 });
  await page.mouse.up();
  const resizedArrowSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(
    Math.hypot(resizedArrowSnap.arrows[0].x2 - resizedArrowSnap.arrows[0].x1, resizedArrowSnap.arrows[0].y2 - resizedArrowSnap.arrows[0].y1) > 210,
    'dragging arrow head endpoint must resize arrow',
  );
  await page.keyboard.press(`${mod}+z`);
  const undoArrowSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(
    Math.abs(Math.hypot(undoArrowSnap.arrows[0].x2 - undoArrowSnap.arrows[0].x1, undoArrowSnap.arrows[0].y2 - undoArrowSnap.arrows[0].y1) - 180) < 1,
    'Undo must restore arrow endpoint in 1 step',
  );

  // Multi-selection: select both rect (stroke=#ef4444, sw=2) and arrow (stroke=#2563eb, sw=3.5) ->
  // mixed fields show empty/indeterminate, editing aligns all selected objects and displays the shared value.
  const multiPts = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const r = s.rects[0];
    const a = s.arrows[0];
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return {
      rx: cb.left + r.x * vp.scale + vp.panX,
      ry: cb.top + (r.y + r.height * 0.5) * vp.scale + vp.panY,
      ax: cb.left + 0.5 * (a.x1 + a.x2) * vp.scale + vp.panX,
      ay: cb.top + 0.5 * (a.y1 + a.y2) * vp.scale + vp.panY,
    };
  });
  await page.locator('[data-action="selection"]').click();
  await page.mouse.click(multiPts.rx, multiPts.ry);
  await page.keyboard.down('Shift');
  await page.mouse.click(multiPts.ax, multiPts.ay);
  await page.keyboard.up('Shift');

  assert.equal(await page.getByTestId('shape-stroke-width').inputValue(), '', 'mixed stroke width must show empty');
  assert.equal(await page.getByTestId('shape-stroke-width').getAttribute('data-mixed'), 'true');
  assert.equal(await page.getByTestId('shape-stroke-input').getAttribute('data-mixed'), 'true');
  assert.equal(await page.getByTestId('shape-fill-input').getAttribute('data-mixed'), 'true');

  // Align stroke and stroke width across both selected shapes -> both align and bar displays the shared value.
  await page.getByTestId('shape-stroke-input').fill('#0f766e');
  await page.getByTestId('shape-stroke-width').fill('3');
  await page.getByTestId('shape-stroke-width').press('Enter');
  const alignedMulti = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(alignedMulti.rects[0].stroke, '#0f766e');
  assert.equal(alignedMulti.arrows[0].stroke, '#0f766e');
  assert.equal(alignedMulti.rects[0].strokeWidth, 3);
  assert.equal(alignedMulti.arrows[0].strokeWidth, 3);
  assert.equal(await page.getByTestId('shape-stroke-width').inputValue(), '3', 'aligned width must display shared value');
  assert.equal(await page.getByTestId('shape-stroke-width').getAttribute('data-mixed'), 'false');
  assert.equal(await page.getByTestId('shape-stroke-input').getAttribute('data-mixed'), 'false');

  // === 17. Centered Text Formatting Bar + stacked Shape+Text bars + Mixed/Same + B/I/U Canvas/SVG/PNG/Undo ===
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
    window.snapdraw.execute('draw.text', {
      content: 'Pd(OAc)2, 80 °C',
      x: 200,
      y: 180,
    });
  });

  await page.locator('[data-action="selection"]').click();
  const txt1Pt = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const t = s.texts[0];
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return { x: cb.left + (t.x + 14) * vp.scale + vp.panX, y: cb.top + (t.y + 8) * vp.scale + vp.panY };
  });
  await page.mouse.click(txt1Pt.x, txt1Pt.y);

  const textBar = page.getByTestId('text-tuning-bar');
  const barsStack = page.getByTestId('tuning-bars-stack');
  await barsStack.waitFor({ state: 'visible', timeout: 5000 });
  await textBar.waitFor({ state: 'visible', timeout: 5000 });
  await shapeBar.waitFor({ state: 'hidden', timeout: 5000 });

  assert.equal(await page.getByTestId('text-tune-color-clear').getAttribute('aria-pressed'), 'true');
  assert.equal(await page.getByTestId('text-tune-size').inputValue(), '16');
  assert.equal(await page.getByTestId('text-tune-font').inputValue(), 'Inter, system-ui, sans-serif');
  assert.equal(await page.getByTestId('text-tune-bold').getAttribute('aria-pressed'), 'false');
  assert.equal(await page.getByTestId('text-tune-italic').getAttribute('aria-pressed'), 'false');
  assert.equal(await page.getByTestId('text-tune-underline').getAttribute('aria-pressed'), 'false');

  // Edit color, size (- / + / input), font family, and B / I / U toggles.
  await page.getByTestId('text-tune-color').fill('#2563eb');
  assert.equal(await page.getByTestId('text-tune-color-clear').getAttribute('aria-pressed'), 'false');
  await page.getByTestId('text-tune-size-inc').click();
  await page.getByTestId('text-tune-size-inc').click();
  assert.equal(await page.getByTestId('text-tune-size').inputValue(), '18');
  await page.getByTestId('text-tune-size').fill('24');
  await page.getByTestId('text-tune-size').press('Enter');
  await page.getByTestId('text-tune-font').selectOption('Georgia, "Times New Roman", serif');
  await page.getByTestId('text-tune-bold').click();
  await page.getByTestId('text-tune-italic').click();
  await page.getByTestId('text-tune-underline').click();

  const styledTextSnap = await page.evaluate(() => window.snapdraw.snapshot());
  const stTxt = styledTextSnap.texts[0];
  assert.equal(stTxt.fill, '#2563eb');
  assert.equal(stTxt.fontSize, 24);
  assert.equal(stTxt.fontFamily, 'Georgia, "Times New Roman", serif');
  assert.equal(stTxt.bold, true);
  assert.equal(stTxt.italic, true);
  assert.equal(stTxt.underline, true);
  assert.equal(await page.getByTestId('text-tune-bold').getAttribute('aria-pressed'), 'true');
  assert.equal(await page.getByTestId('text-tune-italic').getAttribute('aria-pressed'), 'true');
  assert.equal(await page.getByTestId('text-tune-underline').getAttribute('aria-pressed'), 'true');

  // Verify Canvas2D pixels (blue colored text + underline stroke) and SVG export attributes.
  const textRenderCheck = await page.evaluate(() => {
    const canvas = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = canvas.getContext('2d');
    const s = window.snapdraw.snapshot();
    const t = s.texts[0];
    const vp = s.viewport;
    const dpr = window.devicePixelRatio || 1;
    const px = Math.round((t.x * vp.scale + vp.panX) * dpr);
    const py = Math.round((t.y * vp.scale + vp.panY) * dpr);
    const pw = Math.round(240 * dpr);
    const ph = Math.round(34 * dpr);
    const img = ctx.getImageData(Math.max(0, px - 2), Math.max(0, py - 2), pw, ph).data;
    let blueTextPixels = 0;
    for (let i = 0; i < img.length; i += 4) {
      if (img[i + 2] > 180 && img[i] < 100) blueTextPixels++;
    }
    // Check underline horizontal band near y + fontSize * 0.98
    const ulY = Math.round(((t.y + 24 * 0.98) * vp.scale + vp.panY) * dpr);
    const ulImg = ctx.getImageData(Math.max(0, px), Math.max(0, ulY - 2), Math.round(140 * dpr), 5).data;
    let underlinePixels = 0;
    for (let i = 0; i < ulImg.length; i += 4) {
      if (ulImg[i + 2] > 150 && ulImg[i] < 120) underlinePixels++;
    }
    return { blueTextPixels, underlinePixels, svg: window.snapdraw.exportSvg(), v3: window.snapdraw.exportV3() };
  });
  assert.ok(textRenderCheck.blueTextPixels > 50, `Canvas2D must paint #2563eb styled text pixels, got ${textRenderCheck.blueTextPixels}`);
  assert.ok(textRenderCheck.underlinePixels > 40, `Canvas2D must paint underline stroke pixels, got ${textRenderCheck.underlinePixels}`);
  assert.ok(textRenderCheck.svg.includes('font-weight="bold"'), 'SVG export must include bold');
  assert.ok(textRenderCheck.svg.includes('font-style="italic"'), 'SVG export must include italic');
  assert.ok(textRenderCheck.svg.includes('text-decoration="underline"'), 'SVG export must include underline');

  // Verify PNG export works with styled text.
  await page.getByTestId('drawer-copy-btn').click();
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  const styledPngPromise = page.waitForEvent('download');
  await page.getByTestId('drawer-save-fmt-png').click();
  const styledPngDl = await styledPngPromise;
  const styledPngBytes = await readFile(await styledPngDl.path());
  assert.ok(styledPngBytes.length > 500 && styledPngBytes[0] === 0x89 && styledPngBytes[1] === 0x50, 'Styled text PNG export must be valid');
  await page.keyboard.press('Escape');
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'hidden', timeout: 5000 });

  // Deselect on empty canvas, then re-select text, clear color to Auto, test Undo/Redo + v3 JSON roundtrip.
  const emptyCanvasPt = await page.evaluate(() => {
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return { x: cb.left + 450, y: cb.top + 320 };
  });
  await page.mouse.click(emptyCanvasPt.x, emptyCanvasPt.y);
  await textBar.waitFor({ state: 'hidden', timeout: 5000 });
  await page.mouse.click(txt1Pt.x, txt1Pt.y);
  await textBar.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('text-tune-color-clear').click();
  assert.equal(await page.getByTestId('text-tune-color-clear').getAttribute('aria-pressed'), 'true');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).texts[0].fill ?? null, null);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).texts[0].fill, '#2563eb');
  await page.keyboard.press(`${mod}+y`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).texts[0].fill ?? null, null);
  await page.evaluate(v3 => window.snapdraw.importV3(v3), textRenderCheck.v3);
  const afterV3Text = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterV3Text.texts[0].bold, true);
  assert.equal(afterV3Text.texts[0].italic, true);
  assert.equal(afterV3Text.texts[0].underline, true);
  assert.equal(afterV3Text.texts[0].fill, '#2563eb');

  // Multi-text selection: add plain second text, Shift-click both -> Mixed -> align both.
  await page.evaluate(() => {
    window.snapdraw.execute('draw.text', {
      content: 'THF, 12 h',
      x: 200,
      y: 250,
      fontSize: 13,
    });
  });
  const twoTextPts = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return s.texts.map(t => ({
      x: cb.left + (t.x + 14) * vp.scale + vp.panX,
      y: cb.top + (t.y + 8) * vp.scale + vp.panY,
    }));
  });
  await page.mouse.click(twoTextPts[0].x, twoTextPts[0].y);
  await page.keyboard.down('Shift');
  await page.mouse.click(twoTextPts[1].x, twoTextPts[1].y);
  await page.keyboard.up('Shift');

  assert.equal(await page.getByTestId('text-tune-color').getAttribute('data-mixed'), 'true');
  await page.getByTestId('text-tune-color-mixed').waitFor({ state: 'visible', timeout: 3000 });
  assert.equal(await page.getByTestId('text-tune-size').inputValue(), '');
  assert.equal(await page.getByTestId('text-tune-size').getAttribute('placeholder'), '—');
  assert.equal(await page.getByTestId('text-tune-size').getAttribute('data-mixed'), 'true');
  assert.equal(await page.getByTestId('text-tune-font').inputValue(), '');
  assert.equal(await page.getByTestId('text-tune-font').getAttribute('data-mixed'), 'true');
  assert.equal(await page.getByTestId('text-tune-bold').getAttribute('aria-pressed'), 'mixed');
  assert.equal(await page.getByTestId('text-tune-italic').getAttribute('aria-pressed'), 'mixed');
  assert.equal(await page.getByTestId('text-tune-underline').getAttribute('aria-pressed'), 'mixed');

  // Align Bold, Mono font, and Size 18 across both texts.
  await page.getByTestId('text-tune-bold').click();
  await page.getByTestId('text-tune-font').selectOption('ui-monospace, SFMono-Regular, Menlo, monospace');
  await page.getByTestId('text-tune-size').fill('18');
  await page.getByTestId('text-tune-size').press('Enter');
  assert.equal(await page.getByTestId('text-tune-bold').getAttribute('aria-pressed'), 'true');
  assert.equal(await page.getByTestId('text-tune-bold').getAttribute('data-mixed'), 'false');
  assert.equal(await page.getByTestId('text-tune-font').getAttribute('data-mixed'), 'false');
  assert.equal(await page.getByTestId('text-tune-size').getAttribute('data-mixed'), 'false');
  assert.equal(await page.getByTestId('text-tune-size').inputValue(), '18');

  // Simultaneous shape + text selection shows BOTH bars vertically stacked & centered without overlap.
  await shapesBtn.click();
  await shapesMenu.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('shape-insert-rect').click();
  await shapesMenu.waitFor({ state: 'hidden', timeout: 5000 });
  const bothGeo = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('selection.set', {
      rectIds: [s.rects[0].id],
      textIds: [s.texts[0].id],
    });
    window.snapdraw.renderNow();
    const shapeEl = document.querySelector('[data-testid="shape-tuning-bar"]');
    const textEl = document.querySelector('[data-testid="text-tuning-bar"]');
    const toolsEl = document.querySelector('[data-canvas-tools]');
    const parentEl = toolsEl.parentElement;
    const sr = shapeEl.getBoundingClientRect();
    const tr = textEl.getBoundingClientRect();
    const tools = toolsEl.getBoundingClientRect();
    const parent = parentEl.getBoundingClientRect();
    return {
      shapeVisible: getComputedStyle(shapeEl).display !== 'none',
      textVisible: getComputedStyle(textEl).display !== 'none',
      shapeTop: sr.top,
      shapeBottom: sr.bottom,
      shapeLeft: sr.left,
      shapeCenter: sr.left + sr.width * 0.5,
      textTop: tr.top,
      textLeft: tr.left,
      textCenter: tr.left + tr.width * 0.5,
      parentCenter: parent.left + parent.width * 0.5,
      toolsRight: tools.right,
    };
  });
  assert.ok(bothGeo.shapeVisible && bothGeo.textVisible, 'both shape and text bars must be visible simultaneously');
  assert.ok(bothGeo.textTop >= bothGeo.shapeBottom, `text bar must stack below shape bar: textTop=${bothGeo.textTop}, shapeBottom=${bothGeo.shapeBottom}`);
  assert.ok(Math.abs(bothGeo.shapeCenter - bothGeo.parentCenter) <= 4, `shape bar must be centered within 4px: ${bothGeo.shapeCenter} vs ${bothGeo.parentCenter}`);
  assert.ok(Math.abs(bothGeo.textCenter - bothGeo.parentCenter) <= 4, `text bar must be centered within 4px: ${bothGeo.textCenter} vs ${bothGeo.parentCenter}`);
  assert.ok(bothGeo.shapeLeft > bothGeo.toolsRight + 8 && bothGeo.textLeft > bothGeo.toolsRight + 8, 'stacked tuning bars must not overlap left tool strip');

  // Theme contrast check across mocha / dark / light while stacked bars are visible.
  for (const themeId of ['mocha', 'dark', 'light']) {
    await page.evaluate(id => window.snapdraw.setTheme(id), themeId);
    const themeColors = await page.evaluate(() => {
      const tb = document.querySelector('[data-testid="text-tuning-bar"]');
      const sel = document.querySelector('[data-testid="text-tune-font"]');
      const bcs = getComputedStyle(tb);
      const scs = getComputedStyle(sel);
      return {
        barBg: bcs.backgroundColor,
        barFg: bcs.color,
        selBg: scs.backgroundColor,
        selFg: scs.color,
      };
    });
    assert.notEqual(themeColors.barBg, themeColors.barFg, `${themeId}: text bar bg and fg must contrast`);
    assert.notEqual(themeColors.selBg, themeColors.selFg, `${themeId}: font select bg and fg must contrast`);
  }

  // Visible Text Tool (T) button in lower-left canvas tools activates text tool cleanly.
  const textToolBtn = page.getByTestId('drawer-text-btn');
  await textToolBtn.waitFor({ state: 'visible', timeout: 5000 });
  await textToolBtn.click();
  const afterTextToolClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterTextToolClick.activeTool, 'text', 'clicking Text Tool button must activate text tool');

  // === 18. Ghost layer bridging (V->V, V->E, E->E), edge-drag phenyl ghost, Arrow & Text hover ghosts (PR #19) ===
  const toScreen = (wx, wy) => page.evaluate(({ x, y }) => {
    const s = window.snapdraw.snapshot();
    const vp = s.viewport;
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return { x: cb.left + x * vp.scale + vp.panX, y: cb.top + y * vp.scale + vp.panY };
  }, { x: wx, y: wy });

  const countNonBgPixelsBox = (sx0, sy0, sx1, sy1) => page.evaluate(({ x0, y0, x1, y1 }) => {
    const c = document.querySelector('canvas[data-rust-viewport="true"]');
    const rect = c.getBoundingClientRect();
    const dpr = c.width / rect.width;
    const px0 = Math.max(0, Math.floor((Math.min(x0, x1) - rect.left) * dpr));
    const py0 = Math.max(0, Math.floor((Math.min(y0, y1) - rect.top) * dpr));
    const px1 = Math.min(c.width, Math.ceil((Math.max(x0, x1) - rect.left) * dpr));
    const py1 = Math.min(c.height, Math.ceil((Math.max(y0, y1) - rect.top) * dpr));
    const w = Math.max(1, px1 - px0);
    const h = Math.max(1, py1 - py0);
    const d = c.getContext('2d').getImageData(px0, py0, w, h).data;
    let nonWhite = 0;
    for (let i = 0; i < d.length; i += 4) {
      if (d[i] < 245 || d[i + 1] < 245 || d[i + 2] < 245) nonWhite += 1;
    }
    return nonWhite;
  }, { x0: sx0, y0: sy0, x1: sx1, y1: sy1 });

  // 17a. Cross-molecule V->V bridging (reconciles onto larger molecule + Undo/Redo)
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
    window.snapdraw.execute('tool.select', { tool: 'single' });
    window.snapdraw.execute('draw.chain', { length: 3, x: 180, y: 180 });
    window.snapdraw.execute('draw.chain', { length: 1, x: 260, y: 240 });
  });
  const vvSetup = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(vvSetup.molecules.length, 2);
  const largeMol = vvSetup.molecules.slice().sort((a, b) => b.atomIds.length - a.atomIds.length)[0];
  const smallMol = vvSetup.molecules.slice().sort((a, b) => a.atomIds.length - b.atomIds.length)[0];
  const srcAtom = vvSetup.atoms.find(a => a.id === smallMol.atomIds[0]);
  const dstAtom = vvSetup.atoms.find(a => a.id === largeMol.atomIds[0]);

  await page.mouse.move(srcAtom.screenX, srcAtom.screenY);
  await page.mouse.down();
  await page.mouse.move(dstAtom.screenX, dstAtom.screenY, { steps: 6 });
  const vvHoverSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(vvHoverSnap.hover.kind, 'bond');
  assert.equal(vvHoverSnap.hover.mode, 'bridge');
  assert.equal(vvHoverSnap.hover.targetAtomId, dstAtom.id);
  assert.equal(vvHoverSnap.hover.segmentCount, 1);
  // Move off target -> cleanly reverts to chain extend; move back -> re-arms bridge
  await page.mouse.move(srcAtom.screenX + 120, srcAtom.screenY + 70, { steps: 3 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).hover.mode, 'extend');
  await page.mouse.move(dstAtom.screenX, dstAtom.screenY, { steps: 3 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).hover.mode, 'bridge');
  await page.mouse.up();

  const vvAfter = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(vvAfter.atoms.length, 6);
  assert.equal(vvAfter.bonds.length, 5);
  assert.equal(vvAfter.molecules.length, 1);
  assert.equal(vvAfter.molecules[0].id, largeMol.id);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).molecules.length, 2);
  await page.keyboard.press(`${mod}+Shift+Z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).molecules.length, 1);

  // 17b. V->E bridging (cyclopropane closure)
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
    window.snapdraw.execute('tool.select', { tool: 'single' });
    window.snapdraw.execute('draw.chain', { length: 1, x: 200, y: 180, angleDeg: 0 });
    window.snapdraw.execute('draw.chain', { length: 1, x: 213.5, y: 230, angleDeg: 0 });
  });
  const veSetup = await page.evaluate(() => window.snapdraw.snapshot());
  const veSrc = veSetup.atoms[0];
  const veBond = veSetup.bonds[1];
  const veA = veSetup.atoms.find(a => a.id === veBond.a);
  const veB = veSetup.atoms.find(a => a.id === veBond.b);
  const veMid = { x: 0.5 * (veA.screenX + veB.screenX), y: 0.5 * (veA.screenY + veB.screenY) };
  await page.mouse.move(veSrc.screenX, veSrc.screenY);
  await page.mouse.down();
  await page.mouse.move(veMid.x, veMid.y, { steps: 6 });
  const veHover = await page.evaluate(() => window.snapdraw.snapshot().hover);
  assert.equal(veHover.kind, 'ring');
  assert.equal(veHover.mode, 'bridge');
  assert.equal(veHover.targetBondId, veBond.id);
  assert.equal(veHover.segmentCount, 2);
  await page.mouse.up();
  const veAfter = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(veAfter.atoms.length, 4);
  assert.equal(veAfter.bonds.length, 4);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).bonds.length, 2);

  // 17c. E->E bridging (cyclobutane closure)
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
    window.snapdraw.execute('tool.select', { tool: 'single' });
    window.snapdraw.execute('draw.chain', { length: 1, x: 200, y: 180, angleDeg: 90 });
    window.snapdraw.execute('draw.chain', { length: 1, x: 234, y: 180, angleDeg: 90 });
  });
  const eeStart = await toScreen(200, 193.5);
  const eeEnd = await toScreen(234, 193.5);
  await page.mouse.move(eeStart.x, eeStart.y);
  await page.mouse.down();
  await page.mouse.move(eeEnd.x, eeEnd.y, { steps: 6 });
  const eeHover = await page.evaluate(() => window.snapdraw.snapshot().hover);
  assert.equal(eeHover.kind, 'ring');
  assert.equal(eeHover.mode, 'bridge');
  assert.equal(eeHover.segmentCount, 2);
  await page.mouse.up();
  const eeAfter = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(eeAfter.atoms.length, 4);
  assert.equal(eeAfter.bonds.length, 4);
  assert.equal(eeAfter.molecules.length, 1);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).molecules.length, 2);

  // 17d. Dynamic edge-drag aromatic phenyl band + live ghost double-bond pixels
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
    window.snapdraw.execute('tool.select', { tool: 'single' });
    window.snapdraw.execute('draw.chain', { length: 1, x: 240, y: 240, angleDeg: 0 });
  });
  const phStart = await toScreen(253.5, 240);
  const phDrag = await toScreen(253.5, 240 - 68);
  await page.mouse.move(phStart.x, phStart.y);
  await page.mouse.down();
  await page.mouse.move(phDrag.x, phDrag.y, { steps: 6 });
  const phHover = await page.evaluate(() => window.snapdraw.snapshot().hover);
  assert.equal(phHover.kind, 'ring');
  assert.equal(phHover.mode, 'fused');
  assert.equal(phHover.segmentCount, 5);
  assert.equal(phHover.ringAromatic, true, `expected aromatic phenyl ghost in dynamic drag: ${JSON.stringify(phHover)}`);
  const phTop = await toScreen(253.5, 240 - 47);
  const phGhostInk = await countNonBgPixelsBox(phTop.x - 24, phTop.y - 12, phTop.x + 24, phTop.y + 42);
  assert.ok(phGhostInk > 40, `expected visible phenyl ghost ink pixels, got ${phGhostInk}`);
  await page.mouse.up();
  const phAfter = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(phAfter.atoms.length, 6);
  assert.equal(phAfter.bonds.length, 6);
  assert.equal(phAfter.bonds.filter(b => b.order === 2).length, 3, 'edge-drag phenyl must commit benzene with 3 double bonds');
  assert.equal(phAfter.invalidValenceAtomIds.length, 0);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 2);

  // 17e. Arrow & Text tool hover ghosts (translucent pixels + snapshot().hover + active-edit suppression)
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.reset', {});
  });
  await page.keyboard.press('r');
  const arrHoverPt = await toScreen(360, 260);
  await page.mouse.move(arrHoverPt.x, arrHoverPt.y);
  const arrHoverSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(arrHoverSnap.activeTool, 'arrow');
  assert.equal(arrHoverSnap.hover.kind, 'arrow');
  assert.equal(arrHoverSnap.hover.mode, 'placeArrow');
  assert.equal(arrHoverSnap.hover.segmentCount, 1);
  const arrGhostInk = await countNonBgPixelsBox(arrHoverPt.x - 36, arrHoverPt.y - 10, arrHoverPt.x + 36, arrHoverPt.y + 10);
  assert.ok(arrGhostInk > 25, `expected translucent arrow ghost pixels, got ${arrGhostInk}`);
  await page.mouse.click(arrHoverPt.x, arrHoverPt.y);
  const arrPlaced = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(arrPlaced.arrowCount, 1);
  assert.ok(Math.abs(0.5 * (arrPlaced.arrows[0].x1 + arrPlaced.arrows[0].x2) - 360) < 1);
  assert.equal(arrPlaced.hover.mode, 'none');

  await page.getByTestId('drawer-text-btn').click();
  const txtHoverPt = await toScreen(360, 210);
  await page.mouse.move(txtHoverPt.x, txtHoverPt.y);
  const txtHoverSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(txtHoverSnap.activeTool, 'text');
  assert.equal(txtHoverSnap.hover.kind, 'text');
  assert.equal(txtHoverSnap.hover.mode, 'placeText');
  const txtGhostInk = await countNonBgPixelsBox(txtHoverPt.x - 2, txtHoverPt.y - 2, txtHoverPt.x + 30, txtHoverPt.y + 24);
  assert.ok(txtGhostInk > 15, `expected translucent Aa text ghost pixels, got ${txtGhostInk}`);
  await page.mouse.click(txtHoverPt.x, txtHoverPt.y);
  const txtInput = page.getByTestId('text-annotation-input');
  await txtInput.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).hover.mode, 'none', 'text hover ghost must clear during active text edit');
  await txtInput.fill('THF, 60 C');
  await txtInput.press('Enter');
  const txtPlaced = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(txtPlaced.textCount, 1);
  assert.equal(txtPlaced.texts[0].content, 'THF, 60 C');
  const txtAwayPt = await toScreen(480, 300);
  await page.mouse.move(txtAwayPt.x, txtAwayPt.y);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).hover.mode, 'placeText');

  // === 19. Vertex join dots, Ring template ghost, First-shell vertex rotation, 1,3-fusion snap, Center View (PR #20) ===
  // 19a. Tiny vertex join dots eliminate V-notch at internal carbon junctions (and omit terminal carbons) across Mocha & Light
  await selectTheme('mocha');
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.chain', { length: 2, x: 240, y: 240, angleDeg: 0 });
    const recRes = window.snapdraw.execute('view.recenter', {});
    if (!recRes.ok) throw new Error('view.recenter failed: ' + recRes.error);
    for (let i = 0; i < 6; i++) window.snapdraw.execute('view.zoomIn', {});
  });
  const sampleElbowDots = () => page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const c = document.querySelector('canvas[data-rust-viewport="true"]');
    const rect = c.getBoundingClientRect();
    const dpr = c.width / rect.width;
    const ctx = c.getContext('2d');
    const mid = s.atoms[1];
    const left = s.atoms[0];
    const right = s.atoms[2];
    const bx = -(left.screenX - mid.screenX + (right.screenX - mid.screenX));
    const by = -(left.screenY - mid.screenY + (right.screenY - mid.screenY));
    const blen = Math.hypot(bx, by) || 1;
    const sx = mid.screenX + (bx / blen) * 0.6 * s.viewport.scale;
    const sy = mid.screenY + (by / blen) * 0.6 * s.viewport.scale;
    const dMid = ctx.getImageData(Math.round((sx - rect.left) * dpr), Math.round((sy - rect.top) * dpr), 1, 1).data;
    const midLuma = 0.2126 * dMid[0] + 0.7152 * dMid[1] + 0.0722 * dMid[2];
    const tx = left.screenX - mid.screenX;
    const ty = left.screenY - mid.screenY;
    const tlen = Math.hypot(tx, ty) || 1;
    const ex = left.screenX + (tx / tlen) * 0.6 * s.viewport.scale;
    const ey = left.screenY + (ty / tlen) * 0.6 * s.viewport.scale;
    const dTerm = ctx.getImageData(Math.round((ex - rect.left) * dpr), Math.round((ey - rect.top) * dpr), 1, 1).data;
    const termLuma = 0.2126 * dTerm[0] + 0.7152 * dTerm[1] + 0.0722 * dTerm[2];
    return { midLuma, midAlpha: dMid[3], termLuma, termAlpha: dTerm[3] };
  });
  const mochaElbow = await sampleElbowDots();
  assert.equal(mochaElbow.midAlpha, 255);
  assert.equal(mochaElbow.termAlpha, 255);
  assert.ok(mochaElbow.midLuma > 180, `Mocha join dot should paint bright #cdd6f4 ink in V-notch, got ${mochaElbow.midLuma}`);
  assert.ok(mochaElbow.termLuma < 50, `Mocha terminal carbon must keep crisp butt end without dot, got ${mochaElbow.termLuma}`);

  await selectTheme('light');
  const lightElbow = await sampleElbowDots();
  assert.equal(lightElbow.midAlpha, 255);
  assert.equal(lightElbow.termAlpha, 255);
  assert.ok(lightElbow.midLuma < 80, `Light join dot should paint dark ink in V-notch, got ${lightElbow.midLuma}`);
  assert.ok(lightElbow.termLuma > 240, `Light terminal carbon must keep crisp butt end without dot, got ${lightElbow.termLuma}`);

  // 18b. Ring template modal arms live template:<name> hover preview -> click/drag commit + Escape reset
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
  });
  const tplBtn = page.locator('[data-action="ring-templates"]');
  await tplBtn.click();
  const tplDialog = page.getByTestId('ring-template-dialog');
  await tplDialog.waitFor({ state: 'visible', timeout: 5000 });
  await page.locator('[data-template-name="Pyridine"]').click();
  await tplDialog.waitFor({ state: 'hidden', timeout: 5000 });

  const afterTplPick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterTplPick.activeTool, 'template:Pyridine');
  assert.equal(afterTplPick.atoms.length, 0, 'picking template must arm preview instead of immediately dropping');
  assert.equal(await tplBtn.getAttribute('aria-pressed'), 'true');

  const tplPt = await toScreen(280, 240);
  await page.mouse.move(tplPt.x, tplPt.y);
  const tplHover = await page.evaluate(() => window.snapdraw.snapshot().hover);
  assert.equal(tplHover.kind, 'ring');
  assert.equal(tplHover.mode, 'blank');
  assert.equal(tplHover.segmentCount, 6);
  const tplGhostInk = await countNonBgPixelsBox(tplPt.x - 32, tplPt.y - 32, tplPt.x + 32, tplPt.y + 32);
  assert.ok(tplGhostInk > 40, `expected visible Pyridine template ghost pixels, got ${tplGhostInk}`);

  await page.mouse.click(tplPt.x, tplPt.y);
  const afterTplClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterTplClick.atoms.length, 6);
  assert.equal(afterTplClick.bonds.length, 6);
  assert.equal(afterTplClick.atoms.filter(a => a.element === 'N').length, 1);

  const tplCarbon = afterTplClick.atoms.filter(a => a.element === 'C').sort((a, b) => b.x - a.x)[0];
  await page.mouse.move(tplCarbon.screenX, tplCarbon.screenY);
  await page.mouse.down();
  await page.mouse.move(tplCarbon.screenX + 42, tplCarbon.screenY - 24, { steps: 5 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).hover.mode, 'spiro');
  await page.mouse.up();
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 11);

  await page.keyboard.press('Escape');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).activeTool, 'single');
  assert.equal(await tplBtn.getAttribute('aria-pressed'), 'false');

  // 18c. First-shell free-form rotation on single-bond & ring-6 vertex drag
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.chain', { length: 1, x: 240, y: 240, angleDeg: 0 });
  });
  const baseV = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[1];
  const ang22 = (22 * Math.PI) / 180;
  await page.mouse.move(baseV.screenX, baseV.screenY);
  await page.mouse.down();
  await page.mouse.move(baseV.screenX + 25 * Math.cos(ang22), baseV.screenY + 25 * Math.sin(ang22), { steps: 4 });
  await page.mouse.up();
  const afterFreeBond = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterFreeBond.atoms.length, 3);
  const newBondDeg = (Math.atan2(afterFreeBond.atoms[2].y - baseV.y, afterFreeBond.atoms[2].x - baseV.x) * 180) / Math.PI;
  assert.ok(Math.abs(newBondDeg - 22) < 3, `expected free first-shell ~22 deg bond, got ${newBondDeg}`);
  await page.keyboard.press(`${mod}+z`);

  await page.locator('[data-tool="ring-6"]').click();
  await page.mouse.move(baseV.screenX, baseV.screenY);
  await page.mouse.down();
  await page.mouse.move(baseV.screenX + 35 * Math.cos(ang22), baseV.screenY + 35 * Math.sin(ang22), { steps: 4 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).hover.mode, 'spiro');
  await page.mouse.up();
  const afterFreeSpiro = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterFreeSpiro.atoms.length, 7);
  assert.equal(afterFreeSpiro.bonds.length, 7);

  // 18d. 1,3-fusion / bay-region proximity snap & merge (4-atom conjugated bay -> 6-atom benzene)
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, aromatic: true, x: 240, y: 240 });
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('selection.set', { atomIds: [s.atoms[4].id, s.atoms[5].id] });
  });
  await page.keyboard.press('Delete');
  await page.evaluate(() => {
    window.snapdraw.execute('tool.select', { tool: 'phenyl' });
  });
  const baySnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(baySnap.atoms.length, 4);
  const bayMidX = 0.5 * (baySnap.atoms[1].x + baySnap.atoms[2].x) + (240 - 0.5 * (baySnap.atoms[1].x + baySnap.atoms[2].x)) * 0.25;
  const bayMidY = 0.5 * (baySnap.atoms[1].y + baySnap.atoms[2].y) + (240 - 0.5 * (baySnap.atoms[1].y + baySnap.atoms[2].y)) * 0.25;
  const bayPt = await toScreen(bayMidX, bayMidY);
  await page.mouse.move(bayPt.x, bayPt.y);
  const bayHover = await page.evaluate(() => window.snapdraw.snapshot().hover);
  assert.equal(bayHover.mode, 'fused');
  assert.equal(bayHover.segmentCount, 3, 'bay-region closure must skip 2 existing bay bonds and emit 3 closing bonds');
  await page.mouse.click(bayPt.x, bayPt.y);
  const bayAfter = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(bayAfter.atoms.length, 6);
  assert.equal(bayAfter.bonds.length, 6);
  assert.equal(bayAfter.invalidValenceAtomIds.length, 0);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 4);

  // 18e. Center View (recenter-button) centers off-origin structures & shapes inside viewport
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, aromatic: true, x: 2300, y: -1350 });
    window.snapdraw.execute('arrow.insertDefault', { x: 2380, y: -1350 });
    window.snapdraw.execute('draw.text', { content: 'Off-Origin', x: 2390, y: -1390 });
    window.snapdraw.execute('draw.addRect', { x: 2260, y: -1410, width: 230, height: 110 });
  });
  await page.getByTestId('recenter-button').click();
  const recentered = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return {
      scale: s.viewport.scale,
      w: cb.width,
      h: cb.height,
      atomsIn: s.atoms.every(a => {
        const lx = a.screenX - cb.left;
        const ly = a.screenY - cb.top;
        return lx >= 44 && lx <= cb.width - 44 && ly >= 52 && ly <= cb.height - 44;
      }),
      arrowX: s.arrows[0].x2 * s.viewport.scale + s.viewport.panX,
    };
  });
  assert.ok(recentered.scale <= 1.0 && recentered.scale >= 0.1, `scale=${recentered.scale}`);
  assert.ok(recentered.atomsIn, 'recenter-button must bring off-origin atoms into padded viewport');
  assert.ok(recentered.arrowX >= 44 && recentered.arrowX <= recentered.w - 44, 'recenter-button must keep off-origin arrow visible');

  // 19. PR #22: Condensed expansion exports, selection-scoped Copy/Save, isomeric stereo roundtrip, D/T/ions, naming & Bicyclo[3.2.1]octane
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    // Add an arrow only (0 atoms) so the Copy menu button is enabled while SDF export is an atom-empty no-op.
    window.snapdraw.execute('arrow.insertDefault', { x: 240, y: 240 });
  });
  await page.getByTestId('drawer-copy-btn').click();
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-copy-fmt-sdf').click();
  const emptySdfCheckDisplay = await page.evaluate(() => {
    const btn = document.querySelector('[data-testid="drawer-copy-fmt-sdf"]');
    const spans = btn ? Array.from(btn.querySelectorAll('span')) : [];
    const chk = spans.find(s => s.textContent?.trim() === '✓');
    return chk ? window.getComputedStyle(chk).display : 'missing';
  });
  assert.equal(emptySdfCheckDisplay, 'none', 'empty-atom SDF click must not flash checkmark');
  await page.keyboard.press('Escape');
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'hidden', timeout: 5000 });

  // 19a. Ph-CO2Et expands in MOL, SMILES, SDF & SMARTS while CDXML keeps <t><s>CO2Et</s></t>
  await page.evaluate(() => {
    window.snapdraw.execute('io.importSmiles', { smiles: 'Cc1ccccc1', replace: true });
    const s = window.snapdraw.snapshot();
    const degMap = new Map(s.atoms.map(a => [a.id, 0]));
    for (const b of s.bonds) {
      degMap.set(b.a, (degMap.get(b.a) || 0) + 1);
      degMap.set(b.b, (degMap.get(b.b) || 0) + 1);
    }
    const me = s.atoms.find(a => degMap.get(a.id) === 1);
    window.snapdraw.execute('atom.setLabel', { atomId: me.id, label: 'CO2Et' });
  });
  const co2etSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(co2etSnap.molecules.length, 1);
  assert.equal(co2etSnap.molecules[0].name, 'ethyl benzoate');
  assert.equal(co2etSnap.molecules[0].formula, 'C9H10O2');
  assert.ok(Math.abs(co2etSnap.molecules[0].molecularWeight - 150.177) < 0.05);

  const phCo2etSmarts = await page.evaluate(() =>
    window.snapdraw.execute('search.substructure', { query: 'C(=O)O' }),
  );
  assert.equal(phCo2etSmarts.result.matchCount, 1);
  await page.evaluate(() => window.snapdraw.execute('selection.set', { clear: true }));

  async function saveTextFromCopyMenu(fmt) {
    const menu = page.getByTestId('drawer-copy-menu');
    if (!(await menu.isVisible())) {
      await page.getByTestId('drawer-copy-btn').click();
      await menu.waitFor({ state: 'visible', timeout: 5000 });
    }
    const dlPromise = page.waitForEvent('download');
    await page.getByTestId(`drawer-save-fmt-${fmt}`).click();
    return readFile(await (await dlPromise).path(), 'utf8');
  }

  const dlMolText = await saveTextFromCopyMenu('mol');
  assert.ok(/ 11 11\s+0\s+0/.test(dlMolText), `expected 11-atom ethyl benzoate MOL, got:\n${dlMolText}`);

  const dlSmiText = (await saveTextFromCopyMenu('smiles')).trim();
  assert.ok(dlSmiText.includes('O=C(OCC)') || dlSmiText.includes('CCOC(=O)'), `expected ethyl benzoate SMILES, got: ${dlSmiText}`);

  const dlCdxmlText = await saveTextFromCopyMenu('cdxml');
  assert.ok(dlCdxmlText.includes('>CO2Et</s>') && dlCdxmlText.includes('NodeType="Nickname"'));
  assert.ok(!dlCdxmlText.includes('Label="CO2Et"'));
  if (await page.getByTestId('drawer-copy-menu').isVisible()) {
    await page.keyboard.press('Escape');
    await page.getByTestId('drawer-copy-menu').waitFor({ state: 'hidden', timeout: 5000 });
  }

  // 19b. Selection-scoped MOL / SMILES / CDXML / SDF exports only selected 1 of 2 molecules
  await page.evaluate(() => {
    window.snapdraw.execute('io.importSmiles', { smiles: 'c1ccccc1', replace: true });
    window.snapdraw.execute('io.importSmiles', { smiles: 'c1ccc2ccccc2c1', replace: false });
    const s = window.snapdraw.snapshot();
    const benz = s.molecules.find(m => m.atomIds.length === 6);
    window.snapdraw.execute('selection.set', { atomIds: benz.atomIds });
  });

  const selMolTxt = await saveTextFromCopyMenu('mol');
  assert.ok(/  6  6\s+0/.test(selMolTxt), `expected 6-atom selected MOL, got:\n${selMolTxt}`);

  const selSmiTxt = (await saveTextFromCopyMenu('smiles')).trim();
  assert.equal(selSmiTxt, 'c1ccccc1');

  const selCdxmlTxt = await saveTextFromCopyMenu('cdxml');
  assert.equal((selCdxmlTxt.match(/<fragment /g) || []).length, 1);

  const selSdfTxt = await saveTextFromCopyMenu('sdf');
  assert.equal((selSdfTxt.match(/\$\$\$\$/g) || []).length, 1);
  if (await page.getByTestId('drawer-copy-menu').isVisible()) {
    await page.keyboard.press('Escape');
    await page.getByTestId('drawer-copy-menu').waitFor({ state: 'hidden', timeout: 5000 });
  }

  // 19c. L-alanine stereo roundtrip, D/T isotopes, charged ions, naming & Bicyclo[3.2.1]octane
  await page.evaluate(() => {
    window.snapdraw.execute('io.importSmiles', { smiles: 'N[C@@H](C)C(=O)O', replace: true });
    window.snapdraw.execute('view.setStereoLabels', { show: true });
  });
  const alaSnap1 = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(alaSnap1.stereoLabels?.length, 1);
  assert.equal(alaSnap1.stereoLabels[0].label, '(S)');
  const alaExportedSmi = (await saveTextFromCopyMenu('smiles')).trim();
  if (await page.getByTestId('drawer-copy-menu').isVisible()) {
    await page.keyboard.press('Escape');
    await page.getByTestId('drawer-copy-menu').waitFor({ state: 'hidden', timeout: 5000 });
  }
  await page.evaluate(smi => {
    window.snapdraw.execute('io.importSmiles', { smiles: smi, replace: true });
  }, alaExportedSmi);
  const alaSnap2 = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(alaSnap2.stereoLabels?.length, 1);
  assert.equal(alaSnap2.stereoLabels[0].label, '(S)');

  const namingChecks = await page.evaluate(() => {
    const out = {};
    for (const [k, smi] of [
      ['ether', 'CCOCC'],
      ['amine', 'CNC'],
      ['ester', 'CC(=O)OCC'],
      ['py4', 'Nc1ccncc1'],
      ['bh4', '[BH4-]'],
      ['h3o', '[OH3+]'],
    ]) {
      window.snapdraw.execute('io.importSmiles', { smiles: smi, replace: true });
      const m = window.snapdraw.snapshot().molecules[0];
      out[k] = { name: m.name, formula: m.formula };
    }
    return out;
  });
  assert.equal(namingChecks.ether.name, 'diethyl ether');
  assert.equal(namingChecks.amine.name, 'dimethylamine');
  assert.equal(namingChecks.ester.name, 'ethyl acetate');
  assert.equal(namingChecks.py4.name, '4-aminopyridine');
  assert.equal(namingChecks.bh4.name, 'borohydride');
  assert.equal(namingChecks.bh4.formula, 'BH4');
  assert.equal(namingChecks.h3o.name, 'hydronium');
  assert.equal(namingChecks.h3o.formula, 'H3O');

  // Bicyclo[3.2.1]octane template SVG distinct from Bicyclo[2.2.2]octane
  await page.locator('[data-action="ring-templates"]').click();
  await page.getByTestId('ring-template-dialog').waitFor({ state: 'visible', timeout: 5000 });
  const tplSvgs = await page.evaluate(() => {
    const b222 = document.querySelector('[data-template-name="Bicyclo[2.2.2]octane"] svg')?.innerHTML;
    const b321 = document.querySelector('[data-template-name="Bicyclo[3.2.1]octane"] svg')?.innerHTML;
    return { b222, b321 };
  });
  assert.ok(tplSvgs.b222 && tplSvgs.b321 && tplSvgs.b222 !== tplSvgs.b321, 'Bicyclo[3.2.1]octane must be distinct from Bicyclo[2.2.2]octane');
  await page.keyboard.press('Escape');

  // === 20. Interactions, Shortcuts, Cursors, Wheel Pan/Zoom & Outward Ring Fusion Parity (PR #23) ===
  // 20a. Plain wheel scroll pans (-dx, -dy) without zooming; Ctrl+Wheel zooms around cursor clamped [0.25, 4.0]
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.chain', { length: 1, x: 240, y: 240, angleDeg: 0 });
  });
  const wStage = await page.locator('[data-testid="rust-canvas-stage"] canvas').first().boundingBox();
  const wheelCx = wStage.x + 260;
  const wheelCy = wStage.y + 220;
  await page.mouse.move(wheelCx, wheelCy);
  await page.mouse.wheel(32, -48);
  const afterPlainWheel = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(Math.abs(afterPlainWheel.viewport.panX - (-32)) < 1e-3, `plain wheel panX=${afterPlainWheel.viewport.panX}`);
  assert.ok(Math.abs(afterPlainWheel.viewport.panY - 48) < 1e-3, `plain wheel panY=${afterPlainWheel.viewport.panY}`);
  assert.ok(Math.abs(afterPlainWheel.viewport.scale - 1.0) < 1e-6);

  await page.keyboard.down('Control');
  await page.mouse.wheel(0, -120);
  await page.keyboard.up('Control');
  const afterCtrlWheel = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(afterCtrlWheel.viewport.scale > 1.05, `Ctrl+wheel must zoom in, got ${afterCtrlWheel.viewport.scale}`);
  await page.keyboard.down('Control');
  for (let i = 0; i < 40; i++) await page.mouse.wheel(0, -120);
  await page.keyboard.up('Control');
  const maxZoomSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(Math.abs(maxZoomSnap.viewport.scale - 4.0) < 1e-6, `Ctrl+wheel upper clamp=${maxZoomSnap.viewport.scale}`);
  await page.keyboard.down('Control');
  for (let i = 0; i < 60; i++) await page.mouse.wheel(0, 120);
  await page.keyboard.up('Control');
  const minZoomSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(Math.abs(minZoomSnap.viewport.scale - 0.25) < 1e-6, `Ctrl+wheel lower clamp=${minZoomSnap.viewport.scale}`);

  // 20b. Alt/Ctrl+Drag duplicate-and-move in 1 atomic Undo step + static Ctrl/Cmd+click toggle
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.chain', { length: 1, x: 240, y: 240, angleDeg: 0 });
  });
  await page.keyboard.press(`${mod}+a`);
  const dupBase = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(dupBase.atoms.length, 2);
  const dA0 = dupBase.atoms[0];
  await page.keyboard.down('Alt');
  await page.mouse.move(dA0.screenX, dA0.screenY);
  await page.mouse.down();
  await page.mouse.move(dA0.screenX + 48, dA0.screenY + 32, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.up('Alt');
  const afterAltDrag = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterAltDrag.atoms.length, 4, 'Alt+drag must duplicate selection in-place and move clones');
  assert.ok(Math.abs(afterAltDrag.atoms[0].x - dA0.x) < 1e-3);
  assert.ok(Math.abs(afterAltDrag.atoms[2].x - (dA0.x + 48)) < 1e-3);
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 2, '1-step Undo must remove Alt+drag clones');

  // Static Ctrl/Cmd+click (< 6px) toggles selected atom off; Ctrl/Cmd+drag (>= 6px) duplicates
  await page.keyboard.press(`${mod}+a`);
  await page.keyboard.down(mod);
  await page.mouse.click(dA0.screenX, dA0.screenY);
  await page.keyboard.up(mod);
  const afterCtrlClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterCtrlClick.selectedAtomIds.length, 1, 'static Ctrl/Cmd+click must toggle atom off selection');
  const dA1 = afterCtrlClick.atoms[1];
  await page.keyboard.down(mod);
  await page.mouse.move(dA1.screenX, dA1.screenY);
  await page.mouse.down();
  await page.mouse.move(dA1.screenX, dA1.screenY + 40, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.up(mod);
  const afterCtrlDrag = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterCtrlDrag.atoms.length, 3, 'Ctrl/Cmd+drag >= 6px must duplicate selected atom');

  // 20c. Eraser drag Marquee & Lasso bulk delete in 1 atomic Undo step
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, x: 180, y: 200 });
    window.snapdraw.execute('draw.text', { content: 'EtOH', x: 170, y: 245 });
    window.snapdraw.execute('draw.chain', { length: 1, x: 380, y: 200, angleDeg: 0 });
  });
  await page.locator('[data-tool="eraser"]').click();
  const erTopLeft = await toScreen(120, 140);
  const erBotRight = await toScreen(250, 290);
  await page.mouse.move(erTopLeft.x, erTopLeft.y);
  await page.mouse.down();
  await page.mouse.move(erBotRight.x, erBotRight.y, { steps: 5 });
  const eraserRedPx = await countTintedPixels(Math.round(0.5 * (erTopLeft.x + erBotRight.x)), Math.round(erTopLeft.y), 'red');
  assert.ok(eraserRedPx.count >= 5, `expected red eraser marquee border pixels, got ${JSON.stringify(eraserRedPx)}`);
  await page.mouse.up();
  const afterErMarquee = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterErMarquee.atoms.length, 2, 'eraser marquee must delete enclosed 6-ring and keep right chain');
  assert.equal(afterErMarquee.textCount, 0, 'eraser marquee must delete enclosed text');
  await page.keyboard.press(`${mod}+z`);
  const afterErUndo = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterErUndo.atoms.length, 8);
  assert.equal(afterErUndo.textCount, 1);

  // 20d. Bond tools (double orient cycle, 180-deg triple extend, wedge flip) & keyboard 1/2/Space/Enter/+/-/=/Shift+R
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.chain', { length: 1, x: 240, y: 240, angleDeg: 0 });
  });
  const bSnap = await page.evaluate(() => window.snapdraw.snapshot());
  const bmX = 0.5 * (bSnap.atoms[0].screenX + bSnap.atoms[1].screenX);
  const bmY = 0.5 * (bSnap.atoms[0].screenY + bSnap.atoms[1].screenY);
  await page.locator('[data-tool="double"]').click();
  await page.mouse.click(bmX, bmY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).bonds[0].order, 2);
  await page.mouse.click(bmX, bmY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).bonds[0].order, 2, 'double tool stays Double');

  await page.locator('[data-tool="triple"]').click();
  await page.mouse.click(bmX, bmY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).bonds[0].order, 3);
  await page.mouse.click(bSnap.atoms[1].screenX, bSnap.atoms[1].screenY);
  const afterTriExt = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterTriExt.atoms.length, 3);
  assert.equal(afterTriExt.bonds[1].order, 3);
  assert.ok(Math.abs(afterTriExt.atoms[2].y - bSnap.atoms[1].y) < 1e-3, 'triple click on 1-neighbor atom extends 180 deg linearly');

  await page.locator('[data-tool="wedge"]').click();
  await page.mouse.click(bmX, bmY);
  const w1 = (await page.evaluate(() => window.snapdraw.snapshot())).bonds[0];
  assert.equal(w1.stereo, 1);
  await page.mouse.click(bmX, bmY);
  const w2 = (await page.evaluate(() => window.snapdraw.snapshot())).bonds[0];
  assert.equal(w2.stereo, 1);
  assert.equal(w2.a, w1.b, 'second wedge click must flip bond direction');

  // Keyboard 1/2 on hovered bond/atom without switching active tool
  await page.locator('[data-tool="ring-6"]').click();
  await page.mouse.move(bmX, bmY);
  await page.keyboard.press('1');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).bonds[0].order, 1);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).activeTool, 'ring-6');
  await page.keyboard.press('2');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).bonds[0].order, 2);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).activeTool, 'ring-6');

  // Keyboard +, = (+1) and - (-1) over hovered atom + 5 ring hotkey + Space/Enter context menu vs off-atom Space pan cursor
  await page.mouse.move(bSnap.atoms[0].screenX, bSnap.atoms[0].screenY);
  await page.keyboard.press('Shift+Equal');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[0].charge, 1);
  await page.keyboard.press('Equal');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[0].charge, 2);
  await page.keyboard.press('Minus');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[0].charge, 1);
  await page.keyboard.press('Minus');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[0].charge, 0);

  await page.keyboard.press('5');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 7, 'pressing 5 over hovered atom immediately places 5-ring');
  await page.keyboard.press(`${mod}+z`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 3);
  await page.mouse.move(bSnap.atoms[0].screenX, bSnap.atoms[0].screenY);

  await page.keyboard.press('Space');
  await page.getByTestId('context-label-input').waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');
  await page.getByTestId('context-label-input').waitFor({ state: 'hidden', timeout: 5000 });
  await page.mouse.move(bSnap.atoms[0].screenX, bSnap.atoms[0].screenY);
  await page.keyboard.press('Enter');
  await page.getByTestId('context-label-input').waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');
  await page.getByTestId('context-label-input').waitFor({ state: 'hidden', timeout: 5000 });

  const offPt = await toScreen(480, 360);
  await page.mouse.move(offPt.x, offPt.y);
  await page.keyboard.down('Space');
  assert.equal(await page.evaluate(() => document.querySelector('canvas[data-rust-viewport="true"]').style.cursor), 'grab');
  await page.keyboard.up('Space');
  // Off-atom Space tap opens canvas context menu (PR #24); Escape dismisses it cleanly
  await page.getByTestId('context-menu-panel').waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');
  await page.getByTestId('context-menu-panel').waitFor({ state: 'hidden', timeout: 5000 });

  // Verify recenter-button tooltip
  assert.equal(await page.getByTestId('recenter-button').getAttribute('title'), 'Center View');

  // Shift+R rotates -15°
  await page.keyboard.press(`${mod}+a`);
  const beforeRotE2E = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[0];
  await page.keyboard.press('Shift+KeyR');
  const afterRotCCW = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[0];
  assert.ok(Math.hypot(afterRotCCW.x - beforeRotE2E.x, afterRotCCW.y - beforeRotE2E.y) > 0.5);

  // 20e. Double-click component select + Sidebar Ctrl/Shift multi-select + dynamic cursors + empty click clears selection
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, x: 180, y: 200 });
    window.snapdraw.execute('draw.chain', { length: 2, x: 380, y: 200, angleDeg: 0 });
    window.snapdraw.execute('draw.text', { content: 'MeCN', x: 250, y: 280 });
  });
  await page.locator('[data-action="selection"]').click(); // ensure selection mode
  const selSetup = await page.evaluate(() => window.snapdraw.snapshot());
  await page.mouse.dblclick(selSetup.atoms[0].screenX, selSetup.atoms[0].screenY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 6, 'dblclick atom selects whole 6-ring');
  const cMid = {
    x: 0.5 * (selSetup.atoms[6].screenX + selSetup.atoms[7].screenX),
    y: 0.5 * (selSetup.atoms[6].screenY + selSetup.atoms[7].screenY),
  };
  await page.mouse.dblclick(cMid.x, cMid.y);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 3, 'dblclick bond selects whole chain');

  // Empty click clears selection, shows default cursor in select mode, highlights sidebar row on hover, and clears on mouseleave
  await page.mouse.move(offPt.x, offPt.y);
  assert.equal(await page.evaluate(() => document.querySelector('canvas[data-rust-viewport="true"]').style.cursor), 'default');
  await page.mouse.click(offPt.x, offPt.y);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 0);

  await page.mouse.move(selSetup.atoms[0].screenX, selSetup.atoms[0].screenY);
  const row0DotShadow = await page.locator('[data-testid^="canvas-item-row-"]').first().locator('.rounded-full').first().evaluate(el => el.style.boxShadow);
  assert.ok(row0DotShadow && row0DotShadow !== 'none', `expected sidebar row hover dot glow on canvas hover, got ${row0DotShadow}`);
  await page.mouse.move(5, 5);
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).mode, 'none', 'mouseleave must clear hover state');

  // Sidebar multi-select: click row 0, Ctrl+Click row 2 -> both selected; Shift+Click row 2 from row 0 -> 0, 1, 2 selected
  const rows = page.locator('[data-testid^="canvas-item-row-"]');
  await rows.nth(0).click();
  await rows.nth(2).click({ modifiers: [mod] });
  const afterSidebarCtrl = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterSidebarCtrl.selectedAtomIds.length, 6);
  assert.equal(afterSidebarCtrl.selectedTextIds.length, 1);
  await rows.nth(0).click();
  await rows.nth(2).click({ modifiers: ['Shift'] });
  const afterSidebarShift = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterSidebarShift.selectedAtomIds.length, 9);
  assert.equal(afterSidebarShift.selectedTextIds.length, 1);

  // Empty-canvas click in eraser mode deletes active selection
  await page.locator('[data-tool="eraser"]').click();
  await page.mouse.click(offPt.x, offPt.y);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 0, 'empty click in eraser mode must delete active selection');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).textCount, 0);

  // 20f. Outward-only ring fusion on benzene vs unbiased 2-sided shared central bond of naphthalene
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, aromatic: true, x: 240, y: 240 });
  });
  await page.locator('[data-tool="phenyl"]').click();
  const bzSnap = await page.evaluate(() => window.snapdraw.snapshot());
  const bzB0 = bzSnap.bonds[0];
  const bzA1 = bzSnap.atoms.find(a => a.id === bzB0.a);
  const bzA2 = bzSnap.atoms.find(a => a.id === bzB0.b);
  const bzCen = {
    x: bzSnap.atoms.reduce((s, a) => s + a.x, 0) / 6,
    y: bzSnap.atoms.reduce((s, a) => s + a.y, 0) / 6,
  };
  const inwardWorld = {
    x: 0.5 * (bzA1.x + bzA2.x) + (bzCen.x - 0.5 * (bzA1.x + bzA2.x)) * 0.25,
    y: 0.5 * (bzA1.y + bzA2.y) + (bzCen.y - 0.5 * (bzA1.y + bzA2.y)) * 0.25,
  };
  const inwardScr = await toScreen(inwardWorld.x, inwardWorld.y);
  await page.mouse.move(inwardScr.x, inwardScr.y);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).hover.mode, 'fused');
  await page.mouse.click(inwardScr.x, inwardScr.y);
  const napSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(napSnap.atoms.length, 10, 'inward click on benzene edge must fuse outward into naphthalene');
  for (let i = 0; i < napSnap.atoms.length; i++) {
    for (let j = i + 1; j < napSnap.atoms.length; j++) {
      const d = Math.hypot(napSnap.atoms[i].x - napSnap.atoms[j].x, napSnap.atoms[i].y - napSnap.atoms[j].y);
      assert.ok(d > 10, `outward naphthalene atoms must not overlap: d=${d}`);
    }
  }
  // Shared central bond of naphthalene flips freely when hovering/clicking left vs right
  await page.locator('[data-tool="ring-5"]').click();
  const napMid = { x: 0.5 * (bzA1.x + bzA2.x), y: 0.5 * (bzA1.y + bzA2.y) };
  const napDx = bzA2.x - bzA1.x;
  const napDy = bzA2.y - bzA1.y;
  const napLen = Math.hypot(napDx, napDy);
  const napNx = -napDy / napLen;
  const napNy = napDx / napLen;
  const leftScr = await toScreen(napMid.x + napNx * 5.5, napMid.y + napNy * 5.5);
  const rightScr = await toScreen(napMid.x - napNx * 5.5, napMid.y - napNy * 5.5);
  await page.mouse.move(leftScr.x, leftScr.y);
  const hovLeft = await page.evaluate(() => window.snapdraw.snapshot().hover);
  assert.equal(hovLeft.mode, 'fused');
  await page.mouse.click(leftScr.x, leftScr.y);
  const napLeftCen = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const added = s.atoms.slice(10);
    return { x: added.reduce((a, b) => a + b.x, 0) / added.length, y: added.reduce((a, b) => a + b.y, 0) / added.length };
  });
  await page.keyboard.press(`${mod}+z`);
  await page.mouse.move(rightScr.x, rightScr.y);
  const hovRight = await page.evaluate(() => window.snapdraw.snapshot().hover);
  assert.equal(hovRight.mode, 'fused');
  await page.mouse.click(rightScr.x, rightScr.y);
  const napRightCen = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const added = s.atoms.slice(10);
    return { x: added.reduce((a, b) => a + b.x, 0) / added.length, y: added.reduce((a, b) => a + b.y, 0) / added.length };
  });
  assert.ok(
    Math.hypot(napLeftCen.x - napRightCen.x, napLeftCen.y - napRightCen.y) > 35,
    `shared central naphthalene bond must flip cleanly between sides: left=${JSON.stringify(napLeftCen)} right=${JSON.stringify(napRightCen)}`,
  );

  // === 20. Settings UI & Live Reactivity, Context Menu Clamping & Spacebar, Copy Hover, Help/Tour, Center View (C) ===
  // 20a. C key centers off-origin view when not hovering an atom, and assigns Carbon when hovering an atom
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('tool.select', { tool: 'single' });
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, x: 1800, y: 1200 });
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('atom.setLabel', { atomId: s.atoms[0].id, label: 'N' });
  });
  await page.mouse.move(stageBox.x + 25, stageBox.y + 80);
  await page.keyboard.press('c');
  const cRecentered = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return s.atoms.every(a => {
      const lx = a.screenX - cb.left;
      const ly = a.screenY - cb.top;
      return lx >= 44 && lx <= cb.width - 44 && ly >= 52 && ly <= cb.height - 44;
    });
  });
  assert.ok(cRecentered, 'pressing C on empty canvas must recenter off-origin molecule');

  // Hovering atom N + pressing C restores Carbon
  const hoveredAtomN = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[0];
  await page.mouse.move(hoveredAtomN.screenX, hoveredAtomN.screenY);
  await page.keyboard.press('c');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[0].element, 'C');

  // Canvas right-click -> Center View action works cleanly
  await page.evaluate(() => {
    window.snapdraw.execute('view.pan', { dx: -700, dy: 400 });
  });
  await page.mouse.click(stageBox.x + 40, stageBox.y + 80, { button: 'right' });
  const ctxPanel = page.getByTestId('context-menu-panel');
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  await ctxPanel.getByRole('button', { name: /Center View/i }).click();
  await ctxPanel.waitFor({ state: 'hidden', timeout: 5000 });
  const afterCtxRecenter = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return s.atoms.every(a => {
      const lx = a.screenX - cb.left;
      const ly = a.screenY - cb.top;
      return lx >= 44 && lx <= cb.width - 44 && ly >= 52 && ly <= cb.height - 44;
    });
  });
  assert.ok(afterCtxRecenter, 'canvas context menu Center View must center off-screen structure');

  // 20b. Context menu clamps inside right/bottom viewport edge and does not leak key shortcuts to canvas
  const vpSize = page.viewportSize();
  await page.getByTestId('sidebar-toggle').click();
  const fullStageBox = await page.locator('[data-testid="rust-canvas-stage"] canvas').first().boundingBox();
  await page.mouse.click(fullStageBox.x + fullStageBox.width - 8, fullStageBox.y + fullStageBox.height - 8, { button: 'right' });
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  const clampedCtxBox = await ctxPanel.boundingBox();
  assert.ok(
    clampedCtxBox && clampedCtxBox.x + clampedCtxBox.width <= vpSize.width - 6 && clampedCtxBox.y + clampedCtxBox.height <= vpSize.height - 6,
    `context menu near bottom-right corner must stay inside viewport, got ${JSON.stringify(clampedCtxBox)} vs ${JSON.stringify(vpSize)}`,
  );
  await page.keyboard.press('Escape');
  await ctxPanel.waitFor({ state: 'hidden', timeout: 5000 });
  await page.getByTestId('sidebar-toggle').click();

  // Spacebar tap on hovered atom opens Atom Context Menu & pressing Escape/Space closes without pan
  const atomForSpace = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[0];
  await page.mouse.move(atomForSpace.screenX, atomForSpace.screenY);
  await page.keyboard.press(' ');
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  const labelInput = page.getByTestId('context-label-input');
  await labelInput.waitFor({ state: 'visible', timeout: 5000 });
  await labelInput.fill('O');
  await labelInput.press('Enter');
  await ctxPanel.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[0].element, 'O');

  // Bond context menu shortcut 'w' updates bond to wedge WITHOUT changing active tool to 'wedge'
  const bTarget = (await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const a1 = s.atoms.find(a => a.id === s.bonds[1].a);
    const a2 = s.atoms.find(a => a.id === s.bonds[1].b);
    return { mx: 0.5 * (a1.screenX + a2.screenX), my: 0.5 * (a1.screenY + a2.screenY) };
  }));
  await page.mouse.click(bTarget.mx, bTarget.my, { button: 'right' });
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('w');
  await ctxPanel.waitFor({ state: 'hidden', timeout: 5000 });
  const afterBondKey = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterBondKey.bonds[1].stereo, 1);
  assert.equal(afterBondKey.activeTool, 'single', 'bond context menu shortcut must not leak w to activeTool');

  // 20c. Settings panel: Switch track CSS, all 3 tabs, live canvas + SVG reactivity, clamping & localStorage persistence
  const measureCanvasRedAndTotalInk = () => page.evaluate(() => {
    const c = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = c.getContext('2d');
    const data = ctx.getImageData(0, 0, c.width, c.height).data;
    let totalInk = 0;
    let redInk = 0;
    for (let i = 0; i < data.length; i += 4) {
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      if (r < 245 || g < 245 || b < 245) totalInk++;
      if (r > 180 && g < 110 && b < 110) redInk++;
    }
    return { totalInk, redInk };
  });
  const canvasBeforeSettings = await measureCanvasRedAndTotalInk();
  assert.ok(canvasBeforeSettings.redInk > 5, `expected CPK red ink for O before disabling CPK, got ${canvasBeforeSettings.redInk}`);

  await page.getByTestId('drawer-settings-btn').click();
  const settingsPanel = page.getByTestId('drawer-settings-panel');
  await settingsPanel.waitFor({ state: 'visible', timeout: 5000 });
  const switchVisual = await page.evaluate(() => {
    const chk = document.querySelector('[data-testid="settings-use-cpk"]');
    const track = chk.nextElementSibling;
    const trackBgChecked = getComputedStyle(track).backgroundColor;
    const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent-primary').trim();
    return { checked: chk.checked, trackBgChecked, accent };
  });
  assert.equal(switchVisual.checked, true);
  assert.notEqual(switchVisual.trackBgChecked, 'rgba(0, 0, 0, 0)', 'checked switch track must have visible accent background');

  // Toggle CPK off -> switch track changes & canvas/SVG use monochrome ink; Atom Font Size & Label Weight update live
  await page.locator('label[for="cpk-colors"]').click();
  const afterCpkOff = await measureCanvasRedAndTotalInk();
  assert.equal(afterCpkOff.redInk, 0, `disabling CPK must remove red O ink on canvas immediately, got ${afterCpkOff.redInk}`);

  await page.getByTestId('settings-atom-font-size').evaluate(el => {
    el.value = '24';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await page.getByTestId('settings-label-weight').evaluate(el => {
    el.value = '3';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await page.getByTestId('settings-tab-bonds').click();
  await page.getByTestId('settings-bond-thickness').evaluate(el => {
    el.value = '3';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await page.getByTestId('settings-bond-wedge').evaluate(el => {
    el.value = '10';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  const canvasAfterHeavyStyle = await measureCanvasRedAndTotalInk();
  assert.ok(
    canvasAfterHeavyStyle.totalInk > canvasBeforeSettings.totalInk * 1.2,
    `canvas ink must grow noticeably on 24px bold font / 3px bond / 10px wedge: before=${canvasBeforeSettings.totalInk}, after=${canvasAfterHeavyStyle.totalInk}`,
  );
  // Switch back to Atoms tab -> Regular (400) & 22px for SVG + reload assertions
  await page.getByTestId('settings-tab-atoms').click();
  await page.getByTestId('settings-atom-font-size').evaluate(el => {
    el.value = '22';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await page.getByTestId('settings-label-weight').evaluate(el => {
    el.value = '0';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  const canvasAfterRegularWeight = await measureCanvasRedAndTotalInk();
  assert.ok(
    canvasAfterRegularWeight.totalInk < canvasAfterHeavyStyle.totalInk,
    `Regular (400) label weight + 22px must render lighter than Bold (700) + 24px: regular=${canvasAfterRegularWeight.totalInk}, heavy=${canvasAfterHeavyStyle.totalInk}`,
  );
  await page.getByTestId('settings-tab-arrows').click();
  await page.getByTestId('settings-arrow-length').evaluate(el => {
    el.value = '120';
    el.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await page.getByTestId('settings-arrow-head-large').click();

  // Verify SVG export reflects live Settings controls
  await page.evaluate(() => { window.__unexpectedWriteTexts = []; });
  await page.getByTestId('drawer-copy-btn').click();
  await settingsPanel.waitFor({ state: 'hidden', timeout: 5000 });
  const copySvgItem = page.getByTestId('drawer-copy-fmt-svg');
  await copySvgItem.hover();
  await page.waitForFunction(
    () => getComputedStyle(document.querySelector('[data-testid="drawer-copy-fmt-svg"]')).backgroundColor !== 'rgba(0, 0, 0, 0)',
    null,
    { timeout: 3000 },
  );
  const copyMenuItemStyle = await copySvgItem.evaluate(el => ({
    cursor: getComputedStyle(el).cursor,
    bg: getComputedStyle(el).backgroundColor,
  }));
  assert.equal(copyMenuItemStyle.cursor, 'pointer');
  assert.notEqual(copyMenuItemStyle.bg, 'rgba(0, 0, 0, 0)', 'hovered copy menu item must show hover highlight');
  await copySvgItem.click();
  await page.waitForFunction(() => (window.__unexpectedWriteTexts || []).some(t => t.includes('<svg')), null, { timeout: 5000 });
  const styledSvg = await page.evaluate(() => window.__unexpectedWriteTexts.find(t => t.includes('<svg')) || '');
  assert.ok(styledSvg.includes('font-size="22.0"'), `expected 22.0 atom font size in SVG: ${styledSvg}`);
  assert.ok(styledSvg.includes('font-weight="400"'), `expected 400 label weight in SVG: ${styledSvg}`);
  assert.ok(styledSvg.includes('stroke-width="3.00"'), `expected 3.00 bond thickness in SVG: ${styledSvg}`);
  assert.ok(!styledSvg.includes('#ef4444') && !styledSvg.includes('#dc2626'), 'CPK=off must render O in monochrome ink');
  await page.keyboard.press('Escape');

  // Verify settings persist across reload via localStorage, then cleanly reset
  await page.reload();
  await page.waitForFunction(() => typeof window.snapdraw !== 'undefined' && typeof window.snapdraw.execute === 'function', null, { timeout: 15000 });
  const persistedSettings = await page.evaluate(() => window.snapdraw.execute('settings.get', {}).result);
  assert.equal(persistedSettings.style.atomFontSizePx, 22);
  assert.equal(persistedSettings.style.labelWeight, 400);
  assert.equal(persistedSettings.style.useCpkColors, false);
  assert.equal(persistedSettings.style.bondThicknessPx, 3);
  assert.equal(persistedSettings.style.arrowLengthPx, 120);
  assert.equal(persistedSettings.style.arrowHeadSize, 'large');

  await page.evaluate(() => window.snapdraw.execute('settings.reset', {}));
  assert.equal(await page.evaluate(() => localStorage.getItem('snapdraw-settings')), null);

  // 20d. Help modal search, Tour step 1..11 including arrow/visual-shapes fallback & Ring Templates narrow viewport fit
  await page.getByTestId('drawer-help-btn').click();
  const helpModal = page.getByTestId('drawer-help-modal');
  await helpModal.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('help-start-tour-btn').click();
  await helpModal.waitFor({ state: 'hidden', timeout: 5000 });
  const tourTooltip = page.getByTestId('tour-tooltip');
  await tourTooltip.waitFor({ state: 'visible', timeout: 5000 });
  for (let s = 1; s < 8; s++) {
    await page.getByTestId('tour-next-btn').click();
  }
  // Step 8 (Reaction Arrows) must highlight visual-shapes-btn with non-zero spotlight ring in standalone mode
  const ringStyle = await page.getByTestId('tour-spotlight-ring').evaluate(el => ({
    display: getComputedStyle(el).display,
    w: el.getBoundingClientRect().width,
  }));
  assert.equal(ringStyle.display, 'block');
  assert.ok(ringStyle.w > 20, `expected non-zero spotlight ring on standalone step 8, got ${ringStyle.w}`);
  await page.getByTestId('tour-skip-btn').click();
  await tourTooltip.waitFor({ state: 'hidden', timeout: 5000 });

  // Narrow viewport Ring Templates dialog must stay inside viewport without overflowing
  await page.setViewportSize({ width: 520, height: 680 });
  await page.mouse.click(120, 260, { button: 'right' });
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  await ctxPanel.getByRole('button', { name: /Ring Templates/i }).click();
  await tplDialog.waitFor({ state: 'visible', timeout: 5000 });
  const narrowTplBox = await tplDialog.boundingBox();
  assert.ok(narrowTplBox && narrowTplBox.x >= 0 && narrowTplBox.x + narrowTplBox.width <= 520, `Ring Templates dialog overflowed 520px viewport: ${JSON.stringify(narrowTplBox)}`);
  await page.keyboard.press('Escape');
  await tplDialog.waitFor({ state: 'hidden', timeout: 5000 });
  await page.setViewportSize(vpSize);

  // 20e. Atom Cycle Counterion menu item, canvas 'a' Select All, right-click text/arrow Delete, MolecularInfo & ProjectTable backgrounds, Popover mutual exclusion
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, x: 260, y: 240 });
    window.snapdraw.execute('arrow.insertDefault', { x: 400, y: 240 });
    window.snapdraw.execute('draw.text', { content: 'DMSO', x: 380, y: 270 });
  });

  // Verify MolecularInfoPanel has non-transparent bg-surface/75
  const molInfoBg = await page.getByTestId('molecular-info-overlay').evaluate(el => getComputedStyle(el).backgroundColor);
  assert.notEqual(molInfoBg, 'rgba(0, 0, 0, 0)', 'MolecularInfoPanel must have visible bg-surface/75 background');

  // Canvas context menu 'a' key triggers Select All -> sidebar row gets !bg-primary/20 highlight
  await page.mouse.click(stageBox.x + 40, stageBox.y + 80, { button: 'right' });
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('a');
  await ctxPanel.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 6, 'context menu A shortcut must Select All');
  const selRowBg = await page.locator('[data-testid^="canvas-item-row-"]').first().evaluate(el => getComputedStyle(el).backgroundColor);
  assert.notEqual(selRowBg, 'rgba(0, 0, 0, 0)', 'selected sidebar row must have non-transparent !bg-primary/20 background');

  // Atom context menu Cycle Counterion creates counterion fragment
  const cAtom0 = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[0];
  await page.mouse.click(cAtom0.screenX, cAtom0.screenY, { button: 'right' });
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  await ctxPanel.getByRole('button', { name: /Cycle Counterion/i }).click();
  await ctxPanel.waitFor({ state: 'hidden', timeout: 5000 });
  assert.ok((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length > 6, 'Cycle Counterion must add counterion');

  // Right-click text -> Delete Text removes text
  const txtPt = (await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const t = s.texts[0];
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    return { x: cb.left + t.x * s.viewport.scale + s.viewport.panX + 12, y: cb.top + t.y * s.viewport.scale + s.viewport.panY + 8 };
  }));
  await page.mouse.click(txtPt.x, txtPt.y, { button: 'right' });
  await ctxPanel.waitFor({ state: 'visible', timeout: 5000 });
  await ctxPanel.getByRole('button', { name: /Delete Text/i }).click();
  await ctxPanel.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).textCount, 0, 'right-click Delete Text must delete text');

  // Popover mutual exclusion: Visual Shapes -> Settings -> Help -> Copy -> Settings never stack simultaneously
  await page.getByTestId('visual-shapes-btn').click();
  await page.getByTestId('visual-shapes-menu').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-settings-btn').click();
  await settingsPanel.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('visual-shapes-menu').waitFor({ state: 'hidden', timeout: 5000 });
  await page.getByTestId('drawer-help-btn').click();
  await helpModal.waitFor({ state: 'visible', timeout: 5000 });
  await settingsPanel.waitFor({ state: 'hidden', timeout: 5000 });
  await page.keyboard.press('Escape');
  await helpModal.waitFor({ state: 'hidden', timeout: 5000 });
  await page.getByTestId('drawer-copy-btn').click();
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-settings-btn').click();
  await settingsPanel.waitFor({ state: 'visible', timeout: 5000 });
  await page.getByTestId('drawer-copy-menu').waitFor({ state: 'hidden', timeout: 5000 });
  await page.keyboard.press('Escape');
  await settingsPanel.waitFor({ state: 'hidden', timeout: 5000 });

  // 21. PR #25: Hidden structures cannot be canvas-selected (marquee, lasso, Ctrl+A, hover Delete); clicking hidden project-table row unhides + selects
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, aromatic: true, x: 200, y: 240 });
    window.snapdraw.execute('draw.chain', { length: 2, x: 420, y: 240, angleDeg: 0 });
    window.snapdraw.execute('draw.addRect', { x: 150, y: 175, width: 100, height: 130 });
  });
  const hidSetup = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const cb = document.querySelector('canvas[data-rust-viewport="true"]').getBoundingClientRect();
    const toScr = (wx, wy) => ({
      x: cb.left + wx * s.viewport.scale + s.viewport.panX,
      y: cb.top + wy * s.viewport.scale + s.viewport.panY,
    });
    return {
      benzeneId: s.molecules.find(m => m.atomIds.length === 6).id,
      propaneId: s.molecules.find(m => m.atomIds.length === 3).id,
      rectId: s.rects[0].id,
      benzeneA0: { x: s.atoms[0].screenX, y: s.atoms[0].screenY },
      topLeft: toScr(110, 130),
      bottomRight: toScr(520, 350),
      bzTL: toScr(130, 155),
      bzBR: toScr(270, 325),
    };
  });

  // Select all first, then hide benzene and rect via eye buttons -> must immediately deselect hidden items
  await page.keyboard.press(`${mod}+a`);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 9);
  await page.getByTestId(`visibility-item-${hidSetup.benzeneId}`).click();
  await page.getByTestId(`visibility-item-${hidSetup.rectId}`).click();
  assert.equal(await page.getByTestId(`canvas-item-row-${hidSetup.benzeneId}`).getAttribute('data-visible'), 'false');
  assert.equal(await page.getByTestId(`canvas-item-row-${hidSetup.rectId}`).getAttribute('data-visible'), 'false');
  const afterHideSnap = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterHideSnap.selectedAtomIds.length, 3, 'hiding selected benzene must deselect its 6 atoms immediately');
  assert.equal(afterHideSnap.selectedRectIds.length, 0, 'hiding selected rect must deselect it immediately');

  // Box marquee drag over entire canvas (covering hidden benzene + hidden rect + visible propane) must select ONLY visible propane
  const selBtn21 = page.locator('[data-action="selection"]');
  if ((await selBtn21.getAttribute('data-method')) !== 'box') {
    await selBtn21.click();
  }
  await page.mouse.move(hidSetup.topLeft.x, hidSetup.topLeft.y);
  await page.mouse.down();
  await page.mouse.move(hidSetup.bottomRight.x, hidSetup.bottomRight.y, { steps: 6 });
  await page.mouse.up();
  const afterMarquee = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterMarquee.selectedAtomIds.length, 3, 'marquee over hidden benzene must only select visible propane');
  assert.equal(afterMarquee.selectedRectIds.length, 0, 'marquee over hidden rect must not select it');

  // Lasso drag directly over hidden benzene must select nothing
  await selBtn21.click(); // switch to lasso
  assert.equal(await selBtn21.getAttribute('data-method'), 'lasso');
  await page.mouse.move(hidSetup.bzTL.x, hidSetup.bzTL.y);
  await page.mouse.down();
  await page.mouse.move(hidSetup.bzBR.x, hidSetup.bzTL.y, { steps: 4 });
  await page.mouse.move(hidSetup.bzBR.x, hidSetup.bzBR.y, { steps: 4 });
  await page.mouse.move(hidSetup.bzTL.x, hidSetup.bzBR.y, { steps: 4 });
  await page.mouse.up();
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 0, 'lasso over hidden benzene must select nothing');

  // Ctrl+A selects ONLY visible propane
  await page.keyboard.press(`${mod}+a`);
  const afterCtrlA = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterCtrlA.selectedAtomIds.length, 3, 'Ctrl+A must skip hidden benzene');
  assert.equal(afterCtrlA.selectedRectIds.length, 0, 'Ctrl+A must skip hidden rect');

  // Hovering over hidden benzene coordinates + pressing Delete must NOT delete hidden benzene
  await page.keyboard.press('Escape');
  await page.mouse.move(hidSetup.benzeneA0.x, hidSetup.benzeneA0.y);
  await page.keyboard.press('Delete');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 9, 'hover Delete over hidden benzene must not delete it');

  // Clicking the hidden benzene row in the project table must BOTH unhide AND select it simultaneously
  await page.getByTestId(`canvas-item-row-${hidSetup.benzeneId}`).click();
  assert.equal(await page.getByTestId(`canvas-item-row-${hidSetup.benzeneId}`).getAttribute('data-visible'), 'true', 'clicking hidden row must unhide molecule');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 6, 'clicking hidden row must also select all 6 benzene atoms');

  // Clicking the hidden rect row unhides + selects the rect
  await page.getByTestId(`canvas-item-row-${hidSetup.rectId}`).click();
  assert.equal(await page.getByTestId(`canvas-item-row-${hidSetup.rectId}`).getAttribute('data-visible'), 'true', 'clicking hidden rect row must unhide rect');
  assert.deepEqual((await page.evaluate(() => window.snapdraw.snapshot())).selectedRectIds, [hidSetup.rectId]);

  // === 22. Drag selected objects from any tool, full cursor matrix, label Enter autocomplete & chain hysteresis (PR #26) ===
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, x: 200, y: 200 });
    window.snapdraw.execute('arrow.addVisual', { x: 340, y: 180 });
    window.snapdraw.execute('draw.addRect', { x: 340, y: 230, width: 100, height: 60 });
  });
  await page.keyboard.press(`${mod}+a`);
  const s22 = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(s22.selectedAtomIds.length, 6, 'Ctrl+A must select all 6 ring atoms');
  const readCursor = () => page.evaluate(() => document.querySelector('canvas[data-rust-viewport="true"]').style.cursor);

  // 22a. Hover & drag selected molecule while in `ring-6` tool
  await page.locator('[data-tool="ring-6"]').click();
  await page.mouse.move(s22.atoms[0].screenX, s22.atoms[0].screenY);
  assert.equal(await readCursor(), 'grab', 'hovering selected atom in ring-6 must show grab cursor');
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).segmentCount, 0, 'ghost must suppress over selected atom');
  await page.keyboard.down('Alt');
  await page.mouse.move(s22.atoms[0].screenX, s22.atoms[0].screenY);
  assert.equal(await readCursor(), 'copy', 'Alt over selected atom must show copy cursor');
  await page.keyboard.up('Alt');

  await page.mouse.down();
  assert.equal(await readCursor(), 'grabbing');
  await page.mouse.move(s22.atoms[0].screenX + 28, s22.atoms[0].screenY + 14, { steps: 4 });
  await page.mouse.up();
  const s22Moved = await page.evaluate(() => window.snapdraw.snapshot());
  assert.ok(s22Moved.atoms[0].x > s22.atoms[0].x + 20, 'selected ring must drag in ring-6 tool');
  assert.equal(s22Moved.selectedAtomIds.length, 6);
  await page.keyboard.press(`${mod}+z`);

  // 22b. Cursor matrix: rect resize handles, eraser, select mode pointer vs default
  await page.keyboard.press('Escape');
  const s22Rect = (await page.evaluate(() => window.snapdraw.snapshot())).rects[0];
  const nwScr = await toScreen(s22Rect.x, s22Rect.y);
  const neScr = await toScreen(s22Rect.x + s22Rect.width, s22Rect.y);
  // Click/drag unselected arrow from single tool directly (Priority 2.95)
  const s22Arr = (await page.evaluate(() => window.snapdraw.snapshot())).arrows[0];
  const arrMid = await toScreen(0.5 * (s22Arr.x1 + s22Arr.x2), 0.5 * (s22Arr.y1 + s22Arr.y2));
  await page.locator('[data-tool="single"]').click();
  await page.mouse.move(arrMid.x, arrMid.y);
  assert.equal(await readCursor(), 'grab');
  await page.mouse.down();
  assert.equal(await readCursor(), 'grabbing');
  await page.mouse.move(arrMid.x + 20, arrMid.y + 10, { steps: 3 });
  await page.mouse.up();
  assert.ok((await page.evaluate(() => window.snapdraw.snapshot())).arrows[0].x1 > s22Arr.x1 + 12);

  // Select rect via border click -> NW / NE corners show diagonal resize cursors
  await page.mouse.click(nwScr.x + 20, nwScr.y);
  await page.mouse.move(nwScr.x, nwScr.y);
  assert.equal(await readCursor(), 'nwse-resize');
  await page.mouse.move(neScr.x, neScr.y);
  assert.equal(await readCursor(), 'nesw-resize');

  await page.keyboard.press('Escape');
  await page.locator('[data-tool="eraser"]').click();
  assert.equal(await readCursor(), 'not-allowed');

  const selModeBtn = page.locator('[data-action="selection"]');
  await selModeBtn.click();
  const s22RingAtom = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[0];
  const emptyScr = await toScreen(60, 60);
  await page.mouse.move(emptyScr.x, emptyScr.y);
  assert.equal(await readCursor(), 'default');
  await page.mouse.move(s22RingAtom.screenX, s22RingAtom.screenY);
  assert.equal(await readCursor(), 'pointer');

  // 22c. Right-click atom label autocomplete: Enter picks top highlighted suggestion (Boc, OMe), Escape+Enter keeps raw
  await page.locator('[data-tool="single"]').click();
  const ctxAtoms = (await page.evaluate(() => window.snapdraw.snapshot())).atoms;
  const ctxMenuPanel = page.getByTestId('context-menu-panel');
  const lblInput = page.getByTestId('context-label-input');
  const lblSugg = page.getByTestId('context-label-suggestions');

  await page.mouse.click(ctxAtoms[0].screenX, ctxAtoms[0].screenY, { button: 'right' });
  await ctxMenuPanel.waitFor({ state: 'visible', timeout: 5000 });
  await lblInput.fill('');
  await lblInput.pressSequentially('bo');
  await lblSugg.waitFor({ state: 'visible', timeout: 5000 });
  assert.ok((await lblSugg.innerText()).includes('Boc'));
  await lblInput.press('Enter');
  await ctxMenuPanel.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[0].label, 'Boc');

  await page.mouse.click(ctxAtoms[2].screenX, ctxAtoms[2].screenY, { button: 'right' });
  await ctxMenuPanel.waitFor({ state: 'visible', timeout: 5000 });
  await lblInput.fill('');
  await lblInput.pressSequentially('om');
  await lblSugg.waitFor({ state: 'visible', timeout: 5000 });
  await lblInput.press('Enter');
  await ctxMenuPanel.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[2].label, 'OMe');

  // Escape dismisses suggestions, next Enter commits raw 'om'
  await page.mouse.click(ctxAtoms[4].screenX, ctxAtoms[4].screenY, { button: 'right' });
  await ctxMenuPanel.waitFor({ state: 'visible', timeout: 5000 });
  await lblInput.fill('');
  await lblInput.pressSequentially('om');
  await lblSugg.waitFor({ state: 'visible', timeout: 5000 });
  await lblInput.press('Escape');
  await lblSugg.waitFor({ state: 'hidden', timeout: 5000 });
  await lblInput.press('Enter');
  await ctxMenuPanel.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms[4].label, 'om');

  // 22d. Chain extension stability & bucket hysteresis in Chromium
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('tool.select', { tool: 'single' });
    window.snapdraw.execute('draw.chain', { length: 1, x: 180, y: 220, angleDeg: 0 });
  });
  const tip22 = (await page.evaluate(() => window.snapdraw.snapshot())).atoms[1];
  const angRad = -25 * Math.PI / 180;
  const ptAt = (r) => toScreen(207 + r * Math.cos(angRad), 220 + r * Math.sin(angRad));
  await page.mouse.move(tip22.screenX, tip22.screenY);
  await page.mouse.down();
  const p50 = await ptAt(50);
  await page.mouse.move(p50.x, p50.y, { steps: 3 });
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).segmentCount, 2);
  const p70 = await ptAt(70);
  await page.mouse.move(p70.x, p70.y, { steps: 3 });
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).segmentCount, 3);
  // Tremor back to r=56 inside hysteresis band retains 3 segments smoothly
  const p56 = await ptAt(56);
  await page.mouse.move(p56.x, p56.y, { steps: 2 });
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).segmentCount, 3);
  await page.mouse.up();
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 5);

  // 23. Canonical Target Area x Gesture Matrix parity (PR #28)
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.chain', { length: 1, x: 180, y: 200, angleDeg: 0 });
    window.snapdraw.execute('draw.chain', { length: 1, x: 320, y: 200, angleDeg: 0 });
  });

  // 23a. Text tool empty-canvas drag selects atoms via Marquee WITHOUT opening DOM text editor
  await page.locator('[data-tool="text"]').click();
  await page.mouse.move(canvasBox.x + 150, canvasBox.y + 170);
  await page.mouse.down();
  await page.mouse.move(canvasBox.x + 240, canvasBox.y + 230, { steps: 5 });
  await page.mouse.up();
  assert.equal(
    await page.getByTestId('text-annotation-input').count(),
    0,
    'dragging on empty canvas in text tool must NOT open DOM text editor',
  );
  const afterTextMarquee = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterTextMarquee.selectedAtomIds.length, 2, 'dragging on empty canvas in text tool must box-select first ethane');

  // 23b. Empty-canvas click with active selection in drawing tool clears selection ONLY and suppresses hover
  await page.locator('[data-tool="single"]').click();
  await page.mouse.move(canvasBox.x + 120, canvasBox.y + 340);
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).mode, 'none');
  await page.mouse.click(canvasBox.x + 120, canvasBox.y + 340);
  const afterFirstClearClick = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterFirstClearClick.selectedAtomIds.length, 0, '1st empty click clears selection ONLY');
  assert.equal(afterFirstClearClick.atoms.length, 4, '1st empty click must not draw a new bond');
  await page.mouse.move(canvasBox.x + 120, canvasBox.y + 340);
  assert.equal((await page.evaluate(() => window.snapdraw.hover())).mode, 'blank');
  await page.mouse.click(canvasBox.x + 120, canvasBox.y + 340);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).atoms.length, 6, '2nd empty click draws ethane');
  await page.keyboard.press(`${mod}+z`);

  // 23c. Cmd/Ctrl+drag on empty canvas adds second ethane via additive Marquee without drawing
  const selAtoms23 = (await page.evaluate(() => window.snapdraw.snapshot())).atoms;
  await page.keyboard.down('Shift');
  await page.mouse.click(selAtoms23[0].screenX, selAtoms23[0].screenY);
  await page.keyboard.up('Shift');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 2);
  await page.keyboard.down(mod);
  await page.mouse.move(canvasBox.x + 290, canvasBox.y + 170);
  await page.mouse.down();
  await page.mouse.move(canvasBox.x + 380, canvasBox.y + 230, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.up(mod);
  const afterCmdMarquee = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterCmdMarquee.selectedAtomIds.length, 4, 'Cmd/Ctrl+drag on empty canvas must add second ethane to selection');
  assert.equal(afterCmdMarquee.atoms.length, 4, 'Cmd/Ctrl+drag on empty canvas must not add atoms');

  // 23d. Cmd/Ctrl+drag on unselected atom adds it and immediately stretch-drags without dragging siblings
  await page.evaluate(() => window.snapdraw.execute('selection.set', { clear: true }));
  const atoms23d = (await page.evaluate(() => window.snapdraw.snapshot())).atoms;
  await page.keyboard.down(mod);
  await page.mouse.click(atoms23d[0].screenX, atoms23d[0].screenY);
  const unselA3 = atoms23d[3];
  await page.mouse.move(unselA3.screenX, unselA3.screenY);
  await page.mouse.down();
  await page.mouse.move(unselA3.screenX, unselA3.screenY + 30, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.up(mod);
  const afterCmdDrag = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterCmdDrag.selectedAtomIds.length, 2, 'Cmd/Ctrl+drag unselected atom keeps prior selection + adds dragged atom');
  assert.ok(afterCmdDrag.atoms[3].y > atoms23d[3].y + 20, 'Cmd/Ctrl+drag on unselected atom must translate it immediately');
  assert.ok(Math.abs(afterCmdDrag.atoms[2].y - atoms23d[2].y) < 1e-3, 'unselected partner of stretched bond stays anchored');
  await page.keyboard.press(`${mod}+z`);

  // 23e. Thresholded PendingShiftDrag: Shift+drag selected component moves axis-locked WITHOUT deselecting;
  //      static Shift+click toggles component off
  await page.evaluate(() => window.snapdraw.execute('selection.set', { clear: true }));
  const atoms23e = (await page.evaluate(() => window.snapdraw.snapshot())).atoms;
  await page.keyboard.down('Shift');
  await page.mouse.click(atoms23e[0].screenX, atoms23e[0].screenY);
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 2, 'static Shift+click selects component');
  await page.mouse.move(atoms23e[0].screenX, atoms23e[0].screenY);
  await page.mouse.down();
  await page.mouse.move(atoms23e[0].screenX + 40, atoms23e[0].screenY + 8, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.up('Shift');
  const afterShiftDrag = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterShiftDrag.selectedAtomIds.length, 2, 'Shift+drag on already-selected atom must preserve selection');
  assert.ok(afterShiftDrag.atoms[0].x > atoms23e[0].x + 25, 'Shift+drag translates along horizontal axis');
  assert.ok(Math.abs(afterShiftDrag.atoms[0].y - atoms23e[0].y) < 1e-3, 'Shift+drag must axis-lock small perpendicular delta');
  await page.keyboard.down('Shift');
  await page.mouse.click(afterShiftDrag.atoms[0].screenX, afterShiftDrag.atoms[0].screenY);
  await page.keyboard.up('Shift');
  assert.equal((await page.evaluate(() => window.snapdraw.snapshot())).selectedAtomIds.length, 0, 'static Shift+click toggles selected component off');

  // 24. Chem/Stereo/SMARTS/Transforms parity (PR #29, v1.14.0)
  // 24a. Stretched-edge normalization before ring fusion: Cmd/Ctrl+drag stretches ethyl tip, then ring-6 hover/click normalizes to 27px
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('io.importSmiles', { smiles: 'Cc1ccccc1', replace: true });
    window.snapdraw.execute('selection.set', { clear: true });
  });
  const s24 = await page.evaluate(() => {
    const snap = window.snapdraw.snapshot();
    const deg = new Map(snap.atoms.map(a => [a.id, 0]));
    for (const b of snap.bonds) {
      deg.set(b.a, (deg.get(b.a) || 0) + 1);
      deg.set(b.b, (deg.get(b.b) || 0) + 1);
    }
    const tip = snap.atoms.find(a => deg.get(a.id) === 1);
    const bond = snap.bonds.find(b => b.a === tip.id || b.b === tip.id);
    const anchorId = bond.a === tip.id ? bond.b : bond.a;
    const anchor = snap.atoms.find(a => a.id === anchorId);
    return { tip, anchor };
  });
  await page.locator('[data-tool="single"]').click();
  await page.keyboard.down(mod);
  await page.mouse.move(s24.tip.screenX, s24.tip.screenY);
  await page.mouse.down();
  const stretchDx = s24.tip.x - s24.anchor.x;
  const stretchDy = s24.tip.y - s24.anchor.y;
  await page.mouse.move(s24.tip.screenX + stretchDx, s24.tip.screenY + stretchDy, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.up(mod);
  await page.keyboard.press('Escape');

  const stretchedSnap = await page.evaluate(id => window.snapdraw.snapshot().atoms.find(a => a.id === id), s24.tip.id);
  const stretchedLen = Math.hypot(stretchedSnap.x - s24.anchor.x, stretchedSnap.y - s24.anchor.y);
  assert.ok(stretchedLen > 45, `expected stretched bond > 45px, got ${stretchedLen}`);

  await page.locator('[data-tool="ring-6"]').click();
  const midStretched = await toScreen(0.5 * (s24.anchor.x + stretchedSnap.x), 0.5 * (s24.anchor.y + stretchedSnap.y) - 4);
  await page.mouse.move(midStretched.x, midStretched.y);
  const hov24 = await page.evaluate(() => window.snapdraw.hover());
  assert.equal(hov24.mode, 'fused');
  await page.mouse.click(midStretched.x, midStretched.y);
  const afterFuseNorm = await page.evaluate(ids => {
    const snap = window.snapdraw.snapshot();
    const tip = snap.atoms.find(a => a.id === ids.tipId);
    const anc = snap.atoms.find(a => a.id === ids.ancId);
    return { len: Math.hypot(tip.x - anc.x, tip.y - anc.y), ancDx: Math.abs(anc.x - ids.ancX) };
  }, { tipId: s24.tip.id, ancId: s24.anchor.id, ancX: s24.anchor.x });
  assert.ok(Math.abs(afterFuseNorm.len - 27) < 1e-3, `stretched edge must normalize to 27px on ring fusion, got ${afterFuseNorm.len}`);
  assert.ok(afterFuseNorm.ancDx < 1e-4, 'heavier benzene anchor must stay pinned');
  await page.keyboard.press(`${mod}+z`);
  const afterUndo24 = await page.evaluate(id => window.snapdraw.snapshot().atoms.find(a => a.id === id), s24.tip.id);
  assert.ok(Math.hypot(afterUndo24.x - s24.anchor.x, afterUndo24.y - s24.anchor.y) > 45, 'Undo must restore stretched bond');

  // 24b. Multi-molecule per-centroid rotation & flip + 1-anchor diagonal pendant partial flip
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('io.importSmiles', { smiles: 'c1ccccc1.C1CCCC1', replace: true });
    window.snapdraw.execute('selection.set', { all: true });
  });
  const centroidsBefore = await page.evaluate(() => {
    const snap = window.snapdraw.snapshot();
    const m1 = snap.atoms.filter(a => a.moleculeId === snap.atoms[0].moleculeId);
    const m2 = snap.atoms.filter(a => a.moleculeId !== snap.atoms[0].moleculeId);
    const avg = arr => ({
      x: arr.reduce((s, a) => s + a.x, 0) / arr.length,
      y: arr.reduce((s, a) => s + a.y, 0) / arr.length,
    });
    return { c1: avg(m1), c2: avg(m2), a0: { x: m1[0].x, y: m1[0].y }, mol1Id: snap.atoms[0].moleculeId };
  });
  await page.evaluate(() => window.snapdraw.execute('transform.rotate', { degrees: 45 }));
  const afterRot24 = await page.evaluate(mol1Id => {
    const snap = window.snapdraw.snapshot();
    const m1 = snap.atoms.filter(a => a.moleculeId === mol1Id);
    return { x: m1[0].x, y: m1[0].y };
  }, centroidsBefore.mol1Id);
  assert.ok(Math.hypot(afterRot24.x - centroidsBefore.a0.x, afterRot24.y - centroidsBefore.a0.y) > 5, 'atoms inside mol-1 must rotate');
  await page.evaluate(() => window.snapdraw.execute('transform.flip', { axis: 'horizontal' }));
  const centroidsAfter = await page.evaluate(mol1Id => {
    const snap = window.snapdraw.snapshot();
    const m1 = snap.atoms.filter(a => a.moleculeId === mol1Id);
    const m2 = snap.atoms.filter(a => a.moleculeId !== mol1Id);
    const avg = arr => ({
      x: arr.reduce((s, a) => s + a.x, 0) / arr.length,
      y: arr.reduce((s, a) => s + a.y, 0) / arr.length,
    });
    return { c1: avg(m1), c2: avg(m2) };
  }, centroidsBefore.mol1Id);
  assert.ok(Math.hypot(centroidsAfter.c1.x - centroidsBefore.c1.x, centroidsAfter.c1.y - centroidsBefore.c1.y) < 1e-4, 'mol-1 must rotate/flip around its own centroid');
  assert.ok(Math.hypot(centroidsAfter.c2.x - centroidsBefore.c2.x, centroidsAfter.c2.y - centroidsBefore.c2.y) < 1e-4, 'mol-2 must rotate/flip around its own centroid');

  // 1-anchor diagonal pendant flips along attachment bond (H) and perpendicular (V)
  await page.evaluate(() => {
    window.snapdraw.execute('io.importSmiles', { smiles: 'CCc1ccccc1', replace: true });
    window.snapdraw.execute('selection.set', { all: true });
    window.snapdraw.execute('transform.rotate', { degrees: 23 });
  });
  const pend = await page.evaluate(() => {
    const snap = window.snapdraw.snapshot();
    const deg = new Map(snap.atoms.map(a => [a.id, 0]));
    const adj = new Map(snap.atoms.map(a => [a.id, []]));
    for (const b of snap.bonds) {
      deg.set(b.a, (deg.get(b.a) || 0) + 1);
      deg.set(b.b, (deg.get(b.b) || 0) + 1);
      adj.get(b.a).push(b.b);
      adj.get(b.b).push(b.a);
    }
    const ch3 = snap.atoms.find(a => deg.get(a.id) === 1);
    const ch2Id = adj.get(ch3.id)[0];
    const ipsoId = adj.get(ch2Id).find(id => id !== ch3.id);
    const ch2 = snap.atoms.find(a => a.id === ch2Id);
    const ipso = snap.atoms.find(a => a.id === ipsoId);
    window.snapdraw.execute('selection.set', { atomIds: [ch2.id, ch3.id] });
    return { ipso, ch2, ch3 };
  });
  await page.evaluate(() => window.snapdraw.execute('transform.flip', { axis: 'horizontal' }));
  const pendH = await page.evaluate(ids => {
    const snap = window.snapdraw.snapshot();
    return {
      ch2: snap.atoms.find(a => a.id === ids.ch2Id),
      ch3: snap.atoms.find(a => a.id === ids.ch3Id),
    };
  }, { ch2Id: pend.ch2.id, ch3Id: pend.ch3.id });
  assert.ok(Math.hypot(pendH.ch2.x - pend.ch2.x, pendH.ch2.y - pend.ch2.y) < 1e-4, 'H-flip must keep attachment atom on bond axis');
  const cross0 = (pend.ch2.x - pend.ipso.x) * (pend.ch3.y - pend.ipso.y) - (pend.ch2.y - pend.ipso.y) * (pend.ch3.x - pend.ipso.x);
  const crossH = (pendH.ch2.x - pend.ipso.x) * (pendH.ch3.y - pend.ipso.y) - (pendH.ch2.y - pend.ipso.y) * (pendH.ch3.x - pend.ipso.x);
  assert.ok(Math.abs(crossH + cross0) < 1e-3, 'H-flip must reflect ch3 across diagonal attachment bond');
  await page.evaluate(() => window.snapdraw.execute('transform.flip', { axis: 'vertical' }));
  const pendV = await page.evaluate(id => window.snapdraw.snapshot().atoms.find(a => a.id === id), pend.ch2.id);
  assert.ok(Math.hypot(pendV.x - (2 * pend.ipso.x - pend.ch2.x), pendV.y - (2 * pend.ipso.y - pend.ch2.y)) < 1e-4, 'V-flip must reflect ch2 across perpendicular through ipso');

  // 24c. Narrow-end-only wedge stereo: wide-end chiral carbon never falsely labeled; wedge flip transfers label
  const adjChiralV3 = JSON.stringify({
    version: '3.0.0',
    molecules: [{
      id: 'mol-1',
      vertices: [
        { id: 1, x: 240, y: 240, label: 'C', element: 'C' },
        { id: 2, x: 267, y: 240, label: 'C', element: 'C' },
        { id: 3, x: 226.5, y: 216.6, label: 'I', element: 'I' },
        { id: 4, x: 226.5, y: 263.4, label: 'Br', element: 'Br' },
        { id: 5, x: 280.5, y: 216.6, label: 'F', element: 'F' },
        { id: 6, x: 280.5, y: 263.4, label: 'Cl', element: 'Cl' },
      ],
      edges: [
        { id: 1, vertices: [0, 1], shape: 3 },
        { id: 2, vertices: [0, 2], shape: 0 },
        { id: 3, vertices: [0, 3], shape: 0 },
        { id: 4, vertices: [1, 4], shape: 0 },
        { id: 5, vertices: [1, 5], shape: 0 },
      ],
    }],
    arrows: [],
    texts: [],
  });
  await page.evaluate(raw => {
    window.snapdraw.importV3(raw);
    window.snapdraw.execute('view.setStereoLabels', { show: true });
    window.snapdraw.execute('view.zoomReset', {});
  }, adjChiralV3);
  const st1 = await page.evaluate(() => window.snapdraw.snapshot().stereoLabels || []);
  assert.equal(st1.length, 1, `expected exactly 1 narrow-end stereo label, got ${JSON.stringify(st1)}`);
  assert.equal(st1[0].atomId, 1);

  // Clicking the wedge bond flips narrow end to atom 2 -> stereo label moves exclusively to atom 2
  const b1Mid = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    return {
      x: 0.5 * (s.atoms[0].screenX + s.atoms[1].screenX),
      y: 0.5 * (s.atoms[0].screenY + s.atoms[1].screenY),
    };
  });
  await page.locator('[data-tool="wedge"]').click();
  await page.mouse.click(b1Mid.x, b1Mid.y);
  const st2 = await page.evaluate(() => window.snapdraw.snapshot().stereoLabels || []);
  assert.equal(st2.length, 1, `flipped narrow-end stereo must yield 1 label, got ${JSON.stringify(st2)}`);
  assert.equal(st2[0].atomId, 2);

  // 24d. SMARTS bracket edge cases via AgentBridge substructure search
  await page.evaluate(() => window.snapdraw.execute('io.importSmiles', { smiles: 'c1ccc2[nH]ccc2c1.C1CCCCC1', replace: true }));
  const smArom = await page.evaluate(() => window.snapdraw.execute('search.substructure', { query: '[a;r5]' }));
  assert.equal(smArom.result.matchCount, 1);
  assert.equal(smArom.result.atomIds.length, 9);
  const smAliph = await page.evaluate(() => window.snapdraw.execute('search.substructure', { query: '[A;r6]' }));
  assert.equal(smAliph.result.matchCount, 1);
  assert.equal(smAliph.result.atomIds.length, 6);

  // 25. PR #30: 8px bbox alignment snapping & guides, bounded drag-edge auto-zoom-out, bottom-left LCMS protecting-group readout & pruned text panel
  assert.equal(await page.locator('[data-testid="drawer-text-panel"]').count(), 0, 'orphaned drawer-text-panel must be pruned');
  const prunedTextPanelCmd = await page.evaluate(() => window.snapdraw.execute('overlay.toggleTextPanel', { open: true }));
  assert.equal(prunedTextPanelCmd.ok, false, 'pruned overlay.toggleTextPanel command must fail cleanly');

  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('tool.select', { tool: 'select' });
    window.snapdraw.execute('draw.ring', { sides: 4, x: 200, y: 240 });
    window.snapdraw.execute('draw.ring', { sides: 4, x: 400, y: 240 });
    const s = window.snapdraw.snapshot();
    const m1 = s.molecules[0].atomIds;
    window.snapdraw.execute('selection.set', { atomIds: m1 });
  });
  await page.waitForTimeout(60);

  const alignSetup = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const m1Atoms = s.atoms.filter(a => s.molecules[0].atomIds.includes(a.id));
    const m2Atoms = s.atoms.filter(a => s.molecules[1].atomIds.includes(a.id));
    const m1MaxX = Math.max(...m1Atoms.map(a => a.screenX));
    const m2MinX = Math.min(...m2Atoms.map(a => a.screenX));
    const m2MinY = Math.min(...m2Atoms.map(a => a.screenY));
    const m2MaxY = Math.max(...m2Atoms.map(a => a.screenY));
    const grab = m1Atoms[0];
    return {
      grabX: grab.screenX,
      grabY: grab.screenY,
      dxToSnap: (m2MinX - m1MaxX) - 3,
      dyToSnap: 4,
      targetEdgeScreenX: m2MinX,
      targetCyScreenY: 0.5 * (m2MinY + m2MaxY),
    };
  });

  await page.mouse.move(alignSetup.grabX, alignSetup.grabY);
  await page.mouse.down();
  await page.mouse.move(
    alignSetup.grabX + alignSetup.dxToSnap,
    alignSetup.grabY + alignSetup.dyToSnap,
    { steps: 5 },
  );
  await page.waitForTimeout(50);

  const alignActive = await page.evaluate(info => {
    const snap = window.snapdraw.snapshot();
    const canvas = document.querySelector('canvas[data-rust-viewport="true"]');
    const ctx = canvas.getContext('2d');
    const dpr = window.devicePixelRatio || 1;
    const cb = canvas.getBoundingClientRect();
    // Sample vertical guide line above target molecule in open background
    const px = Math.round((info.targetEdgeScreenX - cb.left) * dpr);
    const py = Math.round((info.targetCyScreenY - cb.top - 90) * dpr);
    let guideBlueCount = 0;
    for (let dx = -1; dx <= 1; dx++) {
      for (let dy = -6; dy <= 6; dy++) {
        const d = ctx.getImageData(Math.max(0, px + dx), Math.max(0, py + dy), 1, 1).data;
        if (d[2] > d[0] + 40 && d[3] > 20) guideBlueCount++;
      }
    }
    const m1Atoms = snap.atoms.filter(a => snap.molecules[0].atomIds.includes(a.id));
    const snappedMaxX = Math.max(...m1Atoms.map(a => a.screenX));
    return {
      guides: snap.alignmentGuides,
      snappedMaxX,
      guideBlueCount,
    };
  }, alignSetup);

  assert.ok(alignActive.guides.length >= 2, `expected active X+Y guides during snap drag, got ${JSON.stringify(alignActive.guides)}`);
  assert.ok(Math.abs(alignActive.snappedMaxX - alignSetup.targetEdgeScreenX) < 1.5, 'dragged molecule must snap within 8px to sibling edge');
  assert.ok(alignActive.guideBlueCount > 0, `Canvas2D must render alignment guide pixels along x=${alignSetup.targetEdgeScreenX}`);

  // Esc cancels drag, restores positions, and clears alignment guides
  await page.keyboard.press('Escape');
  await page.waitForTimeout(40);
  const afterEscAlign = await page.evaluate(() => window.snapdraw.snapshot());
  assert.equal(afterEscAlign.alignmentGuides.length, 0, 'Escape must clear alignmentGuides');

  // Bounded drag-edge auto-zoom-out near left viewport edge
  const edgeStart = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    window.snapdraw.execute('selection.set', { atomIds: s.molecules[0].atomIds });
    const a0 = s.atoms[0];
    return { x: a0.screenX, y: a0.screenY };
  });
  await page.mouse.move(edgeStart.x, edgeStart.y);
  await page.mouse.down();
  for (let i = 0; i < 6; i++) {
    await page.mouse.move(canvasBox.x + 24 - i * 3, edgeStart.y, { steps: 2 });
  }
  await page.waitForTimeout(50);
  const afterEdgeZoom = await page.evaluate(() => ({
    scale: window.snapdraw.snapshot().viewport.scale,
    zoomText: document.querySelector('[data-testid="zoom-readout"]')?.textContent || '',
  }));
  await page.mouse.up();
  assert.ok(afterEdgeZoom.scale < 1.0 && afterEdgeZoom.scale >= 0.25, `edge drag must zoom out cleanly within bounds, got ${afterEdgeZoom.scale}`);
  assert.notEqual(afterEdgeZoom.zoomText, '100%', 'zoom readout must reflect bounded auto-zoom-out');

  // Bottom-left LCMS protecting-group deprotection readout (N-Boc-glycine) across themes
  await page.evaluate(() => {
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('io.importSmiles', { smiles: 'CC(C)(C)OC(=O)NCC(=O)O', replace: true });
    window.snapdraw.execute('selection.set', { all: true });
  });
  const lcmsOverlay = page.getByTestId('lcms-mass-overlay');
  await lcmsOverlay.waitFor({ state: 'visible', timeout: 5000 });
  const lcmsInfo = await lcmsOverlay.evaluate(el => {
    const chips = [...el.querySelectorAll('[data-testid="lcms-pg-chip"]')].map(c => c.textContent.trim());
    const masses = [...el.querySelectorAll('[data-testid="lcms-mass-value"]')].map(m => Number(m.textContent.trim()));
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return { chips, masses, box: { x: r.x, y: r.y, w: r.width, h: r.height }, bg: cs.backgroundColor };
  });
  assert.deepEqual(lcmsInfo.chips, ['-Boc', '-tBu'], 'N-Boc-glycine must show -Boc and -tBu chips sorted ascending by fragment mass');
  assert.equal(lcmsInfo.masses.length, 3);
  assert.ok(lcmsInfo.masses[0] < lcmsInfo.masses[1] && lcmsInfo.masses[1] < lcmsInfo.masses[2], 'LCMS rows must be sorted ascending');
  assert.ok(lcmsInfo.box.x < canvasBox.x + 260 && lcmsInfo.box.y + lcmsInfo.box.h > canvasBox.y + canvasBox.height - 200, 'LCMS readout must sit at bottom-left of stage');
  assert.notEqual(lcmsInfo.bg, 'rgba(0, 0, 0, 0)', 'LCMS overlay must use visible semantic theme surface');

  // Theme parity across dark, mocha, nord, and back to light
  for (const tid of ['dark', 'mocha', 'nord', 'light']) {
    const tRes = await page.evaluate(id => window.snapdraw.execute('theme.set', { id }), tid);
    assert.equal(tRes.ok, true, `theme.set ${tid} must succeed`);
    const themeCheck = await lcmsOverlay.evaluate(el => {
      const chip = el.querySelector('[data-testid="lcms-pg-chip"]');
      return {
        bg: getComputedStyle(el).backgroundColor,
        chipBg: chip ? getComputedStyle(chip).backgroundColor : '',
        chipColor: chip ? getComputedStyle(chip).color : '',
      };
    });
    assert.notEqual(themeCheck.bg, 'rgba(0, 0, 0, 0)');
    assert.notEqual(themeCheck.chipBg, 'rgba(0, 0, 0, 0)');
    assert.notEqual(themeCheck.chipColor, themeCheck.chipBg);
  }

  // Clearing selection hides bottom-left LCMS readout
  await page.evaluate(() => window.snapdraw.execute('selection.set', { clear: true }));
  await lcmsOverlay.waitFor({ state: 'hidden', timeout: 5000 });

  // PR #31: Inserting default reaction arrow places it in the gap between side-by-side compounds
  await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('view.zoomReset', {});
    window.snapdraw.execute('draw.ring', { sides: 6, aromatic: true, x: 240, y: 260 });
    window.snapdraw.execute('draw.ring', { sides: 5, aromatic: false, x: 480, y: 260 });
  });
  await page.getByTestId('visual-shapes-btn').click();
  await page.getByTestId('shape-insert-arrow').click();
  await page.evaluate(() => window.snapdraw.execute('selection.set', { clear: true }));
  const smartArrowState = await page.evaluate(() => {
    const s = window.snapdraw.snapshot();
    const m0Atoms = s.atoms.filter(a => s.molecules[0].atomIds.includes(a.id));
    const m1Atoms = s.atoms.filter(a => s.molecules[1].atomIds.includes(a.id));
    const leftMaxX = Math.max(...m0Atoms.map(a => a.x));
    const rightMinX = Math.min(...m1Atoms.map(a => a.x));
    const arr = s.arrows[0];
    return {
      molCount: s.molecules.length,
      arrowCount: s.arrows.length,
      leftMaxX,
      rightMinX,
      arrMidX: (arr.x1 + arr.x2) * 0.5,
      arrY: arr.y1,
    };
  });
  assert.equal(smartArrowState.molCount, 2);
  assert.equal(smartArrowState.arrowCount, 1);
  assert.ok(
    smartArrowState.arrMidX > smartArrowState.leftMaxX && smartArrowState.arrMidX < smartArrowState.rightMinX,
    `expected visual reaction arrow centered between leftMaxX=${smartArrowState.leftMaxX} and rightMinX=${smartArrowState.rightMinX}, got ${smartArrowState.arrMidX}`,
  );
  if (process.env.SNAPDRAW_CAPTURE_PR31_FIGURE) {
    await page.screenshot({ path: 'docs/figures/pr31-smart-arrow-and-roles.png' });
  }
  const rxnArrowState = await page.evaluate(() => {
    window.snapdraw.execute('canvas.clear', {});
    window.snapdraw.execute('draw.ring', { sides: 6, aromatic: true, x: 240, y: 260 });
    window.snapdraw.execute('draw.ring', { sides: 5, aromatic: false, x: 480, y: 260 });
    const res = window.snapdraw.execute('arrow.insertDefault', {});
    const s = window.snapdraw.snapshot();
    const m0Atoms = s.atoms.filter(a => s.molecules[0].atomIds.includes(a.id));
    const m1Atoms = s.atoms.filter(a => s.molecules[1].atomIds.includes(a.id));
    const leftMaxX = Math.max(...m0Atoms.map(a => a.x));
    const rightMinX = Math.min(...m1Atoms.map(a => a.x));
    const arr = s.arrows[0];
    return {
      ok: res.ok,
      arrowCount: s.arrows.length,
      leftMaxX,
      rightMinX,
      arrMidX: (arr.x1 + arr.x2) * 0.5,
    };
  });
  assert.equal(rxnArrowState.ok, true);
  assert.equal(rxnArrowState.arrowCount, 1);
  assert.ok(
    rxnArrowState.arrMidX > rxnArrowState.leftMaxX && rxnArrowState.arrMidX < rxnArrowState.rightMinX,
    `expected reaction arrow centered between leftMaxX=${rxnArrowState.leftMaxX} and rightMinX=${rxnArrowState.rightMinX}, got ${rxnArrowState.arrMidX}`,
  );

  assert.deepEqual(pageErrors, [], `unexpected page errors: ${pageErrors.join('; ')}`);
  assert.deepEqual(consoleErrors, [], `unexpected console errors: ${consoleErrors.join('; ')}`);
  assert.deepEqual(failedRequests, [], `failed requests: ${failedRequests.join('; ')}`);
  assert.deepEqual(externalRequests, [], `external requests forbidden: ${externalRequests.join('; ')}`);
  console.log('PASS drawer-e2e.mjs: all standalone gestures, zoom, exports, copy/paste, transforms, shape & text tuning, bridging, ghosts, vertex dots, templates, recenter, chem-export parity, interactions/shortcuts/wheel/outward-fusion, settings/menus/help/tour, hidden-structure isolation/unhide, drag-across-tools/cursors/label-enter/chain-hysteresis, chem-stereo-smarts-transforms parity, alignment-guides/edge-zoom/lcms/themes, smart-arrow-placement, persistence & hygiene checks green');
} finally {
  await browser.close();
  server.close();
}
