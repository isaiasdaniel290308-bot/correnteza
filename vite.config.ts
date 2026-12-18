import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// QBT_URL só é usado ao rodar no navegador (npm run dev) para testar a interface
const qbt = process.env.QBT_URL || "http://127.0.0.1:8080";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  optimizeDeps: {
    exclude: ["jassub"],
    include: ["jassub > throughput", "jassub > abslink", "jassub > abslink/w3c", "jassub > lfa-ponyfill", "jassub > rvfc-polyfill"],
  },
  worker: { format: "es" },
  server: {
    port: 1420,
    strictPort: true,
    proxy: {
      "/api": {
        target: qbt,
        changeOrigin: true,
        headers: { Referer: qbt, Origin: qbt },
      },
    },
  },
  build: { target: "es2021", chunkSizeWarningLimit: 900 },
});
