// Prints e GIFs da GUI para o README, num Chromium headless (nenhuma janela abre na tela).
// A página é a mesma de gui/ui; o `window.ipc` do wry vira uma ponte para um `regolith-api` de verdade,
// rodando no ambiente de demonstração que o gui-shots.sh monta (HOME falso, projetos inventados).
//   node gui-shots.mjs <pasta ui> <regolith-api> <saída png> <saída gif>
// Precisa do pacote `playwright` (PLAYWRIGHT_DIR=<pasta node_modules/playwright>) e de ffmpeg.
import { spawn, execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { createInterface } from 'node:readline';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';

const [uiDir, apiBin, pngDir, gifDir] = process.argv.slice(2);
const require = createRequire(join(process.env.PLAYWRIGHT_DIR || process.cwd(), 'index.js'));
const { chromium } = require(process.env.PLAYWRIGHT_DIR || 'playwright');
const MIME = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.svg': 'image/svg+xml' };
const W = 1440, H = 900, SCALE = 1;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const api = spawn(apiBin, [], { stdio: ['pipe', 'pipe', 'inherit'] });
// CHROMIUM=<executável> usa um chromium já baixado quando a versão do playwright não bate
const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
let page = null;
createInterface({ input: api.stdout }).on('line', (line) => {
  // o nome da máquina e o usuário de quem roda o script não aparecem no print
  line = line.replace(/"host":"[^"]*"/, '"host":"arch"').replace(/"user":"[^"]*"/, '"user":"ana"');
  page?.evaluate(`window.__rx&&window.__rx(${line})`).catch(() => {});
});

// abre a GUI numa aba nova (com `video`, a aba inteira é gravada) e espera conectar no regolith-api
async function open(video) {
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: SCALE, ...(video ? { recordVideo: { dir: video, size: { width: W, height: H } } } : {}) });
  const p = await ctx.newPage();
  p.on('pageerror', (e) => console.error('  página:', e.message));
  await p.route('http://app.localhost/**', (route) => {
    const path = new URL(route.request().url()).pathname.slice(1) || 'index.html';
    try {
      route.fulfill({ body: readFileSync(join(uiDir, path)), contentType: MIME[extname(path)] || 'application/octet-stream' });
    } catch {
      route.fulfill({ status: 404, body: '' });
    }
  });
  // a casca do wry: linhas sem @ vão para o regolith-api; @host responde o estado da janela; o resto (arrastar, minimizar) não se aplica
  await p.exposeBinding('__toApi', (_, msg) => {
    if (msg === '@host') p.evaluate('window.__host&&window.__host({"on_top":false,"background":false,"autostart":false,"start_hidden":false,"pause_hidden":false})').catch(() => {});
    else if (!msg.startsWith('@')) api.stdin.write(msg + '\n');
  });
  await p.addInitScript(() => {
    window.ipc = { postMessage: (m) => window.__toApi(m) };
    localStorage.setItem('regolith.mode', 'info');
  });
  page = p;
  await p.goto('http://app.localhost/index.html#home');
  await p.waitForFunction(() => document.querySelector('#conn.on'), null, { timeout: 15000 });
  // no GIF o fundo fica parado: os blobs mudam todos os pixels de todo quadro e o arquivo triplica
  if (video) await p.addStyleTag({ content: '.blob { animation: none !important; }' });
  return { ctx, p };
}

const go = async (view, wait = 1800) => {
  await page.evaluate((v) => R.go(v), view);
  await sleep(wait);
};
const shot = async (name) => {
  await page.screenshot({ path: join(pngDir, `${name}.png`) });
  console.log(`  ${name}.png`);
};
const gif = (video, name, from) => {
  execFileSync('ffmpeg', ['-loglevel', 'error', '-y', '-ss', String(from), '-i', video,
    '-vf', 'fps=12,scale=880:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full:max_colors=128[p];[b][p]paletteuse=dither=none:diff_mode=rectangle',
    join(gifDir, `${name}.gif`)]);
  console.log(`  ${name}.gif`);
};

await open(null);
// sobe os sistemas de demonstração pra tela não ficar toda vermelha
await page.evaluate(async () => {
  const list = await R.rpc('systems');
  for (const x of list.slice(0, 2)) await R.rpc('system_start', { project: x.project, id: x.id }).catch(() => {});
});
await sleep(2500);

const only = process.env.ONLY ? process.env.ONLY.split(',') : null;
const want = (n) => !only || only.includes(n);

if (want('shots')) {
  await go('settings', 600); // a saudação só pega o nome depois que o settings chega
  for (const v of ['home', 'systems', 'gpu', 'smith', 'ssh', 'themes']) {
    await go(v, 2200);
    await shot(`gui-${v}`);
  }
  await go('wtf', 6000); // espera o painel Serviços checar as URLs
  await shot('gui-wtf');
  await go('calc', 800);
  for (const l of ['2^10 + sqrt(144)', 'x = 42', 'x * 1.5', '0xff + 0b1010']) {
    await page.keyboard.type(l, { delay: 25 });
    await page.keyboard.press('Enter');
    await sleep(200);
  }
  await shot('gui-calc');
  await go('home', 1200);
  await page.keyboard.press('Control+k');
  await sleep(400);
  await page.keyboard.type('ac', { delay: 120 });
  await sleep(900);
  await shot('gui-paleta');
  await page.keyboard.press('Escape');
}
if (want('gif')) {
  await page.context().close();
  const dir = mkdtempSync(join(tmpdir(), 'regolith-video-'));
  const t0 = Date.now();
  const { ctx, p } = await open(dir);
  await go('settings', 300);
  await go('home', 1500);
  const from = (Date.now() - t0) / 1000 - 1.2;
  for (const v of ['systems', 'smith', 'wtf']) await go(v, 2000);
  // troca de tema clicando nos cards: a GUI inteira repinta a partir do clique
  await go('themes', 1400);
  for (const t of ['Dracula', 'Gruvbox Dark', 'Catppuccin Mocha', 'Mono Indigo']) {
    await p.getByText(t, { exact: true }).first().click().catch((e) => console.error('  tema', t, e.message));
    await sleep(1500);
  }
  await go('home', 900);
  await p.keyboard.press('Control+k');
  await sleep(500);
  await p.keyboard.type('ac', { delay: 160 });
  await sleep(1400);
  await p.keyboard.press('Escape');
  await sleep(600);
  const video = await p.video().path();
  await ctx.close();
  gif(video, 'gui', from.toFixed(2));
  rmSync(dir, { recursive: true, force: true });
}

await browser.close();
api.stdin.end();
api.kill();
