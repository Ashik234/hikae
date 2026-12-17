import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  Board,
  CollectStatus,
  Filter,
  ItemDetail,
  ItemSummary,
  PasteOutcome,
  PauseInfo,
  QueueStatus,
  Settings,
  UiInfo,
  UpdateInfo,
  UpdateResult,
} from './types';

export const searchItems = (query: string, filter: Filter, boardId: number | null) =>
  invoke<ItemSummary[]>('search_items', { query, filter, boardId });
export const frequentItems = () => invoke<ItemSummary[]>('frequent_items');
export const itemDetail = (id: number) => invoke<ItemDetail | null>('item_detail', { id });

export const listBoards = () => invoke<Board[]>('list_boards');
export const createBoard = (name: string) => invoke<Board>('create_board', { name });
export const renameBoard = (id: number, name: string) => invoke<void>('rename_board', { id, name });
export const deleteBoard = (id: number) => invoke<void>('delete_board', { id });
export const reorderBoards = (ids: number[]) => invoke<void>('reorder_boards', { ids });
export const addToBoard = (itemId: number, boardId: number) =>
  invoke<void>('add_to_board', { itemId, boardId });
export const removeFromBoard = (itemId: number, boardId: number) =>
  invoke<void>('remove_from_board', { itemId, boardId });
export const deleteItem = (id: number) => invoke<void>('delete_item', { id });

export const pasteItem = (id: number, plain: boolean) =>
  invoke<PasteOutcome>('paste_item', { id, plain });

/** "Paste all": the items' texts joined with line breaks, in this order, pasted once.
 * Rejects with "Paste all works with text only" if any item is not text. */
export const pasteAll = (ids: number[]) => invoke<PasteOutcome>('paste_all', { ids });
/** "Paste one by one" (2 to 50 items): pastes the first now; each later Ctrl+V pastes the next. */
export const startPasteQueue = (ids: number[]) => invoke<PasteOutcome>('start_paste_queue', { ids });
export const stopPasteQueue = () => invoke<void>('stop_paste_queue');
export const queueStatus = () => invoke<QueueStatus>('queue_status');

export type PasteTransform =
  | 'plain'
  | 'upper'
  | 'lower'
  | 'title'
  | 'trimmed'
  | 'oneLine'
  | 'markdownLink'
  | 'colorHex'
  | 'colorRgb'
  | 'colorHsl'
  | 'jsonPretty'
  | 'jsonMinify'
  | 'fileNames'
  | 'filePathsQuoted'
  | 'noPlaceholders';

/** "Paste as…": pastes the item's text changed by `transform`; the stored item is untouched. */
export const pasteItemAs = (id: number, transform: PasteTransform) =>
  invoke<PasteOutcome>('paste_item_as', { id, transform });
/** Pastes a cleaned link as it was copied, trackers included. Fails when the item has no original. */
export const pasteOriginalLink = (id: number) => invoke<PasteOutcome>('paste_original_link', { id });
/** Saves an image item to the Downloads folder (no dialog); resolves to the file name. */
export const saveImageToDownloads = (id: number) => invoke<string>('save_image_to_downloads', { id });
/** Puts an image item on the clipboard as a file (a temp PNG), so Explorer and upload boxes take it. */
export const copyImageAsFile = (id: number) => invoke<void>('copy_image_as_file', { id });
/** Opens Explorer with the file item's first existing path selected. Rejects when none exists. */
export const showInExplorer = (id: number) => invoke<void>('show_in_explorer', { id });
/** The item's text as an SVG QR code; rejects with "too long" when it does not fit in one. */
export const qrSvg = (id: number) => invoke<string>('qr_svg', { id });
/** The text of an image's QR codes, secret or not; null when it has none. */
export const revealQr = (id: number) => invoke<string | null>('reveal_qr', { id });
/** Opens the web link in an image's QR code in the default browser. */
export const openQrLink = (id: number) => invoke<void>('open_qr_link', { id });
export const copyOcrText = (id: number) => invoke<void>('copy_ocr_text', { id });
export const copyText = (text: string) => invoke<void>('copy_text', { text });
/** The user pressed the popup's top bar: the backend watches for a drag and saves where it ends. */
export const popupDragBegin = () => invoke<void>('popup_drag_begin');
export const hidePopup = () => invoke<void>('hide_popup');
/** Grows the popup to 80% of its monitor for the image viewer (on) or restores it (off). */
export const viewerMode = (on: boolean) => invoke<void>('viewer_mode', { on });

export const getSettings = () => invoke<Settings>('get_settings');
export const updateSettings = (settings: Settings) => invoke<Settings>('update_settings', { settings });
/** Stores the viewer text panel width (the backend clamps it); never touches other settings. */
export const setViewerPanelWidth = (px: number) => invoke<void>('set_viewer_panel_width', { px });
/** Stores whether the first-run tour has been seen; never touches other settings. */
export const setTourSeen = (seen: boolean) => invoke<void>('set_tour_seen', { seen });
/** The running app version. Same call as `getVersion()` without pulling `@tauri-apps/api/app` into the popup. */
export const appVersion = () => invoke<string>('plugin:app|version');
/** Stores the newest What's new notes the user closed; never touches other settings. */
export const setWhatsNewSeen = (version: string) => invoke<void>('set_whats_new_seen', { version });
/** `update_settings` rejects with this after applying a change it could not write to disk. */
export const NOT_SAVED = 'not-saved';
export const NOT_SAVED_NOTICE = "Settings couldn't be saved. Your changes apply until Hikae restarts.";
export const clearHistory = () => invoke<number>('clear_history');
/** null = paused until resumed; 0 = resume; n = pause for n minutes. */
export const setPause = (minutes: number | null) => invoke<void>('set_pause', { minutes });
export const pauseStatus = () => invoke<PauseInfo>('pause_status');
/** Turns Collect mode on or off; the next copy starts a new collected item. */
export const setCollect = (on: boolean) => invoke<CollectStatus>('set_collect', { on });
export const collectStatus = () => invoke<CollectStatus>('collect_status');
export const acknowledgeWelcome = (fetchLinkMeta: boolean, autostart: boolean) =>
  invoke<void>('acknowledge_welcome', { fetchLinkMeta, autostart });
export const uiInfo = () => invoke<UiInfo>('ui_info');
export const openSettings = () => invoke<void>('open_settings');
export const openLicenses = () => invoke<void>('open_licenses');
export const openPrivacy = () => invoke<void>('open_privacy');
export const openFeedback = (kind: 'bug' | 'idea') => invoke<void>('open_feedback', { kind });

export const checkUpdate = () => invoke<UpdateInfo | null>('check_update');
export const installUpdate = () => invoke<void>('install_update');

export const imgUrl = (kind: 'thumb' | 'full' | 'favicon', id: number) =>
  `http://img.localhost/${kind}/${id}`;

export const onHistoryChanged = (cb: (payload: { id: number; isNew: boolean }) => void): Promise<UnlistenFn> =>
  listen<{ id: number; isNew: boolean }>('history-changed', (e) => cb(e.payload));
export const onPopupShown = (cb: () => void): Promise<UnlistenFn> => listen('popup-shown', () => cb());
/** The popup was just hidden (emitted by the backend's hide path). */
export const onPopupHidden = (cb: () => void): Promise<UnlistenFn> => listen('popup-hidden', () => cb());
export const onSettingsChanged = (cb: (settings: Settings) => void): Promise<UnlistenFn> =>
  listen<Settings>('settings-changed', (e) => cb(e.payload));
export const onPauseChanged = (cb: (info: PauseInfo) => void): Promise<UnlistenFn> =>
  listen<PauseInfo>('pause-changed', (e) => cb(e.payload));
export const onCollectChanged = (cb: (status: CollectStatus) => void): Promise<UnlistenFn> =>
  listen<CollectStatus>('collect-changed', (e) => cb(e.payload));
/** The paste queue started, moved on or ended. */
export const onQueueChanged = (cb: (status: QueueStatus) => void): Promise<UnlistenFn> =>
  listen<QueueStatus>('queue-changed', (e) => cb(e.payload));
/** The tray asks an open Settings window to show a section (e.g. "about"). */
export const onSettingsSection = (cb: (section: string) => void): Promise<UnlistenFn> =>
  listen<string>('settings-section', (e) => cb(e.payload));
export const lastUpdateResult = () => invoke<UpdateResult>('last_update_result');
/** An update check finished (from the tray, the startup check or About). */
export const onUpdateChecked = (cb: (result: UpdateResult) => void): Promise<UnlistenFn> =>
  listen<UpdateResult>('update-checked', (e) => cb(e.payload));
/** A check found (version) or cleared (null) the pending update. */
export const onUpdateAvailable = (cb: (version: string | null) => void): Promise<UnlistenFn> =>
  listen<string | null>('update-available', (e) => cb(e.payload));
