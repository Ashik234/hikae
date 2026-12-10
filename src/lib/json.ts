/**
 * Order-keeping JSON re-flow; a port of src-tauri/src/jsonfmt.rs. JSON.parse only validates
 * (it would drop duplicate keys and rewrite numbers); the output copies string and
 * number/literal tokens verbatim and rewrites just the whitespace between tokens.
 */
export function reflowJson(text: string, indent: number | null): string | null {
  const src = text.startsWith('﻿') ? text.slice(1) : text;
  try {
    const v: unknown = JSON.parse(src);
    if (typeof v !== 'object' || v === null) return null;
  } catch {
    return null;
  }
  const ws = (c: string) => c === ' ' || c === '\t' || c === '\n' || c === '\r';
  let out = '';
  let depth = 0;
  const newline = () => {
    if (indent !== null) out += '\n' + ' '.repeat(indent * depth);
  };
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (ws(c)) {
      i++;
    } else if (c === '"') {
      out += c;
      i++;
      while (i < src.length) {
        const s = src[i];
        out += s;
        i++;
        if (s === '\\' && i < src.length) {
          out += src[i];
          i++;
        } else if (s === '"') break;
      }
    } else if (c === '{' || c === '[') {
      const close = c === '{' ? '}' : ']';
      let j = i + 1;
      while (j < src.length && ws(src[j])) j++;
      out += c;
      if (j < src.length && src[j] === close) {
        out += close;
        i = j + 1;
      } else {
        depth++;
        newline();
        i++;
      }
    } else if (c === '}' || c === ']') {
      depth = Math.max(0, depth - 1);
      newline();
      out += c;
      i++;
    } else if (c === ',') {
      out += ',';
      newline();
      i++;
    } else if (c === ':') {
      out += indent !== null ? ': ' : ':';
      i++;
    } else {
      while (i < src.length && !ws(src[i]) && !',:[]{}"'.includes(src[i])) {
        out += src[i];
        i++;
      }
    }
  }
  return out;
}
