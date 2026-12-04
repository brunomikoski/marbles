declare namespace Cloudflare {
	interface Env {
		PASS_KEY: string;
		SHOWCASE_PASSWORD: string;
		RELEASE_KEY: string;
		TEST_MIGRATIONS: import("cloudflare:test").D1Migration[];
		TEST_PASS_PUBLIC: string;
	}
}
