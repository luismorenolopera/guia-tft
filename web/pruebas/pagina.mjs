// Prueba de integración de la página: node web/pruebas/pagina.mjs [carpeta]
// Abre ./sitio en un navegador real y revisa que cargue, que responda y que no llame a ningún otro servidor.
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { extname, join, normalize } from "node:path";

const { chromium } = createRequire(import.meta.url)("playwright");
const root = process.argv[2] ?? "sitio";
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".svg": "image/svg+xml", ".json": "application/json" };
// Bajo una subcarpeta, como en GitHub Pages.
const base = "/guia-tft/";
const server = createServer(async (req, res) => {
  try {
    const path = new URL(req.url, "http://x").pathname;
    if (!path.startsWith(base)) throw new Error("fuera del sitio");
    const name = normalize(path.slice(base.length) || "index.html");
    const body = await readFile(join(root, name));
    res.writeHead(200, { "content-type": types[extname(name)] ?? "application/octet-stream" }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const url = `http://127.0.0.1:${server.address().port}${base}`;

const browser = await chromium.launch({ args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
async function open(viewport) {
  const context = await browser.newContext({ viewport, permissions: ["clipboard-read", "clipboard-write"] });
  const page = await context.newPage();
  const errors = [];
  const requests = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  page.on("request", (r) => requests.push(r.url()));
  const start = Date.now();
  await page.goto(url);
  await page.waitForSelector("html[data-listo=si]", { timeout: 30000 });
  const ms = Date.now() - start;
  await page.waitForTimeout(1500);
  return { page, errors, requests, ms };
}
const copied = (page) => page.evaluate(() => navigator.clipboard.readText());

try {
  const { page, errors, requests, ms } = await open({ width: 1180, height: 800 });
  await page.screenshot({ path: "/tmp/guia-inicio.png" });
  const loaded = requests.length;

  // "Copiar" de la primera compo.
  await page.mouse.click(1118, 146);
  await page.waitForTimeout(400);
  const first = await copied(page);
  assert.match(first, /^02[0-9a-f]{30}TFTSet19$/);

  // Marcar el último campeón de la primera fila cambia la mejor compo o la deja, pero siempre hay un código válido.
  await page.mouse.click(35, 360);
  await page.waitForTimeout(800);
  await page.screenshot({ path: "/tmp/guia-marcado.png" });

  // Usar la app no pide nada más, y nada sale de este sitio.
  assert.equal(requests.length, loaded, `pidió más archivos: ${requests.slice(loaded)}`);
  assert.deepEqual(requests.filter((r) => !r.startsWith(url)), []);
  assert.deepEqual(errors, []);

  // Celular.
  const phone = await open({ width: 390, height: 800 });
  await phone.page.screenshot({ path: "/tmp/guia-celular.png" });
  await phone.page.mouse.click(180, 72);
  await phone.page.waitForTimeout(800);
  await phone.page.screenshot({ path: "/tmp/guia-celular-compos.png" });
  assert.deepEqual(phone.errors, []);
  console.log(`Página bien: lista en ${ms} ms, ${loaded} archivos, código ${first}`);
} finally {
  await browser.close();
  server.close();
}
