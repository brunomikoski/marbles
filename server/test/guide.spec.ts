import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";

function get(path: string): Promise<Response> {
	return worker.fetch(new Request(`${ORIGIN}${path}`), env);
}

describe("getting started", () => {
	it("walks through install, use and asking Claude", async () => {
		const response = await get("/guide");
		const page = await response.text();
		expect(response.status).toBe(200);
		expect(response.headers.get("content-type")).toContain("text/html");
		for (const heading of ["Before you install", "Install", "Use your marbles", "What the colours mean", "Ask Claude for a new marble", "If something looks wrong"]) {
			expect(page).toContain(`<h2>${heading}</h2>`);
		}
	});

	it("installs the skill from the address it was opened at", async () => {
		const page = await (await get("/guide")).text();
		expect(page).toContain(`Invoke-WebRequest ${ORIGIN}/skills/marbles/SKILL.md -UseBasicParsing -OutFile "$dir/SKILL.md"`);
		expect(page).toContain('$dir = "$HOME/.claude/skills/marbles"');
	});

	it("serves the skill it installs", async () => {
		const response = await get("/skills/marbles/SKILL.md");
		expect(response.status).toBe(200);
		expect(response.headers.get("content-type")).toBe("text/markdown; charset=utf-8");
		expect(await response.text()).toMatch(/^---\r?\nname: marbles\r?\n/);
	});

	it("is linked from the home page", async () => {
		expect(await (await get("/")).text()).toContain('<a href="/guide">Getting started</a>');
	});
});
