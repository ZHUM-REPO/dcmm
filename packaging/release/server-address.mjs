#!/usr/bin/env node
// Writes where DCMM's own small server is (`server/`) into the version files of
// the `updates` branch, so that every installed copy finds it.
//
//   DCMM_UPDATE_KEY=<private key .pem> \
//     node packaging/release/server-address.mjs <checkout of the updates branch>
//
// The address is the line in packaging/release/server-address.txt, for example
// https://dcmm.somebody.workers.dev. An empty line says that there is no server
// any more: the lists then leave the window, and DCMM goes on without them.
// It is signed with the key of the releases (see make-update.sh, which has to
// run first: it writes the files anew, without the address).

import { createPrivateKey, sign } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const [folder] = process.argv.slice(2);
const key = process.env.DCMM_UPDATE_KEY;
if (!folder || !key) {
  console.error("usage: DCMM_UPDATE_KEY=<private key .pem> server-address.mjs <checkout of the updates branch>");
  process.exit(1);
}
const url = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "server-address.txt"), "utf8").trim();
// As strict as DCMM itself (`Manifest::server` in crates/dcmm-core/src/selfupdate.rs).
if (url && !/^https:\/\/[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(url)) {
  console.error(`error: ${JSON.stringify(url)} is no address of a server (https:// and a host, nothing behind it)`);
  process.exit(1);
}
const signature = sign(null, Buffer.from(`dcmm-server-v1\n${url}\n`), createPrivateKey(readFileSync(key))).toString("base64");

for (const name of ["channels/experimental.json", "channels/stable.json"]) {
  const path = join(folder, name);
  if (!existsSync(path)) continue;
  const file = JSON.parse(readFileSync(path, "utf8"));
  file.server = { url, signature };
  writeFileSync(path, `${JSON.stringify(file, null, 2)}\n`);
  console.log(`${name}: DCMM's server is ${url || "none"}`);
}
