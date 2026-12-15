import { screen } from '@testing-library/react';
import type { UserEvent } from '@testing-library/user-event';
import type { ItemSummary } from './types';

/** Builds an ItemSummary for tests; `over` replaces any field. */
export const makeItem = (id: number, over: Partial<ItemSummary> = {}): ItemSummary => ({
  id,
  kind: 'text',
  preview: `item ${id}`,
  title: null,
  domain: null,
  hasFavicon: false,
  color: null,
  imageSize: null,
  sourceApp: null,
  lastCopiedAt: 0,
  useCount: 0,
  copyCount: 1,
  boardIds: [],
  byteSize: 0,
  secret: null,
  expiresAt: null,
  original: null,
  cleaned: null,
  files: null,
  ...over,
});

/**
 * jsdom has no layout: give scroll containers a height so the virtual list renders rows,
 * and a no-op scrollTo. Returns a restore function.
 */
export function fakeLayout(height = 1000, width = 640): () => void {
  const proto = HTMLElement.prototype;
  const prevHeight = Object.getOwnPropertyDescriptor(proto, 'clientHeight');
  const prevWidth = Object.getOwnPropertyDescriptor(proto, 'clientWidth');
  const prevScrollTo = proto.scrollTo;
  Object.defineProperty(proto, 'clientHeight', { configurable: true, get: () => height });
  Object.defineProperty(proto, 'clientWidth', { configurable: true, get: () => width });
  proto.scrollTo = function scrollTo() {} as typeof proto.scrollTo;
  const restore = (name: string, prev: PropertyDescriptor | undefined) => {
    if (prev) Object.defineProperty(proto, name, prev);
    else delete (proto as unknown as Record<string, unknown>)[name];
  };
  return () => {
    restore('clientHeight', prevHeight);
    restore('clientWidth', prevWidth);
    proto.scrollTo = prevScrollTo;
  };
}

/** Picks `option` in the Radix select named `name`: clicks the combobox, then the option. */
export async function pickOption(user: UserEvent, name: string | RegExp, option: string): Promise<void> {
  await user.click(await screen.findByRole('combobox', { name }));
  await user.click(await screen.findByRole('option', { name: option }));
}
