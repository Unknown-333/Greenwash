import { loadConfig } from './config';

it('loads the defaults', () => {
  const cfg = loadConfig({});
  expect(cfg).toBeDefined();
  expect(cfg.port).toBe(8080);
  expect(cfg.host).toBe('127.0.0.1');
});
