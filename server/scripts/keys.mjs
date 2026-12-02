import { generateKeyPairSync } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";

const env = new URL("../../.env.local", import.meta.url);
const example = new URL("../../.env.example", import.meta.url);
const publicFile = new URL("../pass-public-key.txt", import.meta.url);

let text = "";
if (existsSync(env)) {
	text = readFileSync(env, "utf8");
} else {
	text = readFileSync(example, "utf8");
}

if (/^PASS_KEY=\S+/m.test(text)) {
	console.error("PASS_KEY already has a value in .env.local. Clear it first if you really want a new key: every dock then needs a release with the new public key.");
	process.exit(1);
}

const pair = generateKeyPairSync("ed25519");
const privateKey = pair.privateKey.export({ format: "der", type: "pkcs8" }).toString("base64url");
const publicKey = pair.publicKey.export({ format: "jwk" }).x;

if (/^PASS_KEY=$/m.test(text)) {
	text = text.replace(/^PASS_KEY=$/m, `PASS_KEY=${privateKey}`);
} else {
	text = `${text.trimEnd()}\nPASS_KEY=${privateKey}\n`;
}
writeFileSync(env, text);
writeFileSync(publicFile, `${publicKey}\n`);
console.log("Private key saved as PASS_KEY in .env.local. Public key written to server/pass-public-key.txt.");
