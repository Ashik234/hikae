import { highlightCode } from './highlight';

test('highlightCode detects rust', () => {
  const code = [
    'use std::fmt;',
    '',
    'impl fmt::Display for Point {',
    "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {",
    '        write!(f, "({}, {})", self.x, self.y)',
    '    }',
    '}',
    '',
    'fn main() {',
    '    let mut v: Vec<i32> = Vec::new();',
    '    v.push(1);',
    '    println!("{:?}", v);',
    '}',
  ].join('\n');
  const { html, language } = highlightCode(code);
  expect(language).toBe('rust');
  expect(html).toContain('hljs-');
});

test('highlightCode escapes html in plain fallback', () => {
  const { html, language } = highlightCode('Remember: <script> tags & quotes " are not allowed');
  expect(language).toBeNull();
  expect(html).toBe('Remember: &lt;script&gt; tags &amp; quotes &quot; are not allowed');
});
