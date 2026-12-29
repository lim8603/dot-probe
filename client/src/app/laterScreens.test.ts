import { describe, expect, it, vi } from 'vitest';

import { ServerSilent } from '../lib/fetchFile';
import { fetchAgain } from './laterScreens';

describe('fetchAgain', () => {
  const fails = () => Promise.reject(new TypeError('Failed to fetch dynamically imported module'));

  it('takes files that come, without asking after the server', async () => {
    const answers = vi.fn(() => Promise.resolve(true));
    await expect(fetchAgain(() => Promise.resolve({}), answers)).resolves.toBe('fetched');
    expect(answers).not.toHaveBeenCalled();
  });

  it('does not ask after a server that has just said nothing', async () => {
    const answers = vi.fn(() => Promise.resolve(true));
    await expect(fetchAgain(() => Promise.reject(new ServerSilent('a.js')), answers)).resolves.toBe('silent');
    expect(answers).not.toHaveBeenCalled();
  });

  it('loads the page anew only for a server that answers', async () => {
    await expect(fetchAgain(fails, () => Promise.resolve(true))).resolves.toBe('reload');
    await expect(fetchAgain(fails, () => Promise.resolve(false))).resolves.toBe('silent');
  });
});
