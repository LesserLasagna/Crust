# Design: WebAssembly Bundle Favicon

## Overview

1. **Asset (`web/favicon.ico`)**:
   - Provide a compact valid `.ico` file (`web/favicon.ico`) matching Crust's Nocturne Forge palette (`#202538` / `#fc6183` / `#fee484`).
2. **HTML Link (`web/index.html`)**:
   - Add `<link rel="icon" type="image/x-icon" href="/favicon.ico" />` inside `<head>` so browsers find the icon both via `<link rel="icon">` and the default `/favicon.ico` probe.
3. **Bundle Staging & Verification (`scripts/build-wasm`, `scripts/test-deploy-web`)**:
   - `scripts/build-wasm` copies `web/favicon.ico` into `$dist_dir/favicon.ico` alongside `index.html`, `crust_app.js`, and `crust_app_bg.wasm`.
   - `scripts/test-deploy-web` asserts that `$dist_dir/favicon.ico` is non-empty and `$dist_dir/index.html` contains `<link rel="icon"`.
