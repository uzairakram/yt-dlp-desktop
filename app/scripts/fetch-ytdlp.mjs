#!/usr/bin/env node
// Downloads the standalone yt-dlp build for the current platform into
// app/src-tauri/resources/bin so Tauri can bundle it with the app.
//
// The download is checksum-verified against the release's SHA2-256SUMS file.
// Run manually with `npm --prefix app run prepare-ytdlp`, or force a refresh
// with `--force` (or FETCHLY_FORCE_YTDLP=1). Set FETCHLY_YTDLP_CHANNEL to
// stable, nightly or master.

import { createHash } from "node:crypto";
import { mkdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const here = path.dirname(fileURLToPath(import.meta.url));
const appDir = path.resolve(here, "..");
const outputDir = path.join(appDir, "src-tauri", "resources", "bin");

// The archive is not an executable, so macOS notarization does not require a
// separate code signature for it. Fetchly extracts it on first launch.
const destination = path.join(outputDir, "yt-dlp.gz");
const manifest = path.join(outputDir, "yt-dlp.platform");
const isWindows = process.platform === "win32";

const args = new Set(process.argv.slice(2));
const force = args.has("--force") || process.env.FETCHLY_FORCE_YTDLP === "1";
const allowMissing = args.has("--allow-missing");

const channel = (process.env.FETCHLY_YTDLP_CHANNEL || "stable").trim() || "stable";
const repositories = {
  stable: "yt-dlp/yt-dlp",
  nightly: "yt-dlp/yt-dlp-nightly-builds",
  master: "yt-dlp/yt-dlp-master-builds",
};

function assetName() {
  if (process.platform === "darwin") return "yt-dlp_macos";
  if (isWindows) return "yt-dlp.exe";
  if (process.arch === "arm64") return "yt-dlp_linux_aarch64";
  return "yt-dlp_linux";
}

async function isFile(file) {
  try {
    return (await stat(file)).isFile();
  } catch {
    return false;
  }
}

async function cacheMatches(cacheKey) {
  if (!(await isFile(destination))) return false;
  try {
    return (await readFile(manifest, "utf8")).trim() === cacheKey;
  } catch {
    return false;
  }
}

async function download(url, description) {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`${description} failed with HTTP ${response.status} (${url})`);
  }
  return response;
}

async function main() {
  const repository = repositories[channel];
  if (!repository) {
    throw new Error(
      `unknown FETCHLY_YTDLP_CHANNEL "${channel}" (expected stable, nightly or master)`,
    );
  }

  await mkdir(outputDir, { recursive: true });

  const cacheKey = `${process.platform}-${process.arch}:${channel}`;
  if (!force && (await cacheMatches(cacheKey))) {
    console.log(`[yt-dlp] using existing bundled archive ${path.relative(appDir, destination)}`);
    return;
  }
  if (await isFile(destination)) {
    console.log("[yt-dlp] cached archive targets another platform or channel; refreshing");
  }

  const base = `https://github.com/${repository}/releases/latest/download`;
  const asset = assetName();
  console.log(`[yt-dlp] downloading ${asset} from the ${channel} channel`);

  const [sumsResponse, binaryResponse] = await Promise.all([
    download(`${base}/SHA2-256SUMS`, "checksum download"),
    download(`${base}/${asset}`, "yt-dlp download"),
  ]);

  const sums = await sumsResponse.text();
  const expected = sums
    .split("\n")
    .map((line) => line.trim().split(/\s+/))
    .filter((parts) => parts.length >= 2)
    .find((parts) => parts[parts.length - 1].replace(/^\*/, "") === asset)?.[0]
    ?.toLowerCase();

  if (!expected) {
    throw new Error(`the release does not publish a checksum for ${asset}`);
  }

  const bytes = Buffer.from(await binaryResponse.arrayBuffer());
  const actual = createHash("sha256").update(bytes).digest("hex");
  if (actual !== expected) {
    throw new Error(
      `checksum mismatch for ${asset}: expected ${expected}, got ${actual}. Download discarded.`,
    );
  }

  const compressed = gzipSync(bytes, { level: 9 });
  const temporary = `${destination}.download-${process.pid}`;
  try {
    await writeFile(temporary, compressed);
    if (await isFile(destination)) await rm(destination, { force: true });
    await rename(temporary, destination);
    await writeFile(manifest, `${cacheKey}\n`);
  } finally {
    await rm(temporary, { force: true });
  }

  console.log(
    `[yt-dlp] bundled ${asset} (sha256 ${actual.slice(0, 12)}…, ${(
      compressed.length /
      1024 /
      1024
    ).toFixed(1)} MiB compressed) at ${path.relative(appDir, destination)}`,
  );
}

main().catch(async (error) => {
  const message = `[yt-dlp] ${error.message}`;
  if (allowMissing) {
    const fallback = (await cacheMatches(
      `${process.platform}-${process.arch}:${channel}`,
    ))
      ? "the previously bundled archive will be used"
      : "the app will fall back to a system yt-dlp";
    console.warn(`${message}; ${fallback}`);
    return;
  }
  console.error(message);
  console.error(
    "[yt-dlp] a bundled build is required for packaging; check the network connection and retry",
  );
  process.exitCode = 1;
});
