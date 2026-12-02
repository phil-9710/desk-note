import { cloudflareTest, readD1Migrations } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig(async () => {
  const migrations = await readD1Migrations(new URL("./migrations", import.meta.url).pathname);
  return {
    plugins: [
      cloudflareTest({
        wrangler: { configPath: "./wrangler.toml" },
        miniflare: {
          bindings: {
            TEST_MIGRATIONS: migrations,
            WIDGET_KEY: "test-widget-key",
            BOT_KEY_YELLO: "test-yello-key",
            BOT_KEY_NED: "test-ned-key",
            BOT_KEY_FIN: "test-fin-key",
            DESKLIST_ALLOW_TEST_CLOCK: "1",
            RATE_LIMIT_PER_MINUTE: "12",
            TOMORROW_HOUR_MYT: "9",
          },
        },
      }),
    ],
    test: {
      fileParallelism: false,
      sequence: { concurrent: false },
    },
  };
});
