import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";

function open(cookie = ""): Promise<Response> {
	const headers: Record<string, string> = {};
	if (cookie) {
		headers.cookie = cookie;
	}
	return worker.fetch(new Request(`${ORIGIN}/showcase`, { headers }), env);
}

function enter(password: string, secret = env.SHOWCASE_PASSWORD): Promise<Response> {
	const body = new FormData();
	body.set("password", password);
	return worker.fetch(new Request(`${ORIGIN}/showcase`, { method: "POST", body }), { ...env, SHOWCASE_PASSWORD: secret });
}

function ticket(response: Response): string {
	return (response.headers.get("set-cookie") ?? "").split(";")[0];
}

describe("showcase", () => {
	it("asks for the password first", async () => {
		const response = await open();
		const page = await response.text();
		expect(response.status).toBe(200);
		expect(page).toContain('type="password"');
		expect(page).not.toContain("Drag it, snap it, merge it");
	});

	it("turns a wrong password away", async () => {
		const response = await enter("marbles");
		expect(response.status).toBe(401);
		expect(response.headers.get("set-cookie")).toBeNull();
		expect(await response.text()).toContain("That password isn't right");
	});

	it("lets the right password in and remembers it", async () => {
		const response = await enter(" M4rbl3s ");
		expect(response.status).toBe(303);
		expect(response.headers.get("location")).toBe("/showcase");
		expect(response.headers.get("set-cookie")).toContain("HttpOnly");
		const shown = await open(`other=1; ${ticket(response)}`);
		expect(await shown.text()).toContain("Drag it, snap it, merge it");
	});

	it("forgets the old cookie when the password changes", async () => {
		const response = await enter("m4rbl3s");
		const shown = await worker.fetch(new Request(`${ORIGIN}/showcase`, { headers: { cookie: ticket(response) } }), {
			...env,
			SHOWCASE_PASSWORD: "something else",
		});
		expect(await shown.text()).not.toContain("Drag it, snap it, merge it");
	});

	it("stays shut when no password is set", async () => {
		const response = await enter("", "");
		expect(response.status).toBe(401);
	});
});
