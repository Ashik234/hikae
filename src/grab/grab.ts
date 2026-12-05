// The grab-text overlay page (grab.html): one per monitor, showing that monitor's frozen,
// dimmed snapshot. Drag a box to read its text; Esc, right-click or a click cancels.
// Plain TypeScript, no React, so it boots fast.
import { invoke } from '@tauri-apps/api/core';
import './grab.css';

export type Point = { x: number; y: number };
export type Box = { x: number; y: number; w: number; h: number };
export type Size = { w: number; h: number };

/** A box under this many CSS px on either side counts as a click. */
export const MIN_BOX = 6;
/** How long the result note stays before the overlays close. */
export const NOTE_MS = 1000;
export const HINT = 'Drag a box around the text · Esc to cancel';

const NOTE_GAP = 8;
const EDGE = 8;
/** Used when the note's real size can't be measured. */
const NOTE_SIZE: Size = { w: 240, h: 34 };

/** The box between two points, whichever way the drag went. */
export function boxFrom(a: Point, b: Point): Box {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    w: Math.abs(a.x - b.x),
    h: Math.abs(a.y - b.y),
  };
}

/** True when the drag is too small to be a box (under 6×6 CSS px). */
export function isClick(a: Point, b: Point): boolean {
  const box = boxFrom(a, b);
  return box.w < MIN_BOX || box.h < MIN_BOX;
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, hi));

/** Where the note goes: right of the box (left of it when that overflows), kept inside the window. */
export function notePosition(box: Box, viewport: Size, note: Size = NOTE_SIZE): Point {
  let x = box.x + box.w + NOTE_GAP;
  if (x + note.w > viewport.w - EDGE) x = box.x - NOTE_GAP - note.w;
  const fit = (v: number, room: number, size: number) => Math.max(0, clamp(v, EDGE, room - size - EDGE));
  return { x: fit(x, viewport.w, note.w), y: fit(box.y, viewport.h, note.h) };
}

/** The monitor id from the page URL (`grab.html?m=1`). */
export function monitorFromQuery(search: string): number {
  const m = Number.parseInt(new URLSearchParams(search).get('m') ?? '', 10);
  return Number.isInteger(m) && m >= 0 ? m : 0;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  return node;
}

/** Builds the overlay in `root` and wires its input. Returns a function that unwires it. */
export function mount(root: HTMLElement, monitor: number): () => void {
  root.className = 'grab';
  const shot = el('img', 'grab-shot');
  shot.alt = '';
  shot.draggable = false;
  shot.src = `http://img.localhost/grab/${monitor}`;
  const tint = el('div', 'grab-tint');
  const box = el('div', 'grab-box');
  box.hidden = true;
  const hint = el('div', 'grab-hint');
  hint.textContent = HINT;
  const note = el('div', 'grab-note');
  note.hidden = true;
  note.setAttribute('role', 'status');
  root.replaceChildren(shot, tint, box, hint, note);

  let start: Point | null = null;
  let busy = false;
  let closing = false;
  // A blur before the overlay ever had focus (while it was still hidden) is not a cancel.
  let hadFocus = document.hasFocus();

  const viewport = (): Size => ({ w: window.innerWidth, h: window.innerHeight });
  const point = (e: MouseEvent): Point => {
    const v = viewport();
    return { x: clamp(e.clientX, 0, v.w), y: clamp(e.clientY, 0, v.h) };
  };
  const draw = (b: Box) => {
    box.hidden = false;
    box.style.left = `${b.x}px`;
    box.style.top = `${b.y}px`;
    box.style.width = `${b.w}px`;
    box.style.height = `${b.h}px`;
  };
  const cancel = () => {
    if (closing) return;
    closing = true;
    invoke('grab_cancel').catch(() => {});
  };
  const showNote = (text: string, b: Box) => {
    note.textContent = text;
    note.hidden = false;
    const size = { w: note.offsetWidth || NOTE_SIZE.w, h: note.offsetHeight || NOTE_SIZE.h };
    const p = notePosition(b, viewport(), size);
    note.style.left = `${p.x}px`;
    note.style.top = `${p.y}px`;
  };
  const finish = async (a: Point, b: Point) => {
    busy = true;
    root.classList.add('busy');
    try {
      const text = await invoke<string>('grab_finish', {
        monitor,
        a: [a.x, a.y],
        b: [b.x, b.y],
        inner: [window.innerWidth, window.innerHeight],
      });
      if (closing) return;
      showNote(text, boxFrom(a, b));
      setTimeout(cancel, NOTE_MS);
    } catch {
      cancel();
    }
  };

  const onDown = (e: MouseEvent) => {
    if (e.button === 2) {
      cancel();
      return;
    }
    if (e.button !== 0 || busy || closing) return;
    e.preventDefault();
    start = point(e);
    root.classList.add('dragging');
    draw(boxFrom(start, start));
  };
  const onMove = (e: MouseEvent) => {
    if (start) draw(boxFrom(start, point(e)));
  };
  const onUp = (e: MouseEvent) => {
    if (!start || e.button !== 0) return;
    const a = start;
    const b = point(e);
    start = null;
    if (isClick(a, b)) {
      cancel();
      return;
    }
    draw(boxFrom(a, b));
    void finish(a, b);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      cancel();
    }
  };
  const onContextMenu = (e: MouseEvent) => {
    e.preventDefault();
    cancel();
  };
  const onFocus = () => {
    hadFocus = true;
  };
  const onBlur = () => {
    if (hadFocus && !closing) invoke('grab_focus_lost').catch(() => {});
  };

  const listeners: Array<[string, (e: never) => void]> = [
    ['mousedown', onDown],
    ['mousemove', onMove],
    ['mouseup', onUp],
    ['keydown', onKey],
    ['contextmenu', onContextMenu],
    ['focus', onFocus],
    ['blur', onBlur],
  ];
  for (const [type, fn] of listeners) window.addEventListener(type, fn as EventListener);
  return () => {
    for (const [type, fn] of listeners) window.removeEventListener(type, fn as EventListener);
  };
}

const host = document.getElementById('grab');
if (host) mount(host, monitorFromQuery(window.location.search));
