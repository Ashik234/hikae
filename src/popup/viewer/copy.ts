import { copyText } from '../../api';

/** Copies text; never throws. Logs only the error kind, never the text. */
export async function copyWithFeedback(text: string): Promise<'copied' | 'failed'> {
  try {
    await copyText(text);
    return 'copied';
  } catch (err) {
    console.warn('copy failed', typeof err === 'string' ? err : err instanceof Error ? err.name : 'unknown');
    return 'failed';
  }
}
