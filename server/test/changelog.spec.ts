import { env } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import { changelog, releases } from "../src/changelog";
import worker from "../src/index";

const LOG = `# Changelog

## [Unreleased]

- Not out yet.

## [0.2.0] - 2026-12-10

### Highlights

- A new **weather** marble.

### Added

- The weather marble, with \`hourly\` forecasts. See [the guide](https://marbles.bar/guide).

### Fixed

- A <script> in a note stays text.

## [0.1.0] - 2026-12-01

### Added

- First release.
`;

describe("changelog", () => {
	it("lists released versions newest first and leaves Unreleased out", () => {
		const list = releases(LOG);
		expect(list.map((release) => release.version)).toEqual(["0.2.0", "0.1.0"]);
		expect(list[0].highlights).toEqual(["A new **weather** marble."]);
		expect(list[0].groups.map((group) => group.title)).toEqual(["Added", "Fixed"]);
		expect(list[1].highlights).toEqual([]);
	});

	it("gives each version an anchor the app links to, and hides the details behind the highlights", () => {
		const page = changelog(LOG);
		expect(page).toContain('<article id="0.2.0">');
		expect(page).toContain("<li>A new <b>weather</b> marble.</li>");
		expect(page).toContain("<summary>Everything that changed</summary>");
		expect(page).toContain('<a href="https://marbles.bar/guide">the guide</a>');
		expect(page).toContain("<code>hourly</code>");
		expect(page).toContain("A &lt;script&gt; in a note stays text.");
		expect(page).not.toContain("Not out yet.");
	});

	it("serves the shipped changelog at /changelog", async () => {
		const response = await worker.fetch(new Request("https://api.test/changelog"), env);
		expect(response.status).toBe(200);
		expect(response.headers.get("content-type")).toContain("text/html");
		expect(await response.text()).toContain('<article id="0.1.0-dev.6">');
	});
});
