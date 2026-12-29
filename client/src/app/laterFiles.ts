/**
 * Fetches the files of a part of the console before it is imported.
 *
 * A browser remembers a module that could not be fetched for as long as the page stands: the next import
 * fails without asking the server, and where a file the module brings along failed, so does the import of
 * the module under another address. One drop of a wireless link would then keep a screen shut until the page
 * is loaded anew. A plain fetch is not remembered, so it may be asked again, and the import after it reads
 * what the browser holds.
 */
import { fetchFile } from '../lib/fetchFile';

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

/** The files the browser holds. */
const here = new Set<string>();
/** Those on their way, so that parts that share one fetch it once. */
const coming = new Map<string, Promise<void>>();

function hold(file: string, anew: boolean): Promise<void> {
  if (here.has(file)) return Promise.resolve();
  const known = anew ? undefined : coming.get(file);
  if (known) return known;
  const asked = fetchFile(import.meta.env.BASE_URL + file).then(() => void here.add(file));
  coming.set(file, asked);
  const over = () => {
    if (coming.get(file) === asked) coming.delete(file);
  };
  asked.then(over, over);
  return asked;
}

/**
 * Imports a part once its files are here. `part` is the path the import names, from `src`. Where they do
 * not come it fails without importing, so that the browser has no failure to remember and the part may
 * still open on this page.
 *
 * `anew` asks for the files now, whatever is on its way: a person who presses once the link is back is not
 * to be answered by an asking from before, which is about to fail.
 *
 * Without a list, as on the development server, it only imports.
 */
export async function importLater<T>(
  part: string,
  load: () => Promise<T>,
  { anew = false, list = readList() }: { anew?: boolean; list?: LaterFiles } = {},
): Promise<T> {
  await Promise.all((list[part] ?? []).map((file) => hold(file, anew)));
  return load();
}
