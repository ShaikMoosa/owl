// Write the manifest installed copies of Owl read to find a newer version.
//
//   node .github/scripts/latest-json.mjs <setup.exe> <version> <download URL> <notes.md> [public key]
//
// The installer's signature must sit beside it as <setup.exe>.sig. Given the
// public key the app is built with, a signature made with another key is an error.
import { readFileSync } from "node:fs";
import { basename } from "node:path";
import { pathToFileURL } from "node:url";

/** The id minisign writes into both halves of a key and into its signatures. */
const keyId = (encoded) => Buffer.from(Buffer.from(encoded, "base64").toString().split("\n")[1], "base64")
  .subarray(2, 10).toString("hex");

export function manifest({ setup, version, url, notes }) {
  return {
    version,
    notes,
    pub_date: new Date().toISOString(),
    platforms: {
      "windows-x86_64": { signature: readFileSync(`${setup}.sig`, "utf8").trim(), url }
    }
  };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [setup, version, download, notes, publicKey] = process.argv.slice(2);
  if (!notes) throw new Error("usage: latest-json.mjs <setup.exe> <version> <download URL> <notes.md> [public key]");
  if (publicKey && keyId(publicKey) !== keyId(readFileSync(`${setup}.sig`, "utf8"))) {
    throw new Error("The installer was signed with a different key from the one in tauri.conf.json.");
  }
  const url = `${download.replace(/\/$/, "")}/${encodeURIComponent(basename(setup))}`;
  console.log(JSON.stringify(manifest({ setup, version, url, notes: readFileSync(notes, "utf8").trim() }), null, 2));
}
