import { describe, expect, it } from 'vitest';
import { parseTags } from './tags';

describe('parseTags', () => {
  it('trims and lowercases', () => {
    const tags = parseTags(' A, b ');
    expect(tags).toEqual(['a', 'b']);
  });
});
