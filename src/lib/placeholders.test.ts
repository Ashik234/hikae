import { placeholderSegments } from './placeholders';

const lit = (text: string) => ({ text, placeholder: false });
const ph = (text: string) => ({ text, placeholder: true });

test('marks_known_names_and_keeps_escapes_and_unknowns_literal', () => {
  expect(placeholderSegments('Hi {Date} {{cursor}} {x}')).toEqual([lit('Hi '), ph('{Date}'), lit(' {{cursor}} {x}')]);
});

test('a_lone_placeholder_is_one_marked_segment', () => {
  expect(placeholderSegments('{cursor}')).toEqual([ph('{cursor}')]);
});

test('empty_text_has_no_segments', () => {
  expect(placeholderSegments('')).toEqual([]);
});

test('names_match_in_any_case', () => {
  expect(placeholderSegments('{DATE}{Time}{cLiPbOaRd}{CURSOR}')).toEqual([
    ph('{DATE}'),
    ph('{Time}'),
    ph('{cLiPbOaRd}'),
    ph('{CURSOR}'),
  ]);
});

test('adjacent_placeholders_stay_separate', () => {
  expect(placeholderSegments('{date}{time} {date}')).toEqual([ph('{date}'), ph('{time}'), lit(' '), ph('{date}')]);
});

test('escaped_known_names_are_never_marked', () => {
  for (const s of ['{{date}}', '{{Time}}', '{{clipboard}}', '{{CURSOR}}']) {
    expect(placeholderSegments(s)).toEqual([lit(s)]);
  }
});

test('other_braces_are_literal_and_merged', () => {
  for (const s of ['{unknown} {', '}}', '}', '{{', '{{unknown}}', '{', '{date', 'x{{}}y', '{dat}']) {
    expect(placeholderSegments(s), s).toEqual([lit(s)]);
  }
});

test('a_half_escape_leaves_the_inner_placeholder_marked', () => {
  expect(placeholderSegments('{{date}')).toEqual([lit('{'), ph('{date}')]);
});

test('nested_braces_follow_the_backend_scan', () => {
  // The first brace is plain text, then `{{date}}` is an escape: nothing is marked.
  expect(placeholderSegments('{{{date}}}')).toEqual([lit('{{{date}}}')]);
  expect(placeholderSegments('{a{date}b}')).toEqual([lit('{a'), ph('{date}'), lit('b}')]);
});

test('non_ascii_after_a_brace_is_literal', () => {
  expect(placeholderSegments('{é} {日付}')).toEqual([lit('{é} {日付}')]);
  expect(placeholderSegments('é{date}日')).toEqual([lit('é'), ph('{date}'), lit('日')]);
});

test('json_snippet_braces', () => {
  expect(placeholderSegments('{"when": "{date}"}')).toEqual([lit('{"when": "'), ph('{date}'), lit('"}')]);
  expect(placeholderSegments('{"a":{"b":1}}')).toEqual([lit('{"a":{"b":1}}')]);
});
