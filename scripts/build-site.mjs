// Builds the landing page's published files into one folder, for Vercel.
// Published set: site/* (minus tests), docs/media/* -> media/, and the seal.
import { cpSync, mkdirSync, readdirSync, rmSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

/** Lists files under `dir` as sorted, `/`-separated paths relative to it. */
function listFiles(dir, prefix = '') {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? listFiles(path.join(dir, e.name), `${prefix}${e.name}/`) : [`${prefix}${e.name}`],
  );
}

/**
 * Removes and recreates `out`, copies the published set into it and returns
 * the written files, sorted, relative to `out`.
 */
export function buildSite(root, out) {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  cpSync(path.join(root, 'site'), out, {
    recursive: true,
    filter: (src) => !src.endsWith('.test.js'),
  });
  cpSync(path.join(root, 'docs', 'media'), path.join(out, 'media'), { recursive: true });
  cpSync(path.join(root, 'assets', 'logo', 'hikae-seal.svg'), path.join(out, 'hikae-seal.svg'));
  return listFiles(out).sort();
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url) {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const files = buildSite(root, path.join(root, '_site'));
  console.log(`Built _site/ with ${files.length} files.`);
}
