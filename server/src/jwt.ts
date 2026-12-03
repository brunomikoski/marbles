const encoder = new TextEncoder();
const decoder = new TextDecoder();

export type Claims = Record<string, unknown>;

export interface Parts {
	header: Claims;
	claims: Claims;
	signed: Uint8Array;
	signature: Uint8Array;
}

export function encode(bytes: Uint8Array): string {
	let binary = "";
	for (const byte of bytes) {
		binary += String.fromCharCode(byte);
	}
	return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export async function sha256(text: string): Promise<string> {
	const digest = await crypto.subtle.digest("SHA-256", encoder.encode(text));
	return encode(new Uint8Array(digest));
}

export function decode(text: string): Uint8Array {
	const base64 = text.replace(/-/g, "+").replace(/_/g, "/");
	const padded = base64 + "=".repeat((4 - (base64.length % 4)) % 4);
	return Uint8Array.from(atob(padded), (char) => char.charCodeAt(0));
}

export function encodeJson(value: unknown): string {
	return encode(encoder.encode(JSON.stringify(value)));
}

export function split(token: string): Parts | null {
	const pieces = token.split(".");
	if (pieces.length !== 3) {
		return null;
	}
	try {
		const header = object(JSON.parse(decoder.decode(decode(pieces[0]))));
		const claims = object(JSON.parse(decoder.decode(decode(pieces[1]))));
		if (!header) {
			return null;
		}
		if (!claims) {
			return null;
		}
		return { header, claims, signed: encoder.encode(`${pieces[0]}.${pieces[1]}`), signature: decode(pieces[2]) };
	} catch {
		return null;
	}
}

function object(value: unknown): Claims | null {
	if (typeof value !== "object") {
		return null;
	}
	if (value === null) {
		return null;
	}
	return value as Claims;
}
