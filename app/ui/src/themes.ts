// Themes put forward on the home and catalog screens even when they are only
// a sub-theme in the catalog (the Botanical Collection is "Icons > Botanical
// Collection" at Rebrickable).
import type { CatalogFilter, ThemeCount } from "./api";

const FEATURED = [{ pattern: /botani/i, label: "Botanicals", query: "botanical" }];

export interface Featured {
  label: string;
  /** null when the catalog is not loaded or has no such theme. */
  sets: number | null;
  filter: CatalogFilter;
}

/** For each featured range, the biggest matching theme, or a word search. */
export function featuredThemes(themes: ThemeCount[], subThemes: ThemeCount[]): Featured[] {
  return FEATURED.map(({ pattern, label, query }) => {
    const best = [...themes, ...subThemes].filter((t) => pattern.test(t.theme)).sort((a, b) => b.sets - a.sets)[0];
    return best
      ? { label, sets: best.sets, filter: { theme: best.theme } }
      : { label, sets: null, filter: { query } };
  });
}

/** The part after "Top > ": what a sub-theme is called inside its group. */
export function shortTheme(theme: string): string {
  const parts = theme.split(" > ");
  return parts[parts.length - 1];
}
