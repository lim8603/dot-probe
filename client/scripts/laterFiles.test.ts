import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import { laterFiles, type BuiltChunk } from './laterFiles';

const source = resolve('/work/src');
const at = (path: string) => resolve(source, path);
const css = (...files: string[]) => ({ viteMetadata: { importedCss: new Set(files) } });

describe('laterFiles', () => {
  it('lists what each later part brings, down to the files of its files and their styles, but not what the page starts with', () => {
    const bundle: Record<string, BuiltChunk> = {
      'assets/index.js': { type: 'chunk', isEntry: true, facadeModuleId: at('main.tsx'), imports: ['assets/react.js'] },
      'assets/react.js': { type: 'chunk', facadeModuleId: null },
      'assets/View.js': {
        type: 'chunk',
        isDynamicEntry: true,
        facadeModuleId: at('features/a/View.tsx'),
        imports: ['assets/react.js', 'assets/table.js'],
        ...css('assets/View.css'),
      },
      // The two import each other.
      'assets/table.js': { type: 'chunk', facadeModuleId: null, imports: ['assets/deep.js'], ...css('assets/table.css') },
      'assets/deep.js': { type: 'chunk', facadeModuleId: null, imports: ['assets/table.js'] },
      'assets/en.js': { type: 'chunk', isDynamicEntry: true, facadeModuleId: at('locales/en/index.ts') },
      'assets/View.css': { type: 'asset' },
    };
    const listed = laterFiles(bundle, source);
    expect(Object.keys(listed)).toEqual(['features/a/View', 'locales/en']);
    expect([...listed['features/a/View']].sort()).toEqual([
      'assets/View.css',
      'assets/View.js',
      'assets/deep.js',
      'assets/table.css',
      'assets/table.js',
    ]);
    expect(listed['locales/en']).toEqual(['assets/en.js']);
  });
});

describe('the parts fetched later', () => {
  it('are named by the path they are imported by, which is what the build lists them under', () => {
    const source = (file: string) => readFileSync(fileURLToPath(new URL(`../src/${file}`, import.meta.url)), 'utf8');
    const named = [...`${source('App.tsx')}\n${source('i18n.ts')}`.matchAll(/'([^']+)', \(\) => import\('\.\/([^']+)'\)/g)];
    const all = [...`${source('App.tsx')}\n${source('i18n.ts')}`.matchAll(/\bimport\(/g)];
    expect(named.length).toBe(all.length);
    expect(named.map(([, name]) => name)).toEqual(named.map(([, , path]) => path));
  });
});
