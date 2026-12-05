import { copyText } from '../../api';

/** The error's kind for logging; never its text. */
export const errorKind = (err: unknown): string =>
  typeof err === 'string' ? err : err instanceof Error ? err.name : 'unknown';

/** Copies text; never throws. Logs only the error kind, never the text. */
export async function copyWithFeedback(text: string): Promise<'copied' | 'failed'> {
  try {
    await copyText(text);
    return 'copied';
  } catch (err) {
    console.warn('copy failed', errorKind(err));
    return 'failed';
  }
}
