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
});
