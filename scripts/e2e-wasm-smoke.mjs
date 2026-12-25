#!/usr/bin/env node
// Headless Playwright smoke and interactive E2E test plan for Crust's WebAssembly app.
//
// Usage:
//   node scripts/e2e-wasm-smoke.mjs [BUNDLE_DIR]
//   node scripts/e2e-wasm-smoke.mjs --url https://crust.lesserlasagna.com
//
// Options:
//   --url URL     Run against a live HTTPS origin instead of a loopback bundle server
//   -h, --help    Show usage
//
// Environment:
//   E2E_BASE_URL           Optional live HTTPS origin (same as --url)
//   EXPECTED_RELEASE_TAG   Optional exact tag expected in /version.json
//   EXPECTED_RELEASE_SHA   Optional exact commit sha (or prefix) expected in /version.json
//   E2E_TIMEOUT_MS         Optional navigation/canvas/interaction timeout (default: 30000)

import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import path from "node:path";

const require = createRequire(import.meta.url);

const USAGE = `Usage:
  node scripts/e2e-wasm-smoke.mjs [BUNDLE_DIR]
  node scripts/e2e-wasm-smoke.mjs --url https://crust.lesserlasagna.com

Options:
  --url URL     Run against a live HTTPS origin instead of loopback BUNDLE_DIR
  -h, --help    Show usage

Environment:
  E2E_BASE_URL           Optional live HTTPS origin (same as --url)
  EXPECTED_RELEASE_TAG   Optional exact tag expected in /version.json
  EXPECTED_RELEASE_SHA   Optional exact commit sha (or prefix) expected in /version.json
  E2E_TIMEOUT_MS         Optional timeout in ms (default: 30000)`;

function parseArgs(argv) {
  let bundleArg = null;
  let liveUrl = (process.env.E2E_BASE_URL ?? "").trim() || null;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") {
      console.log(USAGE);
      process.exit(0);
    }
    if (arg === "--url") {
      if (i + 1 >= argv.length) {
        throw new Error("--url requires an https:// URL argument");
      }
      liveUrl = argv[i + 1].trim();
      i += 1;
      continue;
    }
    if (arg.startsWith("-")) {
      throw new Error(`Unknown option: ${arg}`);
    }
    if (bundleArg !== null) {
      throw new Error(`Unexpected extra argument: ${arg}`);
    }
    bundleArg = arg;
  }

  if (liveUrl !== null && bundleArg !== null) {
    throw new Error("Pass either BUNDLE_DIR or --url URL, not both");
  }
  if (liveUrl !== null) {
    let parsed;
    try {
      parsed = new URL(liveUrl);
    } catch {
      throw new Error(`Invalid --url value: ${liveUrl}`);
    }
    if (parsed.protocol !== "https:") {
      throw new Error(`--url must use https:// (got: ${liveUrl})`);
    }
    return {
      mode: "live",
      origin: parsed.origin,
      bundleDir: null,
    };
  }
  return {
    mode: "loopback",
    origin: null,
    bundleDir: path.resolve(bundleArg ?? "/reports/wasm-dist"),
  };
}

const config = (() => {
  try {
    return parseArgs(process.argv.slice(2));
  } catch (err) {
    console.error(`e2e-wasm-smoke: FAILED: ${err.message}`);
    process.exit(1);
  }
})();

const expectedTag = (process.env.EXPECTED_RELEASE_TAG ?? "").trim();
const expectedSha = (process.env.EXPECTED_RELEASE_SHA ?? "").trim();
const timeoutMs = Number.parseInt(process.env.E2E_TIMEOUT_MS ?? "30000", 10);

const MIME_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
};

// Load HTTP security headers from the staged `_headers` file's `/*` rule block,
// stripping only HTTPS-only directives incompatible with HTTP loopback serving:
// - `Strict-Transport-Security` (ignored over HTTP / only meaningful over TLS)
// - `upgrade-insecure-requests` inside `Content-Security-Policy` (would rewrite
//   subresource requests from http://127.0.0.1 to https://127.0.0.1 and fail)
function loadSecurityHeaders(rootDir) {
  const headersPath = path.join(rootDir, "_headers");
  if (!fs.existsSync(headersPath)) {
    throw new Error(`Bundle missing required _headers file: ${headersPath}`);
  }
  const headers = {};
  let inGlobalBlock = false;
  for (const rawLine of fs.readFileSync(headersPath, "utf8").split(/\r?\n/)) {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith("#")) {
      continue;
    }
    if (!/^\s/.test(rawLine)) {
      inGlobalBlock = trimmed === "/*";
      continue;
    }
    if (!inGlobalBlock) {
      continue;
    }
    const colon = trimmed.indexOf(":");
    if (colon <= 0) {
      continue;
    }
    const name = trimmed.slice(0, colon).trim();
    let value = trimmed.slice(colon + 1).trim();
    if (name.toLowerCase() === "strict-transport-security") {
      continue;
    }
    if (name.toLowerCase() === "content-security-policy") {
      value = value
        .split(";")
        .map((part) => part.trim())
        .filter((part) => part && part.toLowerCase() !== "upgrade-insecure-requests")
        .join("; ");
    }
    headers[name] = value;
  }
  if (Object.keys(headers).length === 0) {
    throw new Error(`No global /* security headers found in ${headersPath}`);
  }
  return headers;
}

function createStaticServer(rootDir, securityHeaders) {
  return http.createServer((req, res) => {
    const rawUrl = new URL(req.url ?? "/", "http://127.0.0.1");
    let pathname;
    try {
      pathname = decodeURIComponent(rawUrl.pathname);
    } catch {
      res.writeHead(400, securityHeaders);
      res.end("Bad request");
      return;
    }
    if (pathname === "/") {
      pathname = "/index.html";
    }
    const resolved = path.resolve(rootDir, `.${pathname}`);
    if (resolved !== rootDir && !resolved.startsWith(`${rootDir}${path.sep}`)) {
      res.writeHead(403, securityHeaders);
      res.end("Forbidden");
      return;
    }
    fs.readFile(resolved, (err, data) => {
      if (err) {
        res.writeHead(err.code === "ENOENT" ? 404 : 500, securityHeaders);
        res.end(err.code === "ENOENT" ? "Not found" : "Internal server error");
        return;
      }
      const ext = path.extname(resolved).toLowerCase();
      const contentType = MIME_TYPES[ext] ?? "application/octet-stream";
      res.writeHead(200, {
        ...securityHeaders,
        "Content-Type": contentType,
        "Cache-Control": pathname === "/version.json" ? "no-cache" : "no-store",
      });
      res.end(data);
    });
  });
}

async function loadPlaywright() {
  try {
    return await import("playwright");
  } catch {
    const candidates = [
      process.env.PLAYWRIGHT_MODULE,
      "playwright",
      "playwright-core",
      "/usr/lib/node_modules/playwright",
      "/usr/local/lib/node_modules/playwright",
      "/ms-playwright/node_modules/playwright",
    ].filter(Boolean);
    for (const candidate of candidates) {
      try {
        return require(candidate);
      } catch {
        // Try next candidate path.
      }
    }
    throw new Error(
      "Could not load playwright module; install playwright or set PLAYWRIGHT_MODULE",
    );
  }
}

function assertValidVersionManifest(manifest) {
  if (!manifest || typeof manifest !== "object") {
    throw new Error("/version.json must be a JSON object");
  }
  for (const field of ["tag", "version", "sha"]) {
    if (typeof manifest[field] !== "string" || manifest[field].trim() === "") {
      throw new Error(`/version.json missing non-empty string field '${field}'`);
    }
  }
  if (expectedTag && manifest.tag !== expectedTag) {
    throw new Error(
      `/version.json tag mismatch: got '${manifest.tag}', expected '${expectedTag}'`,
    );
  }
  if (expectedSha && !manifest.sha.startsWith(expectedSha) && manifest.sha !== expectedSha) {
    throw new Error(
      `/version.json sha mismatch: got '${manifest.sha}', expected '${expectedSha}'`,
    );
  }
}

async function verifyLiveEdgeHeaders(origin) {
  const httpOrigin = `http://${new URL(origin).host}/`;
  const redirectRes = await fetch(httpOrigin, {
    redirect: "manual",
    signal: AbortSignal.timeout(timeoutMs),
  });
  const location = redirectRes.headers.get("location") ?? "";
  if (
    (redirectRes.status !== 301 && redirectRes.status !== 308) ||
    !location.toLowerCase().startsWith("https://")
  ) {
    throw new Error(
      `Expected HTTP 301/308 redirect to https:// from ${httpOrigin}, got ${redirectRes.status} (location='${location}')`,
    );
  }

  const indexRes = await fetch(`${origin}/`, {
    signal: AbortSignal.timeout(timeoutMs),
  });
  if (indexRes.status !== 200) {
    throw new Error(`GET ${origin}/ returned HTTP ${indexRes.status}`);
  }
  const hsts = indexRes.headers.get("strict-transport-security") ?? "";
  const csp = (indexRes.headers.get("content-security-policy") ?? "").toLowerCase();
  const referrer = (indexRes.headers.get("referrer-policy") ?? "").toLowerCase();
  const xcto = (indexRes.headers.get("x-content-type-options") ?? "").toLowerCase();
  const coop = (indexRes.headers.get("cross-origin-opener-policy") ?? "").toLowerCase();
  const corp = (indexRes.headers.get("cross-origin-resource-policy") ?? "").toLowerCase();
  const perms = indexRes.headers.get("permissions-policy") ?? "";

  if (!/max-age=\d+/i.test(hsts)) {
    throw new Error(`Missing or invalid Strict-Transport-Security header: '${hsts}'`);
  }
  for (const directive of [
    "default-src 'self'",
    "script-src 'self' 'wasm-unsafe-eval'",
    "connect-src 'self'",
    "frame-ancestors 'none'",
    "upgrade-insecure-requests",
  ]) {
    if (!csp.includes(directive)) {
      throw new Error(`Content-Security-Policy missing directive "${directive}": '${csp}'`);
    }
  }
  if (!referrer.includes("no-referrer")) {
    throw new Error(`Referrer-Policy must be no-referrer (got '${referrer}')`);
  }
  if (!xcto.includes("nosniff")) {
    throw new Error(`X-Content-Type-Options must be nosniff (got '${xcto}')`);
  }
  if (!coop.includes("same-origin")) {
    throw new Error(`Cross-Origin-Opener-Policy must be same-origin (got '${coop}')`);
  }
  if (!corp.includes("same-origin")) {
    throw new Error(`Cross-Origin-Resource-Policy must be same-origin (got '${corp}')`);
  }
  if (!perms.trim()) {
    throw new Error("Missing Permissions-Policy header");
  }

  const wasmRes = await fetch(`${origin}/crust_app_bg.wasm`, {
    method: "HEAD",
    signal: AbortSignal.timeout(timeoutMs),
  });
  const wasmType = (wasmRes.headers.get("content-type") ?? "").toLowerCase();
  if (wasmRes.status !== 200 || !wasmType.startsWith("application/wasm")) {
    throw new Error(
      `Expected HTTP 200 application/wasm for /crust_app_bg.wasm, got ${wasmRes.status} (${wasmType})`,
    );
  }
}

async function waitForTitle(page, expectedTitle) {
  await page.waitForFunction(
    (expected) => document.title === expected,
    expectedTitle,
    { timeout: Math.min(timeoutMs, 15000) },
  );
}

async function waitFrames(page, count = 2) {
  await page.evaluate(
    (n) =>
      new Promise((resolve) => {
        let remaining = n;
        function step() {
          remaining -= 1;
          if (remaining <= 0) {
            resolve();
          } else {
            requestAnimationFrame(step);
          }
        }
        requestAnimationFrame(step);
      }),
    count,
  );
}

async function runInteractiveTestPlan(page, context, box, versionJson, setCookieHeaders) {
  const cleanTitle = `Untitled - Crust v${versionJson.version}`;
  const dirtyTitle = `Untitled* - Crust v${versionJson.version}`;

  const startX = box.x + box.width * 0.55;
  const startY = box.y + box.height * 0.45;
  await page.mouse.move(startX, startY);
  await page.mouse.down();
  await page.mouse.move(startX + 60, startY + 20, { steps: 5 });
  await page.mouse.up();
  await waitForTitle(page, dirtyTitle);

  await page.keyboard.press("Control+z");
  await waitForTitle(page, cleanTitle);

  await page.keyboard.press("Control+y");
  await waitForTitle(page, dirtyTitle);

  for (const chord of [
    "Control+=",
    "Control+0",
    "Control+g",
    "Control+g",
    "Control+k",
    "Escape",
    "g",
    "b",
  ]) {
    await page.keyboard.press(chord);
    await waitFrames(page, 2);
  }

  const finalTitle = await page.title();
  if (finalTitle !== dirtyTitle) {
    throw new Error(
      `Title drifted after interactive shortcuts: got '${finalTitle}', expected '${dirtyTitle}'`,
    );
  }

  const jsCookies = await page.evaluate(() => document.cookie);
  if (jsCookies !== "") {
    throw new Error(`Expected zero JS cookies for zero-knowledge privacy, got '${jsCookies}'`);
  }
  const browserCookies = await context.cookies();
  if (browserCookies.length > 0) {
    const names = browserCookies.map((c) => c.name).join(", ");
    throw new Error(`Expected zero browser cookies (including HttpOnly), got: ${names}`);
  }
  if (setCookieHeaders.length > 0) {
    throw new Error(
      `Expected zero Set-Cookie response headers, got: ${setCookieHeaders.join("; ")}`,
    );
  }
}

async function main() {
  let server = null;
  let browser = null;
  let origin = config.origin;

  try {
    if (config.mode === "live") {
      await verifyLiveEdgeHeaders(origin);
    } else {
      for (const required of [
        "_headers",
        "index.html",
        "boot.js",
        "crust_app.js",
        "crust_app_bg.wasm",
        "version.json",
      ]) {
        const filePath = path.join(config.bundleDir, required);
        if (!fs.existsSync(filePath) || fs.statSync(filePath).size === 0) {
          throw new Error(`Bundle missing or empty required file: ${filePath}`);
        }
      }
      const securityHeaders = loadSecurityHeaders(config.bundleDir);
      server = createStaticServer(config.bundleDir, securityHeaders);
      await new Promise((resolve, reject) => {
        server.once("error", reject);
        server.listen(0, "127.0.0.1", resolve);
      });
      const addr = server.address();
      if (!addr || typeof addr === "string") {
        throw new Error("Failed to bind loopback HTTP server");
      }
      origin = `http://127.0.0.1:${addr.port}`;
    }

    const { chromium } = await loadPlaywright();
    browser = await chromium.launch({
      headless: true,
      args: ["--disable-dev-shm-usage", "--no-sandbox"],
    });
    const context = await browser.newContext({
      viewport: { width: 1280, height: 800 },
    });
    const page = await context.newPage();

    const pageErrors = [];
    const consoleErrors = [];
    const outboundRequests = [];
    const setCookieHeaders = [];

    page.on("pageerror", (err) => {
      pageErrors.push(err.message);
    });
    page.on("console", (msg) => {
      if (msg.type() === "error") {
        consoleErrors.push(msg.text());
      }
    });
    page.on("response", (res) => {
      const value = res.headers()["set-cookie"];
      if (value) {
        setCookieHeaders.push(`${res.url()}: ${value}`);
      }
    });
    await page.route("**/*", (route) => {
      const url = route.request().url();
      if (
        url.startsWith("data:") ||
        url.startsWith("blob:") ||
        url.startsWith(`${origin}/`) ||
        url === origin
      ) {
        return route.continue();
      }
      outboundRequests.push(url);
      return route.abort("blockedbyclient");
    });

    await page.goto(`${origin}/`, {
      waitUntil: "networkidle",
      timeout: timeoutMs,
    });

    await page.waitForFunction(
      () => document.documentElement.dataset.crustReady === "true",
      null,
      { timeout: timeoutMs },
    );

    const errorBanner = await page.evaluate(() => {
      const el = document.getElementById("crust-error");
      if (!el) return null;
      return {
        display: window.getComputedStyle(el).display,
        text: (el.textContent ?? "").trim(),
      };
    });
    if (errorBanner && (errorBanner.display !== "none" || errorBanner.text !== "")) {
      throw new Error(`#crust-error banner visible: ${JSON.stringify(errorBanner)}`);
    }

    const canvas = page.locator("#crust-canvas");
    await canvas.waitFor({ state: "visible", timeout: timeoutMs });
    const box = await canvas.boundingBox();
    if (!box || box.width <= 0 || box.height <= 0) {
      throw new Error(`#crust-canvas has invalid bounding box: ${JSON.stringify(box)}`);
    }

    const versionRes = await page.request.get(`${origin}/version.json`);
    if (versionRes.status() !== 200) {
      throw new Error(`GET /version.json returned HTTP ${versionRes.status()}`);
    }
    const versionJson = await versionRes.json();
    assertValidVersionManifest(versionJson);

    const expectedTitle = `Untitled - Crust v${versionJson.version}`;
    const actualTitle = await page.title();
    if (actualTitle !== expectedTitle) {
      throw new Error(
        `Unexpected document.title: got '${actualTitle}', expected '${expectedTitle}'`,
      );
    }

    await runInteractiveTestPlan(page, context, box, versionJson, setCookieHeaders);

    if (pageErrors.length > 0) {
      throw new Error(`Uncaught pageerror(s): ${pageErrors.join("; ")}`);
    }
    if (consoleErrors.length > 0) {
      throw new Error(`Console error(s): ${consoleErrors.join("; ")}`);
    }
    if (outboundRequests.length > 0) {
      throw new Error(
        `Unexpected outbound non-origin request(s): ${outboundRequests.join(", ")}`,
      );
    }

    console.log(
      `e2e-wasm-smoke: OK (mode=${config.mode}, url=${origin}, tag=${versionJson.tag}, sha=${versionJson.sha}, canvas=${Math.round(box.width)}x${Math.round(box.height)}, plan=interactive)`,
    );
  } finally {
    if (browser) {
      await browser.close();
    }
    if (server) {
      await new Promise((resolve) => server.close(resolve));
    }
  }
}

main().catch((err) => {
  console.error(`e2e-wasm-smoke: FAILED: ${err.message}`);
  process.exit(1);
});
