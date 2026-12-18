// Upgrades the Download button from the Releases page to the latest installer.
// The only network request this page makes. Without JavaScript, or on any failure, the
// button keeps its Releases-page link.

export const FALLBACK_URL = 'https://github.com/Ashik234/hikae/releases/latest';
export const API_URL = 'https://api.github.com/repos/Ashik234/hikae/releases/latest';

const GITHUB = 'https://github.com/';
const INSTALLER_SUFFIX = '_x64-setup.exe';

/**
 * The installer link from a GitHub "latest release" response, or null when anything is
 * missing or points away from github.com.
 * @param {unknown} release
 * @returns {{ url: string, version: string, notesUrl: string } | null}
 */
export function installerLink(release) {
  if (!release || typeof release !== 'object') return null;
  const { tag_name: tag, html_url: notesUrl, assets } = /** @type {Record<string, unknown>} */ (release);
  if (typeof tag !== 'string' || !tag || typeof notesUrl !== 'string' || !notesUrl.startsWith(GITHUB)) return null;
  if (!Array.isArray(assets)) return null;
  const asset = assets.find((a) => a && typeof a.name === 'string' && a.name.endsWith(INSTALLER_SUFFIX));
  const url = asset?.browser_download_url;
  if (typeof url !== 'string' || !url.startsWith(GITHUB)) return null;
  return { url, version: tag.replace(/^v/, ''), notesUrl };
}

/**
 * Points `button` at the latest installer and names its version in `info`. Leaves both as
 * they are on any failure.
 * @param {HTMLAnchorElement} button
 * @param {HTMLElement} info
 * @param {typeof fetch} [fetchFn]
 */
export async function wireDownload(button, info, fetchFn = fetch) {
  let link = null;
  try {
    const res = await fetchFn(API_URL, { headers: { Accept: 'application/vnd.github+json' } });
    if (res.ok) link = installerLink(await res.json());
  } catch {
    link = null;
  }
  if (!link) return;
  button.href = link.url;
  const notes = document.createElement('a');
  // GitHub's release pages carry no notes; the site's changelog does.
  notes.href = 'changelog.html';
  notes.textContent = 'Release notes';
  info.replaceChildren(`Hikae ${link.version} · 64-bit installer · `, notes);
}

if (typeof document !== 'undefined') {
  const button = document.getElementById('download');
  const info = document.getElementById('download-info');
  if (button instanceof HTMLAnchorElement && info) void wireDownload(button, info);
}
