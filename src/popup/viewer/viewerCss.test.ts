// The project has no @types/node; the test reads the stylesheet from the repo root (vitest's cwd).
// @ts-expect-error node builtin, untyped here
import fs from 'node:fs';

declare const process: { cwd(): string };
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
