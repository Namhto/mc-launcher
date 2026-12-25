import js from "@eslint/js";
import reactHooks from "eslint-plugin-react-hooks";
import { defineConfig, globalIgnores } from "eslint/config";
import tseslint from "typescript-eslint";
import { ownText } from "./tools/eslint/own-text.js";

export default defineConfig([
  globalIgnores([".claude/", "dist/", "target/", "builds/", "docs/", "src-tauri/", "src/core/bindings.ts"]),
  js.configs.recommended,
  {
    files: ["**/*.{ts,tsx}"],
    extends: [tseslint.configs.recommendedTypeChecked, reactHooks.configs.flat.recommended],
    languageOptions: { parserOptions: { projectService: true } },
  },
  {
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["**/*.test.{ts,tsx}"],
    plugins: { launcher: { rules: { "own-text": ownText } } },
    rules: { "launcher/own-text": "error" },
  },
]);
