import fs from "node:fs";
import path from "node:path";

const targets = await (await fetch("http://127.0.0.1:9444/json")).json();
const target = targets.find((t) => t.url.includes("plugin.localhost"));
if (!target) throw new Error("plugin target not found");
const ws = new WebSocket(target.webSocketDebuggerUrl);
let id = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    pending.get(msg.id)(msg);
    pending.delete(msg.id);
  }
};
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = reject;
});
const send = (method, params = {}) =>
  new Promise((resolve) => {
    const n = ++id;
    pending.set(n, resolve);
    ws.send(JSON.stringify({ id: n, method, params }));
  });

const expression = String.raw`
(async () => {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const button = (text) => [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === text);
  const click = async (text) => { const b = button(text); if (!b) throw new Error('missing button ' + text); b.click(); await sleep(120); };
  const type = async (value) => {
    const ta = document.querySelector('textarea');
    if (!ta) throw new Error('textarea missing');
    ta.value = value;
    ta.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(260);
  };
  const setRange = async (index, value) => {
    const el = document.querySelectorAll('input[type=range]')[index];
    el.value = String(value);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(120);
  };
  const setColor = async (index, value) => {
    const el = document.querySelectorAll('input[type=color]')[index];
    el.value = value;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    await sleep(120);
  };
  const style = async (name) => {
    if (name === 'default') {
      await click('方块'); await click('方形'); await setRange(0, 4);
      await setColor(0, '#000000'); await setColor(1, '#ffffff');
    } else if (name === 'dots') {
      await click('圆点'); await click('圆角');
      await setRange(0, 4); await setColor(0, '#000000'); await setColor(1, '#ffffff');
    } else if (name === 'margin2') {
      await click('方块'); await click('方形'); await setRange(0, 2);
      await setColor(0, '#000000'); await setColor(1, '#ffffff');
    } else if (name === 'roundedTeal') {
      await click('圆角'); await click('圆角'); await setRange(0, 4);
      await setColor(0, '#0f766e'); await setColor(1, '#ffffff');
    } else if (name === 'eccH') {
      await click('方块'); await click('方形'); await setRange(0, 4);
      await setColor(0, '#000000'); await setColor(1, '#ffffff');
      await click('H');
    }
    await sleep(450);
    const img = document.querySelector('img.code');
    if (!img) throw new Error('preview img missing');
    const prefix = 'data:image/svg+xml;base64,';
    if (!img.src.startsWith(prefix)) throw new Error('unexpected src ' + img.src.slice(0, 30));
    return img.src.slice(prefix.length);
  };
  await click('生成');
  const payloads = [
    '中文短文本',
    '中文 + emoji 😀 + URL https://example.com/二维码',
    'WIFI:T:WPA;S:Kitova;P:test1234;;',
    'BEGIN:VCARD\nVERSION:3.0\nFN:张三\nTEL:13800138000\nEND:VCARD',
    'https://example.com/qr-acceptance?x=1',
    '长中文'.repeat(130),
    '1234567890'.repeat(70),
    'Kitova QR acceptance',
    'A',
    '可扫码验收中文段落'.repeat(13),
  ];
  const styles = ['default', 'dots', 'margin2', 'roundedTeal', 'eccH'];
  const out = [];
  for (let i = 0; i < payloads.length; i++) {
    await type(payloads[i]);
    for (const name of styles) {
      out.push({ i, style: name, text: payloads[i], svg: await style(name) });
    }
  }
  return out;
})()
`;
const res = await send("Runtime.evaluate", {
  expression,
  awaitPromise: true,
  returnByValue: true,
});
const value = res.result?.result?.value;
if (!value) {
  console.error(JSON.stringify(res, null, 2));
  process.exit(1);
}
const dir = path.resolve("target", "plugin-acceptance");
fs.mkdirSync(dir, { recursive: true });
for (const item of value) {
  const file = path.join(dir, `qr-${String(item.i).padStart(2, "0")}-${item.style}.svg`);
  fs.writeFileSync(file, Buffer.from(item.svg, "base64"));
}
fs.writeFileSync(
  path.join(dir, "manifest.json"),
  JSON.stringify(
    value.map(({ i, style, text }) => ({ i, style, text })),
    null,
    2,
  ) + "\n",
);
console.log(`wrote ${value.length} SVG files to ${dir}`);
ws.close();
