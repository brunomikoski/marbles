import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";

describe("showcase", () => {
	it("sends the old address to the homepage", async () => {
		const response = await worker.fetch(new Request(`${ORIGIN}/showcase`), env);
		expect(response.status).toBe(301);
		expect(response.headers.get("location")).toBe(`${ORIGIN}/`);
	});
});
