import { execFileSync } from "node:child_process";
import tailwindcss from "@tailwindcss/vite";
import { sveltekit } from "@sveltejs/kit/vite";
import { defineConfig } from "vite";

function git(args: string[]): string | null {
  try {
    return (
      execFileSync("git", args, {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "ignore"],
      }).trim() || null
    );
  } catch {
    return null;
  }
}

const appVersion =
  process.env.APP_VERSION?.trim() ||
  git(["describe", "--tags", "--match", "v*", "--always", "--dirty"]) ||
  "dev";
const appCommit =
  process.env.APP_COMMIT?.trim() || git(["rev-parse", "HEAD"]) || "";

export default defineConfig({
  plugins: [tailwindcss(), sveltekit()],
  define: {
    __APP_VERSION__: JSON.stringify(appVersion),
    __APP_COMMIT__: JSON.stringify(appCommit),
  },
  server: {
    proxy: {
      "/api": "http://localhost:8000",
      "/auth": "http://localhost:8000",
      "/document": "http://localhost:8000",
      "/rooms/ws": {
        target: "http://localhost:8000",
        ws: true,
        changeOrigin: true,
      },
    },
  },
});
