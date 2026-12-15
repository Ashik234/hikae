// The project has no @types/node; the test reads the stylesheet from the repo root (vitest's cwd).
// @ts-expect-error node builtin, untyped here
import fs from 'node:fs';

declare const process: { cwd(): string };
const popupCss = fs.readFileSync(`${process.cwd()}/src/styles/popup.css`, 'utf8') as string;
const css = fs.readFileSync(`${process.cwd()}/src/styles/viewer.css`, 'utf8') as string;

test('text_rows_wrap_at_word_boundaries', () => {
  expect(css).toMatch(/\.viewer-row-text\s*\{[^}]*overflow-wrap:\s*break-word/);
  expect(css).not.toMatch(/overflow-wrap:\s*anywhere/);
});

test('panel_column_is_a_pixel_variable', () => {
  expect(css).toMatch(/\.viewer-main\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)\s*var\(--panel-w\)/);
});

test('lines_scroll_vertically_only', () => {
  expect(css).toMatch(/\.viewer-lines\s*\{[^}]*overflow-x:\s*hidden/);
});

test('row_copy_button_is_a_22px_outlined_square', () => {
  const rule = /\.viewer-row-copy\s*\{([^}]*)\}/.exec(css)?.[1] ?? '';
  expect(rule).toMatch(/width:\s*22px/);
  expect(rule).toMatch(/height:\s*22px/);
  expect(rule).toMatch(/border:\s*1px solid var\(--border\)/);
});

test('scroller_leaves_room_for_the_focus_ring', () => {
  const rule = /\.viewer-lines\s*\{([^}]*)\}/.exec(css)?.[1] ?? '';
  // ring = 2px outline + 2px offset; the pill sits 2px outside the row. Both need >= 4px.
  expect(rule).toMatch(/padding:\s*([4-9]|\d\d)px/);
  expect(rule).toMatch(/overflow-y:\s*auto/);
});

test('footer_hints_fill_the_bar_so_wrapped_ones_are_hidden', () => {
  const footer = /\.footer\s*\{([^}]*)\}/.exec(popupCss)?.[1] ?? '';
  const hint = /\.footer-hint\s*\{([^}]*)\}/.exec(popupCss)?.[1] ?? '';
  expect(footer).toMatch(/flex-wrap:\s*wrap/);
  expect(footer).toMatch(/overflow:\s*hidden/);
  expect(footer).toMatch(/box-sizing:\s*border-box/);
  expect(footer).toMatch(/--footer-h:\s*34px/);
  expect(footer).toMatch(/height:\s*var\(--footer-h\)/);
  // Content box = footer height minus the 1px top border; a shorter line would show row 2.
  expect(footer).toMatch(/border-top:\s*1px/);
  expect(hint).toMatch(/height:\s*calc\(var\(--footer-h\)\s*-\s*1px\)/);
  expect(hint).toMatch(/white-space:\s*nowrap/);
});

test('thumb_strip_has_no_scrollbar', () => {
  expect(css).toMatch(/\.viewer-thumbs\s*\{[^}]*scrollbar-width:\s*none/);
});
