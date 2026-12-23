import { afterEach, describe, expect, it, vi } from 'vitest';

import i18n from '../../i18n';
import { controlSim } from './orderSimApi';

describe('order simulator refusals', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('words a coded refusal in the console language, with the status beside it', async () => {
    const body = JSON.stringify({ error: 'no solution has started it', reason_code: 'order_sim.not_started' });
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 409, text: async () => body }));
    for (const lng of ['ko', 'en', 'zh']) {
      await i18n.changeLanguage(lng);
      await expect(controlSim('http://sim:21071', 'tok', 'start')).rejects.toMatchObject({
        name: 'OrderSimRequestError',
        status: 409,
        message: i18n.getFixedT(lng, 'simulation')('server.order_sim.not_started'),
      });
    }
    await i18n.changeLanguage('ko');
  });
});
