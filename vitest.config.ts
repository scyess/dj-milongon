import { defineConfig, mergeConfig } from "vitest/config";
import viteConfig from "./vite.config.ts";

export default mergeConfig(
  viteConfig(),
  defineConfig({
    test: {
      environment: "jsdom",
      globals: true,
      setupFiles: ["./src/test/setup.ts"],
      include: ["src/**/*.test.{ts,tsx}"],
      // `npm run coverage`. The build fails below these numbers.
      coverage: {
        provider: "v8",
        include: ["src/**/*.{ts,tsx}"],
        exclude: [
          "src/ipc/bindings/**",
          "src/test/**",
          "src/**/*.test.{ts,tsx}",
          "src/main.tsx",
          "src/display/main.tsx",
        ],
        reporter: ["text-summary", "text"],
        thresholds: { lines: 90, functions: 90, branches: 85, statements: 90 },
      },
    },
  }),
);
