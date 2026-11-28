import fs from "node:fs";
import path from "node:path";

const dir = path.resolve("target", "plugin-acceptance");
const files = fs
  .readdirSync(dir)
  .filter((f) => f.endsWith(".svg"))
  .sort();
const svgs = files.map((f) => fs.readFileSync(path.join(dir, f)).toString("base64"));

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

const expression = `(async()=>{
  const svgs=${JSON.stringify(svgs)};
  const out=[];
  for (const b64 of svgs) {
    const img=new Image();
    img.src='data:image/svg+xml;base64,'+b64;
    await img.decode();
    const c=document.createElement('canvas');
    c.width=1024; c.height=1024;
    const ctx=c.getContext('2d');
    ctx.fillStyle='#fff'; ctx.fillRect(0,0,1024,1024);
    ctx.drawImage(img,0,0,1024,1024);
    out.push(c.toDataURL('image/png').split(',')[1]);
  }
  return out;
})()`;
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
for (let i = 0; i < files.length; i++) {
  fs.writeFileSync(
    path.join(dir, files[i].replace(/\.svg$/, ".png")),
    Buffer.from(value[i], "base64"),
  );
}
console.log(`rasterized ${value.length} PNGs`);
ws.close();
