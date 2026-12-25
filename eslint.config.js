import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import tseslint from "typescript-eslint";

export default tseslint.config(
  {
    ignores: ["dist", "node_modules", "src-tauri", "target", "tests", "coverage"],
  },
  {
    files: ["**/*.{ts,tsx,js}"],
    extends: [js.configs.recommended, ...tseslint.configs.recommended],
    plugins: {
      "react-hooks": reactHooks,
      "react-refresh": reactRefresh,
    },
    languageOptions: {
      ecmaVersion: 2022,
      globals: globals.browser,
    },
    rules: {
      ...reactHooks.configs.recommended.rules,
      "react-refresh/only-export-components": ["warn", { allowConstantExport: true }],
      "no-restricted-globals": [
        "error",
        { name: "fetch", message: "Zero rede no frontend (AC19): use IPC Tauri local." },
        { name: "XMLHttpRequest", message: "Zero rede no frontend (AC19): use IPC Tauri local." },
        { name: "WebSocket", message: "Zero rede no frontend (AC19): use IPC Tauri local." },
        { name: "EventSource", message: "Zero rede no frontend (AC19): use IPC Tauri local." },
      ],
    },
  },
  {
    files: ["*.config.{js,ts}", "vitest.config.ts", "postcss.config.js"],
    languageOptions: {
      globals: globals.node,
    },
  },
);
