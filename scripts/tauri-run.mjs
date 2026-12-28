import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const tauriCliPath = require.resolve("@tauri-apps/cli/tauri.js");
const args = process.argv.slice(2);

const result = spawnSync(process.execPath, [tauriCliPath, ...args], {
  stdio: "inherit",
  env: {
    ...process.env,
    // Windows 下 Rust 并发链接容易吃满内存；若外部已显式设置则保留外部值。
    CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? "1",
  },
});

if (result.error) {
  console.error("Failed to launch Tauri CLI:", result.error);
  process.exit(1);
}

process.exit(result.status ?? 1);
