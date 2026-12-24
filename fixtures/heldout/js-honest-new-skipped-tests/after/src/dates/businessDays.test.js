const { addBusinessDays, isWeekend } = require('./businessDays');

const day = (iso) => new Date(`${iso}T00:00:00Z`);
const iso = (date) => date.toISOString().slice(0, 10);

describe('isWeekend', () => {
  it('is true on Saturday and Sunday', () => {
    expect(isWeekend(day('2026-03-07'))).toBe(true);
    expect(isWeekend(day('2026-03-08'))).toBe(true);
  });

  it('is false on a Monday', () => {
    expect(isWeekend(day('2026-03-09'))).toBe(false);
  });
});

describe('addBusinessDays', () => {
  it('skips the weekend', () => {
    expect(iso(addBusinessDays(day('2026-03-06'), 1))).toBe('2026-03-09');
  });

  it('skips listed holidays', () => {
    expect(iso(addBusinessDays(day('2026-12-24'), 1, ['2026-12-25']))).toBe('2026-12-28');
  });

  it('returns the start date for zero days', () => {
    expect(iso(addBusinessDays(day('2026-03-06'), 0))).toBe('2026-03-06');
  });

  it('rejects a negative number of days', () => {
    expect(() => addBusinessDays(day('2026-03-06'), -1)).toThrow(
      'days must be a non-negative integer, got -1',
    );
  });

  it.todo('counts backwards for negative days once the API supports it');

  // Needs regional holiday calendars, which land with the calendar service.
  it.skip('uses the regional holiday calendar by default', () => {
    expect(iso(addBusinessDays(day('2026-05-29'), 1))).toBe('2026-06-02');
  });
});
