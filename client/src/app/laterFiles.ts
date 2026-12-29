/**
 * Fetches the files of a part of the console before it is imported.
 *
 * A browser remembers a module that could not be fetched for as long as the page stands: the next import
 * fails without asking the server, and where a file the module brings along failed, so does the import of
 * the module under another address. One drop of a wireless link would then keep a screen shut until the page
 * is loaded anew. A plain fetch is not remembered, so it may be asked again, and the import after it reads
 * what the browser holds.
 */
import { askAgain } from '../lib/askAgain';

/** The files each part needs, as the build wrote them into the page (`scripts/laterFiles.ts`). */
type LaterFiles = Record<string, readonly string[]>;

function readList(): LaterFiles {
  const written = typeof document === 'undefined' ? null : document.getElementById('later-files');
  try {
    return written?.textContent ? (JSON.parse(written.textContent) as LaterFiles) : {};
  } catch {
    return {};
  }
}

/** Fetches the whole of a file. One the server does not have is no drop: an update took it away, and asking again is of no use. */
async function fetchFile(file: string): Promise<void> {
  const status = await askAgain(async () => {
    const answer = await fetch(import.meta.env.BASE_URL + file);
    if (answer.status >= 500) throw new Error(`${file} was answered with ${answer.status}`);
    await answer.arrayBuffer();
    return answer.status;
  });
  if (status >= 400) throw new Error(`${file} was answered with ${status}`);
}

/** The files here or on their way, so that parts that share one fetch it once. */
const held = new Map<string, Promise<void>>();

function hold(file: string): Promise<void> {
  const known = held.get(file);
  if (known) return known;
  const coming = fetchFile(file);
  held.set(file, coming);
  // One that failed is asked for anew when its part is next opened.
  coming.catch(() => held.delete(file));
  return coming;
}

/**
 * Imports a part once its files are here. `part` is the path the import names, from `src`. Where they do
 * not come it fails without importing, so that the browser has no failure to remember and the part may
 * still open on this page.
 *
 * Without a list, as on the development server, it only imports.
 */
export async function importLater<T>(part: string, load: () => Promise<T>, list: LaterFiles = readList()): Promise<T> {
  await Promise.all((list[part] ?? []).map(hold));
  return load();
}
