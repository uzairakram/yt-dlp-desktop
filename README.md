# Fetchly

A cross-platform desktop front end for [yt-dlp](https://github.com/yt-dlp/yt-dlp), built with Rust and Tauri 2. Fetchly is a working name for the product; the package identifier is `app.fetchly.desktop`.

The application does not host, proxy or re-encode media. It asks the open-source yt-dlp sidecar to download content the user has the right to download, and it adds a fast native interface for the options people actually use.

## Status

This repository contains the **foundations + desktop MVP** slice of the requirements document:

- a UI-independent Rust core (`fetchly-core`)
- a typed yt-dlp option catalogue and coverage reporter (`fetchly-ytdlp-options`)
- dependency discovery, checksum-verified updates and rollback (`fetchly-deps`)
- a headless CLI (`fetchly-cli`)
- a Tauri 2 + React/TypeScript desktop app (`app/`)

Implemented today:

- URL validation, batch URL input, drag and drop, URL-list import
- metadata inspection with thumbnails, duration, uploader, chapters, subtitle languages and (flat) playlist entries
- simple, manual and advanced format selection; format sorting
- playlist selection translated to `--playlist-items`
- output folder, filename templates with a live template preview, overwrite policy, temporary folder, filename restrictions
- subtitles (manual/auto/embed/convert), thumbnails, metadata/chapters, section downloads
- audio extraction with format and quality; SponsorBlock mark/remove categories
- network options: proxy, rate limit, retries, concurrent fragments, external downloader, headers, impersonation
- live-stream options and raw advanced arguments with validation
- SQLite task and history persistence, queue concurrency, pause/resume/cancel/retry/reorder, per-task logs
- built-in and user presets, including JSON import/export
- command preview with secret redaction and generated `0600` config files for long commands/credentials
- a built-in yt-dlp: the build downloads the official binary (checksum-verified), bundles it compressed, and extracts it into the writable managed folder on first launch, so no system installation is required
- dependency doctor, managed yt-dlp update/rollback, JavaScript-runtime detection, and a launch-time update check that notifies when a newer build is available
- OS-keychain credential storage attached to downloads by account key at run time; secrets are stripped from the task database and logs
- plugin directory management in Settings, merged into every generated command
- optional clipboard link monitoring while the window is focused
- CSV and HTML option-coverage exports from the app and the CLI
- first-run legal notice, light/dark/system theme, keyboard navigation, diagnostics export

Not completed yet (tracked against the full requirements):

- full localization (English is the only shipped locale)
- signed/notarized installers for all platforms (the release workflow and signing instructions are included; the owner must supply certificates)
- automatic updates for the Fetchly application itself

## Workspace layout

```
crates/
  core/            option model, command builder, process runner, progress parser,
                   metadata, SQLite, queue, presets, secrets, events
  ytdlp-options/   yt-dlp --help parser, option catalogue, coverage report,
                   advanced-argument validation and splitting
  deps-manager/    tool discovery, version probes, verified yt-dlp install/update/rollback
  cli/             `fetchly` headless front end (doctor, info, formats, download, presets, coverage)
app/
  src/             React + TypeScript UI
  src-tauri/       Tauri commands, app state and event forwarding
```

The core owns all business logic. Both front ends are thin adapters over it.

## Build and run

Requirements: Rust stable, Node.js 20+, and a platform toolchain supported by Tauri 2.

```bash
# Desktop app
npm --prefix app install
npm --prefix app run tauri dev

# Production UI bundle
npm --prefix app run build

# Rust checks and tests
cargo check --workspace
cargo test --workspace
```

The first `tauri dev` or `tauri build` downloads the official standalone
yt-dlp binary for the current platform, verifies its SHA-256 checksum against
the release's `SHA2-256SUMS`, and stores it compressed at
`app/src-tauri/resources/bin/yt-dlp.gz`. Tauri bundles it with the app, and the
first launch extracts it to the per-user managed binary folder. Set
`FETCHLY_YTDLP_CHANNEL=nightly` (or `master`) to bundle a different channel, or
run `npm --prefix app run prepare-ytdlp -- --force` to refresh the archive.

When the packaged app is opened from Finder, Spotlight or the Dock, macOS only
provides a minimal `PATH`. Fetchly adds Homebrew (`/opt/homebrew/bin`,
`/usr/local/bin`), MacPorts, `~/.local/bin`, Cargo and Deno locations to the
environment it uses for tool discovery and child processes, so ffmpeg and the
JavaScript runtime are found even when they are not in the GUI `PATH`.

To stay offline during development, use a system installation: Fetchly falls
back to `PATH` when no bundled or managed binary is available, and
**Settings → Engine** accepts a custom path and switches to system mode. The
built-in engine remains the default. ffmpeg is not bundled; install it
separately for merging and audio conversion.

### Headless CLI

```bash
cargo run -p fetchly-cli -- doctor
cargo run -p fetchly-cli -- info "https://example.com/video" --json
cargo run -p fetchly-cli -- formats "https://example.com/video"
cargo run -p fetchly-cli -- download "https://example.com/video" --preset 1080p-mp4
cargo run -p fetchly-cli -- download "https://example.com/video" --dry-run
cargo run -p fetchly-cli -- presets
cargo run -p fetchly-cli -- coverage --show-other
cargo run -p fetchly-cli -- coverage --csv --output coverage.csv
cargo run -p fetchly-cli -- coverage --html --output coverage.html
```

## Packaging and signing

`npm --prefix app run tauri build` produces unsigned bundles (the first build
downloads and verifies the yt-dlp archive). The GitHub
workflow in `.github/workflows/release.yml` builds macOS, Windows and Linux
artifacts on version tags and signs/notarizes them when the certificate secrets
described in [`docs/SIGNING.md`](docs/SIGNING.md) are present.

## Architecture and safety

- **Argument arrays, never shell strings.** `fetchly_core::command::build` returns a structured `CommandPlan`; `tokio::process::Command` receives vector arguments. Advanced arguments are tokenised by the option crate and appended as an array.
- **Secret redaction.** Password, two-factor and video-password flags are marked secret. They never appear in the preview or logs; instead they are written to a temporary config file passed with `--config-locations`.
- **Restricted files.** Generated config files are created with mode `0600` on Unix, and app data/log directories are created with private permissions. Credentials stored by the app use the operating system keychain.
- **Stable progress protocol.** Downloads use a `--progress-template` line protocol plus `--print` markers for title and final file path. The parser tolerates missing fields and ANSI codes.
- **Crash recovery.** Active tasks are persisted in SQLite. On startup, interrupted tasks are returned to the queue.
- **Dependency isolation.** `fetchly-deps` depends on the core, never the other way round. The queue is front-end agnostic and starts its own Tokio runtime when called from Tauri's setup hook.

## Configuration locations

Fetchly uses the standard per-user directories from the `directories`/`dirs` conventions:

- macOS: `~/Library/Application Support/Fetchly`
- Windows: `%APPDATA%\Fetchly`
- Linux: `$XDG_DATA_HOME/fetchly` or `~/.local/share/fetchly`

The Settings screen shows the live paths for data, config, logs, managed binaries, plugins and the default download folder.

## Testing

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
npm --prefix app run build
```

The Rust suite covers the option model defaults, command building and redaction, config-file fallback, progress and metadata parsers, settings and preset round-trips, SQLite ordering, process cancellation and dependency helpers. The TypeScript build runs `tsc --noEmit` before bundling.

## License

MIT for the Fetchly source. yt-dlp is distributed under the Unlicense. ffmpeg is used under the LGPL or GPL depending on the build. Fetchly is an independent project and is not affiliated with yt-dlp, ffmpeg or any video platform.
