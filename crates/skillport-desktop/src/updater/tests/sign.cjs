// Generate a one-use Ed25519 key in memory. Only the wrapped public key and
// detached minisign signature leave this process.
const { createHash, generateKeyPairSync, randomBytes, sign } = require("node:crypto");
const { readFileSync } = require("node:fs");
const { publicKey, privateKey } = generateKeyPairSync("ed25519");
const keyId = randomBytes(8);
const raw = Buffer.from(publicKey.export({ format: "jwk" }).x, "base64url");
const packet = (tag, body) => Buffer.concat([Buffer.from(tag), keyId, body]).toString("base64");
const wrap = (lines) => Buffer.from(lines.join("\n")).toString("base64");
const digest = createHash("blake2b512").update(readFileSync("fixture.exe")).digest();
const signature = sign(null, digest, privateKey);
const comment = "file:fixture.exe";
const globalSig = sign(null, Buffer.concat([signature, Buffer.from(comment)]), privateKey);
process.stdout.write(JSON.stringify([
  wrap(["untrusted comment: fixture public key", packet("Ed", raw)]),
  wrap(["untrusted comment: fixture signature", packet("ED", signature),
    "trusted comment: " + comment, globalSig.toString("base64")]),
]));
