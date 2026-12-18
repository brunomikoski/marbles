import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";
const TEN_YEARS = 10 * 365 * 24 * 3600;

function send(path: string, method = "GET", body?: string): Promise<Response> {
	return worker.fetch(new Request(`${ORIGIN}${path}`, { method, body }), env);
}

describe("old installs", () => {
	it("get a pass that never runs out, from any email", async () => {
		const before = Math.floor(Date.now() / 1000);
		const response = await send("/v1/pass", "POST", JSON.stringify({ version: "0.1.0-dev.11" }));
		const body = (await response.json()) as { email: string; pass: string; expires_at: number };
		expect(response.status).toBe(200);
		expect(body.email).toBe("");
		expect(body.pass).toBe("open");
		expect(body.expires_at).toBeGreaterThanOrEqual(before + TEN_YEARS);
		expect(body.expires_at).toBeLessThanOrEqual(before + TEN_YEARS + 60);
	});

	it("sign out without a fuss", async () => {
		const response = await send("/v1/session", "DELETE");
		expect(response.status).toBe(204);
		expect(await response.text()).toBe("");
	});

	it("are told to update when they try to sign in", async () => {
		const response = await send("/v1/session", "POST", JSON.stringify({ id_token: "x" }));
		expect(response.status).toBe(410);
		const body = (await response.json()) as { error: string; message: string };
		expect(body.error).toBe("gone");
		expect(body.message).toContain("no longer needs an account");
		expect(body.message).toContain("Update Marbles");
	});

	it("are told where feedback goes when they send a report", async () => {
		const response = await send("/v1/report", "POST", "{}");
		expect(response.status).toBe(410);
		const body = (await response.json()) as { error: string; message: string };
		expect(body.error).toBe("gone");
		expect(body.message).toContain("GitHub issues");
	});
});

describe("old account addresses", () => {
	const paths = ["/signin", "/account", "/account/pc", "/forgot", "/admin", `/password/${"a".repeat(43)}`, `/mail/off/${"a".repeat(22)}`];

	it("show one page that says Marbles is free and gives the install line", async () => {
		for (const path of paths) {
			for (const method of ["GET", "POST"]) {
				const response = await send(path, method, method === "POST" ? "x=1" : undefined);
				const page = await response.text();
				expect(response.status).toBe(200);
				expect(response.headers.get("content-type")).toContain("text/html");
				expect(response.headers.get("x-robots-tag")).toBe("noindex");
				expect(page).toContain("free and open source");
				expect(page).toContain(`irm ${ORIGIN}/install.ps1 | iex`);
				expect(page).toContain('href="/download"');
				expect(page).toContain('href="/guide"');
				expect(page).toContain('href="https://github.com/brunomikoski/marbles"');
			}
		}
	});

	it("leave other addresses alone", async () => {
		expect((await send("/accounts")).status).toBe(404);
		expect((await send("/password/")).status).toBe(404);
	});
});
