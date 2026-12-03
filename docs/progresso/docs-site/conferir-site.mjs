// Serve site/ em 127.0.0.1:<porta> e confere no Obscura (CDP): imagens quebradas, rolagem lateral, recursos externos.
import { pathToFileURL } from 'node:url';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
const [pwDir, porta, portaCdp, raizSite, saida] = process.argv.slice(2);
const { chromium } = (await import(pathToFileURL(path.join(pwDir, 'index.js')).href)).default;
const tipos = { '.html': 'text/html; charset=utf-8', '.css': 'text/css', '.webp': 'image/webp', '.svg': 'image/svg+xml' };
const srv = http.createServer((q, r) => {
  let u = decodeURIComponent(q.url.split('?')[0]); if (u.endsWith('/')) u += 'index.html';
  const f = path.join(raizSite, u);
  if (!f.startsWith(raizSite) || !fs.existsSync(f)) { r.writeHead(404); r.end('404'); console.log('404', u); return; }
  r.writeHead(200, { 'Content-Type': tipos[path.extname(f)] || 'application/octet-stream' }); r.end(fs.readFileSync(f));
});
await new Promise((ok) => srv.listen(Number(porta), '127.0.0.1', ok));
const browser = await chromium.connectOverCDP(`http://127.0.0.1:${portaCdp}`);
const context = browser.contexts()[0] || await browser.newContext();
let falhas = 0;
for (const [nome, w, h] of [['desktop', 1366, 900], ['celular', 390, 844]]) {
  const page = await context.newPage();
  await page.setViewportSize({ width: w, height: h });
  const erros = []; const reqs = [];
  page.on('console', (m) => { if (m.type() === 'error') erros.push(m.text()); });
  page.on('pageerror', (e) => erros.push(String(e)));
  page.on('request', (q) => reqs.push(q.url()));
  await page.goto(`http://127.0.0.1:${porta}/`);
  await page.waitForTimeout(800);
  const cdp = await context.newCDPSession(page);
  const shot = await cdp.send('Page.captureScreenshot', { format: 'png' });
  fs.writeFileSync(path.join(saida, `site-${nome}.png`), Buffer.from(shot.data, 'base64'));
  // rola até cada imagem (as lazy carregam) e confere
  const n = await page.evaluate(() => document.images.length);
  for (let i = 0; i < n; i++) { await page.evaluate((k) => document.images[k].scrollIntoView(), i); await page.waitForTimeout(300); }
  await page.waitForTimeout(800);
  const imgs = await page.evaluate(async () => Promise.all([...document.images].map(async (im) => {
    const src = im.currentSrc || im.src;
    let status = 0, bytes = 0;
    try { const r = await fetch(src); status = r.status; bytes = (await r.arrayBuffer()).byteLength; } catch (e) { status = -1; }
    return { src: src.replace(location.origin, ''), completo: im.complete, largura: im.naturalWidth, status, bytes, lazy: im.loading };
  })));
  const medidas = await page.evaluate(() => ({ scrollW: document.documentElement.scrollWidth, clientW: document.documentElement.clientWidth, innerW: innerWidth, bodyW: document.body.scrollWidth }));
  const largos = await page.evaluate(() => [...document.querySelectorAll('body *')].filter((e) => e.getBoundingClientRect().right > innerWidth + 1 && !e.closest('pre')).slice(0, 8).map((e) => `${e.tagName}.${e.className} right=${Math.round(e.getBoundingClientRect().right)}`));
  const externos = reqs.filter((u) => !u.startsWith(`http://127.0.0.1:${porta}/`) && !u.startsWith('data:'));
  const quebradas = imgs.filter((x) => x.status !== 200 || x.bytes === 0 || (x.completo && x.largura === 0));
  console.log(`== ${nome} ${w}px: ${n} imagens, quebradas ${quebradas.length}, scrollWidth ${medidas.scrollW} / largura ${medidas.clientW}, externos ${externos.length}, erros ${erros.length}`);
  for (const x of imgs) console.log('   ', JSON.stringify(x));
  if (largos.length) console.log('   além da largura:', largos.join(' | '));
  const altura = await page.evaluate(() => document.documentElement.scrollHeight);
  console.log('   altura', altura);
  for (let y = h, k = 1; y < altura && k <= 8; y += h, k++) {
    await page.evaluate((yy) => window.scrollTo(0, yy), y); await page.waitForTimeout(250);
    const sh = await cdp.send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(path.join(saida, `site-${nome}-${k}.png`), Buffer.from(sh.data, 'base64'));
  }
  if (quebradas.length || medidas.scrollW > medidas.clientW || externos.length || erros.length) falhas++;
  if (erros.length) console.log('   erros:', erros.join(' | '));
  await page.close();
}
await browser.close().catch(() => {});
srv.close();
console.log(falhas ? `FALHA em ${falhas} vista(s)` : 'OK nas duas vistas');
process.exit(falhas ? 1 : 0);
