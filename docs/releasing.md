# Releasing Owl

## Once: the signing key

Installed copies of Owl accept an update only when it is signed with your private
key. Make the pair on your own machine, outside the repository:

```powershell
npm run tauri -- signer generate -w "$HOME\.tauri\owl.key"
```

Give the private key and its password to GitHub, and nowhere else:

```powershell
Get-Content "$HOME\.tauri\owl.key" -Raw | gh secret set TAURI_SIGNING_PRIVATE_KEY --repo ShaikMoosa/owl
```

```powershell
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo ShaikMoosa/owl
```

Put the **public** key, the contents of `owl.key.pub`, in
`src-tauri/tauri.conf.json` under `plugins.updater.pubkey` and commit it.

Back up `owl.key` and its password. Without them, installed copies can never be
updated again.

The key in use was made on 2027-01-01 with no password, so there is no
password secret to set. For a password, make a new pair before 0.2.0 is
published; after that, installed copies accept only the key they shipped with.

This is not a code-signing certificate: Windows still warns about the installer.

## Each release

1. Set the version in `src-tauri/tauri.conf.json`, `Cargo.toml` and
   `package.json`, and write `docs/release-notes/v<version>.md`.
2. Merge to `main`, then tag that commit `v<version>` and push the tag.
3. `release.yml` runs every check, the redaction tests among them, and leaves a
   draft release with the installer, its signature and checksum, `latest.json`,
   and `redaction-report.txt` with its signature: what the redaction tests found
   for that commit, signed with the same key. It stops if the secret does not
   match the public key.
4. Try the installer, then publish the draft **as a full release**. GitHub's
   "latest release", which the app reads, ignores pre-releases.

## Withdrawing a release

- Delete `latest.json` from it, or mark it a pre-release, and installed copies
  stop being offered it.
- Owl only moves to a higher version. To go back, release the old code under a
  higher number; people can also install an older installer by hand.

## Not built

There is one channel. There is no beta channel and no staged rollout.
