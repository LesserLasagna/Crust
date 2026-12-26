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
//   EXPECTED_RELEASE_SHA   Optional exact full commit sha expected in /version.json
//   E2E_TIMEOUT_MS         Optional navigation/canvas/interaction timeout (default: 30000)

import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import path from "node:path";
import zlib from "node:zlib";

import {
  hasSetCookie,
  probeHttpRedirect,
  validateRedirect,
  validateSecurityHeaders,
  validateWasmMime,
} from "./lib/web-edge-policy.mjs";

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
  EXPECTED_RELEASE_SHA   Optional exact full 40-char commit sha expected in /version.json
  EXPECTED_ASSET_DIGESTS Optional JSON map of live asset paths to SHA-256 hex digests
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

const REQUIRED_ASSET_PATHS = [
  "/",
  "/boot.js",
  "/crust_app.js",
  "/crust_app_bg.wasm",
  "/version.json",
];

const expectedTag = (process.env.EXPECTED_RELEASE_TAG ?? "").trim();
const expectedSha = (process.env.EXPECTED_RELEASE_SHA ?? "").trim();
const expectedAssetDigestsRaw = (process.env.EXPECTED_ASSET_DIGESTS ?? "").trim();
const timeoutRaw = (process.env.E2E_TIMEOUT_MS ?? "30000").trim();
const timeoutMs = /^\d+$/.test(timeoutRaw) ? Number(timeoutRaw) : Number.NaN;
if (!Number.isSafeInteger(timeoutMs) || timeoutMs <= 0) {
  console.error(
    `e2e-wasm-smoke: FAILED: E2E_TIMEOUT_MS must be a positive integer (got '${timeoutRaw}')`,
  );
  process.exit(1);
}

if (expectedSha && !/^[0-9a-f]{40}$/.test(expectedSha)) {
  console.error(
    `e2e-wasm-smoke: FAILED: EXPECTED_RELEASE_SHA must be a full 40-character lowercase hex SHA (got '${expectedSha}')`,
  );
  process.exit(1);
}

const expectedAssetDigests = (() => {
  if (!expectedAssetDigestsRaw) return null;
  let parsed;
  try {
    parsed = JSON.parse(expectedAssetDigestsRaw);
  } catch (err) {
    console.error(`e2e-wasm-smoke: FAILED: invalid EXPECTED_ASSET_DIGESTS JSON: ${err.message}`);
    process.exit(1);
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    console.error("e2e-wasm-smoke: FAILED: EXPECTED_ASSET_DIGESTS must be a JSON object");
    process.exit(1);
  }
  for (const assetPath of REQUIRED_ASSET_PATHS) {
    if (typeof parsed[assetPath] !== "string" || !/^[0-9a-f]{64}$/.test(parsed[assetPath])) {
      console.error(
        `e2e-wasm-smoke: FAILED: EXPECTED_ASSET_DIGESTS missing valid 64-char SHA-256 for '${assetPath}'`,
      );
      process.exit(1);
    }
  }
  return parsed;
})();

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

function isAllowedUrl(url, origin) {
  return (
    url.startsWith("data:") ||
    url.startsWith("blob:") ||
    url === origin ||
    url.startsWith(`${origin}/`)
  );
}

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
  if (expectedSha && manifest.sha !== expectedSha) {
    throw new Error(
      `/version.json sha mismatch: got '${manifest.sha}', expected '${expectedSha}'`,
    );
  }
}

async function verifyLiveEdgeHeaders(origin) {
  const httpOrigin = `http://${new URL(origin).host}/`;
  const redirectProbe = await probeHttpRedirect(httpOrigin, timeoutMs);
  if (redirectProbe.hasSetCookie) {
    throw new Error(`Unexpected Set-Cookie header on HTTP redirect probe (${httpOrigin})`);
  }
  validateRedirect(redirectProbe.status, redirectProbe.locations, origin);

  const indexRes = await fetch(`${origin}/`, {
    redirect: "error",
    signal: AbortSignal.timeout(timeoutMs),
  });
  if (indexRes.status !== 200) {
    throw new Error(`GET ${origin}/ returned HTTP ${indexRes.status}`);
  }
  validateSecurityHeaders(indexRes.headers);
  if (expectedAssetDigests) {
    const body = Buffer.from(await indexRes.arrayBuffer());
    const digest = crypto.createHash("sha256").update(body).digest("hex");
    if (digest !== expectedAssetDigests["/"]) {
      throw new Error(`Live asset '/' SHA-256 mismatch: got ${digest}, expected ${expectedAssetDigests["/"]}`);
    }
  }

  const wasmRes = await fetch(`${origin}/crust_app_bg.wasm`, {
    method: "HEAD",
    redirect: "error",
    signal: AbortSignal.timeout(timeoutMs),
  });
  if (wasmRes.status !== 200) {
    throw new Error(`HEAD ${origin}/crust_app_bg.wasm returned HTTP ${wasmRes.status}`);
  }
  if (hasSetCookie(wasmRes.headers)) {
    throw new Error(`Unexpected Set-Cookie header on WASM probe (${origin}/crust_app_bg.wasm)`);
  }
  validateWasmMime(wasmRes.headers.get("content-type"));

  if (expectedAssetDigests) {
    for (const assetPath of REQUIRED_ASSET_PATHS) {
      if (assetPath === "/") continue;
      const res = await fetch(`${origin}${assetPath}`, {
        redirect: "error",
        signal: AbortSignal.timeout(timeoutMs),
      });
      if (res.status !== 200) {
        throw new Error(`GET ${origin}${assetPath} returned HTTP ${res.status}`);
      }
      if (hasSetCookie(res.headers)) {
        throw new Error(`Unexpected Set-Cookie header on asset probe (${origin}${assetPath})`);
      }
      const body = Buffer.from(await res.arrayBuffer());
      const digest = crypto.createHash("sha256").update(body).digest("hex");
      if (digest !== expectedAssetDigests[assetPath]) {
        throw new Error(
          `Live asset '${assetPath}' SHA-256 mismatch: got ${digest}, expected ${expectedAssetDigests[assetPath]}`,
        );
      }
    }
  }
}

async function withDeadline(description, promise, limitMs) {
  let timer = null;
  try {
    return await Promise.race([
      promise,
      new Promise((_, reject) => {
        timer = setTimeout(
          () => reject(new Error(`Timed out after ${limitMs}ms waiting for ${description}`)),
          limitMs,
        );
      }),
    ]);
  } finally {
    if (timer !== null) {
      clearTimeout(timer);
    }
  }
}

async function pollUntil(description, checkFn, limitMs) {
  const deadline = Date.now() + limitMs;
  while (true) {
    const remaining = deadline - Date.now();
    if (remaining <= 0) {
      throw new Error(`Timed out after ${limitMs}ms waiting for ${description}`);
    }
    const ok = await withDeadline(
      description,
      Promise.resolve().then(checkFn),
      remaining,
    );
    if (ok) {
      return;
    }
    const sleepMs = Math.min(50, Math.max(0, deadline - Date.now()));
    if (sleepMs <= 0) {
      throw new Error(`Timed out after ${limitMs}ms waiting for ${description}`);
    }
    await new Promise((resolve) => setTimeout(resolve, sleepMs));
  }
}

async function waitForTitle(page, expectedTitle) {
  await pollUntil(
    `document.title === '${expectedTitle}'`,
    async () => (await page.title()) === expectedTitle,
    Math.min(timeoutMs, 15_000),
  );
}

async function waitTwoFrames(page) {
  await withDeadline(
    "two animation frames",
    page.evaluate(
      () =>
        new Promise((resolve) => {
          requestAnimationFrame(() => requestAnimationFrame(resolve));
        }),
    ),
    Math.min(timeoutMs, 15_000),
  );
}

function assertBuffersDiffer(a, b, description) {
  if (Buffer.compare(a, b) === 0) {
    throw new Error(`Expected visible canvas change for: ${description}`);
  }
}

function verifyExportedPngContainsDrawing(pngBytes) {
  const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  if (pngBytes.length < 24 || !pngBytes.subarray(0, 8).equals(sig)) {
    throw new Error("Downloaded file is not a valid PNG (bad signature)");
  }
  let offset = 8;
  let width = 0;
  let height = 0;
  let bitDepth = 0;
  let colorType = 0;
  let sawIend = false;
  const idatChunks = [];
  while (offset + 8 <= pngBytes.length) {
    const length = pngBytes.readUInt32BE(offset);
    const type = pngBytes.subarray(offset + 4, offset + 8).toString("ascii");
    const dataStart = offset + 8;
    const dataEnd = dataStart + length;
    if (dataEnd + 4 > pngBytes.length) {
      throw new Error(`Truncated PNG chunk '${type}'`);
    }
    const chunkData = pngBytes.subarray(dataStart, dataEnd);
    if (type === "IHDR") {
      width = chunkData.readUInt32BE(0);
      height = chunkData.readUInt32BE(4);
      bitDepth = chunkData[8];
      colorType = chunkData[9];
    } else if (type === "IDAT") {
      idatChunks.push(chunkData);
    } else if (type === "IEND") {
      if (length !== 0) {
        throw new Error(`Invalid IEND chunk length: ${length}`);
      }
      sawIend = true;
      break;
    }
    offset = dataEnd + 4;
  }
  if (!sawIend) {
    throw new Error("Exported PNG is truncated (missing terminating IEND chunk)");
  }
  if (width !== 800 || height !== 600 || bitDepth !== 8 || colorType !== 6) {
    throw new Error(
      `Unexpected exported PNG IHDR: ${width}x${height} bitDepth=${bitDepth} colorType=${colorType}`,
    );
  }
  if (idatChunks.length === 0) {
    throw new Error("Exported PNG contains no IDAT chunks");
  }
  const inflated = zlib.inflateSync(Buffer.concat(idatChunks));
  const rowStride = 1 + width * 4;
  if (inflated.length !== rowStride * height) {
    throw new Error(
      `Unexpected inflated PNG length: ${inflated.length} (expected ${rowStride * height})`,
    );
  }
  // Undo scanline filters just enough to detect non-white drawn pixels cleanly.
  const bpp = 4;
  const prevRow = Buffer.alloc(width * bpp);
  const currRow = Buffer.alloc(width * bpp);
  let nonWhitePixels = 0;
  for (let y = 0; y < height; y += 1) {
    const filter = inflated[y * rowStride];
    const src = y * rowStride + 1;
    for (let x = 0; x < width * bpp; x += 1) {
      const raw = inflated[src + x];
      const left = x >= bpp ? currRow[x - bpp] : 0;
      const up = prevRow[x];
      const upLeft = x >= bpp ? prevRow[x - bpp] : 0;
      if (filter === 0) {
        currRow[x] = raw;
      } else if (filter === 1) {
        currRow[x] = (raw + left) & 0xff;
      } else if (filter === 2) {
        currRow[x] = (raw + up) & 0xff;
      } else if (filter === 3) {
        currRow[x] = (raw + ((left + up) >> 1)) & 0xff;
      } else if (filter === 4) {
        const p = left + up - upLeft;
        const pa = Math.abs(p - left);
        const pb = Math.abs(p - up);
        const pc = Math.abs(p - upLeft);
        const pr = pa <= pb && pa <= pc ? left : pb <= pc ? up : upLeft;
        currRow[x] = (raw + pr) & 0xff;
      } else {
        throw new Error(`Unsupported PNG filter type ${filter}`);
      }
    }
    for (let x = 0; x < width * bpp; x += 4) {
      if (currRow[x] !== 255 || currRow[x + 1] !== 255 || currRow[x + 2] !== 255) {
        nonWhitePixels += 1;
      }
    }
    currRow.copy(prevRow);
  }
  if (nonWhitePixels === 0) {
    throw new Error("Exported PNG is completely white; drawn stroke missing");
  }
  return nonWhitePixels;
}

async function runInteractiveTestPlan(page, box, versionJson) {
  const cleanTitle = `Untitled - Crust v${versionJson.version}`;
  const dirtyTitle = `Untitled* - Crust v${versionJson.version}`;
  const savedTitle = `untitled.png - Crust v${versionJson.version}`;

  const centerClip = {
    x: box.x + 200,
    y: box.y + 80,
    width: Math.max(200, box.width - 300),
    height: Math.max(200, box.height - 200),
  };
  const timelineClip = {
    x: box.x,
    y: Math.max(0, box.y + box.height - 104),
    width: Math.min(360, box.width),
    height: 68,
  };

  const cleanShot = await page.screenshot({ clip: centerClip });

  // 1. Draw a Pencil stroke across the canvas center -> title becomes dirty and pixels change.
  const startX = box.x + box.width * 0.55;
  const startY = box.y + box.height * 0.45;
  await page.mouse.move(startX, startY);
  await page.mouse.down();
  await page.mouse.move(startX + 60, startY + 20, { steps: 5 });
  await page.mouse.up();
  await waitForTitle(page, dirtyTitle);
  await waitTwoFrames(page);
  const drawnShot = await page.screenshot({ clip: centerClip });
  assertBuffersDiffer(cleanShot, drawnShot, "Pencil stroke on canvas");

  // 2. Undo (Ctrl+Z) and Redo (Ctrl+Y), then wait past the 450ms redo highlight fade.
  await page.keyboard.press("Control+z");
  await waitForTitle(page, cleanTitle);
  await page.keyboard.press("Control+y");
  await waitForTitle(page, dirtyTitle);
  await page.waitForTimeout(600);
  await waitTwoFrames(page);
  const postRedoShot = await page.screenshot({ clip: centerClip });

  // 3. Zoom in one frame per shortcut so none are batched/dropped, verify grid toggles at >= 400%.
  for (let i = 0; i < 5; i += 1) {
    await page.keyboard.press("Control+=");
    await waitTwoFrames(page);
  }
  const zoomedShot = await page.screenshot({ clip: centerClip });
  assertBuffersDiffer(postRedoShot, zoomedShot, "Zoom In (Control+=)");

  await page.keyboard.press("Control+g");
  await waitTwoFrames(page);
  const gridOnShot = await page.screenshot({ clip: centerClip });
  assertBuffersDiffer(zoomedShot, gridOnShot, "Pixel Grid ON (Control+g)");

  await page.keyboard.press("Control+g");
  await waitTwoFrames(page);
  const gridOffShot = await page.screenshot({ clip: centerClip });
  assertBuffersDiffer(gridOnShot, gridOffShot, "Pixel Grid OFF (Control+g)");

  await page.keyboard.press("Control+0");
  await waitTwoFrames(page);

  // 4. Omni Bar opens and collapses the History Timeline, then status-bar chip re-expands it.
  const timelineExpandedShot = await page.screenshot({ clip: timelineClip });
  const beforeOmniShot = await page.screenshot({ clip: centerClip });
  await page.keyboard.press("Control+k");
  await waitTwoFrames(page);
  const omniOpenShot = await page.screenshot({ clip: centerClip });
  assertBuffersDiffer(beforeOmniShot, omniOpenShot, "Omni Bar open (Control+k)");

  await page.keyboard.type("History Timeline");
  await page.keyboard.press("Enter");
  await waitTwoFrames(page);
  const timelineCollapsedShot = await page.screenshot({ clip: timelineClip });
  assertBuffersDiffer(
    timelineExpandedShot,
    timelineCollapsedShot,
    "History Timeline collapsed via Omni Bar",
  );

  // Click status bar Toggle History Timeline chip (bottom-right edge).
  await page.mouse.click(box.x + box.width - 45, box.y + box.height - 16);
  await waitTwoFrames(page);
  const timelineReExpandedShot = await page.screenshot({ clip: timelineClip });
  assertBuffersDiffer(
    timelineCollapsedShot,
    timelineReExpandedShot,
    "History Timeline re-expanded via status bar chip",
  );

  // 5. Switch to Fill tool (`g`) and verify two distant regions both flood-fill (a Pencil dot cannot).
  const fillRegionA = { x: box.x + 280, y: box.y + 120, width: 32, height: 32 };
  const fillRegionB = { x: box.x + 600, y: box.y + 420, width: 32, height: 32 };
  const beforeFillA = await page.screenshot({ clip: fillRegionA });
  const beforeFillB = await page.screenshot({ clip: fillRegionB });
  await page.keyboard.press("g");
  await page.mouse.click(startX - 40, startY + 40);
  await waitTwoFrames(page);
  const afterFillA = await page.screenshot({ clip: fillRegionA });
  const afterFillB = await page.screenshot({ clip: fillRegionB });
  assertBuffersDiffer(beforeFillA, afterFillA, "Fill tool (`g`) region A");
  assertBuffersDiffer(beforeFillB, afterFillB, "Fill tool (`g`) region B");
  await page.keyboard.press("Control+z");
  await page.keyboard.press("b");
  await waitTwoFrames(page);

  // 6. Save via Ctrl+S -> Enter to trigger <a download> PNG export and verify drawn pixels.
  await page.keyboard.press("Control+s");
  await waitTwoFrames(page);
  const [download] = await Promise.all([
    page.waitForEvent("download", { timeout: Math.min(timeoutMs, 15000) }),
    page.keyboard.press("Enter"),
  ]);
  if (download.suggestedFilename() !== "untitled.png") {
    throw new Error(`Unexpected download filename: '${download.suggestedFilename()}'`);
  }
  const downloadPath = await download.path();
  if (!downloadPath) {
    throw new Error("Playwright did not save downloaded PNG to a readable path");
  }
  const pngBytes = fs.readFileSync(downloadPath);
  const nonWhitePixels = verifyExportedPngContainsDrawing(pngBytes);
  await waitForTitle(page, savedTitle);
  return nonWhitePixels;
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
      serviceWorkers: "block",
      acceptDownloads: true,
    });
    const page = await context.newPage();

    const pageErrors = [];
    const consoleErrors = [];
    const outboundRequests = [];
    const setCookieUrls = [];
    const unexpectedPopups = [];
    const webSockets = [];
    const pendingResponseChecks = [];

    const watchPage = (targetPage) => {
      targetPage.on("pageerror", (err) => {
        pageErrors.push(err.message);
      });
      targetPage.on("console", (msg) => {
        if (msg.type() === "error") {
          consoleErrors.push(msg.text());
        }
      });
      targetPage.on("websocket", (ws) => {
        webSockets.push(ws.url());
      });
    };

    watchPage(page);
    context.on("page", (popup) => {
      unexpectedPopups.push(popup.url());
      watchPage(popup);
    });
    context.on("request", (req) => {
      const url = req.url();
      if (!isAllowedUrl(url, origin)) {
        outboundRequests.push(url);
      }
    });
    context.on("response", (res) => {
      const check = (async () => {
        const headers = await res.headersArray();
        for (const { name, value } of headers) {
          const lower = name.toLowerCase();
          if (lower === "set-cookie") {
            setCookieUrls.push(res.url());
          } else if (lower === "location" && res.status() >= 300 && res.status() < 400) {
            try {
              const target = new URL(value, res.url()).href;
              if (!isAllowedUrl(target, origin)) {
                outboundRequests.push(target);
              }
            } catch {
              outboundRequests.push(value);
            }
          }
        }
      })().catch((err) => {
        consoleErrors.push(`response header inspection failed: ${err.message}`);
      });
      pendingResponseChecks.push(check);
    });
    await context.route("**/*", (route) => {
      const url = route.request().url();
      if (isAllowedUrl(url, origin)) {
        return route.continue();
      }
      outboundRequests.push(url);
      return route.abort("blockedbyclient");
    });

    await page.addInitScript(() => {
      delete window.showSaveFilePicker;
    });

    await page.goto(`${origin}/`, {
      waitUntil: "networkidle",
      timeout: timeoutMs,
    });

    await pollUntil(
      "document.documentElement.dataset.crustReady === 'true'",
      () => page.evaluate(() => document.documentElement.dataset.crustReady === "true"),
      timeoutMs,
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

    const versionRes = await fetch(`${origin}/version.json`, {
      redirect: "error",
      signal: AbortSignal.timeout(timeoutMs),
    });
    if (versionRes.status !== 200) {
      throw new Error(`GET /version.json returned HTTP ${versionRes.status}`);
    }
    if (hasSetCookie(versionRes.headers)) {
      throw new Error(`Unexpected Set-Cookie header on /version.json (${origin}/version.json)`);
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

    const nonWhitePixels = await runInteractiveTestPlan(page, box, versionJson);
    await Promise.all(pendingResponseChecks);

    const jsCookies = await page.evaluate(() => document.cookie);
    if (jsCookies !== "") {
      throw new Error("Expected zero JS cookies for zero-knowledge privacy");
    }
    const browserCookies = await context.cookies();
    if (browserCookies.length > 0) {
      throw new Error(`Expected zero browser cookies (found ${browserCookies.length})`);
    }
    if (setCookieUrls.length > 0) {
      throw new Error(
        `Unexpected Set-Cookie response header(s) on: ${[...new Set(setCookieUrls)].join(", ")}`,
      );
    }
    if (unexpectedPopups.length > 0) {
      throw new Error(`Unexpected popup page(s): ${unexpectedPopups.join(", ")}`);
    }
    if (webSockets.length > 0) {
      throw new Error(`Unexpected WebSocket connection(s): ${webSockets.join(", ")}`);
    }
    if (pageErrors.length > 0) {
      throw new Error(`Uncaught pageerror(s): ${pageErrors.join("; ")}`);
    }
    if (consoleErrors.length > 0) {
      throw new Error(`Console error(s): ${consoleErrors.join("; ")}`);
    }
    if (outboundRequests.length > 0) {
      throw new Error(
        `Unexpected outbound non-origin request(s): ${[...new Set(outboundRequests)].join(", ")}`,
      );
    }

    console.log(
      `e2e-wasm-smoke: OK (mode=${config.mode}, url=${origin}, tag=${versionJson.tag}, sha=${versionJson.sha}, canvas=${Math.round(box.width)}x${Math.round(box.height)}, pngNonWhitePx=${nonWhitePixels}, plan=interactive)`,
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
