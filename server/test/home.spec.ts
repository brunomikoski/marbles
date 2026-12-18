import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";

describe("home page", () => {
	it("is the whole homepage, open to everyone", async () => {
		const response = await worker.fetch(new Request(`${ORIGIN}/`), env);
		const page = await response.text();
		expect(response.status).toBe(200);
		expect(page).toContain('id="s-hero"');
		expect(page).toContain('id="build"');
		expect(page).not.toContain('type="password"');
		expect(page).not.toContain('type="email"');
	});

	it("takes no sign-ups", async () => {
		const response = await worker.fetch(new Request(`${ORIGIN}/`, { method: "POST", body: new URLSearchParams({ email: "ana@example.com" }) }), env);
		expect(response.status).toBe(404);
	});

	it("gives shared links a 1200 by 630 preview image", async () => {
		const page = await (await worker.fetch(new Request(`${ORIGIN}/`), env)).text();
		expect(page).toContain('<meta property="og:image" content="https://marbles.bar/og.png">');
		expect(page).toContain('<meta name="twitter:card" content="summary_large_image">');
		const image = await worker.fetch(new Request(`${ORIGIN}/og.png`), env);
		expect(image.status).toBe(200);
		expect(image.headers.get("content-type")).toBe("image/png");
		const bytes = new DataView(await image.arrayBuffer());
		expect(bytes.getUint32(0)).toBe(0x89504e47);
		expect([bytes.getUint32(16), bytes.getUint32(20)]).toEqual([1200, 630]);
	});
});
