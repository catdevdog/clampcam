// 모든 화면을 그려 접근성과 넘침을 검사하고, 누르면 맞는 명령이 나가는지 확인함.
// 사용: node test/screens.mjs  (먼저 npm run build). 그림은 test/out에 남음.
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
import { chromium } from 'playwright-core';

const here = import.meta.dirname;
const dist = join(here, '../dist');
const out = join(here, 'out');
const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8');
const { security } = JSON.parse(readFileSync(join(here, '../src-tauri/tauri.conf.json'))).app;
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.ttf': 'font/ttf' };
const server = createServer((request, response) => {
  if (request.url === '/favicon.ico') return response.writeHead(204).end();
  const file = join(dist, request.url === '/' ? 'index.html' : request.url);
  if (!file.startsWith(dist) || !existsSync(file)) return response.writeHead(404).end();
  response.writeHead(200, { 'content-type': TYPES[extname(file)], 'content-security-policy': security.csp });
  response.end(readFileSync(file));
});
await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
const url = `http://127.0.0.1:${server.address().port}/`;

const local = process.env.CHROMIUM ?? '/opt/pw-browsers/chromium';
const browser = await chromium.launch(existsSync(local) ? { executablePath: local } : { channel: 'chrome' });

// 보낼 상태

const lens = (id, more) => ({
  id, facing: id, zoom_min: 0.6, zoom_max: 10, max_fps: 60, torch: true,
  ev_min: -2, ev_max: 2, focus_lock: true, wb_lock: true, ...more,
});
const base = {
  version: '0.3.0', camera: 'ready', phase: 'searching', link: null, usb: null, wifi: null, stream: null,
  on: true, since: null, phones: [], qr: null, download: 'idle',
  settings: { width: 1920, height: 1080, fps: 30, mbps: 8, auto: true, mirror: false, upside_down: false },
};
const issue = (code, more) => ({ code, phone: null, detail: null, devices: [], ...more });
const phone = { phone: 'Galaxy S24' };
const streaming = {
  streaming: true, lens: 'back', width: 1920, height: 1080, fps: 30,
  zoom: 1, ev: 0, focus_lock: false, wb_lock: false, torch: false,
};
const link = {
  phone: 'Galaxy S24', route: 'cable', internet: false, state: streaming, battery: { level: 82, charging: true },
  lenses: [lens('back'), lens('front', { torch: false, focus_lock: false, max_fps: 30 })],
};
const linked = { ...base, phase: 'linked', link };
const live = () => ({ ...linked, since: Date.now() - 724_000 });
const none = { usb: issue('no_device'), wifi: issue('none_registered') };
const known = { phones: [{ id: 'a1', name: 'Galaxy S24' }] };

// 등록용 코드와 크기가 같은 그림.
const qr = (() => {
  let path = '';
  let n = 7;
  for (let y = 0; y < 37; y++) for (let x = 0; x < 37; x++) {
    n = (n * 1103515245 + 12345) % 2147483648;
    const corner = (x < 7 || x > 29) && y < 7 || x < 7 && y > 29;
    if (corner ? [0, 6].includes(x % 30) || [0, 6].includes(y % 30) || x % 30 > 1 && x % 30 < 5 && y % 30 > 1 && y % 30 < 5 : (n >> 16) % 2) path += `M${x} ${y}h1v1h-1z`;
  }
  return { size: 37, path };
})();

const SCREENS = {
  'connect': { ...base, ...none, qr },
  'connect-known': { ...base, ...known, usb: issue('no_device'), wifi: issue('not_found', phone), qr },
  'connect-tools': { ...base, ...none, usb: issue('adb_missing'), qr },
  'connect-forgotten': { ...base, ...known, usb: issue('debugging_off', phone), wifi: issue('not_registered', phone), qr },
  'camera-missing': { ...base, ...none, camera: 'missing' },
  'camera-denied': { ...base, ...none, camera: 'denied' },
  'camera-unsupported': { ...base, ...none, camera: 'unsupported' },
  'camera-failed': { ...base, ...none, camera: { failed: '0xC00D36B2' } },
  'tether': { ...base, usb: issue('debugging_off', phone), qr },
  'allow': { ...base, usb: issue('unauthorized', phone) },
  'debugging': { ...base, usb: issue('debugging_off', phone) },
  'app-missing': { ...base, usb: issue('app_missing', phone) },
  'several': { ...base, usb: issue('several', { devices: [{ serial: 'R5CX10ABCDE', name: 'Galaxy S24' }, { serial: '0A1B2C3D', name: 'Pixel 8' }] }) },
  'camera-in-use': { ...base, stream: issue('camera_in_use') },
  'unknown': { ...base, usb: issue('adb_failed', { detail: "adb: error: cannot connect to daemon" }) },
  'live': live(),
  'live-wifi-front': { ...live(), link: { ...link, route: 'wifi', battery: { level: 9, charging: false }, state: { ...streaming, lens: 'front', zoom: 2.4, ev: -0.6, wb_lock: true } } },
  'live-tether': { ...live(), link: { ...link, route: 'tether', internet: true } },
  'preview': { ...linked, on: false },
  'preview-no-camera': { ...linked, camera: 'unsupported' },
  'opening': { ...linked, link: { ...link, state: null, battery: null } },
  'lost': { ...live(), phase: 'lost' },
  'stopped': { ...linked, phase: 'stopped' },
  'settings': { ...linked, ...known, settings: { ...base.settings, fps: 60 }, link: { ...link, state: { ...streaming, lens: 'front' } } },
};
/** 그림을 찍기 전에 누를 것. */
const FIRST = {
  'camera-unsupported': null,
  'tether': async (page) => page.locator('.actions button').first().click(),
  'preview-no-camera': async (page) => page.locator('.actions button').last().click(),
  'settings': async (page) => page.locator('header button').click(),
};

const problems = [];

async function open(options = {}) {
  const context = await browser.newContext({
    viewport: { width: 1120, height: 780 }, locale: 'ko-KR', permissions: ['clipboard-write'], ...options,
  });
  const page = await context.newPage();
  page.on('pageerror', (e) => problems.push(`${options.name ?? ''} 오류: ${e.message}`));
  page.on('console', (m) => m.type() === 'error' && problems.push(`${options.name ?? ''} 콘솔: ${m.text()}`));
  await page.addInitScript({ path: join(here, 'fake.js') });
  await page.goto(url);
  await page.waitForFunction(() => window.calls.some((c) => c.command === 'watch'));
  const show = (view) => page.evaluate((v) => window.push('watch', { t: 'view', view: v }), view);
  const tick = () => page.evaluate(() => window.push('watch', { t: 'tick', fps: 30, mbps: 8, latency: 84.4 }));
  const picture = () =>
    page.evaluate(() => {
      const send = (...bytes) => window.push('preview', new Uint8Array(bytes).buffer);
      send(0, 0, 0, 0, 1, 0x67, 0x64, 0, 0x28, 0, 0, 0, 1, 0x68);
      send(1, 0, 0, 0, 1, 0x65);
    });
  const calls = (command) => page.evaluate((c) => window.calls.filter((x) => x.command === c).map((x) => x.args), command);
  return { page, show, tick, picture, calls, close: () => context.close() };
}

/** 화면 밖으로 나가거나 잘린 글자. */
const clipped = () => {
  const found = [];
  const root = document.documentElement;
  if (root.scrollWidth > root.clientWidth || root.scrollHeight > root.clientHeight) found.push('창 전체가 밀림');
  for (const e of document.querySelectorAll('button, h1, h2, p, span, strong, label, li, output')) {
    if (e.closest('.hidden, .phone, [aria-hidden=true]') || !e.checkVisibility()) continue;
    if (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline') found.push(`넘침: ${e.textContent.trim()}`);
    // 버튼 글자는 한 줄이어야 함.
    if (e.tagName === 'BUTTON' && !e.closest('header') && e.getBoundingClientRect().height > 60) found.push(`두 줄 버튼: ${e.textContent.trim()}`);
  }
  return found;
};

/** Tab만 눌러서 닿지 않거나, 닿아도 화면 밖에 있거나, 어디인지 보이지 않는 것. */
async function unreachable(page) {
  const count = await page.evaluate(() => {
    const all = (document.querySelector('dialog[open]') ?? document).querySelectorAll('button, input');
    const usable = [...all].filter((e) => !e.disabled && e.checkVisibility());
    for (const e of usable) e.dataset.left = '';
    return usable.length;
  });
  const hidden = [];
  for (let i = 0; i < count + 2; i++) {
    await page.keyboard.press('Tab');
    const bad = await page.evaluate(() => {
      const e = document.activeElement;
      if (!('left' in e.dataset)) return null;
      delete e.dataset.left;
      const { top, bottom } = e.getBoundingClientRect();
      // 슬라이더는 손잡이에 테두리가 생김.
      const marked = e.type === 'range' || getComputedStyle(e).outlineStyle !== 'none';
      return top < -1 || bottom > innerHeight + 1 || !marked ? e.textContent.trim() || e.id : null;
    });
    if (bad) hidden.push(`Tab으로 가도 보이지 않음: ${bad}`);
  }
  const left = await page.evaluate(() => [...document.querySelectorAll('[data-left]')].map((e) => e.textContent.trim() || e.id));
  return [...hidden, ...left.map((l) => `Tab으로 닿지 않음: ${l}`)];
}

async function look(options, folder) {
  const s = await open(options);
  await s.page.evaluate(axe);
  for (const [name, view] of Object.entries(SCREENS)) {
    // 이전 화면에서 고른 것이 남지 않게 함.
    await s.page.reload();
    await s.page.waitForFunction(() => window.calls.some((c) => c.command === 'watch'));
    await s.page.evaluate(axe);
    await s.show(view);
    await FIRST[name]?.(s.page);
    if (view.link) {
      await s.tick();
      if (name !== 'opening' && name !== 'settings') await s.picture();
    }
    await s.page.evaluate(() => document.fonts.ready);
    await s.page.waitForTimeout(60);
    const where = `${folder}/${name}`;
    await s.page.screenshot({ path: join(out, `${folder}-${name}.png`) });
    for (const p of await s.page.evaluate(clipped)) problems.push(`${where}: ${p}`);
    const { violations } = await s.page.evaluate(() =>
      window.axe.run(document, { runOnly: ['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa', 'best-practice'] }),
    );
    for (const v of violations) {
      // 창 앱이라 웹 페이지의 구역 규칙은 맞지 않음.
      if (['region', 'landmark-one-main'].includes(v.id)) continue;
      problems.push(`${where}: ${v.id} ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`);
    }
    for (const p of await unreachable(s.page)) problems.push(`${where}: ${p}`);
  }
  await s.close();
}

// 동작

const TESTS = {
  async '연결 화면을 열면 등록 코드를 만들고 벗어나면 멈춤'(s) {
    await s.show(SCREENS.connect);
    await s.page.getByRole('img', { name: '폰에서 스캔할 등록용 QR 코드' }).waitFor();
    await s.show(live());
    await s.page.getByText('송출 중', { exact: true }).waitFor();
    assert.deepEqual(await s.calls('pair'), [{ on: true }, { on: false }]);
  },
  async '키보드만으로 IP 연결'(s) {
    await s.page.evaluate(() => (window.answers.connect_to = () => Promise.reject('not_scanned')));
    await s.show(SCREENS.connect);
    await s.page.getByRole('button', { name: 'IP로 연결' }).focus();
    await s.page.keyboard.press('Enter');
    await s.page.keyboard.type('192.168.0.12');
    await s.page.keyboard.press('Enter');
    await s.page.getByRole('alert').filter({ hasText: 'QR 코드를 먼저 스캔하세요' }).waitFor();
    assert.deepEqual(await s.calls('connect_to'), [{ address: '192.168.0.12' }]);
    await s.page.keyboard.press('Escape');
    await s.page.getByRole('dialog').waitFor({ state: 'detached' });
    assert.equal(await s.page.evaluate(() => document.activeElement.textContent), 'IP로 연결');
  },
  async '케이블 문제를 두고 Wi-Fi로 연결'(s) {
    await s.show(SCREENS.allow);
    await s.page.getByRole('button', { name: '허용 창 다시 띄우기' }).click();
    assert.equal((await s.calls('ask_again')).length, 1);
    await s.page.getByRole('button', { name: '케이블 없이 연결' }).click();
    await s.page.getByRole('heading', { name: '폰을 연결하세요' }).waitFor();
    await s.page.getByRole('button', { name: '해결 방법' }).click();
    await s.page.getByRole('heading', { name: '폰 화면에서 USB 디버깅을 허용하세요' }).waitFor();
    // 케이블을 뽑았다가 다시 꽂으면 다시 알림.
    await s.page.getByRole('button', { name: '케이블 없이 연결' }).click();
    await s.show(SCREENS.connect);
    await s.show(SCREENS.allow);
    await s.page.getByRole('heading', { name: '폰 화면에서 USB 디버깅을 허용하세요' }).waitFor();
  },
  async '등록한 폰을 충전만 할 때는 화면을 막지 않음'(s) {
    await s.show(SCREENS['connect-forgotten']);
    await s.page.getByRole('heading', { name: '폰을 연결하세요' }).waitFor();
    await s.page.getByRole('button', { name: '해결 방법' }).click();
    await s.page.getByRole('heading', { name: '폰에서 USB 디버깅을 켜세요' }).waitFor();
  },
  async '여러 폰 가운데 고름'(s) {
    await s.show(SCREENS.several);
    await s.page.getByRole('button', { name: 'Pixel 8' }).click();
    assert.deepEqual(await s.calls('pick'), [{ serial: '0A1B2C3D' }]);
  },
  async '카메라 등록을 거절하면 알림'(s) {
    await s.page.evaluate(() => (window.answers.install = () => Promise.reject('refused')));
    await s.show(SCREENS['camera-missing']);
    await s.page.getByRole('button', { name: '카메라 등록' }).click();
    await s.page.getByRole('alert').filter({ hasText: '관리자 권한을 받지 못했습니다' }).waitFor();
    await s.page.getByRole('button', { name: '나중에' }).click();
    await s.page.getByRole('heading', { name: '폰을 연결하세요' }).waitFor();
    await s.show({ ...linked, camera: 'missing' });
    await s.page.getByRole('button', { name: '카메라 등록' }).click();
    await s.page.getByRole('heading', { name: '카메라를 Windows에 등록하세요' }).waitFor();
  },
  async '송출 화면의 조작'(s) {
    await s.show(live());
    await s.picture();
    await s.page.waitForFunction(() => document.querySelector('canvas').width === 1280);
    assert.equal(await s.page.evaluate(() => window.codec), 'avc1.640028');
    const press = (name) => s.page.getByRole('button', { name, exact: true }).click();
    await press('전면');
    await press('좌우 반전');
    await press('초점 고정');
    await press('플래시');
    await press('송출 중지');
    assert.deepEqual(await s.calls('lens'), [{ id: 'front' }]);
    assert.deepEqual(await s.calls('change_settings'), [{ settings: { ...base.settings, mirror: true } }]);
    assert.deepEqual(await s.calls('adjust'), [{ set: { focus_lock: true } }, { set: { torch: true } }]);
    assert.deepEqual(await s.calls('switch'), [{ on: false }]);
  },
  async '배터리 잔량과 충전 여부'(s) {
    const show = (battery) => s.show({ ...linked, link: { ...link, battery } });
    const shown = s.page.getByRole('img', { name: /배터리/ });
    await show({ level: 100, charging: true });
    await s.page.getByRole('img', { name: '배터리 100%, 충전 중' }).waitFor();
    await show({ level: 7, charging: false });
    await s.page.getByRole('img', { name: '배터리 7%', exact: true }).waitFor();
    assert.equal((await shown.textContent()).trim(), '7%');
    // 끊긴 동안에는 지금 값을 모름.
    await s.show({ ...linked, phase: 'lost' });
    await shown.waitFor({ state: 'detached' });
    // 알려 주지 않는 예전 폰 앱.
    await show(null);
    await s.page.getByText('USB로 연결됨').waitFor();
    assert.equal(await shown.count(), 0);
  },
  async '폰이 못 하는 조작은 보이지 않음'(s) {
    await s.show(SCREENS['live-wifi-front']);
    await s.page.getByRole('button', { name: '색감 고정' }).waitFor();
    assert.equal(await s.page.getByRole('button', { name: '플래시' }).count(), 0);
    assert.equal(await s.page.getByRole('button', { name: '초점 고정' }).count(), 0);
  },
  async '슬라이더를 빨리 움직이면 마지막 값만 이어서 보냄'(s) {
    await s.page.evaluate(() => (window.answers.adjust = () => new Promise((done) => setTimeout(done, 40))));
    await s.show(live());
    const zoom = s.page.getByRole('slider', { name: '줌' });
    const track = await zoom.boundingBox();
    await s.page.mouse.move(track.x + 40, track.y + 22);
    await s.page.mouse.down();
    for (let x = 40; x <= 180; x += 2) await s.page.mouse.move(track.x + x, track.y + 22);
    // 끄는 동안 늦게 온 값에 손잡이가 끌려가지 않아야 함.
    const held = await zoom.inputValue();
    await s.show(live());
    assert.equal(await zoom.inputValue(), held);
    await s.page.mouse.up();
    await s.page.waitForTimeout(150);
    const zooms = (await s.calls('adjust')).map((a) => a.set.zoom);
    assert.ok(zooms.length < 40, `${zooms.length}번 보냄`);
    assert.ok(Math.abs(Math.log2(zooms.at(-1)) - Number(held)) < 0.001);
  },
  async '방향키로 노출 조절'(s) {
    await s.show(live());
    await s.page.evaluate((view) => {
      window.answers.adjust = ({ set }) => {
        Object.assign(view.link.state, set);
        window.push('watch', { t: 'view', view: structuredClone(view) });
      };
    }, live());
    await s.page.getByRole('slider', { name: '노출' }).focus();
    await s.page.keyboard.press('ArrowRight');
    assert.ok(Math.abs((await s.calls('adjust'))[0].set.ev - 0.1) < 1e-6);
    assert.equal(await s.page.getByRole('slider', { name: '노출' }).getAttribute('aria-valuetext'), '+0.1 EV');
  },
  async '화면이 가려지면 영상을 받지 않음'(s) {
    await s.show(live());
    const hide = (hidden) =>
      s.page.evaluate((h) => {
        Object.defineProperty(document, 'hidden', { value: h, configurable: true });
        document.dispatchEvent(new Event('visibilitychange'));
      }, hidden);
    const closed = (await s.calls('close_preview')).length;
    await hide(true);
    assert.equal((await s.calls('close_preview')).length, closed + 1);
    await hide(false);
    assert.equal((await s.calls('preview')).length, 2);
  },
  async '폰에서 중지하면 다시 시작할 수 있음'(s) {
    await s.show(SCREENS.stopped);
    await s.page.getByRole('button', { name: '다시 시작' }).click();
    assert.equal((await s.calls('retry')).length, 1);
  },
  async '송출 중에 닫으면 물어봄'(s) {
    await s.show(live());
    await s.page.evaluate(() => window.push('watch', { t: 'closing' }));
    await s.page.keyboard.press('Escape');
    // 창이 사라진 뒤에 닫힘 이벤트가 따로 옴.
    await s.page.waitForFunction(() => window.calls.some((c) => c.command === 'closing'));
    await s.page.evaluate(() => window.push('watch', { t: 'closing' }));
    await s.page.getByRole('button', { name: '끝내기' }).click();
    assert.deepEqual(await s.calls('closing'), [{ quit: false }, { quit: true }]);
  },
  async '설정을 바꾸고 폰을 등록하고 지움'(s) {
    await s.show({ ...linked, ...known });
    await s.page.getByRole('button', { name: '설정' }).click();
    await s.page.getByRole('button', { name: '1280×720' }).click();
    await s.page.getByRole('checkbox', { name: '폰이 연결되면 바로 송출' }).click();
    const saved = (await s.calls('change_settings')).map((c) => c.settings);
    assert.deepEqual([saved[0].height, saved[1].auto], [720, false]);
    await s.page.getByRole('button', { name: 'Galaxy S24 등록 해제' }).click();
    assert.deepEqual(await s.calls('forget'), [{ id: 'a1' }]);
    await s.page.getByRole('button', { name: '폰 등록' }).click();
    await s.show({ ...linked, ...known, qr });
    await s.page.getByRole('img', { name: /QR/ }).waitFor();
    await s.show({ ...linked, qr, phones: [...known.phones, { id: 'b2', name: 'Pixel 8' }] });
    await s.page.getByRole('img', { name: /QR/ }).waitFor({ state: 'detached' });
    assert.deepEqual(await s.calls('pair'), [{ on: true }, { on: false }]);
    await s.page.keyboard.press('Escape');
    await s.page.getByRole('region', { name: '카메라 조작' }).waitFor();
  },
  async '로그 복사'(s) {
    await s.page.evaluate(() => (window.answers.log = 'Clampcam 0.3.0'));
    await s.show(SCREENS.unknown);
    await s.page.getByRole('button', { name: '로그 복사' }).click();
    await s.page.getByText('복사했습니다', { exact: false }).waitFor();
  },
};

async function behave() {
  await Promise.all(
    Object.entries(TESTS).map(async ([name, test]) => {
      const s = await open({ name });
      s.page.setDefaultTimeout(5000);
      try {
        await test(s);
        console.log(`통과  ${name}`);
      } catch (e) {
        problems.push(`${name}: ${e.message}`);
      }
      await s.close();
    }),
  );
}

await Promise.all([
  look({ name: '한국어' }, 'ko'),
  look({ name: '어두운 화면', colorScheme: 'dark' }, 'dark'),
  look({ name: '영어', locale: 'en-US', viewport: { width: 1200, height: 780 } }, 'en'),
  // 창을 가장 작게 했을 때. 배율 150%인 노트북에서도 이 정도가 됨.
  look({ name: '작은 창', locale: 'en-US', viewport: { width: 720, height: 560 } }, 'small'),
]);
await behave();
await browser.close();
server.close();
console.log(`화면 ${Object.keys(SCREENS).length * 4}개, 동작 ${Object.keys(TESTS).length}개`);
if (problems.length) {
  console.error(`\n문제 ${problems.length}개\n${[...new Set(problems)].join('\n')}`);
  process.exit(1);
}
