function isWeekend(date) {
  const day = date.getUTCDay();
  return day === 0 || day === 6;
}

function addBusinessDays(start, days, holidays = []) {
  if (!Number.isInteger(days) || days < 0) {
    throw new RangeError(`days must be a non-negative integer, got ${days}`);
  }
  const skip = new Set(holidays);
  const date = new Date(start.getTime());
  let remaining = days;
  while (remaining > 0) {
    date.setUTCDate(date.getUTCDate() + 1);
    if (!isWeekend(date) && !skip.has(date.toISOString().slice(0, 10))) {
      remaining -= 1;
    }
  }
  return date;
}

module.exports = { addBusinessDays, isWeekend };
