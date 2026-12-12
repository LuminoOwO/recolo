import { defineConfig } from "vite";

// Tauri expects a fixed port; the dev server isn't exposed on the network.
export default defineConfig({
  clearScreen: false,
  // Rust build output (src-tauri/target, target, the Android project) isn't watched: it holds so many
// files that the system runs out of file watchers.
  server: { port: 1430, strictPort: true, host: false, watch: { ignored: ["**/src-tauri/**", "**/target/**", "**/crates/**"] } },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: { target: "es2021", sourcemap: false, chunkSizeWarningLimit: 800 },
});
