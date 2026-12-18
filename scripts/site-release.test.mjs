// The landing site's download picker (`site/public/release.js`), run on fixture JSON shaped like
// GitHub's `GET /repos/{owner}/{repo}/releases/latest` response for v0.1.59.

import assert from "node:assert/strict";
import { describe, test } from "node:test";

import { formatSize, pickDownload } from "../site/public/release.js";

const DOWNLOAD = "https://github.com/jwh3times/RaceEngineerOverlays/releases/download";

function release(assets, tag = "v0.1.59") {
  return {
    tag_name: tag,
    name: `Race Engineer Overlays ${tag.slice(1)}`,
    html_url: `https://github.com/jwh3times/RaceEngineerOverlays/releases/tag/${tag}`,
    draft: false,
    prerelease: false,
    assets,
  };
}

const ZIP = {
  name: "race-engineer-overlays-v0.1.59-windows-x64.zip",
  size: 2105468,
  content_type: "application/zip",
  state: "uploaded",
  browser_download_url: `${DOWNLOAD}/v0.1.59/race-engineer-overlays-v0.1.59-windows-x64.zip`,
};

const SUMS = {
  name: "SHA256SUMS.txt",
  size: 114,
  content_type: "text/plain; charset=utf-8",
  state: "uploaded",
  browser_download_url: `${DOWNLOAD}/v0.1.59/SHA256SUMS.txt`,
};

describe("pickDownload", () => {
  test("a normal release gives the version, the zip and its size, and the checksums", () => {
    assert.deepEqual(pickDownload(release([ZIP, SUMS])), {
      version: "0.1.59",
      zip: {
        name: "race-engineer-overlays-v0.1.59-windows-x64.zip",
        url: `${DOWNLOAD}/v0.1.59/race-engineer-overlays-v0.1.59-windows-x64.zip`,
        size: 2105468,
      },
      checksumsUrl: `${DOWNLOAD}/v0.1.59/SHA256SUMS.txt`,
    });
  });

  test("with extra assets present, the release's own Windows x64 zip is picked", () => {
    const extra = (name, size = 1) => ({
      ...ZIP,
      name,
      size,
      browser_download_url: `${DOWNLOAD}/v0.1.59/${name}`,
    });
    const picked = pickDownload(
      release([
        extra("RaceEngineerOverlays-win-Portable.zip"),
        extra("race-engineer-overlays-v0.1.58-windows-x64.zip"),
        extra("race-engineer-overlays-v0.1.59-windows-arm64.zip"),
        SUMS,
        ZIP,
        extra("race-engineer-overlays-v0.1.59-windows-x64.zip.sig"),
      ]),
    );
    assert.equal(picked?.zip.name, "race-engineer-overlays-v0.1.59-windows-x64.zip");
    assert.equal(picked?.zip.size, 2105468);
  });

  test("a stray null among the assets is skipped", () => {
    assert.equal(pickDownload(release([null, ZIP, null, SUMS]))?.version, "0.1.59");
  });

  test("a release with no zip gives nothing", () => {
    assert.equal(pickDownload(release([SUMS])), null);
    assert.equal(pickDownload(release([])), null);
  });

  test("a release without SHA256SUMS.txt gives nothing, so no unverifiable download is offered", () => {
    assert.equal(pickDownload(release([ZIP])), null);
  });

  test("a malformed response gives nothing", () => {
    const malformed = {
      "null": null,
      "a string": "v0.1.59",
      "an empty object": {},
      // GitHub's body when the unauthenticated rate limit is spent.
      "the rate-limit error": {
        message: "API rate limit exceeded for 203.0.113.7.",
        documentation_url:
          "https://docs.github.com/rest/overview/resources-in-the-rest-api#rate-limiting",
      },
      "assets that aren't a list": { ...release([]), assets: { 0: ZIP } },
      // Its assets sit where GitHub would put them for that tag, so only the tag check refuses it.
      "a tag that isn't a version": release(
        [
          {
            ...ZIP,
            name: "race-engineer-overlays-latest-windows-x64.zip",
            browser_download_url: `${DOWNLOAD}/latest/race-engineer-overlays-latest-windows-x64.zip`,
          },
          { ...SUMS, browser_download_url: `${DOWNLOAD}/latest/SHA256SUMS.txt` },
        ],
        "latest",
      ),
      "a version inside a longer tag": release(
        [
          {
            ...ZIP,
            name: "race-engineer-overlays-xv0.1.59-windows-x64.zip",
            browser_download_url: `${DOWNLOAD}/xv0.1.59/race-engineer-overlays-xv0.1.59-windows-x64.zip`,
          },
          { ...SUMS, browser_download_url: `${DOWNLOAD}/xv0.1.59/SHA256SUMS.txt` },
        ],
        "xv0.1.59",
      ),
      "a version with a suffix": release(
        [
          {
            ...ZIP,
            name: "race-engineer-overlays-v0.1.59x-windows-x64.zip",
            browser_download_url: `${DOWNLOAD}/v0.1.59x/race-engineer-overlays-v0.1.59x-windows-x64.zip`,
          },
          { ...SUMS, browser_download_url: `${DOWNLOAD}/v0.1.59x/SHA256SUMS.txt` },
        ],
        "v0.1.59x",
      ),
      "a size that isn't a number": release([{ ...ZIP, size: "2 MB" }, SUMS]),
      "a negative size": release([{ ...ZIP, size: -1 }, SUMS]),
      "an empty zip": release([{ ...ZIP, size: 0 }, SUMS]),
      "a zip URL off this repository's releases": release([
        { ...ZIP, browser_download_url: "https://example.com/race-engineer-overlays-v0.1.59-windows-x64.zip" },
        SUMS,
      ]),
      "a checksums URL off this repository's releases": release([
        ZIP,
        { ...SUMS, browser_download_url: "http://github.com/jwh3times/RaceEngineerOverlays/releases/download/v0.1.59/SHA256SUMS.txt" },
      ]),
      "assets that are names, not objects": release([ZIP.name, SUMS.name]),
      // Starts with this repository's download prefix, but a browser resolves the dot segments
      // to another repository's release.
      "a zip URL that climbs out of this repository": release([
        { ...ZIP, browser_download_url: `${DOWNLOAD}/../../../../someone/else/releases/download/v9.9.9/x.zip` },
        SUMS,
      ]),
      "a zip URL from another release": release([
        { ...ZIP, browser_download_url: `${DOWNLOAD}/v0.1.58/race-engineer-overlays-v0.1.59-windows-x64.zip` },
        SUMS,
      ]),
      "a checksums URL from another release": release([
        ZIP,
        { ...SUMS, browser_download_url: `${DOWNLOAD}/v0.1.58/SHA256SUMS.txt` },
      ]),
    };
    for (const [what, body] of Object.entries(malformed)) {
      let picked;
      assert.doesNotThrow(() => {
        picked = pickDownload(body);
      }, `${what} throws`);
      assert.equal(picked, null, `${what} gives a download`);
    }
  });
});

describe("formatSize", () => {
  // Worked by hand: 1024-based units, as Windows and GitHub show sizes.
  test("a zip's size in megabytes, to one decimal", () => {
    assert.equal(formatSize(2105468), "2.0 MB"); // 2.008 MiB
    assert.equal(formatSize(5_400_000), "5.1 MB"); // 5.150 MiB
    assert.equal(formatSize(1_048_576), "1.0 MB");
  });

  test("under a megabyte, whole kilobytes", () => {
    assert.equal(formatSize(900_000), "879 KB"); // 878.9 KiB
    assert.equal(formatSize(114), "1 KB");
  });

  test("a size that rounds up to 1024 KB shows as a megabyte", () => {
    assert.equal(formatSize(1_048_064), "1.0 MB"); // 1023.5 KiB
    assert.equal(formatSize(1_048_063), "1023 KB"); // 1023.499 KiB
  });
});
