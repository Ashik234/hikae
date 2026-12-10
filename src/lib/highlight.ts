import hljs from 'highlight.js/lib/core';
import bash from 'highlight.js/lib/languages/bash';
import cpp from 'highlight.js/lib/languages/cpp';
import csharp from 'highlight.js/lib/languages/csharp';
import css from 'highlight.js/lib/languages/css';
import go from 'highlight.js/lib/languages/go';
import java from 'highlight.js/lib/languages/java';
import javascript from 'highlight.js/lib/languages/javascript';
import json from 'highlight.js/lib/languages/json';
import markdown from 'highlight.js/lib/languages/markdown';
import powershell from 'highlight.js/lib/languages/powershell';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import sql from 'highlight.js/lib/languages/sql';
import typescript from 'highlight.js/lib/languages/typescript';
import xml from 'highlight.js/lib/languages/xml';
import yaml from 'highlight.js/lib/languages/yaml';
import '../styles/highlight.css';

const LANGUAGES = {
  bash,
  cpp,
  csharp,
  css,
  go,
  java,
  javascript,
  json,
  markdown,
  powershell,
  python,
  rust,
  sql,
  typescript,
  xml, // also html
  yaml,
};
for (const [name, lang] of Object.entries(LANGUAGES)) hljs.registerLanguage(name, lang);

/** Preview highlights only text within both caps; anything larger renders plain. */
export const HIGHLIGHT_MAX_BYTES = 100 * 1024;
export const HIGHLIGHT_MAX_LINES = 2000;

const encoder = new TextEncoder();

/** True when `text` is small enough (UTF-8 bytes and line count) to auto-highlight. */
export function withinHighlightLimits(text: string): boolean {
  // Every UTF-16 code unit encodes to at least one byte, so this skips the encode when clearly over.
  if (text.length > HIGHLIGHT_MAX_BYTES) return false;
  if (encoder.encode(text).length > HIGHLIGHT_MAX_BYTES) return false;
  let lines = 1;
  for (let i = text.indexOf('\n'); i !== -1; i = text.indexOf('\n', i + 1)) {
    if (++lines > HIGHLIGHT_MAX_LINES) return false;
  }
  return true;
}

/** Below this auto-detect relevance the text is shown plain (clipboard code has no extension). */
const MIN_RELEVANCE = 5;

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/**
 * Auto-detects the language and returns highlighted HTML (hljs-* spans, safe to inject).
 * Weak matches fall back to escaped plain text with `language: null`.
 */
export function highlightCode(text: string): { html: string; language: string | null; label: string | null } {
  const result = hljs.highlightAuto(text);
  if (!result.language || result.relevance < MIN_RELEVANCE) {
    return { html: escapeHtml(text), language: null, label: null };
  }
  return { html: result.value, language: result.language, label: hljs.getLanguage(result.language)?.name ?? result.language };
}
