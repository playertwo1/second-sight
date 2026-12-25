import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Porta fixa exigida pelo Tauri (`devUrl` em src-tauri/tauri.conf.json).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    host: "localhost",
    port: 1420,
    strictPort: true,
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
  },
});
