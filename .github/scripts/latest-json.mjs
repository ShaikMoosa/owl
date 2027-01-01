// Write the manifest installed copies of Owl read to find a newer version.
//
//   node .github/scripts/latest-json.mjs <setup.exe> <version> <download URL> <notes.md>
//
// The installer's signature must sit beside it as <setup.exe>.sig.
import { readFileSync } from "node:fs";
import { basename } from "node:path";
import { pathToFileURL } from "node:url";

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
  const [setup, version, download, notes] = process.argv.slice(2);
  if (!notes) throw new Error("usage: latest-json.mjs <setup.exe> <version> <download URL> <notes.md>");
  const url = `${download.replace(/\/$/, "")}/${encodeURIComponent(basename(setup))}`;
  console.log(JSON.stringify(manifest({ setup, version, url, notes: readFileSync(notes, "utf8").trim() }), null, 2));
}
