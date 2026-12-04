import { cleanup, render } from '@testing-library/react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import * as highlight from '../lib/highlight';
import { usePopupStore } from '../store';
import { makeItem } from '../test-utils';
import type { ItemKind, ItemSummary } from '../types';
import Preview from './Preview';

vi.mock('../lib/highlight', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/highlight')>();
  return { ...actual, highlightCode: vi.fn(actual.highlightCode) };
});

const CODE = 'function add(a, b) {\n  return a + b;\n}\nconst x = add(1, 2);\nconsole.log(x);';

let texts: Record<number, string>;

beforeEach(() => {
  texts = {};
  vi.mocked(highlight.highlightCode).mockClear();
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      if (cmd === 'item_detail') {
        const id = (args as { id: number }).id;
        const summary = usePopupStore.getState().items.find((i) => i.id === id) as ItemSummary;
        return { summary, text: texts[id], ocrText: null, ocrStatus: null, ocrWords: null };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  cleanup();
  clearMocks();
});

async function show(kind: ItemKind, text: string) {
  const item = makeItem(1, { kind, preview: text.length < 2000 ? text : text.slice(0, 2000) });
  texts[1] = text;
  usePopupStore.setState({ items: [item], selected: 0, previewOpen: true });
  const view = render(<Preview />);
  await vi.waitFor(() => expect(view.container.querySelector('pre')?.textContent).toBe(text));
  return view;
}

test('text_item_renders_plain_pre', async () => {
  const { container } = await show('text', CODE);
  expect(container.querySelector('pre')).not.toBeNull();
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
  expect(highlight.highlightCode).not.toHaveBeenCalled();
});

test('large_code_renders_plain', async () => {
  const big = `${CODE}\n${'// pad\n'.repeat(Math.ceil(highlight.HIGHLIGHT_MAX_BYTES / 7))}`;
  const { container } = await show('code', big);
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
  const inputs = vi.mocked(highlight.highlightCode).mock.calls.map(([t]) => t.length);
  expect(Math.max(0, ...inputs)).toBeLessThan(big.length);
});

test('multibyte_code_over_byte_cap_renders_plain', async () => {
  // Under the cap in characters, over it in UTF-8 bytes.
  const text = `const s = "${'é'.repeat(highlight.HIGHLIGHT_MAX_BYTES / 2 - 5)}";`;
  expect(text.length).toBeLessThan(highlight.HIGHLIGHT_MAX_BYTES);
  const { container } = await show('code', text);
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
});

test('too_many_lines_renders_plain', async () => {
  const text = `${CODE}\n${'x\n'.repeat(highlight.HIGHLIGHT_MAX_LINES)}`;
  const { container } = await show('code', text);
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
});

test('small_code_is_highlighted', async () => {
  const { container } = await show('code', CODE);
  expect(container.querySelector('[class*="hljs"]')).not.toBeNull();
});

test('highlight_not_rerun_for_same_text', async () => {
  const { rerender } = await show('code', CODE);
  expect(highlight.highlightCode).toHaveBeenCalledTimes(1);
  usePopupStore.setState({ items: [makeItem(1, { kind: 'code', preview: CODE, title: 'refreshed' })] });
  rerender(<Preview />);
  expect(highlight.highlightCode).toHaveBeenCalledTimes(1);
});
