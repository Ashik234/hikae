import { render, screen } from '@testing-library/react';
import { makeItem } from '../../test-utils';
import ColorCard from './ColorCard';
import FileCard from './FileCard';
import ImageCard from './ImageCard';
import LinkCard from './LinkCard';

const link = (over = {}) =>
  makeItem(3, {
    kind: 'link',
    preview: 'https://tauri.app/start/',
    title: 'Tauri 2.0',
    domain: 'tauri.app',
    ...over,
  });

test('link card shows title and domain', () => {
  render(<LinkCard item={link({ hasFavicon: true })} />);
  expect(screen.getByText('Tauri 2.0')).toBeInTheDocument();
  expect(screen.getByText('tauri.app')).toBeInTheDocument();
  expect(screen.getByText('https://tauri.app/start/')).toBeInTheDocument();
  expect(document.querySelector('img')).toHaveAttribute('src', 'http://img.localhost/favicon/3');
});

test('link card without title shows domain', () => {
  render(<LinkCard item={link({ title: null })} />);
  expect(screen.getByText('tauri.app')).toBeInTheDocument();
  expect(screen.getByText('https://tauri.app/start/')).toBeInTheDocument();
  // No favicon: globe icon instead of an image.
  expect(document.querySelector('img')).toBeNull();
});

test('color card renders swatch with color', () => {
  render(<ColorCard item={makeItem(4, { kind: 'color', preview: '#3B82F6', color: '#3b82f6' })} />);
  expect(screen.getByText('#3B82F6')).toBeInTheDocument();
  const swatch = document.querySelector('.swatch');
  expect(swatch).toHaveStyle({ backgroundColor: 'rgb(59, 130, 246)' });
});

test('image card uses thumb url', () => {
  render(<ImageCard item={makeItem(7, { kind: 'image', preview: '', imageSize: [1920, 1080] })} />);
  expect(document.querySelector('img')).toHaveAttribute('src', 'http://img.localhost/thumb/7');
  expect(screen.getByText('Screenshot · 1920×1080')).toBeInTheDocument();
});

test('image card shows OCR text when present', () => {
  render(<ImageCard item={makeItem(7, { kind: 'image', preview: 'Invoice #42', imageSize: [800, 600] })} />);
  expect(screen.getByText('Invoice #42')).toBeInTheDocument();
});

test('file_row_shows_first_name_count_and_folder', () => {
  const files = { firstName: 'report.pdf', firstFolder: 'C:\\Docs', count: 3, dropped: 0 };
  const { unmount } = render(<FileCard item={makeItem(5, { kind: 'file', preview: '', files })} />);
  expect(screen.getByText('report.pdf + 2 more')).toBeInTheDocument();
  expect(screen.getByText('C:\\Docs')).toBeInTheDocument();
  unmount();
  render(<FileCard item={makeItem(5, { kind: 'file', preview: '', files: { ...files, count: 1 } })} />);
  expect(screen.getByText('report.pdf')).toBeInTheDocument();
  expect(screen.queryByText(/more/)).toBeNull();
});
