window.addEventListener("keydown", (event) => {
  if (!(event.ctrlKey || event.metaKey)) return;
  const tag = event.target?.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA") return;
  if (
    event.key === "+" ||
    event.key === "=" ||
    event.key === "-" ||
    event.key === "_" ||
    event.key === "0" ||
    event.key.toLowerCase() === "o" ||
    event.key.toLowerCase() === "s"
  ) {
    event.preventDefault();
  }
});

async function boot() {
  const { default: init, start_crust } = await import("./crust_app.js");
  await init();
  await start_crust("crust-canvas");
  document.documentElement.dataset.crustReady = "true";
}

boot().catch((err) => {
  document.documentElement.dataset.crustReady = "error";
  const banner = document.getElementById("crust-error");
  if (banner) {
    banner.textContent = "Crust failed to initialize WebAssembly/WebGL: " + String(err);
    banner.style.display = "block";
  }
  console.error(err);
});
