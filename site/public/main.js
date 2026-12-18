// Points the download button at the latest release's zip. Without this script, or when GitHub's
// API fails or answers with something the picker can't use, both links keep their default: the
// repository's latest release page.

import { formatSize, pickDownload } from "./release.js";

const LATEST = "https://api.github.com/repos/jwh3times/RaceEngineerOverlays/releases/latest";

async function offerLatest() {
  const response = await fetch(LATEST);
  if (!response.ok) return;
  const picked = pickDownload(await response.json());
  if (!picked) return;

  const button = document.getElementById("download");
  button.href = picked.zip.url;
  button.textContent = `Download reo ${picked.version} (${formatSize(picked.zip.size)})`;
  document.getElementById("checksums").href = picked.checksumsUrl;
}

offerLatest().catch(() => {
  // Offline, blocked or rate-limited: the links already go to the releases page.
});
