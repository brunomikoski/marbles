import { env, SELF } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import worker from "../src/index";

const ORIGIN = "https://api.test";
const SITE = "https://marbles.bar";
const INDEXED = ["/", "/guide", "/changelog", "/privacy"];

function get(path: string, method = "GET", origin = ORIGIN): Promise<Response> {
	return worker.fetch(new Request(`${origin}${path}`, { method, redirect: "manual" }), env);
}

function attribute(page: string, pattern: RegExp): string {
	return pattern.exec(page)?.[1] ?? "";
}

describe("search engines", () => {
	it("may crawl everything and find the sitemap from robots.txt", async () => {
		const response = await get("/robots.txt");
		const text = await response.text();
		expect(response.headers.get("content-type")).toContain("text/plain");
		expect(text).toContain("User-agent: *\nAllow: /");
		expect(text).toContain(`Sitemap: ${SITE}/sitemap.xml`);
		expect(text).not.toContain("Disallow");
	});

	it("lists every public page in the sitemap, and each one answers", async () => {
		const response = await get("/sitemap.xml");
		const xml = await response.text();
		expect(response.headers.get("content-type")).toContain("application/xml");
		const listed = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]);
		expect(listed).toEqual(INDEXED.map((path) => `${SITE}${path}`));
		for (const path of INDEXED) {
			expect((await get(path)).status).toBe(200);
		}
	});

	it("gives each public page a canonical address, a short description and a link preview", async () => {
		for (const path of INDEXED) {
			const response = await get(path);
			const page = await response.text();
			expect(response.headers.get("x-robots-tag")).toBeNull();
			expect(page).toContain(`<link rel="canonical" href="${SITE}${path}">`);
			expect(page).toContain(`<meta property="og:url" content="${SITE}${path}">`);
			expect(page).toContain(`<meta property="og:image" content="${SITE}/og.png">`);
			const description = attribute(page, /<meta name="description" content="([^"]+)">/);
			expect(description.length).toBeGreaterThan(70);
			expect(description.length).toBeLessThanOrEqual(160);
		}
	});

	it("keeps the old account pages and missing pages out of search results", async () => {
		for (const path of ["/account", "/forgot", "/signin", `/password/${"a".repeat(43)}`, `/mail/off/${"a".repeat(22)}`, "/nothing"]) {
			expect((await get(path)).headers.get("x-robots-tag")).toBe("noindex");
		}
	});

	it("describes the app and answers the homepage's questions in structured data", async () => {
		const page = await (await get("/")).text();
		const json = attribute(page, /<script type="application\/ld\+json">([\s\S]*?)<\/script>/);
		const graph: Record<string, unknown>[] = JSON.parse(json)["@graph"];
		const kinds = graph.map((node) => node["@type"]);
		expect(kinds).toEqual(["Organization", "WebSite", "SoftwareApplication", "FAQPage"]);
		const app = graph[2];
		expect(app.operatingSystem).toBe("Windows 11");
		expect(app.description).toBe(attribute(page, /<meta name="description" content="([^"]+)">/));
		const questions = (graph[3].mainEntity as { name: string; acceptedAnswer: { text: string } }[]).map((entry) => entry.name);
		const summaries = [...page.matchAll(/<summary>([^<]+)<\/summary>/g)].map((match) => match[1]);
		expect(summaries.length).toBeGreaterThan(0);
		expect(questions).toEqual(summaries);
		expect(json).not.toContain("</");
	});
});

describe("addresses", () => {
	it("moves plain http to https, keeping the path and query", async () => {
		const response = await get("/guide?from=mail", "GET", "http://marbles.bar");
		expect(response.status).toBe(308);
		expect(response.headers.get("location")).toBe(`${SITE}/guide?from=mail`);
	});

	it("sends www to the bare domain", async () => {
		const response = await get("/privacy", "GET", "https://www.marbles.bar");
		expect(response.status).toBe(301);
		expect(response.headers.get("location")).toBe(`${SITE}/privacy`);
	});

	it("tells browsers to stay on https", async () => {
		expect((await get("/")).headers.get("strict-transport-security")).toBe("max-age=31536000");
	});

	it("answers HEAD like GET without a body, including PowerShell's Content-Length of zero", async () => {
		for (const path of ["/", "/guide", "/og.png", "/install.ps1", "/download"]) {
			const plain = await get(path);
			const powershell = await SELF.fetch(`${ORIGIN}${path}`, {
				method: "HEAD",
				headers: { "Content-Length": "0" },
				redirect: "manual",
			});
			expect(plain.status, path).toBe(path === "/download" ? 302 : 200);
			for (const response of [await get(path, "HEAD"), powershell]) {
				expect(response.status, path).toBe(plain.status);
				expect(response.headers.get("location"), path).toBe(plain.headers.get("location"));
				expect(response.headers.get("content-type"), path).toBe(plain.headers.get("content-type"));
				expect(await response.text(), path).toBe("");
			}
		}
	});
});

describe("missing pages", () => {
	it("shows a page with a way home", async () => {
		const response = await get("/no-such-page");
		const page = await response.text();
		expect(response.status).toBe(404);
		expect(response.headers.get("content-type")).toContain("text/html");
		expect(page).toContain('<header class="top">');
		expect(page).toContain('href="/"');
	});

	it("still answers the app's API in JSON", async () => {
		const response = await get("/v1/nothing");
		expect(response.status).toBe(404);
		expect(await response.json()).toMatchObject({ error: "not_found" });
	});
});

describe("icons", () => {
	it("serves a favicon.ico for browsers and search results", async () => {
		const response = await get("/favicon.ico");
		expect(response.headers.get("content-type")).toBe("image/x-icon");
		const bytes = new DataView(await response.arrayBuffer());
		expect(bytes.getUint32(0)).toBe(0x00000100);
	});

	it("serves a 180 by 180 home screen icon", async () => {
		const response = await get("/apple-touch-icon.png");
		expect(response.headers.get("content-type")).toBe("image/png");
		const bytes = new DataView(await response.arrayBuffer());
		expect(bytes.getUint32(0)).toBe(0x89504e47);
		expect([bytes.getUint32(16), bytes.getUint32(20)]).toEqual([180, 180]);
	});
});
