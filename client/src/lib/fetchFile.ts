import { askAgain, NoUseAskingAgain } from './askAgain';

/**
 * How long the server may say nothing before an asking counts as lost, ms. A wireless link seldom refuses:
 * its packets go missing, and the browser itself would wait for minutes.
 */
export const SILENT_AFTER_MS = 3_000;
/** How often the silence is looked at, ms. */
const LOOK_EVERY_MS = 250;

/** Nothing was heard from the server for {@link SILENT_AFTER_MS}. */
export class ServerSilent extends Error {
  constructor(file: string) {
    super(`the server says nothing of ${file}`);
    this.name = 'ServerSilent';
  }
}

/** The server does not have the file: an update took it away. */
export class FileGone extends NoUseAskingAgain {
  constructor(file: string, status: number) {
    super(`${file} was answered with ${status}`);
    this.name = 'FileGone';
  }
}

/**
 * When any file was last heard of. The files of a screen share a few connections, so one may wait its turn
 * behind others that are coming slowly: only silence on all of them is a lost link.
 */
let heardAt = 0;

async function once(url: string): Promise<void> {
  const from = performance.now();
  const stop = new AbortController();
  const watch = setInterval(() => {
    if (performance.now() - Math.max(from, heardAt) >= SILENT_AFTER_MS) stop.abort(new ServerSilent(url));
  }, LOOK_EVERY_MS);
  try {
    const answer = await fetch(url, { signal: stop.signal });
    heardAt = performance.now();
    if (answer.status >= 500) throw new Error(`${url} was answered with ${answer.status}`);
    if (!answer.ok) throw new FileGone(url, answer.status);
    // Read to its end, which is when the browser holds the whole of it.
    const body = answer.body?.getReader();
    while (body && !(await body.read()).done) heardAt = performance.now();
  } finally {
    clearInterval(watch);
  }
}

/**
 * Has the browser hold a file of the console, asking again where a drop of the link kept it away. Fails
 * within seconds, with {@link ServerSilent} or {@link FileGone} where it is one of these; a file that comes
 * slowly is waited for.
 */
export function fetchFile(url: string): Promise<void> {
  return askAgain(() => once(url));
}
