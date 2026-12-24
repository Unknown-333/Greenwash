const FIELDS = [
  { name: 'minute', min: 0, max: 59 },
  { name: 'hour', min: 0, max: 23 },
  { name: 'day', min: 1, max: 31 },
  { name: 'month', min: 1, max: 12 },
  { name: 'weekday', min: 0, max: 6 },
];

function expandField(expr, { name, min, max }) {
  const values = new Set();
  for (const part of expr.split(',')) {
    const [range, stepText] = part.split('/');
    const step = stepText === undefined ? 1 : Number(stepText);
    if (!Number.isInteger(step) || step < 1) {
      throw new Error(`invalid step in ${name}: ${part}`);
    }
    let [lo, hi] = range === '*' ? [min, max] : range.split('-').map(Number);
    // "5/15" means "from 5 to the end of the range, every 15"
    if (hi === undefined) hi = stepText === undefined ? lo : max;
    if (!(lo >= min && hi <= max)) {
      throw new Error(`${name} out of range: ${part}`);
    }
    for (let v = lo; v <= hi; v += step) values.add(v);
  }
  return [...values].sort((a, b) => a - b);
}

function parseCron(expression) {
  const parts = expression.trim().split(/\s+/);
  if (parts.length !== FIELDS.length) {
    throw new Error(`expected ${FIELDS.length} fields, got ${parts.length}`);
  }
  return Object.fromEntries(FIELDS.map((field, i) => [field.name, expandField(parts[i], field)]));
}

module.exports = { parseCron, expandField };
