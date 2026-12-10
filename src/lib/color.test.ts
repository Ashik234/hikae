import { contrastRatio, parseColor, ratioText, toHex, toHsl, toRgb, wcagBadge } from './color';

const rows: [string, string, string, string][] = [
  ['#5B5BD6', '#5B5BD6', 'rgb(91, 91, 214)', 'hsl(240, 60%, 60%)'],
  ['#fff', '#FFFFFF', 'rgb(255, 255, 255)', 'hsl(0, 0%, 100%)'],
  ['#5B5BD6FF', '#5B5BD6', 'rgb(91, 91, 214)', 'hsl(240, 60%, 60%)'],
  ['rgba(255, 0, 0, 0.5)', '#FF000080', 'rgba(255, 0, 0, 0.5)', 'hsla(0, 100%, 50%, 0.5)'],
  ['hsl(120deg 100% 25%)', '#008000', 'rgb(0, 128, 0)', 'hsl(120, 100%, 25%)'],
  ['rgb(300, -5, 0)', '#FF0000', 'rgb(255, 0, 0)', 'hsl(0, 100%, 50%)'],
  ['rgb(50% 0% 100% / 25%)', '#8000FF40', 'rgba(128, 0, 255, 0.25)', 'hsla(270, 100%, 50%, 0.25)'],
  ['#0000', '#00000000', 'rgba(0, 0, 0, 0)', 'hsla(0, 0%, 0%, 0)'],
];

test.each(rows)('conversion %s', (input, hex, rgb, hsl) => {
  const c = parseColor(input)!;
  expect(c).not.toBeNull();
  expect(toHex(c)).toBe(hex);
  expect(toRgb(c)).toBe(rgb);
  expect(toHsl(c)).toBe(hsl);
});

test('alpha rounding and edges', () => {
  const rgba = (s: string) => toRgb(parseColor(s)!);
  expect(rgba('rgba(1, 2, 3, 0.125)')).toBe('rgba(1, 2, 3, 0.13)');
  expect(rgba('rgba(1, 2, 3, 0.625)')).toBe('rgba(1, 2, 3, 0.63)');
  let z = parseColor('rgba(1, 2, 3, -0)')!;
  expect(toRgb(z)).toBe('rgba(1, 2, 3, 0)');
  expect(toHex(z)).toBe('#01020300');
  z = parseColor('rgba(1, 2, 3, -0%)')!;
  expect(toRgb(z)).toBe('rgba(1, 2, 3, 0)');
  const o = parseColor('rgba(1, 2, 3, 0.996)')!;
  expect(toHex(o)).toBe('#010203');
  expect(toRgb(o)).toBe('rgb(1, 2, 3)');
  expect(toHsl(o)).toBe('hsl(210, 50%, 1%)');
});

test('hue wraps and hex alpha reads back', () => {
  expect(toHex(parseColor('hsl(360, 100%, 50%)')!)).toBe('#FF0000');
  expect(toHex(parseColor('hsl(-120, 100%, 50%)')!)).toBe('#0000FF');
  expect(toRgb(parseColor('#FF000080')!)).toBe('rgba(255, 0, 0, 0.5)');
});

test('rejects non-colours and non-finite numbers', () => {
  expect(parseColor('red')).toBeNull();
  expect(parseColor('#12345')).toBeNull();
  expect(parseColor('rgb(1, 2)')).toBeNull();
  expect(parseColor('rgb(inf, 0, 0)')).toBeNull();
  expect(parseColor('rgb(nan, 0, 0)')).toBeNull();
  expect(parseColor('rgb(1deg, 0, 0)')).toBeNull();
  expect(parseColor('hsl(1, 2, 3deg)')).toBeNull();
});

test('contrast ratios', () => {
  const c = parseColor('#5B5BD6')!;
  expect(contrastRatio(c, 'white').toFixed(1)).toBe('5.4');
  expect(contrastRatio(c, 'black').toFixed(1)).toBe('3.9');
  expect(contrastRatio(parseColor('rgba(0,0,0,0)')!, 'white').toFixed(1)).toBe('1.0');
});

test('partial alpha composites over the background', () => {
  const c = parseColor('rgba(0, 0, 0, 0.5)')!;
  // white: mid grey 127.5 -> L 0.2140 -> 1.05/0.264 = 3.98; black: stays black -> 1.0
  expect(contrastRatio(c, 'white').toFixed(1)).toBe('4.0');
  expect(contrastRatio(c, 'black').toFixed(1)).toBe('1.0');
});

test('wcag badges', () => {
  expect(wcagBadge(7)).toBe('AAA');
  expect(wcagBadge(6.99)).toBe('AA');
  expect(wcagBadge(4.5)).toBe('AA');
  expect(wcagBadge(3)).toBe('AA large');
  expect(wcagBadge(2.99)).toBe('Fail');
});

test('ratio text never rounds up across a badge threshold', () => {
  // #777777 on white is 4.478: "4.5" would sit beside an "AA large" badge.
  const r = contrastRatio(parseColor('#777777')!, 'white');
  expect(wcagBadge(r)).toBe('AA large');
  expect(ratioText(r)).toBe('4.4');
  expect(ratioText(6.999)).toBe('6.9');
  expect(ratioText(2.96)).toBe('2.9');
  expect(ratioText(7)).toBe('7.0');
  expect(ratioText(21)).toBe('21.0');
});
