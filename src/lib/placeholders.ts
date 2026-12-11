/** A run of a snippet's text, marked when it is a placeholder that is filled on paste. */
export interface PlaceholderSegment {
  text: string;
  placeholder: boolean;
}

const NAMES = ['date', 'time', 'clipboard', 'cursor'];

/** Length of `name}` when `s` starts with a known name (any case) and its closing brace, else 0. */
function knownLen(s: string): number {
  for (const name of NAMES) {
    if (s.length > name.length && s.slice(0, name.length).toLowerCase() === name && s[name.length] === '}') {
      return name.length + 1;
    }
  }
  return 0;
}

/**
 * Splits `text` into literal and placeholder runs. It is the scan the backend uses to fill
 * snippets (src-tauri/src/snippet.rs), without the values: `{name}` with a known name (any case)
 * is a placeholder; `{{name}}` is an escape that stays as typed and is never marked; every other
 * brace is plain text. Adjacent literal text is merged into one segment.
 */
export function placeholderSegments(text: string): PlaceholderSegment[] {
  const out: PlaceholderSegment[] = [];
  const push = (t: string, placeholder: boolean) => {
    if (!t) return;
    const last = out[out.length - 1];
    if (last && !placeholder && !last.placeholder) last.text += t;
    else out.push({ text: t, placeholder });
  };
  let rest = text;
  for (;;) {
    const pos = rest.indexOf('{');
    if (pos < 0) break;
    push(rest.slice(0, pos), false);
    const brace = rest.slice(pos);
    const escLen = brace.startsWith('{{') ? knownLen(brace.slice(2)) : 0;
    const len = knownLen(brace.slice(1));
    if (escLen > 0 && brace[2 + escLen] === '}') {
      // `{{name}}`: kept as typed.
      push(brace.slice(0, 3 + escLen), false);
      rest = brace.slice(3 + escLen);
    } else if (len > 0) {
      push(brace.slice(0, 1 + len), true);
      rest = brace.slice(1 + len);
    } else {
      push('{', false);
      rest = brace.slice(1);
    }
  }
  push(rest, false);
  return out;
}
