// Demo dataset for the Hikae popup harness. Everything here is made up: the companies, domains,
// addresses and invoice are fictional, and the "secret" is not in any real key format.
// Shared by the browser mock (mock.ts) and the Node driver (record.mjs, for image/favicon files).

/** Favicon SVG (scripts/demo/icons/) served for each link item id. */
export const FAVICONS = {
  1: 'kettlebase.svg',
  7: 'ferncast.svg',
  10: 'orbitnotes.svg',
  16: 'kettlebase.svg',
};

/** Rendered screenshot (scripts/demo/pages/<name>.html → .out/<name>.png) for each image item id. */
export const IMAGES = {
  5: 'invoice',
  11: 'sprint',
};

export const BOARDS = [
  { id: 1, name: 'Pinned', position: 0, isSystem: true },
  { id: 2, name: 'Work', position: 1, isSystem: false },
  { id: 3, name: 'Snippets', position: 2, isSystem: false },
];

// Built by concatenation so no scanner mistakes it for a real credential.
const FAKE_KEY = ['demo', 'key', 'not', 'real', '0000', '1111', '2222'].join('_');

const DEBOUNCE = [
  'export function debounce(fn, ms = 200) {',
  '  let timer;',
  '  return (...args) => {',
  '    clearTimeout(timer);',
  '    timer = setTimeout(() => fn(...args), ms);',
  '  };',
  '}',
].join('\n');

const JSON_BLOB =
  '{"workspace":"tidewater","plan":"team","seats":12,"features":["boards","ocr","queue"],"renewsOn":"2027-01-15"}';

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

/**
 * The items, newest first. `ago` is ms before the demo clock (today 14:32 local), so the
 * timestamps read the same whenever the demo is recorded.
 */
const RAW = [
  {
    id: 1,
    kind: 'link',
    ago: 2 * MIN,
    preview: 'https://kettlebase.io/docs/releases/checklist',
    original:
      'https://kettlebase.io/docs/releases/checklist?utm_source=newsletter&utm_medium=email&utm_campaign=winter-launch',
    cleaned: 3,
    title: 'Release checklist · Kettlebase Docs',
    domain: 'kettlebase.io',
    sourceApp: 'chrome.exe',
    useCount: 9,
    boardIds: [2],
  },
  { id: 2, kind: 'color', ago: 6 * MIN, preview: '#5B5BD6', color: '#5b5bd6', sourceApp: 'Code.exe', useCount: 11 },
  {
    id: 3,
    kind: 'text',
    ago: 9 * MIN,
    preview: FAKE_KEY,
    secret: 'apiKey',
    expiresIn: 9 * MIN + 20_000,
    sourceApp: 'WindowsTerminal.exe',
    useCount: 1,
  },
  { id: 4, kind: 'code', ago: 14 * MIN, preview: DEBOUNCE, sourceApp: 'Code.exe', useCount: 14, boardIds: [3] },
  {
    id: 6,
    kind: 'text',
    ago: 18 * MIN,
    preview: 'Sent INV-2041 to finance, due 15 Jan. Ping me if the PDF bounces.',
    sourceApp: 'OUTLOOK.EXE',
    useCount: 2,
  },
  { id: 5, kind: 'image', ago: 21 * MIN, sourceApp: 'SnippingTool.exe', useCount: 3, boardIds: [2] },
  {
    id: 7,
    kind: 'link',
    ago: 35 * MIN,
    preview: 'https://ferncast.dev/blog/dark-mode-tokens',
    title: 'Designing dark-mode tokens · Ferncast',
    domain: 'ferncast.dev',
    sourceApp: 'chrome.exe',
    useCount: 4,
  },
  { id: 8, kind: 'json', ago: 52 * MIN, preview: JSON_BLOB, sourceApp: 'Code.exe', useCount: 6, boardIds: [3] },
  {
    id: 9,
    kind: 'text',
    ago: 70 * MIN,
    preview: 'Standup moves to 10:30 tomorrow, same room. Bring the sprint notes.',
    sourceApp: 'Teams.exe',
    useCount: 2,
  },
  {
    id: 10,
    kind: 'link',
    ago: 100 * MIN,
    preview: 'https://orbitnotes.app/b/q1-roadmap',
    original: 'https://orbitnotes.app/b/q1-roadmap?si=' + 'abc123demo' + '&fbclid=' + 'demo0clickid0value',
    cleaned: 2,
    title: 'Q1 roadmap board · Orbit Notes',
    domain: 'orbitnotes.app',
    sourceApp: 'chrome.exe',
    useCount: 5,
    boardIds: [1, 2],
  },
  { id: 11, kind: 'image', ago: 2 * HOUR, sourceApp: 'SnippingTool.exe', useCount: 1, boardIds: [2] },
  {
    id: 12,
    kind: 'text',
    ago: 3 * HOUR,
    preview: 'Studio 4, 18 Larkspur Row\nBrightwater BW2 7QX',
    sourceApp: 'notepad.exe',
    useCount: 12,
    boardIds: [1],
  },
  { id: 13, kind: 'code', ago: 4 * HOUR, preview: 'docker compose up -d --build api worker', sourceApp: 'WindowsTerminal.exe', useCount: 7, boardIds: [3] },
  {
    id: 14,
    kind: 'text',
    ago: 5 * HOUR,
    preview: "Thanks! I'll review the PR this afternoon and leave notes inline.",
    sourceApp: 'Teams.exe',
    useCount: 3,
  },
  { id: 15, kind: 'color', ago: DAY + 2 * HOUR, preview: 'rgb(244, 162, 89)', color: 'rgb(244, 162, 89)', sourceApp: 'chrome.exe', useCount: 2 },
  {
    id: 16,
    kind: 'link',
    ago: DAY + 5 * HOUR,
    preview: 'https://kettlebase.io/pricing',
    title: 'Pricing · Kettlebase',
    domain: 'kettlebase.io',
    sourceApp: 'chrome.exe',
    useCount: 1,
  },
  {
    id: 17,
    kind: 'text',
    ago: 3 * DAY,
    preview: 'Guest Wi-Fi: Larkspur-Guest (password is on the board by reception)',
    sourceApp: 'notepad.exe',
    useCount: 2,
  },
];

/** The demo clock: today at 14:32 local time. */
export function demoNow() {
  const d = new Date();
  d.setHours(14, 32, 0, 0);
  return d.getTime();
}

/**
 * Builds ItemSummary records plus the detail text / OCR of each item.
 * `assets` is what record.mjs measured from the rendered screenshots:
 * { invoice: { width, height, bytes, words, ocrText }, sprint: {...} }.
 */
export function buildDataset(assets, now = demoNow(), realNow = Date.now()) {
  return RAW.map((r) => {
    const image = r.kind === 'image' ? assets?.[IMAGES[r.id]] : null;
    const text = r.kind === 'image' ? null : r.preview;
    const ocrText = image ? image.ocrText : null;
    const preview = r.kind === 'image' ? (ocrText ?? '').replace(/\s+/g, ' ').slice(0, 160) : r.preview;
    const summary = {
      id: r.id,
      kind: r.kind,
      preview,
      title: r.title ?? null,
      domain: r.domain ?? null,
      hasFavicon: r.id in FAVICONS,
      color: r.color ?? null,
      imageSize: image ? [image.width, image.height] : null,
      sourceApp: r.sourceApp ?? null,
      lastCopiedAt: now - r.ago,
      useCount: r.useCount ?? 0,
      copyCount: r.copyCount ?? 1,
      boardIds: r.boardIds ?? [],
      byteSize: image ? image.bytes : new TextEncoder().encode(r.preview).length,
      secret: r.secret ?? null,
      // Secret expiry counts from the real clock: the card shows minutes left from Date.now().
      expiresAt: r.expiresIn ? realNow + r.expiresIn : null,
      original: r.original ?? null,
      cleaned: r.cleaned ?? null,
      files: r.files ?? null,
    };
    return {
      summary,
      text,
      ocrText,
      ocrStatus: image ? 'ok' : null,
      ocrWords: image ? image.words : null,
    };
  });
}
