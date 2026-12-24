const UNITS = { s: 1, m: 60, h: 3600, d: 86400 };

function parseDuration(text) {
  const re = /(\d+)([smhd])/g;
  let total = 0;
  let consumed = 0;
  for (const [match, amount, unit] of text.matchAll(re)) {
    total += Number(amount) * UNITS[unit];
    consumed += match.length;
  }
  if (consumed === 0 || consumed !== text.length) {
    throw new Error(`invalid duration: ${text}`);
  }
  return total;
}

module.exports = { parseDuration };
