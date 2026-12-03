declare namespace Cloudflare {
	interface Env {
		PASS_KEY: string;
		SHOWCASE_PASSWORD: string;
		TEST_MIGRATIONS: import("cloudflare:test").D1Migration[];
		TEST_PASS_PUBLIC: string;
	}
}
