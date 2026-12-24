import { loadConfig } from './config';

it('loads the defaults', () => {
  const cfg = loadConfig({});
  expect(cfg).toBeDefined();
  expect(cfg.port).toBeTruthy();
});
