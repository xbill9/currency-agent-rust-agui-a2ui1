import { defineConfig, globalIgnores } from "eslint/config";
import nextVitals from "eslint-config-next/core-web-vitals";
import nextTs from "eslint-config-next/typescript";

export default defineConfig([
  ...nextVitals,
  ...nextTs,
  // Leftovers from the CopilotKit starter and build output (see CLAUDE.md).
  globalIgnores([".next/**", "out/**", "next-env.d.ts", "scripts/**", "docker/**", "fixtures/**"]),
]);
