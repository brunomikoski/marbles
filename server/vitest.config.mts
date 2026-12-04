import { generateKeyPairSync } from "node:crypto";
import path from "node:path";
import { cloudflareTest, readD1Migrations } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig(async () => {
	const migrations = await readD1Migrations(path.join(import.meta.dirname, "migrations"));
	const pair = generateKeyPairSync("ed25519");
	return {
		plugins: [
			cloudflareTest({
				wrangler: { configPath: "./wrangler.jsonc" },
				miniflare: {
					bindings: {
						TEST_MIGRATIONS: migrations,
						TEST_PASS_PUBLIC: pair.publicKey.export({ format: "jwk" }).x ?? "",
						GOOGLE_CLIENT_IDS: "web.apps.googleusercontent.com, desktop.apps.googleusercontent.com",
						GOOGLE_WEB_CLIENT_ID: "web.apps.googleusercontent.com",
						PASS_KEY: pair.privateKey.export({ format: "der", type: "pkcs8" }).toString("base64url"),
						SHOWCASE_PASSWORD: "m4rbl3s",
						RELEASE_KEY: "test-release-key",
						RESEND_API_KEY: "re_test",
					},
				},
			}),
		],
		test: {
			setupFiles: ["./test/migrate.ts"],
		},
	};
});
