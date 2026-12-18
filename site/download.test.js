import { installerLink, wireDownload, FALLBACK_URL } from './download.js';

const release = {
  tag_name: 'v0.1.5',
  html_url: 'https://github.com/Ashik234/hikae/releases/tag/v0.1.5',
  assets: [
    {
      name: 'Hikae_0.1.5_x64-setup.exe.sig',
      browser_download_url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/Hikae_0.1.5_x64-setup.exe.sig',
    },
    { name: 'latest.json', browser_download_url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/latest.json' },
    {
      name: 'Hikae_0.1.5_x64-setup.exe',
      browser_download_url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/Hikae_0.1.5_x64-setup.exe',
    },
  ],
};

test('installerLink picks the setup exe, not its signature', () => {
  expect(installerLink(release)).toEqual({
    url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/Hikae_0.1.5_x64-setup.exe',
    version: '0.1.5',
    notesUrl: 'https://github.com/Ashik234/hikae/releases/tag/v0.1.5',
  });
});

test('installerLink returns null for anything else', () => {
  for (const bad of [
    null,
    'x',
    {},
    { ...release, assets: [] },
    { ...release, assets: 'x' },
    { ...release, tag_name: undefined },
    { ...release, assets: [{ name: 'Hikae_0.1.5_x64-setup.exe', browser_download_url: 'https://evil.example/x.exe' }] },
  ]) {
    expect(installerLink(bad)).toBeNull();
  }
});

function dom() {
  document.body.innerHTML = `<a id="download" href="${FALLBACK_URL}">Download for Windows</a><p id="download-info"></p>`;
  return [document.getElementById('download'), document.getElementById('download-info')];
}

test('wireDownload points the button at the installer and names the version', async () => {
  const [button, info] = dom();
  await wireDownload(button, info, async () => ({ ok: true, json: async () => release }));
  expect(button.getAttribute('href')).toBe(release.assets[2].browser_download_url);
  expect(info.textContent).toContain('Hikae 0.1.5 · 64-bit installer');
  // GitHub's release pages carry no notes, so the link opens the site's changelog.
  expect(info.querySelector('a')?.getAttribute('href')).toBe('changelog.html');
});

test('wireDownload keeps the fallback when the request fails', async () => {
  for (const fetchFn of [
    async () => {
      throw new TypeError('offline');
    },
    async () => ({ ok: false, status: 403, json: async () => ({}) }),
    async () => ({
      ok: true,
      json: async () => {
        throw new SyntaxError('not json');
      },
    }),
  ]) {
    const [button, info] = dom();
    await wireDownload(button, info, fetchFn);
    expect(button.getAttribute('href')).toBe(FALLBACK_URL);
    expect(info.textContent).toBe('');
  }
});

test('wireDownload writes the version as text', async () => {
  const [button, info] = dom();
  await wireDownload(button, info, async () => ({
    ok: true,
    json: async () => ({ ...release, tag_name: 'v<img src=x onerror=alert(1)>' }),
  }));
  expect(info.querySelector('img')).toBeNull();
});
