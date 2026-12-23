// Bedient de geïnstalleerde app via de echte WebView2.
import { chromium } from 'playwright-core';
import { existsSync } from 'node:fs';

const clip = process.argv[2];
let browser;
for (let i = 0; i < 40 && !browser; i++) {
  browser = await chromium.connectOverCDP('http://127.0.0.1:9222').catch(() => new Promise(r => setTimeout(r, 500)));
}
if (!browser) throw new Error('venster komt niet op');
// De verbinding kan er eerder zijn dan het venster.
const page = browser.contexts()[0].pages()[0] ?? await browser.contexts()[0].waitForEvent('page', { timeout: 20000 });
const errors = [];
page.on('pageerror', e => errors.push(e.message));
page.on('console', m => m.type() === 'error' && errors.push(m.text()));
await page.waitForSelector('.formats input', { state: 'attached' });
console.log('opslaan in:', await page.textContent('#folder'));

await page.click('#go');
if (!(await page.textContent('#error')).includes('Plak een')) throw new Error('foutmelding ontbreekt');
for (const format of ['mp3', 'mp4']) {
  // Slepen gaat via het besturingssysteem; geef het bestand daarom als sleepgebeurtenis van Tauri.
  await page.evaluate(path => window.__TAURI__.event.emit('tauri://drag-drop', { paths: [path], position: { x: 1, y: 1 } }), clip);
  await page.waitForFunction(() => document.querySelector('#fileName').textContent === 'clip.mkv');
  await page.click(`.formats label:has(input[value=${format}])`);
  await page.click('#go');
  await page.waitForFunction(() => document.querySelector('#fileName').textContent !== 'clip.mkv');
}
await page.fill('#url', 'https://youtu.be/jNQXAC9IVRw');
await page.click('.formats label:has(input[value=mp3])');
await page.click('#go');

const list = () => page.evaluate(() => window.__TAURI__.core.invoke('list_jobs'));
let jobs;
for (let i = 0; i < 150; i++) {
  jobs = await list();
  if (jobs.length === 3 && jobs.every(j => ['klaar', 'mislukt'].includes(j.state))) break;
  await new Promise(r => setTimeout(r, 1000));
}
await page.waitForTimeout(800);
await page.screenshot({ path: 'app.png', fullPage: true });
console.table(jobs.map(({ title, format, state, size, error, output }) => ({ title, format, state, size, error, output })));
if (errors.length) throw new Error(errors.join('\n'));
// YouTube weigert datacenters soms; dat telt daarom niet als fout.
if (!jobs.slice(0, 2).every(j => j.state === 'klaar' && existsSync(j.output))) throw new Error('omzetten mislukt');

// Laat iets lopen, zodat blijkt dat afsluiten ook dat stopt.
await page.evaluate(() => window.__TAURI__.core.invoke('start', { url: 'https://youtu.be/jNQXAC9IVRw', file: null, format: 'mp4', height: 1080, bitrate: 0, folder: document.querySelector('#folder').textContent }));
await page.waitForTimeout(1000);
process.exit(0); // alleen de verbinding verbreken, de app blijft open
