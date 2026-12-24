const CARRIERS = [
  { name: 'dhl', maxWeightKg: 30, base: 4.99, perKg: 0.5 },
  { name: 'ups', maxWeightKg: 70, base: 7.5, perKg: 0.4 },
];

const MULTI_PACK_HANDLING = 0.25;

function chooseCarrier(order) {
  const weight = order.items.reduce((sum, item) => sum + item.weightKg * item.qty, 0);
  const carrier = CARRIERS.find((c) => weight <= c.maxWeightKg);
  if (!carrier) {
    throw new Error(`no carrier for ${weight}kg`);
  }
  const handling = order.items.some((item) => item.qty > 1) ? MULTI_PACK_HANDLING : 0;
  const raw = carrier.base + carrier.perKg * Math.max(0, weight - 1) + handling;
  return { carrier: carrier.name, cost: Math.round(raw * 100) / 100 };
}

module.exports = { chooseCarrier, CARRIERS };
