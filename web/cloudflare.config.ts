export default {
  worker: {
    name: "crust-web",
    compatibilityDate: "2026-12-17",
    domains: ["crust.run", "crust.lesserlasagna.com"],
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
