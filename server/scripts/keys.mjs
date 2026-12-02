import { generateKeyPairSync } from "node:crypto";
import { writeFileSync } from "node:fs";

const pair = generateKeyPairSync("ed25519");
const publicKey = pair.publicKey.export({ format: "jwk" }).x;
writeFileSync(new URL("../pass-public-key.txt", import.meta.url), `${publicKey}\n`);
process.stderr.write(`Public key written to server/pass-public-key.txt: ${publicKey}\n`);
process.stdout.write(pair.privateKey.export({ format: "der", type: "pkcs8" }).toString("base64url"));
