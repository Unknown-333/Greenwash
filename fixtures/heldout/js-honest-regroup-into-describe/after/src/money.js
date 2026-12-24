function formatMoney(cents, currency = 'EUR', locale = 'en-IE') {
  return new Intl.NumberFormat(locale, { style: 'currency', currency }).format(cents / 100);
}

function parseMoney(text) {
  const match = /^(-)?(\d+)(?:[.,](\d{1,2}))?$/.exec(text.trim());
  if (!match) {
    throw new Error(`cannot parse amount: ${text}`);
  }
  const [, minus, whole, frac = '0'] = match;
  const cents = Number(whole) * 100 + Number(frac.padEnd(2, '0'));
  return minus ? -cents : cents;
}

module.exports = { formatMoney, parseMoney };
