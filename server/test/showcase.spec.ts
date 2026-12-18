import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import showcase from "../../showcase/index.html";
import worker from "../src/index";

const ORIGIN = "https://api.test";
const REPO = "https://github.com/brunomikoski/marbles";

describe("showcase", () => {
	it("sends the old address to the homepage", async () => {
		const response = await worker.fetch(new Request(`${ORIGIN}/showcase`), env);
		expect(response.status).toBe(301);
		expect(response.headers.get("location")).toBe(`${ORIGIN}/`);
	});

	it("has no form, no email field and no sign-in or invite", () => {
		expect(showcase).not.toMatch(/<form\b/i);
		expect(showcase).not.toMatch(/type="email"/i);
		expect(showcase).not.toContain('action="/"');
		expect(showcase).not.toContain("/account");
		expect(showcase).not.toMatch(/private beta|request an invite|get an invite|sign in/i);
	});

	it("offers the install line with a copy button, then the installer, then the repo", () => {
		const block = /<div class="install" id="install">[\s\S]*?\n<\/div>/.exec(showcase)?.[0] ?? "";
		const line = block.indexOf("<code>irm https://marbles.bar/install.ps1 | iex</code>");
		const copy = block.indexOf("<button");
		const installer = block.indexOf('href="/download"');
		const repo = block.indexOf(`href="${REPO}"`);
		expect(line).toBeGreaterThan(-1);
		expect(copy).toBeGreaterThan(line);
		expect(installer).toBeGreaterThan(copy);
		expect(repo).toBeGreaterThan(installer);
	});

	it("points every call to action at the install block", () => {
		expect(showcase).not.toContain('href="#join"');
		expect(showcase).toContain('<a class="go sm" href="#install">Download</a>');
		expect(showcase).toContain('<a class="go" href="#install">Download Marbles</a>');
	});

	it("links the repository from the header and the footer", () => {
		expect(showcase).toMatch(new RegExp(`<a class="gh" href="${REPO}">`));
		expect(showcase).toMatch(new RegExp(`<footer>.*<a href="${REPO}">GitHub</a>`));
	});

	it("says it is free and open source where search and sharing read it", () => {
		expect(showcase).toMatch(/<meta name="description" content="[^"]*Free and open source/);
		expect(showcase).toMatch(/<meta property="og:description" content="[^"]*Free and open source/);
	});

	it("lists only what really leaves the PC, with no sign-in and no feedback upload", () => {
		const leaves = /<ul class="leaves">([\s\S]*?)<\/ul>/.exec(showcase)?.[1] ?? "";
		for (const item of ["Calendar", "Weather", "Prices", "Updates", "Feedback"]) {
			expect(leaves).toContain(`<b>${item}</b>`);
		}
		expect(leaves).not.toContain("Sign-in");
		expect(leaves).toContain("Nothing is sent");
	});

	it("answers that no account is needed and that it is free and open source", () => {
		const account = /<summary>Do I need an account\?<\/summary><p>([\s\S]*?)<\/p>/.exec(showcase)?.[1] ?? "";
		expect(account.startsWith("No.")).toBe(true);
		const free = /<summary>Is it free\?<\/summary><p>([\s\S]*?)<\/p>/.exec(showcase)?.[1] ?? "";
		expect(free).toContain("MIT");
		expect(free).toContain(REPO);
	});

	it("keeps the vibe-code answer and the install warning", () => {
		expect(showcase).toContain("Why download this when I could vibe-code my own?");
		expect(showcase).toContain("send a pull request");
		expect(showcase).toContain("Why does Windows warn me when I install it?");
	});

	it("never claims that nothing leaves the PC", () => {
		expect(showcase.toLowerCase()).not.toContain("nothing leaves your");
		expect(showcase.toLowerCase()).not.toContain("lightest");
	});
});
