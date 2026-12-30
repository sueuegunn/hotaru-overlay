import { defineConfig } from "vite";
import { resolve } from "node:path";

// Two pages, one per window: the overlay and the settings. The tray menu is
// built in Rust.
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    rollupOptions: {
      input: {
        overlay: resolve(__dirname, "overlay.html"),
        settings: resolve(__dirname, "settings.html"),
      },
    },
  },
});
