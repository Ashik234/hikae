export type ItemKind = 'text' | 'link' | 'color' | 'json' | 'code' | 'image' | 'file';

export type Filter = 'all' | 'links' | 'images' | 'code' | 'colors' | 'files';

export type SecretKind = 'apiKey' | 'token' | 'card' | 'privateKey';

export interface ItemSummary {
  id: number;
  kind: ItemKind;
  preview: string;
  title: string | null;
  domain: string | null;
  hasFavicon: boolean;
  color: string | null;
  imageSize: [number, number] | null;
  sourceApp: string | null;
  /** Unix ms. */
  lastCopiedAt: number;
  /** Pastes from Hikae. */
  useCount: number;
  /** Copies: 1, plus one for each duplicate copy. */
  copyCount: number;
  boardIds: number[];
  /** Stored size in bytes (PNG for images, UTF-8 for text). */
  byteSize: number;
  /** Set when the text looks like a secret; the card shows a mask. */
  secret: SecretKind | null;
  /** Unix ms at which a secret is deleted; null = it stays. */
  expiresAt: number | null;
  /** The link as copied, before tracking was cleaned from it. */
  original: string | null;
  /** How many tracking parameters were removed from the link. */
  cleaned: number | null;
  /** A file item's row fields; null for other kinds. */
  files: FileSummary | null;
}

/** What a file item's row shows. */
export interface FileSummary {
  /** The first file's name. */
  firstName: string;
  /** The folder holding the first file. */
  firstFolder: string;
  /** How many paths the item keeps. */
  count: number;
  /** How many more paths the copy had that were not kept. */
  dropped: number;
}

/** One path of a file item. */
export interface FileEntry {
  path: string;
  name: string;
  folder: string;
  /** Whether the path exists (checked when the detail is read). */
  exists: boolean;
}

/** One recognized word; coordinates are in original image pixels. */
export interface OcrWordBox {
  t: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface ItemDetail {
  summary: ItemSummary;
  text: string | null;
  ocrText: string | null;
  ocrStatus: string | null;
  /** null: not scanned for word boxes yet; []: scanned, none found. */
  ocrWords: OcrWordBox[] | null;
  /** Every path of a file item, in order; null for other kinds. */
  files: FileEntry[] | null;
  /** QR codes read from an image; null when not scanned yet or none were found. */
  qr: QrInfo | null;
}

/** The text of an image's QR codes (one per line). A secret code (a token, a Wi-Fi password)
 * comes with `text: null`; `revealQr` fetches it after a click. */
export interface QrInfo {
  text: string | null;
  secret: boolean;
}

export interface Board {
  id: number;
  name: string;
  position: number;
  isSystem: boolean;
  /** The Snippets system board (Pinned is the other system board). */
  isSnippets: boolean;
  itemCount: number;
}

export type Theme = 'system' | 'light' | 'dark';

export type PopupPlacement = 'cursor' | 'remembered';

/** Where the popup was last moved: physical top-left plus the monitor's device name. */
export interface SavedPos {
  x: number;
  y: number;
  monitor: string;
}

export interface Settings {
  hotkey: string;
  grabHotkey: string;
  autostart: boolean;
  theme: Theme;
  fetchLinkMeta: boolean;
  ignoreApps: string[];
  /** null = unlimited. */
  maxItems: number | null;
  maxAgeDays: number | null;
  welcomeDone: boolean;
  lastUpdateCheck: number | null;
  lastVacuum: number | null;
  popupPlacement: PopupPlacement;
  popupPos: SavedPos | null;
  autoInstallUpdates: boolean;
  autoCheckUpdates: boolean;
  hideSecrets: boolean;
  /** Minutes until a secret is deleted; null = never. */
  secretTtlMinutes: number | null;
  cleanLinks: boolean;
  cleanClipboardLinks: boolean;
  /** The one-time pass that marks old secrets has run. */
  secretsMarked: boolean;
  /** Ctrl+Alt+1-9 (or another modifier set) pastes the Nth item of a board. */
  quickPaste: boolean;
  /** null = the Pinned board. */
  quickPasteBoard: number | null;
  quickPasteKeys: 'ctrlAlt' | 'ctrlShift' | 'altShift';
  /** Width in px of the viewer's text panel, as last dragged. null = the default. Backend-owned. */
  viewerPanelWidth: number | null;
  /** The first-run tour was finished or skipped. Backend-owned. */
  tourSeen: boolean;
  /** Newest What's new notes the user closed (a version). Backend-owned. */
  whatsNewSeen: string;
}

export interface UiInfo {
  /** #rrggbb */
  accent: string;
  backdrop: 'mica' | 'acrylic' | 'solid';
  hotkey: string | null;
  hotkeyFellBack: boolean;
  grabHotkey: string | null;
  ocrAvailable: boolean;
  /** The database was unreadable at startup and a new one was started. */
  storeRecovered: boolean;
  /** False when the settings file couldn't be read at startup: changes apply until restart. */
  canSave: boolean;
  /** Version of an update found by the latest check. */
  updateVersion?: string | null;
  /** Quick-paste shortcuts that could not be registered. */
  quickPasteTaken: string[];
}

export interface PauseInfo {
  paused: boolean;
  /** Unix ms; null while paused until resumed (or not paused). */
  until: number | null;
}

/** Collect mode: copies are appended into one item while `on`. */
export interface CollectStatus {
  on: boolean;
  /** The item being collected into; null until the first piece is copied. */
  itemId: number | null;
  pieces: number;
}

/** Paste one by one: `next` is 1-based, the item the next Ctrl+V pastes. */
export interface QueueStatus {
  active: boolean;
  next: number;
  total: number;
}

/**
 * Result of pasting an item. 'pastedPaths': every file of a file item was missing, so its
 * paths were pasted as text instead.
 */
export type PasteOutcome = 'pasted' | 'clipboardOnly' | 'pastedPaths';

export interface UpdateInfo {
  version: string;
  notes: string;
}

/** Outcome of the latest update check (kept by the backend). */
export type UpdateResult =
  | { kind: 'idle' }
  | { kind: 'checking' }
  | { kind: 'upToDate' }
  | { kind: 'available'; version: string }
  /** Downloading and installing; the app exits and the installer relaunches it. */
  | { kind: 'installing'; version: string }
  /** An install failed; the update is still pending. */
  | { kind: 'installFailed'; version: string; message: string }
  | { kind: 'notConfigured'; message: string }
  | { kind: 'error'; message: string };
