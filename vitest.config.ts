import { defineConfig, mergeConfig } from "vitest/config";
import viteConfig from "./vite.config.ts";

export default mergeConfig(
  viteConfig(),
  defineConfig({
    test: {
      environment: "jsdom",
      globals: true,
      setupFiles: ["./src/test/setup.ts"],
      // A stylesheet's text, imported with `?raw` (a test keeps a table's
      // usual column widths and its CSS alike); other stylesheets stay
      // empty in the tests, as Vitest leaves them.
      css: { include: [/\.css\?raw$/] },
      include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.mjs"],
      // `npm run coverage`. The build fails below these numbers.
      coverage: {
        provider: "v8",
        include: ["src/**/*.{ts,tsx}", "scripts/**/*.mjs"],
        exclude: [
          "src/ipc/bindings/**",
          "src/test/**",
          "src/**/*.test.{ts,tsx}",
          "scripts/**/*.test.mjs",
          // Tested by running them as programs (Git hooks, a throwaway
          // repository), which coverage can't see.
          "scripts/check-setup.mjs",
          "scripts/commit-version.mjs",
          "scripts/install-git-hooks.mjs",
          "scripts/build-installer.mjs",
          // Only the runner: its decisions (check-steps.mjs) are covered.
          "scripts/check.mjs",
          "src/main.tsx",
          "src/display/main.tsx",
        ],
        reporter: ["text-summary", "text"],
        thresholds: { lines: 90, functions: 90, branches: 85, statements: 90 },
      },
    },
  }),
);
