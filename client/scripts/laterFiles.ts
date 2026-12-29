/**
 * Vite plugin: writes into the built page which files each part fetched later needs, for the console to
 * fetch them before it imports the part (`src/app/laterFiles.ts`). The list goes with the page, so it is
 * always that of the build the page came from.
 */
import { relative, resolve } from 'node:path';
import type { Plugin } from 'vite';

/** What the list reads of a built chunk. */
export interface BuiltChunk {
  type: string;
  isEntry?: boolean;
  isDynamicEntry?: boolean;
  /** The module the chunk stands for; null for one only shared by others. */
  facadeModuleId?: string | null;
  imports?: string[];
  viteMetadata?: { importedCss?: Iterable<string> };
}

/** The files `name` needs, its own first: the chunks it imports, those they import, and the styles of all. */
function filesOf(bundle: Record<string, BuiltChunk>, name: string, found = new Set<string>()): Set<string> {
  const chunk = bundle[name];
  if (!chunk || chunk.type !== 'chunk' || found.has(name)) return found;
  found.add(name);
  for (const imported of chunk.imports ?? []) filesOf(bundle, imported, found);
  for (const style of chunk.viteMetadata?.importedCss ?? []) found.add(style);
  return found;
}

/**
 * The files of each part fetched later, by its module's path in `source` without the extension (a folder's
 * `index` by the folder), as the import names it. Files the page itself starts with are left out.
 */
export function laterFiles(bundle: Record<string, BuiltChunk>, source: string): Record<string, string[]> {
  const first = new Set<string>();
  for (const [name, chunk] of Object.entries(bundle)) if (chunk.isEntry) filesOf(bundle, name, first);
  const later: Record<string, string[]> = {};
  for (const [name, chunk] of Object.entries(bundle)) {
    if (!chunk.isDynamicEntry || !chunk.facadeModuleId) continue;
    const part = relative(source, chunk.facadeModuleId.split('?')[0]).replaceAll('\\', '/');
    later[part.replace(/\.\w+$/, '').replace(/\/index$/, '')] = [...filesOf(bundle, name)].filter((f) => !first.has(f));
  }
  return later;
}

export function laterFilesInPage(): Plugin {
  let source = '';
  return {
    name: 'later-files',
    apply: 'build',
    configResolved(config) {
      source = resolve(config.root, 'src');
    },
    transformIndexHtml: {
      order: 'post',
      handler(_html, { bundle }) {
        if (!bundle) return undefined;
        const list = laterFiles(bundle as unknown as Record<string, BuiltChunk>, source);
        return [
          { tag: 'script', attrs: { type: 'application/json', id: 'later-files' }, children: JSON.stringify(list), injectTo: 'head-prepend' },
        ];
      },
    },
  };
}
