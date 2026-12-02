import { decode, encode, encodeJson } from "./jwt";

export const PASS_SECONDS = 24 * 3600;

export interface Pass {
	token: string;
	expires: number;
}

export async function issue(email: string, device: string, privateKey: string, now: number): Promise<Pass> {
	const key = await crypto.subtle.importKey("pkcs8", decode(privateKey), { name: "Ed25519" }, false, ["sign"]);
	const expires = now + PASS_SECONDS;
	const signed = `${encodeJson({ alg: "EdDSA", typ: "JWT" })}.${encodeJson({ sub: email, dev: device, iat: now, exp: expires })}`;
	const signature = await crypto.subtle.sign({ name: "Ed25519" }, key, new TextEncoder().encode(signed));
	return { token: `${signed}.${encode(new Uint8Array(signature))}`, expires };
}
