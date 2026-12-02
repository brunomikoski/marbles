import { split } from "./jwt";

const KEYS_URL = "https://www.googleapis.com/oauth2/v3/certs";
const ISSUERS = ["accounts.google.com", "https://accounts.google.com"];
const SKEW = 60;
const DEFAULT_KEY_AGE = 3600;

interface GoogleKey extends JsonWebKey {
	kid?: string;
}

let cache: { keys: GoogleKey[]; until: number } | null = null;

export async function verify(token: string, audiences: string[], now: number): Promise<string | null> {
	const parts = split(token);
	if (!parts) {
		return null;
	}
	if (parts.header.alg !== "RS256") {
		return null;
	}
	const jwk = await find(String(parts.header.kid), now);
	if (!jwk) {
		return null;
	}
	const key = await crypto.subtle.importKey("jwk", jwk, { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, ["verify"]);
	const valid = await crypto.subtle.verify("RSASSA-PKCS1-v1_5", key, parts.signature, parts.signed);
	if (!valid) {
		return null;
	}
	const claims = parts.claims;
	if (!ISSUERS.includes(String(claims.iss))) {
		return null;
	}
	if (!audiences.includes(String(claims.aud))) {
		return null;
	}
	if (typeof claims.exp !== "number") {
		return null;
	}
	if (claims.exp + SKEW < now) {
		return null;
	}
	if (typeof claims.iat !== "number") {
		return null;
	}
	if (claims.iat - SKEW > now) {
		return null;
	}
	if (claims.email_verified !== true) {
		return null;
	}
	if (typeof claims.email !== "string") {
		return null;
	}
	return claims.email.toLowerCase();
}

async function find(kid: string, now: number): Promise<GoogleKey | undefined> {
	const fresh = cache && cache.until > now;
	if (fresh) {
		const known = cache?.keys.find((key) => key.kid === kid);
		if (known) {
			return known;
		}
	}
	const keys = await load(now);
	return keys.find((key) => key.kid === kid);
}

async function load(now: number): Promise<GoogleKey[]> {
	const response = await fetch(KEYS_URL);
	if (!response.ok) {
		return [];
	}
	const body = await response.json<{ keys?: GoogleKey[] }>();
	if (!Array.isArray(body.keys)) {
		return [];
	}
	const age = /max-age=(\d+)/.exec(response.headers.get("cache-control") ?? "");
	let seconds = DEFAULT_KEY_AGE;
	if (age) {
		seconds = Number(age[1]);
	}
	cache = { keys: body.keys, until: now + seconds };
	return body.keys;
}
