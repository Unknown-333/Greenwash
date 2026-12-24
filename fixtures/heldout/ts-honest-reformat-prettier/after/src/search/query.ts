export interface Query {
  terms: string[];
  filters: Record<string, string>;
  exclude: string[];
}

export function parseQuery(input: string): Query {
  const query: Query = { terms: [], filters: {}, exclude: [] };
  for (const token of input.trim().split(/\s+/).filter(Boolean)) {
    if (token.startsWith("-") && token.length > 1) {
      query.exclude.push(token.slice(1).toLowerCase());
    } else if (/^[a-z]+:.+/i.test(token)) {
      const [key, ...rest] = token.split(":");
      query.filters[key.toLowerCase()] = rest.join(":");
    } else {
      query.terms.push(token.toLowerCase());
    }
  }
  return query;
}
