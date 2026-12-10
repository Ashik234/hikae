import { reflowJson } from './json';

test('pretty keeps order and numbers', () => {
  expect(reflowJson('{"b":1,"a":[1.0,-0,1e3],"c":{}}', 2)).toBe(
    '{\n  "b": 1,\n  "a": [\n    1.0,\n    -0,\n    1e3\n  ],\n  "c": {}\n}',
  );
});

test('minify', () => {
  expect(reflowJson('{\n  "x" : [ ]\n}', null)).toBe('{"x":[]}');
});

test('strings are kept byte for byte', () => {
  const min = '{"s":"a, b: {c} [d] \\"q\\" \\\\ é é"}';
  const pretty = reflowJson(min, 2)!;
  expect(reflowJson(pretty, null)).toBe(min);
});

test('nested empties, top-level array, trailing backslash', () => {
  expect(reflowJson('[[],{}]', 2)).toBe('[\n  [],\n  {}\n]');
  expect(reflowJson('[1,[2]]', 2)).toBe('[\n  1,\n  [\n    2\n  ]\n]');
  const min = '{"a":"x\\\\"}';
  const pretty = reflowJson(min, 2)!;
  expect(pretty).toBe('{\n  "a": "x\\\\"\n}');
  expect(reflowJson(pretty, null)).toBe(min);
});

test('duplicate keys kept', () => {
  expect(reflowJson('{"a":1,"a":2}', null)).toBe('{"a":1,"a":2}');
});

test('bom dropped, invalid and scalar rejected', () => {
  expect(reflowJson('﻿[1]', null)).toBe('[1]');
  expect(reflowJson('[1,', 2)).toBeNull();
  expect(reflowJson('42', 2)).toBeNull();
});
