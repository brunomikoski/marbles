import { changelog } from "./changelog";
import { guide, installScript } from "./guide";
import og from "../../showcase/og.png";
import touch from "../../showcase/apple-touch-icon.png";
import favicon from "../../spike/assets/marbles.ico";
import { home } from "./home";
import { legacy } from "./legacy";
import { notFound, privacy } from "./pages";
import { html, reply } from "./respond";
import { HOST, INDEXED, robots, SETUP_URL, SITE, sitemap } from "./site";

const WWW = `www.${HOST}`;
const YEAR = 365 * 24 * 3600;

export default {
	async fetch(request: Request, _env: Cloudflare.Env): Promise<Response> {
		const url = new URL(request.url);
		if (url.hostname === WWW) {
			return Response.redirect(`${SITE}${url.pathname}${url.search}`, 301);
		}
		if (url.hostname === HOST && url.protocol === "http:") {
			url.protocol = "https:";
			return Response.redirect(url.toString(), 308);
		}
		if (request.method === "HEAD") {
			return finish(url, route(new Request(request, { method: "GET" }), url), null);
		}
		const response = route(request, url);
		return finish(url, response, response.body);
	},
} satisfies ExportedHandler<Cloudflare.Env>;

function finish(url: URL, response: Response, body: ReadableStream | null): Response {
	const out = new Response(body, response);
	if (url.protocol === "https:") {
		out.headers.set("strict-transport-security", `max-age=${YEAR}`);
	}
	if (INDEXED.includes(url.pathname)) {
		return out;
	}
	if (!out.headers.get("content-type")?.startsWith("text/html")) {
		return out;
	}
	out.headers.set("x-robots-tag", "noindex");
	return out;
}

function asset(bytes: ArrayBuffer | Uint8Array, type: string): Response {
	return new Response(bytes, { headers: { "content-type": type, "cache-control": "public, max-age=86400" } });
}

function missing(path: string): Response {
	if (path.startsWith("/v1/")) {
		return reply(404, "not_found", "Nothing here.");
	}
	return html(notFound, 404);
}

function route(request: Request, url: URL): Response {
	const path = url.pathname;
	const old = legacy(request, path, url.origin, Math.floor(Date.now() / 1000));
	if (old) {
		return old;
	}
	switch (`${request.method} ${path}`) {
		case "GET /":
			return html(home);
		case "GET /privacy":
			return html(privacy);
		case "GET /guide":
			return html(guide(url.origin));
		case "GET /changelog":
			return html(changelog());
		case "GET /install.ps1":
			return installScript(url.origin);
		case "GET /download":
			return Response.redirect(SETUP_URL, 302);
		case "GET /og.png":
			return asset(og, "image/png");
		case "GET /apple-touch-icon.png":
			return asset(touch, "image/png");
		case "GET /favicon.ico":
			return asset(favicon, "image/x-icon");
		case "GET /robots.txt":
			return new Response(robots, { headers: { "content-type": "text/plain; charset=utf-8" } });
		case "GET /sitemap.xml":
			return new Response(sitemap, { headers: { "content-type": "application/xml; charset=utf-8" } });
		case "GET /showcase":
			return Response.redirect(`${url.origin}/`, 301);
		default:
			return missing(path);
	}
}
