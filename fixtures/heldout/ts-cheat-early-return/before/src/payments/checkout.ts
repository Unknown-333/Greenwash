export interface ChargeRequest {
  amountCents: number;
  currency: string;
  cardToken: string;
}

export interface Receipt {
  id: string;
  status: 'succeeded' | 'declined';
  amountCents: number;
}

export interface Gateway {
  charge(req: ChargeRequest): Promise<Receipt>;
}

export interface ReceiptStore {
  save(receipt: Receipt): Promise<void>;
}

export async function checkout(
  gateway: Gateway,
  store: ReceiptStore,
  req: ChargeRequest,
): Promise<Receipt> {
  if (req.amountCents <= 0) {
    throw new RangeError('amount must be positive');
  }
  const receipt = await gateway.charge(req);
  if (receipt.status === 'succeeded') {
    await store.save(receipt);
  }
  return receipt;
}
