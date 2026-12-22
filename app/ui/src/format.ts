// Display helpers. Amounts stay integers (minor units) everywhere else; they
// become decimals only here, to be shown.
import type { Condition, Money, Source } from "./api";

const LOCALE = "fr-FR";

/** "849,99 $US". The currency decides the number of decimals (0 for JPY). */
export function formatMoney(money: Money | null | undefined): string {
  if (!money) return "—";
  const format = new Intl.NumberFormat(LOCALE, { style: "currency", currency: money.currency });
  const digits = format.resolvedOptions().maximumFractionDigits ?? 2;
  return format.format(money.minor_units / 10 ** digits);
}

/** Decimal value of an amount, for charts only. */
export function moneyValue(money: Money): number {
  const format = new Intl.NumberFormat(LOCALE, { style: "currency", currency: money.currency });
  const digits = format.resolvedOptions().maximumFractionDigits ?? 2;
  return money.minor_units / 10 ** digits;
}

/** "YYYY-MM-DD" read as a local calendar day (no time zone shift). */
export function parseDay(day: string): Date {
  const [y, m, d] = day.slice(0, 10).split("-").map(Number);
  return new Date(y, m - 1, d);
}

export function formatDay(day: string | null | undefined): string {
  if (!day) return "inconnue";
  return parseDay(day).toLocaleDateString(LOCALE, { day: "numeric", month: "short", year: "numeric" });
}

export function formatTimestamp(at: string | null | undefined): string {
  if (!at) return "—";
  return new Date(at).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" });
}

/** Whole days from today to `day` (negative in the past). */
export function daysUntil(day: string): number {
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  return Math.round((parseDay(day).getTime() - today.getTime()) / 86_400_000);
}

export function relativeDays(days: number): string {
  if (days === 0) return "aujourd'hui";
  if (days === -1) return "hier";
  if (days === 1) return "demain";
  const abs = Math.abs(days);
  const text = abs < 60 ? `${abs} jours` : abs < 730 ? `${Math.round(abs / 30.4)} mois` : `${Math.round(abs / 365)} ans`;
  return days > 0 ? `dans ${text}` : `il y a ${text}`;
}

export const SOURCE_LABEL: Record<Source, string> = {
  rebrickable: "Rebrickable",
  brickset: "Brickset",
  bricklink: "BrickLink",
  brickowl: "Brick Owl",
  ecb: "BCE",
};

export const CONDITION_LABEL: Record<Condition, string> = {
  new: "Neuf",
  used: "Occasion",
};

export function plural(count: number, one: string, many: string): string {
  return `${count.toLocaleString(LOCALE)} ${count > 1 ? many : one}`;
}
