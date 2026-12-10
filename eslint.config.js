import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

export default tseslint.config(
  { ignores: ["dist", "src-tauri", "coverage"] },
  {
    files: ["**/*.{ts,tsx}"],
    extends: [js.configs.recommended, ...tseslint.configs.recommended],
    languageOptions: { globals: globals.browser },
    plugins: { "react-hooks": reactHooks },
    rules: { ...reactHooks.configs.recommended.rules },
  },
  {
    // Scripts run by Node (`npm run check-setup`), in plain JavaScript.
    files: ["scripts/**/*.mjs"],
    extends: [js.configs.recommended],
    languageOptions: { globals: globals.node },
  },
  {
    // The setup check may have to run on an old Node, to say "upgrade Node".
    files: ["scripts/check-setup.mjs", "scripts/setup-checks.mjs"],
    rules: {
      "no-restricted-syntax": [
        "error",
        { selector: "ChainExpression", message: "No `?.`: old Node can't run it." },
        {
          selector: "LogicalExpression[operator='??']",
          message: "No `??`: old Node can't run it.",
        },
      ],
    },
  },
);
