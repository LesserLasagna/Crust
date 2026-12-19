#!/usr/bin/env node
// Headless Playwright smoke test for Crust's packaged WebAssembly bundle.
//
// Usage: node scripts/e2e-wasm-smoke.mjs [BUNDLE_DIR]
//
// Environment:
//   EXPECTED_RELEASE_TAG   Optional exact tag expected in /version.json
//   E2E_TIMEOUT_MS         Optional navigation/canvas timeout (default: 30000)

import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import path from "node:path";

const require = createRequire(import.meta.url);

const bundleDir = path.resolve(process.argv[2] ?? "/reports/wasm-dist");
const expectedTag = (process.env.EXPECTED_RELEASE_TAG ?? "").trim();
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

const SECURITY_HEADERS = {
  "Content-Security-Policy":
    "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' blob: data:; font-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
  "Referrer-Policy": "no-referrer",
  "X-Content-Type-Options": "nosniff",
  "X-Frame-Options": "DENY",
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Resource-Policy": "same-origin",
};

function createStaticServer(rootDir) {
  return http.createServer((req, res) => {
    const rawUrl = new URL(req.url ?? "/", "http://127.0.0.1");
    let pathname;
    try {
      pathname = decodeURIComponent(rawUrl.pathname);
    } catch {
      res.writeHead(400, SECURITY_HEADERS);
      res.end("Bad request");
      return;
    }
    if (pathname === "/") {
      pathname = "/index.html";
    }
    const resolved = path.resolve(rootDir, `.${pathname}`);
    if (resolved !== rootDir && !resolved.startsWith(`${rootDir}${path.sep}`)) {
      res.writeHead(403, SECURITY_HEADERS);
      res.end("Forbidden");
      return;
    }
    fs.readFile(resolved, (err, data) => {
      if (err) {
        res.writeHead(err.code === "ENOENT" ? 404 : 500, SECURITY_HEADERS);
        res.end(err.code === "ENOENT" ? "Not found" : "Internal server error");
        return;
      }
      const ext = path.extname(resolved).toLowerCase();
      const contentType = MIME_TYPES[ext] ?? "application/octet-stream";
      res.writeHead(200, {
        ...SECURITY_HEADERS,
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
}

async function main() {
  for (const required of [
    "index.html",
    "boot.js",
    "crust_app.js",
    "crust_app_bg.wasm",
    "version.json",
  ]) {
    const filePath = path.join(bundleDir, required);
    if (!fs.existsSync(filePath) || fs.statSync(filePath).size === 0) {
      throw new Error(`Bundle missing or empty required file: ${filePath}`);
    }
  }

  const server = createStaticServer(bundleDir);
  let browser;
  try {
    await new Promise((resolve, reject) => {
      server.once("error", reject);
      server.listen(0, "127.0.0.1", resolve);
    });
    const addr = server.address();
    if (!addr || typeof addr === "string") {
      throw new Error("Failed to bind loopback HTTP server");
    }
    const origin = `http://127.0.0.1:${addr.port}`;

    const { chromium } = await loadPlaywright();
    browser = await chromium.launch({
      headless: true,
      args: ["--disable-dev-shm-usage", "--no-sandbox"],
    });
    const context = await browser.newContext();
    const page = await context.newPage();

    const pageErrors = [];
    const consoleErrors = [];
    const outboundRequests = [];

    page.on("pageerror", (err) => {
      pageErrors.push(err.message);
    });
    page.on("console", (msg) => {
      if (msg.type() === "error") {
        consoleErrors.push(msg.text());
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

    if (pageErrors.length > 0) {
      throw new Error(`Uncaught pageerror(s): ${pageErrors.join("; ")}`);
    }
    if (consoleErrors.length > 0) {
      throw new Error(`Console error(s): ${consoleErrors.join("; ")}`);
    }
    if (outboundRequests.length > 0) {
      throw new Error(
        `Unexpected outbound non-loopback request(s): ${outboundRequests.join(", ")}`,
      );
    }

    console.log(
      `e2e-wasm-smoke: OK (tag=${versionJson.tag}, sha=${versionJson.sha}, canvas=${Math.round(box.width)}x${Math.round(box.height)})`,
    );
  } finally {
    if (browser) {
      await browser.close();
    }
    await new Promise((resolve) => server.close(resolve));
  }
}

main().catch((err) => {
  console.error(`e2e-wasm-smoke: FAILED: ${err.message}`);
  process.exit(1);
});
