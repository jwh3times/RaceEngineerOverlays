// The download picker: from GitHub's latest-release JSON to what the download button needs.
// Pure, so `scripts/site-release.test.mjs` runs it on fixture JSON; `main.js` calls it in the page.

const TAG = /^v\d+\.\d+\.\d+$/;
const DOWNLOADS = "https://github.com/jwh3times/RaceEngineerOverlays/releases/download/";

// The asset named `name`, when it is a download from this repository's releases; otherwise null.
function asset(assets, name) {
  const found = assets.find((a) => a !== null && typeof a === "object" && a.name === name);
  if (!found) return null;
  const url = found.browser_download_url;
  if (typeof url !== "string" || !url.startsWith(DOWNLOADS)) return null;
  return found;
}

// `{ version, zip: { name, url, size }, checksumsUrl }` for the release's Windows x64 zip and its
// SHA256SUMS.txt, or null when the response isn't a release with both: the page then links to the
// releases page instead.
export function pickDownload(release) {
  if (release === null || typeof release !== "object") return null;
  const { tag_name: tag, assets } = release;
  if (typeof tag !== "string" || !TAG.test(tag) || !Array.isArray(assets)) return null;
  // The release workflow's `package` job names the zip after the tag.
  const zip = asset(assets, `race-engineer-overlays-${tag}-windows-x64.zip`);
  const sums = asset(assets, "SHA256SUMS.txt");
  if (!zip || !sums || !Number.isSafeInteger(zip.size) || zip.size <= 0) return null;
  return {
    version: tag.slice(1),
    zip: { name: zip.name, url: zip.browser_download_url, size: zip.size },
    checksumsUrl: sums.browser_download_url,
  };
}

// A size in bytes as the download button shows it, in 1024-based units as Windows and GitHub do:
// "2.0 MB", or whole kilobytes under a megabyte.
export function formatSize(bytes) {
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) return `${mb.toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}
