import { act, cleanup, render, screen } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import * as highlight from '../lib/highlight';
import { usePopupStore } from '../store';
import { makeItem } from '../test-utils';
import type { FileEntry, ItemKind, ItemSummary, QrInfo } from '../types';
import Preview from './Preview';
import { qrWebLink } from './QrLine';

vi.mock('../lib/highlight', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/highlight')>();
  return { ...actual, highlightCode: vi.fn(actual.highlightCode) };
});

const CODE = 'function add(a, b) {\n  return a + b;\n}\nconst x = add(1, 2);\nconsole.log(x);';

let texts: Record<number, string>;
let fileDetail: FileEntry[] | null = null;
let qrImpl: () => Promise<string>;
let qrDetail: QrInfo | null = null;
let qrSecretText: string | null = null;
let calls: { cmd: string; args: unknown }[] = [];

beforeEach(() => {
  texts = {};
  fileDetail = null;
  qrDetail = null;
  qrSecretText = null;
  calls = [];
  usePopupStore.setState({ qrShown: false, revealedId: null });
  qrImpl = () => Promise.resolve('<svg viewBox="0 0 29 29"></svg>');
  vi.mocked(highlight.highlightCode).mockClear();
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      calls.push({ cmd, args });
      if (cmd === 'reveal_qr') return qrSecretText;
      if (cmd === 'item_detail') {
        const id = (args as { id: number }).id;
        const summary = usePopupStore.getState().items.find((i) => i.id === id) as ItemSummary;
        return { summary, text: texts[id], ocrText: null, ocrStatus: null, ocrWords: null, files: fileDetail, qr: qrDetail };
      }
      if (cmd === 'qr_svg') return qrImpl();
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
  const view = render(<Preview />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(view.container.querySelector('pre')?.textContent).toBe(text));
  return view;
}

test('text_item_renders_plain_pre', async () => {
  const { container } = await show('text', CODE);
  expect(container.querySelector('pre')).not.toBeNull();
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
  expect(highlight.highlightCode).not.toHaveBeenCalled();
});

const BOARDS = [
  { id: 2, name: 'Snippets', position: 0, isSystem: true, isSnippets: true, itemCount: 1 },
  { id: 3, name: 'Work', position: 1, isSystem: false, isSnippets: false, itemCount: 1 },
];

async function showOnBoard(kind: ItemKind, text: string, boardId: number) {
  const item = makeItem(1, { kind, preview: text, boardIds: [boardId] });
  texts[1] = text;
  usePopupStore.setState({ items: [item], boards: BOARDS, selected: 0, previewOpen: true });
  const view = render(<Preview />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(view.container.querySelector('pre')?.textContent).toBe(text));
  return view;
}

test('snippet_preview_marks_placeholders', async () => {
  const { container } = await showOnBoard('text', 'Hi {date}', 2);
  const marks = container.querySelectorAll('mark.placeholder');
  expect(marks).toHaveLength(1);
  expect(marks[0].textContent).toBe('{date}');
  expect(screen.getByText('Placeholders fill when pasted')).toBeInTheDocument();
});

test('non_snippet_preview_has_no_marks_or_footer', async () => {
  const { container } = await showOnBoard('text', 'Hi {date}', 3);
  expect(container.querySelector('mark')).toBeNull();
  expect(screen.queryByText('Placeholders fill when pasted')).not.toBeInTheDocument();
});

test('json_snippet_is_plain_text_with_marks', async () => {
  const text = '{"when": "{date}"}';
  const { container } = await showOnBoard('json', text, 2);
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
  expect(container.querySelector('mark.placeholder')?.textContent).toBe('{date}');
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

test('colour_preview_formats_and_contrast', () => {
  usePopupStore.setState({ items: [makeItem(1, { kind: 'color', preview: '#5B5BD6', color: '#5B5BD6' })], selected: 0, previewOpen: true });
  const { container } = render(<Preview />, { wrapper: TooltipProvider });
  const t = container.textContent ?? '';
  expect(t).toContain('#5B5BD6');
  expect(t).toContain('rgb(91, 91, 214)');
  expect(t).toContain('hsl(240, 60%, 60%)');
  expect(container.querySelector('.preview-contrast')?.textContent).toMatch(/White\s*5\.3:1\s*AA(?! large)/); // 5.368, truncated
  expect(container.querySelector('.preview-contrast')?.textContent).toMatch(/Black\s*3\.9:1\s*AA large/);
});

test('colour_contrast_ratio_matches_its_badge', () => {
  // #777777 on white is 4.478: below AA, so the ratio must not print as 4.5.
  usePopupStore.setState({ items: [makeItem(1, { kind: 'color', preview: '#777777', color: '#777777' })], selected: 0, previewOpen: true });
  const { container } = render(<Preview />, { wrapper: TooltipProvider });
  expect(container.querySelector('.preview-contrast')?.textContent).toMatch(/White\s*4\.4:1\s*AA large/);
});

test('json_preview_keeps_order_and_number_text', async () => {
  const text = '{"b":1,"a":1.0}';
  texts[1] = text;
  usePopupStore.setState({ items: [makeItem(1, { kind: 'json', preview: text })], selected: 0, previewOpen: true });
  const { container } = render(<Preview />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(container.querySelector('pre')?.textContent).toBe('{\n  "b": 1,\n  "a": 1.0\n}'));
});

test('invalid_json_shows_raw_text', async () => {
  const raw = '{"b":1,"a":';
  const { container } = await show('json', raw);
  expect(container.querySelector('pre')?.textContent).toBe(raw);
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
  expect(highlight.highlightCode).not.toHaveBeenCalled();
});

test('json_whose_reflow_exceeds_caps_shows_raw_text', async () => {
  const raw = `[${Array.from({ length: highlight.HIGHLIGHT_MAX_LINES + 100 }, (_, i) => i).join(',')}]`;
  expect(highlight.withinHighlightLimits(raw)).toBe(true);
  const { container } = await show('json', raw);
  expect(container.querySelector('pre')?.textContent).toBe(raw);
  expect(container.querySelector('[class*="hljs"]')).toBeNull();
  expect(highlight.highlightCode).not.toHaveBeenCalled();
});

test('hsl_deg_colour_preview_values', () => {
  usePopupStore.setState({ items: [makeItem(1, { kind: 'color', preview: 'hsl(120deg 100% 25%)', color: 'hsl(120deg 100% 25%)' })], selected: 0, previewOpen: true });
  const { container } = render(<Preview />, { wrapper: TooltipProvider });
  const t = container.textContent ?? '';
  expect(t).toContain('#008000');
  expect(t).toContain('rgb(0, 128, 0)');
  expect(t).toContain('hsl(120, 100%, 25%)');
});

test('code_preview_shows_language_label', async () => {
  const ts = 'interface User {\n  id: number;\n  name: string;\n}\nconst u: User = { id: 1, name: "a" };\nexport function f(x: User): string { return x.name; }';
  const { container } = await show('code', ts);
  await vi.waitFor(() => expect(container.querySelector('.preview-lang')?.textContent).toBe('TypeScript'));
});

test('no_language_label_when_unrecognised', async () => {
  const { container } = await show('code', 'hello there, this is just some prose');
  expect(container.querySelector('.preview-lang')).toBeNull();
});

describe('cleaned links', () => {
  const link = (cleaned: number) =>
    makeItem(1, {
      kind: 'link',
      preview: 'https://a.test/',
      original: 'https://a.test/?utm_source=x',
      cleaned,
    });

  test('preview_cleaned_line', async () => {
    usePopupStore.setState({ items: [link(2)], selected: 0, previewOpen: true });
    const { container } = render(<Preview />, { wrapper: TooltipProvider });
    expect(container.querySelector('.preview-cleaned')?.textContent).toBe('Cleaned 2 trackers · Show original');
    expect(container.querySelector('.preview-link-url')?.textContent).toBe('https://a.test/');
    await userEvent.click(screen.getByRole('button', { name: 'Show original' }));
    expect(container.querySelector('.preview-link-url')?.textContent).toBe('https://a.test/?utm_source=x');
    await userEvent.click(screen.getByRole('button', { name: 'Show clean link' }));
    expect(container.querySelector('.preview-link-url')?.textContent).toBe('https://a.test/');
  });

  test('preview_cleaned_line_singular', () => {
    usePopupStore.setState({ items: [link(1)], selected: 0, previewOpen: true });
    render(<Preview />, { wrapper: TooltipProvider });
    expect(screen.getByText(/^Cleaned 1 tracker ·/)).toBeInTheDocument();
  });

  test('no_cleaned_line_without_original', () => {
    usePopupStore.setState({ items: [makeItem(1, { kind: 'link', preview: 'https://a.test/' })], selected: 0, previewOpen: true });
    render(<Preview />, { wrapper: TooltipProvider });
    expect(screen.queryByText(/Cleaned/)).not.toBeInTheDocument();
  });

  test('original_shown_resets_when_selection_moves', async () => {
    const other = { ...link(1), id: 2 };
    usePopupStore.setState({ items: [link(1), other], selected: 0, previewOpen: true });
    render(<Preview />, { wrapper: TooltipProvider });
    await userEvent.click(screen.getByRole('button', { name: 'Show original' }));
    act(() => usePopupStore.setState({ selected: 1 }));
    expect(screen.getByRole('button', { name: 'Show original' })).toBeInTheDocument();
    act(() => usePopupStore.setState({ selected: 0 }));
    expect(screen.getByRole('button', { name: 'Show original' })).toBeInTheDocument();
  });
});

test('preview_info_line_shows_copy_count', async () => {
  const item = makeItem(1, { preview: 'hello', copyCount: 3 });
  texts[1] = 'hello';
  usePopupStore.setState({ items: [item], selected: 0, previewOpen: true });
  const view = render(<Preview />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(view.container.querySelector('pre')?.textContent).toBe('hello'));
  expect(screen.getByText('Copied 3 times')).toBeTruthy();
});

test('preview_info_line_hidden_for_one_copy', async () => {
  const view = await show('text', 'hello');
  expect(view.container.querySelector('.preview-info')).toBeNull();
  expect(screen.queryByText(/Copied \d+ times?/)).toBeNull();
});

test('secret_preview_shows_copy_count', () => {
  const item = makeItem(1, { secret: 'apiKey', copyCount: 2 });
  usePopupStore.setState({ items: [item], selected: 0, previewOpen: true });
  render(<Preview />, { wrapper: TooltipProvider });
  expect(screen.getByText('Copied 2 times')).toBeTruthy();
});

test('file_preview_lists_paths_and_missing', async () => {
  const files = { firstName: 'a.txt', firstFolder: 'C:\\One', count: 2, dropped: 5 };
  const item = makeItem(1, { kind: 'file', preview: '', files });
  fileDetail = [
    { path: 'C:\\One\\a.txt', name: 'a.txt', folder: 'C:\\One', exists: true },
    { path: 'D:\\Two\\b.txt', name: 'b.txt', folder: 'D:\\Two', exists: false },
  ];
  usePopupStore.setState({ items: [item], selected: 0, previewOpen: true });
  render(<Preview />, { wrapper: TooltipProvider });
  expect(screen.getByText('a.txt + 1 more')).toBeInTheDocument();
  expect(await screen.findByText('b.txt')).toBeInTheDocument();
  expect(screen.getByText('a.txt')).toBeInTheDocument();
  expect(screen.getByText('C:\\One')).toBeInTheDocument();
  expect(screen.getByText('D:\\Two')).toBeInTheDocument();
  expect(screen.getAllByText('missing')).toHaveLength(1);
  expect(screen.getByText('+5 more not kept')).toBeInTheDocument();
});

describe('QR code', () => {
  test('qr_button_swaps_body_for_the_code', async () => {
    const { container } = await show('text', 'hello');
    await userEvent.click(screen.getByRole('button', { name: 'QR' }));
    const img = await screen.findByRole('img', { name: 'QR code' });
    expect(img.getAttribute('src')).toMatch(/^data:image\/svg\+xml/);
    expect(container.querySelector('pre')).toBeNull();
    expect(screen.queryByText('hello')).toBeNull();
  });

  test('qr_too_long', async () => {
    qrImpl = () => Promise.reject('too long');
    await show('text', 'hello');
    await userEvent.click(screen.getByRole('button', { name: 'QR' }));
    expect(await screen.findByText('Too long for a QR code')).toBeTruthy();
    expect(screen.queryByRole('img', { name: 'QR code' })).toBeNull();
  });

  test('no_qr_button_for_image_file_or_masked_secret', async () => {
    usePopupStore.setState({ items: [makeItem(1, { kind: 'image' })], selected: 0, previewOpen: true });
    const { rerender } = render(<Preview />, { wrapper: TooltipProvider });
    expect(screen.queryByRole('button', { name: 'QR' })).toBeNull();
    act(() => usePopupStore.setState({ items: [makeItem(1, { kind: 'file', preview: '', files: null })] }));
    rerender(<Preview />);
    expect(screen.queryByRole('button', { name: 'QR' })).toBeNull();
    act(() => usePopupStore.setState({ items: [makeItem(1, { secret: 'apiKey' })] }));
    rerender(<Preview />);
    expect(screen.queryByRole('button', { name: 'QR' })).toBeNull();
  });

  test('revealed_secret_has_qr_button', async () => {
    usePopupStore.setState({ items: [makeItem(1, { secret: 'apiKey' })], selected: 0, previewOpen: true });
    render(<Preview />, { wrapper: TooltipProvider });
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    await userEvent.click(screen.getByRole('button', { name: 'QR' }));
    expect(await screen.findByRole('img', { name: 'QR code' })).toBeTruthy();
  });

  test('hiding_a_secret_ends_its_qr', async () => {
    usePopupStore.setState({ items: [makeItem(1, { secret: 'apiKey' })], selected: 0, previewOpen: true });
    render(<Preview />, { wrapper: TooltipProvider });
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    await userEvent.click(screen.getByRole('button', { name: 'QR' }));
    await screen.findByRole('img', { name: 'QR code' });
    await userEvent.click(screen.getByRole('button', { name: 'Hide' }));
    expect(usePopupStore.getState().qrShown).toBe(false);
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    expect(screen.queryByRole('img', { name: 'QR code' })).toBeNull();
  });

  test('qr_other_error_shows_generic_text', async () => {
    qrImpl = () => Promise.reject('boom');
    await show('text', 'hello');
    await userEvent.click(screen.getByRole('button', { name: 'QR' }));
    expect(await screen.findByText("Couldn't make a QR code")).toBeTruthy();
  });
});

describe('QR line', () => {
  const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
  const showImage = () => {
    usePopupStore.setState({ items: [makeItem(1, { kind: 'image', preview: '' })], selected: 0, previewOpen: true });
    return render(<Preview />, { wrapper: TooltipProvider });
  };

  test('image_preview_shows_qr_line', async () => {
    qrDetail = { text: 'https://a.example/x', secret: false };
    showImage();
    expect(await screen.findByText('QR: https://a.example/x')).toBeTruthy();
    await userEvent.click(screen.getByRole('button', { name: 'Copy' }));
    expect(called('copy_text').map((c) => c.args)).toEqual([{ text: 'https://a.example/x' }]);
    await userEvent.click(screen.getByRole('button', { name: 'Open' }));
    expect(called('open_qr_link').map((c) => c.args)).toEqual([{ id: 1 }]);
  });

  test('non_link_qr_has_no_open', async () => {
    qrDetail = { text: 'TABLE 12', secret: false };
    showImage();
    expect(await screen.findByText('QR: TABLE 12')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Copy' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Open' })).toBeNull();
  });

  test('qr_web_link_matches_what_the_backend_opens', () => {
    expect(qrWebLink('https://a.example/x')).toBe(true);
    expect(qrWebLink('http://a.example/x\nmore')).toBe(true);
    for (const risky of [
      'https://a.example/a,b',
      'https://a.example\\x',
      'https://a.example/a b',
      'https://a.example/a\u0007b',
      'https://a.example/a\tb',
      'ftp://a.example/x',
      'javascript:alert(1)',
    ]) {
      expect(qrWebLink(risky)).toBe(false);
    }
  });

  test('risky_link_has_copy_but_no_open', async () => {
    qrDetail = { text: 'https://a.example/?,\\\\host\\share\\x.exe', secret: false };
    showImage();
    expect(await screen.findByRole('button', { name: 'Copy' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Open' })).toBeNull();
  });

  test('long_qr_text_shows_the_first_200_chars', async () => {
    const long = 'x'.repeat(150) + 'y'.repeat(150);
    qrDetail = { text: long, secret: false };
    showImage();
    expect(await screen.findByText(`QR: ${long.slice(0, 200)}…`)).toBeTruthy();
    await userEvent.click(screen.getByRole('button', { name: 'Copy' }));
    expect(called('copy_text').map((c) => c.args)).toEqual([{ text: long }]);
  });

  test('secret_qr_masked', async () => {
    qrDetail = { text: null, secret: true };
    qrSecretText = 'WIFI:T:WPA;S:home;P:hunter22;;';
    showImage();
    expect(await screen.findByText('QR: hidden')).toBeTruthy();
    expect(screen.queryByText(/hunter22/)).toBeNull();
    expect(called('reveal_qr')).toEqual([]);
    await userEvent.click(screen.getByRole('button', { name: 'Show' }));
    expect(called('reveal_qr').map((c) => c.args)).toEqual([{ id: 1 }]);
    expect(await screen.findByText('QR: WIFI:T:WPA;S:home;P:hunter22;;')).toBeTruthy();
  });

  test('no_qr_line_without_codes', async () => {
    showImage();
    await vi.waitFor(() => expect(called('item_detail')).toHaveLength(1));
    expect(screen.queryByText(/^QR:/)).toBeNull();
  });
});
