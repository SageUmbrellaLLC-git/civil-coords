import { defineConfig } from "vite";

export default defineConfig({
  base: "/sdk/civil-coords/",
  server: {
    fs: {
      allow: ["../.."],
    },
  },
  build: {
    outDir: "dist",
    assetsInlineLimit: 0,
  },
});
