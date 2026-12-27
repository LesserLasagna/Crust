#!/usr/bin/env node
// Shared strict edge security header, redirect, MIME, and Cloudflare mode-domain
// validator used by scripts/deploy-web and scripts/e2e-wasm-smoke.mjs.
//
// CLI usage:
//   node scripts/lib/web-edge-policy.mjs --check-headers <redirect_hdrs> <index_hdrs> <wasm_hdrs>
//   node scripts/lib/web-edge-policy.mjs --domain-for-mode <cloudflare.config.ts> <staging|production>

import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { pathToFileURL } from "node:url";

const MIN_HSTS_MAX_AGE = 15_552_000;

const EXPECTED_CSP = new Map([
  ["default-src", ["'self'"]],
  ["script-src", ["'self'", "'wasm-unsafe-eval'"]],
  ["style-src", ["'self'", "'unsafe-inline'"]],
  ["connect-src", ["'self'"]],
  ["img-src", ["'self'", "blob:", "data:"]],
  ["font-src", ["'self'"]],
  ["object-src", ["'none'"]],
  ["base-uri", ["'none'"]],
  ["frame-ancestors", ["'none'"]],
  ["form-action", ["'none'"]],
  ["upgrade-insecure-requests", []],
]);

const REQUIRED_DISABLED_PERMISSIONS = [
  "camera",
  "microphone",
  "geolocation",
  "payment",
  "usb",
];

function getHeader(headers, name) {
  const target = name.toLowerCase();
  if (headers instanceof Headers) {
    return headers.get(target) ?? "";
  }
  for (const [k, v] of Object.entries(headers ?? {})) {
    if (k.toLowerCase() === target) {
      return Array.isArray(v) ? v.join(", ") : String(v ?? "");
    }
  }
  return "";
}

function getRawHeader(headers, name) {
  const target = name.toLowerCase();
  if (headers instanceof Headers) {
    return headers.get(target);
  }
  for (const [k, v] of Object.entries(headers ?? {})) {
    if (k.toLowerCase() === target) {
      return v;
    }
  }
  return undefined;
}

export function hasSetCookie(headers) {
  if (headers instanceof Headers) {
    if (typeof headers.getSetCookie === "function") {
      return headers.getSetCookie().length > 0;
    }
    return headers.has("set-cookie");
  }
  for (const [k, v] of Object.entries(headers ?? {})) {
    if (k.toLowerCase() === "set-cookie" && v !== undefined && v !== null) {
      return true;
    }
  }
  return false;
}

export function validateRedirect(status, location, expectedOrigin = null) {
  if (status !== 301 && status !== 308) {
    throw new Error(`Expected HTTP 301 or 308 redirect, got ${status}`);
  }
  if (Array.isArray(location)) {
    if (location.length !== 1) {
      throw new Error(`Expected a single HTTPS redirect Location header, got ${location.length}`);
    }
    location = location[0];
  }
  const loc = String(location ?? "").trim();
  if (!loc || /\s/.test(loc)) {
    throw new Error(`Malformed or combined HTTPS redirect Location header: '${loc}'`);
  }
  let parsed;
  try {
    parsed = new URL(loc);
  } catch {
    throw new Error(`Malformed HTTPS redirect Location header: '${loc}'`);
  }
  if (parsed.protocol !== "https:") {
    throw new Error(`Expected HTTPS redirect Location header, got '${loc}'`);
  }
  if (expectedOrigin && parsed.origin !== new URL(expectedOrigin).origin) {
    throw new Error(
      `HTTP redirect Location origin mismatch: got '${parsed.origin}', expected '${expectedOrigin}'`,
    );
  }
}

function parseCspDirectives(cspRaw) {
  const directives = new Map();
  for (const segment of cspRaw.split(";")) {
    const trimmed = segment.trim();
    if (!trimmed) continue;
    const parts = trimmed.split(/\s+/);
    const name = parts[0].toLowerCase();
    if (directives.has(name)) {
      throw new Error(`Duplicate Content-Security-Policy directive '${name}'`);
    }
    const sources = parts.slice(1).map((s) => s.toLowerCase());
    directives.set(name, sources);
  }
  return directives;
}

function validateCsp(cspRaw) {
  if (!cspRaw.trim()) {
    throw new Error("Missing Content-Security-Policy header");
  }
  const actual = parseCspDirectives(cspRaw);
  for (const [directive, expectedSources] of EXPECTED_CSP.entries()) {
    if (!actual.has(directive)) {
      throw new Error(`Content-Security-Policy missing directive '${directive}'`);
    }
    const got = [...actual.get(directive)].sort();
    const exp = [...expectedSources].sort();
    if (got.length !== exp.length || got.some((val, idx) => val !== exp[idx])) {
      throw new Error(
        `Content-Security-Policy directive '${directive}' mismatch: got [${got.join(" ")}], expected [${exp.join(" ")}]`,
      );
    }
  }
  for (const directive of actual.keys()) {
    if (!EXPECTED_CSP.has(directive)) {
      throw new Error(`Unexpected Content-Security-Policy directive '${directive}'`);
    }
  }
}

function validateHsts(hstsRaw) {
  if (Array.isArray(hstsRaw)) {
    if (hstsRaw.length !== 1) {
      throw new Error(
        `Strict-Transport-Security contains duplicate header (${hstsRaw.length} entries)`,
      );
    }
    hstsRaw = hstsRaw[0];
  }
  const hsts = String(hstsRaw ?? "");
  if (hsts.includes(",")) {
    throw new Error(
      `Strict-Transport-Security must not contain comma-coalesced or duplicate headers: '${hsts}'`,
    );
  }
  const tokens = hsts
    .split(";")
    .map((t) => t.trim().toLowerCase())
    .filter(Boolean);
  const directives = new Map();
  for (const token of tokens) {
    const eq = token.indexOf("=");
    const name = eq >= 0 ? token.slice(0, eq).trim() : token;
    const value = eq >= 0 ? token.slice(eq + 1).trim() : null;
    if (!name || !/^[a-z0-9-]+$/.test(name)) {
      throw new Error(`Strict-Transport-Security contains invalid directive '${name}': '${hsts}'`);
    }
    if (directives.has(name)) {
      throw new Error(`Strict-Transport-Security contains duplicate directive '${name}': '${hsts}'`);
    }
    directives.set(name, value);
  }
  if (!directives.has("max-age")) {
    throw new Error(`Strict-Transport-Security missing max-age: '${hsts}'`);
  }
  const rawAge = directives.get("max-age") ?? "";
  if (!/^\d+$/.test(rawAge)) {
    throw new Error(`Strict-Transport-Security invalid max-age: '${hsts}'`);
  }
  const age = Number.parseInt(rawAge, 10);
  if (age < MIN_HSTS_MAX_AGE) {
    throw new Error(
      `Strict-Transport-Security max-age too low (${age} < ${MIN_HSTS_MAX_AGE}): '${hsts}'`,
    );
  }
  if (!directives.has("includesubdomains") || directives.get("includesubdomains") !== null) {
    throw new Error(`Strict-Transport-Security missing bare includeSubDomains: '${hsts}'`);
  }
}

function validatePermissionsPolicy(policyRaw) {
  if (!policyRaw.trim()) {
    throw new Error("Missing Permissions-Policy header");
  }
  const directives = new Map();
  for (const entry of policyRaw.split(",")) {
    const trimmed = entry.trim();
    if (!trimmed) continue;
    const eq = trimmed.indexOf("=");
    if (eq <= 0) {
      throw new Error(`Invalid Permissions-Policy entry: '${trimmed}'`);
    }
    const name = trimmed.slice(0, eq).trim().toLowerCase();
    const allowlist = trimmed.slice(eq + 1).trim();
    directives.set(name, allowlist);
  }
  for (const feature of REQUIRED_DISABLED_PERMISSIONS) {
    const allowlist = directives.get(feature);
    if (allowlist !== "()") {
      throw new Error(
        `Permissions-Policy must disable '${feature}=()' (got '${allowlist ?? "missing"}')`,
      );
    }
  }
}

export function validateSecurityHeaders(headers) {
  if (hasSetCookie(headers)) {
    throw new Error("Unexpected Set-Cookie header on response");
  }
  validateHsts(getRawHeader(headers, "strict-transport-security"));
  validateCsp(getHeader(headers, "content-security-policy"));

  const referrer = getHeader(headers, "referrer-policy").trim().toLowerCase();
  if (referrer !== "no-referrer") {
    throw new Error(`Referrer-Policy must be 'no-referrer' (got '${referrer}')`);
  }
  const xcto = getHeader(headers, "x-content-type-options").trim().toLowerCase();
  if (xcto !== "nosniff") {
    throw new Error(`X-Content-Type-Options must be 'nosniff' (got '${xcto}')`);
  }
  const coop = getHeader(headers, "cross-origin-opener-policy").trim().toLowerCase();
  if (coop !== "same-origin") {
    throw new Error(`Cross-Origin-Opener-Policy must be 'same-origin' (got '${coop}')`);
  }
  const corp = getHeader(headers, "cross-origin-resource-policy").trim().toLowerCase();
  if (corp !== "same-origin") {
    throw new Error(`Cross-Origin-Resource-Policy must be 'same-origin' (got '${corp}')`);
  }
  validatePermissionsPolicy(getHeader(headers, "permissions-policy"));
}

export function validateWasmMime(contentType) {
  const value = String(contentType ?? "").trim();
  if (!/^application\/wasm(\s*;.*)?$/i.test(value)) {
    throw new Error(`Expected Content-Type application/wasm, got '${value}'`);
  }
}

export function parseRawHttpHeaders(text) {
  // Use the final HTTP header block in case of intermediate responses.
  const blocks = text
    .split(/\r?\n\r?\n/)
    .map((b) => b.trim())
    .filter((b) => /^HTTP\/[\d.]+\s+\d+/.test(b));
  if (blocks.length === 0) {
    throw new Error("No HTTP response status line found in header file");
  }
  const lines = blocks[blocks.length - 1].split(/\r?\n/);
  const statusMatch = /^HTTP\/[\d.]+\s+(\d+)/.exec(lines[0]);
  if (!statusMatch) {
    throw new Error(`Malformed HTTP status line: '${lines[0]}'`);
  }
  const status = Number.parseInt(statusMatch[1], 10);
  const headers = {};
  for (const line of lines.slice(1)) {
    const colon = line.indexOf(":");
    if (colon <= 0) continue;
    const key = line.slice(0, colon).trim().toLowerCase();
    const val = line.slice(colon + 1).trim();
    if (key in headers) {
      headers[key] = Array.isArray(headers[key])
        ? [...headers[key], val]
        : [headers[key], val];
    } else {
      headers[key] = val;
    }
  }
  return { status, headers };
}

export function probeHttpRedirect(httpUrl, timeoutMs = 30_000) {
  return new Promise((resolve, reject) => {
    const req = http.request(httpUrl, { method: "GET" }, (res) => {
      const locations = [];
      let sawSetCookie = false;
      for (let i = 0; i + 1 < res.rawHeaders.length; i += 2) {
        const key = res.rawHeaders[i].toLowerCase();
        const val = res.rawHeaders[i + 1];
        if (key === "location") {
          locations.push(val);
        } else if (key === "set-cookie") {
          sawSetCookie = true;
        }
      }
      res.resume();
      resolve({ status: res.statusCode ?? 0, locations, hasSetCookie: sawSetCookie });
    });
    const timer = setTimeout(() => {
      req.destroy(new Error(`Timed out after ${timeoutMs}ms probing ${httpUrl}`));
    }, timeoutMs);
    req.on("close", () => clearTimeout(timer));
    req.on("error", reject);
    req.end();
  });
}

export async function resolveDomainForMode(configPath, mode) {
  const configUrl = pathToFileURL(path.resolve(configPath)).href;
  const { default: loadConfig } = await import(configUrl);
  if (typeof loadConfig !== "function") {
    throw new Error(`${configPath} default export must be a function`);
  }
  const config = loadConfig({ mode });
  const domain = config?.worker?.domains?.[0];
  if (typeof domain !== "string" || domain.trim() === "") {
    throw new Error(`No worker domain configured for mode '${mode}' in ${configPath}`);
  }
  return `https://${domain.trim()}`;
}

async function runCli(argv) {
  const [cmd, ...rest] = argv;
  if (cmd === "--check-headers" && (rest.length === 3 || rest.length === 4)) {
    const [redirectFile, indexFile, wasmFile, expectedOrigin = null] = rest;
    const redirect = parseRawHttpHeaders(fs.readFileSync(redirectFile, "utf8"));
    const index = parseRawHttpHeaders(fs.readFileSync(indexFile, "utf8"));
    const wasm = parseRawHttpHeaders(fs.readFileSync(wasmFile, "utf8"));
    if (hasSetCookie(redirect.headers)) {
      throw new Error("Unexpected Set-Cookie header on HTTP redirect response");
    }
    validateRedirect(redirect.status, redirect.headers.location, expectedOrigin);
    if (index.status !== 200) {
      throw new Error(`Expected HTTP 200 for index response, got ${index.status}`);
    }
    validateSecurityHeaders(index.headers);
    if (wasm.status !== 200) {
      throw new Error(`Expected HTTP 200 for wasm response, got ${wasm.status}`);
    }
    if (hasSetCookie(wasm.headers)) {
      throw new Error("Unexpected Set-Cookie header on wasm response");
    }
    validateWasmMime(getHeader(wasm.headers, "content-type"));
    return;
  }
  if (cmd === "--domain-for-mode" && rest.length === 2) {
    const url = await resolveDomainForMode(rest[0], rest[1]);
    console.log(url);
    return;
  }
  throw new Error(
    "Usage: web-edge-policy.mjs --check-headers <redirect> <index> <wasm> [expected_origin] | --domain-for-mode <config> <mode>",
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  runCli(process.argv.slice(2)).catch((err) => {
    console.error(`web-edge-policy: ${err.message}`);
    process.exit(1);
  });
}
