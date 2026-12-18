import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";

function get(path: string): Promise<Response> {
	return worker.fetch(new Request(`${ORIGIN}${path}`), env);
}

describe("getting started", () => {
	it("walks through install, use and asking your AI", async () => {
		const response = await get("/guide");
		const page = await response.text();
		expect(response.status).toBe(200);
		expect(response.headers.get("content-type")).toContain("text/html");
		for (const heading of ["Install", "Use your marbles", "What the colours mean", "Ask your AI for a new marble", "If something looks wrong"]) {
			expect(page).toContain(`<h2>${heading}</h2>`);
		}
	});

	it("puts the install line first and the download after it, on our own address", async () => {
		const page = await (await get("/guide")).text();
		expect(page).toContain('<a href="/download">Download the installer</a>');
		expect(page.indexOf(`<pre>irm ${ORIGIN}/install.ps1 | iex</pre>`)).toBeLessThan(page.indexOf('href="/download"'));
	});

	it("installs with one line from the address it was opened at", async () => {
		const page = await (await get("/guide")).text();
		expect(page).toContain(`<pre>irm ${ORIGIN}/install.ps1 | iex</pre>`);
		expect(page).toContain(`run "irm ${ORIGIN}/install.ps1 | iex" in Windows PowerShell`);
	});

	it("gives Claude a sentence that asks it to suggest marbles", async () => {
		const page = await (await get("/guide")).text();
		expect(page).toContain("<pre>Suggest a few marbles for my taskbar that I'd use every day.");
	});

	it("serves the install script, plain ASCII so Windows PowerShell 5.1 reads it right", async () => {
		const response = await get("/install.ps1");
		const script = await response.text();
		expect(response.status).toBe(200);
		expect(response.headers.get("content-type")).toBe("text/plain; charset=utf-8");
		expect(script).toContain("releases/latest/download/Marbles-win-Setup.exe");
		expect(script).toContain("& $cli setup");
		expect(script.indexOf("VerifiedAndReputablePolicyState")).toBeLessThan(script.indexOf("Invoke-WebRequest"));
		expect(script).toContain(`Getting started: ${ORIGIN}/guide`);
		expect(script).not.toContain("{{origin}}");
		expect(script).not.toMatch(/invite|sign in/i);
		expect(/^[\x09\x0a\x0d\x20-\x7e]*$/.test(script)).toBe(true);
	});

	it("needs no invite, account or sign-in, and says where the marbles come from", async () => {
		const page = await (await get("/guide")).text();
		expect(page).not.toMatch(/your invite|sign in|signed in|sign out|password|\/account|\/forgot/i);
		expect(page).toContain("There is no account and no invite");
	});

	it("connects the calendar from its marble", async () => {
		const page = await (await get("/guide")).text();
		expect(page).toContain("hover the <b>Calendar</b> marble");
		expect(page).toContain("offers to connect Google");
		expect(page).toContain("iCal link");
	});

	it("sends feedback and problems to GitHub", async () => {
		const page = await (await get("/guide")).text();
		expect(page).toContain('<a href="https://github.com/brunomikoski/marbles/issues">GitHub issues</a>');
		expect(page).toContain("Send feedback (it opens a new issue on GitHub)");
	});

	it("points to the source for people who want to build their own", async () => {
		const page = await (await get("/guide")).text();
		expect(page).toContain('<section class="band alt" id="source">');
		expect(page).toContain('<a href="https://github.com/brunomikoski/marbles">github.com/brunomikoski/marbles</a>');
	});

	it("is linked from the home page", async () => {
		expect(await (await get("/")).text()).toContain('<a href="/guide">Getting started</a>');
	});
});
