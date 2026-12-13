# Building signed Fetchly installers

The repository can build unsigned bundles on every platform with:

```bash
npm --prefix app run tauri build
```

Producing signed, notarized artifacts requires certificates owned by the
publisher. The release workflow at `.github/workflows/release.yml` reads them
from repository secrets and passes them to the Tauri bundler. Nothing secret is
stored in the repository.

## macOS: Developer ID and notarization

1. Create a **Developer ID Application** certificate in the Apple Developer
   portal and export it from Keychain Access as a password-protected `.p12`.
2. Base64-encode the certificate:

   ```bash
   base64 -i DeveloperID.p12 | pbcopy
   ```

3. Add these repository secrets:

   | Secret | Value |
   | --- | --- |
   | `APPLE_CERTIFICATE` | Base64 `.p12` contents |
   | `APPLE_CERTIFICATE_PASSWORD` | Password chosen during export |
   | `APPLE_SIGNING_IDENTITY` | For example `Developer ID Application: Example Ltd (TEAMID)` |
   | `APPLE_ID` | Apple ID used for notarization |
   | `APPLE_PASSWORD` | App-specific password for that Apple ID |
   | `APPLE_TEAM_ID` | Apple Developer team identifier |

4. Push a tag such as `v0.1.0`. The workflow creates a draft GitHub release with
   `.dmg` and `.app.tar.gz` artifacts. Tauri signs the app, submits it to Apple's
   notary service and staples the result.

The bundled yt-dlp is shipped as a compressed `resources/bin/yt-dlp.gz` data
file and unpacked into the per-user data directory on first launch. It is not
an executable inside the code-signed bundle, so notarization does not require a
separate signature for it. Keep it compressed when changing the packaging.

To verify a local build:

```bash
codesign --verify --deep --strict --verbose=2 "Fetchly.app"
spctl --assess --type execute --verbose=2 "Fetchly.app"
xcrun stapler validate "Fetchly.app"
```

## Windows: Authenticode

Tauri reads Windows signing configuration from `bundle.windows` in
`app/src-tauri/tauri.conf.json`. Add an EV or standard code-signing certificate
to the runner, then set:

```json
{
  "bundle": {
    "windows": {
      "certificateThumbprint": "THUMBPRINT",
      "digestAlgorithm": "sha256",
      "timestampUrl": "http://timestamp.digicert.com"
    }
  }
}
```

Keep the certificate password in a repository secret and import the certificate
before the Tauri build step. For hardware-backed certificates, run the build on
a self-hosted runner with the token/HSM available.

## Linux

Linux packages (`.deb`, `.rpm`, `.AppImage`) are reproducible but not signed by
default. Sign the AppImage with `gpg`/`minisign`, or publish SHA-256 checksums
alongside the release assets, and attach the public key to the release notes.

## Updater signing

If the Tauri updater is enabled later, generate a key with:

```bash
npm --prefix app run tauri signer generate -- -w ~/.tauri/fetchly.key
```

Store the private key and password as `TAURI_SIGNING_PRIVATE_KEY` and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Commit only the public key.

## Reproducing the workflow locally

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
npm --prefix app run build
npm --prefix app run tauri build
```

Unsigned local builds are fine for development but will trigger Gatekeeper and
SmartScreen warnings when distributed.
