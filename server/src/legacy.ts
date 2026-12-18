import { installLine } from "./guide";
import { page } from "./pages";
import { html, reply } from "./respond";
import { REPO } from "./site";

const TEN_YEARS = 10 * 365 * 24 * 3600;
const ACCOUNT_PAGES = /^\/(?:(?:signin|account|forgot|admin)(?:\/.*)?|password\/.+|mail\/off\/.+)$/;

function door(origin: string): string {
	return page(
		"Marbles is free now",
		"door",
		`<h1>Marbles is free now</h1>
<p class="lede">Marbles is free and open source, and it needs no account. There is no sign-in, no invite and no password any more.</p>
<h2>Get the version without sign-in</h2>
<p>Paste this line in Windows PowerShell. It installs the latest Marbles, or updates the one you have.</p>
<div class="cmd"><pre>${installLine(origin)}</pre></div>
<p class="say">Rather download it? <a href="/download">Download the installer</a>.</p>
<p class="note"><a href="/guide">Getting started</a> · <a href="${REPO}">Marbles on GitHub</a></p>`,
	);
}

export function legacy(request: Request, path: string, origin: string, now: number): Response | null {
	switch (`${request.method} ${path}`) {
		case "POST /v1/pass":
			return Response.json({ email: "", pass: "open", expires_at: now + TEN_YEARS });
		case "DELETE /v1/session":
			return new Response(null, { status: 204 });
		case "POST /v1/session":
			return reply(410, "gone", "Marbles no longer needs an account. Update Marbles to the latest version to use it without signing in.");
		case "POST /v1/report":
			return reply(410, "gone", "Marbles no longer sends reports to a server. Update Marbles; feedback now goes to GitHub issues.");
	}
	if (!ACCOUNT_PAGES.test(path)) {
		return null;
	}
	return html(door(origin));
}
