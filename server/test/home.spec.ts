import { env } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";

beforeEach(async () => {
	await env.DB.prepare("delete from waitlist").run();
});

function ask(fields: Record<string, string>): Promise<Response> {
	return worker.fetch(new Request(`${ORIGIN}/`, { method: "POST", body: new URLSearchParams(fields) }), env);
}

async function listed(): Promise<string[]> {
	const rows = await env.DB.prepare("select email from waitlist order by email").all<{ email: string }>();
	return rows.results.map((row) => row.email);
}

describe("home page", () => {
	it("asks for an email to join the beta", async () => {
		const response = await worker.fetch(new Request(`${ORIGIN}/`), env);
		const page = await response.text();
		expect(response.status).toBe(200);
		expect(page).toContain('<form method="post" action="/">');
		expect(page).toContain('type="email" name="email"');
		expect(page).toContain("Request an invite");
	});

	it("is the whole homepage, open to everyone", async () => {
		const page = await (await worker.fetch(new Request(`${ORIGIN}/`), env)).text();
		expect(page).toContain('id="s-hero"');
		expect(page).toContain('id="build"');
		expect(page).not.toContain('type="password"');
	});

	it("shows a sign-up as a done marble where the form was", async () => {
		const page = await (await ask({ email: "ana@example.com" })).text();
		expect(page).toContain('<span class="marble done">');
		expect(page).not.toContain('<form method="post" action="/">');
		expect(page).toContain('id="s-hero"');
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

	it("lets invited people sign in to their account", async () => {
		const page = await (await worker.fetch(new Request(`${ORIGIN}/`), env)).text();
		expect(page).toContain('<a href="/account">Sign in</a>');
	});

	it("puts the email on the waitlist once, however it is typed", async () => {
		const response = await ask({ email: " Ana@Example.com " });
		expect(response.status).toBe(200);
		expect(await response.text()).toContain("We'll email ana@example.com when there's a spot.");
		await ask({ email: "ana@example.com" });
		expect(await listed()).toEqual(["ana@example.com"]);
	});

	it("turns away what isn't an email and keeps what was typed", async () => {
		const response = await ask({ email: "ana@example" });
		const page = await response.text();
		expect(response.status).toBe(400);
		expect(page).toContain("That doesn't look like an email");
		expect(page).toContain('value="ana@example"');
		expect(await listed()).toEqual([]);
	});

	it("turns away a missing or overlong email", async () => {
		expect((await ask({})).status).toBe(400);
		expect((await ask({ email: `${"a".repeat(250)}@example.com` })).status).toBe(400);
		expect(await listed()).toEqual([]);
	});

	it("escapes what it shows back", async () => {
		const page = await (await ask({ email: '"><script>@x.io' })).text();
		expect(page).not.toContain("<script>@");
	});

	it("thanks a bot that filled the hidden field but keeps nothing", async () => {
		const response = await ask({ email: "bot@example.com", website: "spam" });
		expect(response.status).toBe(200);
		expect(await response.text()).toContain("You're on the list");
		expect(await listed()).toEqual([]);
	});
});
