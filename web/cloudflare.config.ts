export default ({ mode = "production" }: { mode?: string } = {}) => {
  const isStaging = mode === "staging";
  if (mode !== "production" && !isStaging) {
    throw new Error(`Unsupported Cloudflare deploy mode: ${mode}`);
  }
  return {
    worker: {
      name: isStaging ? "crust-web-staging" : "crust-web",
      compatibilityDate: "2026-12-17",
      domains: [isStaging ? "staging.crust.run" : "crust.run"],
      observability: {
        enabled: true,
        logs: {
          enabled: true,
        },
        traces: {
          enabled: true,
        },
      },
    },
  };
};
