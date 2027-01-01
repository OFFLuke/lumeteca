import { language, locale, num } from "./i18n";

export { plural } from "./i18n";

// I tempi sono "ora locale dello scatto" codificata come UTC: formattiamo sempre in UTC.
const opts = (o: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat(locale, { timeZone: "UTC", ...o });

const fDay = opts({ day: "numeric", month: "long", year: "numeric" });
const fDayShort = opts({ day: "numeric", month: "short", year: "numeric" });
const fDayLong = opts({ weekday: "long", day: "numeric", month: "long", year: "numeric" });
const fMonth = opts({ month: "long" });
const fMonthYear = opts({ month: "long", year: "numeric" });
const fTime = opts({ hour: language === "en" ? "numeric" : "2-digit", minute: "2-digit" });

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
const d = (t: number) => new Date(t * 1000);

export const dayLabel = (t: number) => fDay.format(d(t));
/** "31 dic 2026" */
export const dayShortLabel = (t: number) => fDayShort.format(d(t));
export const dayLongLabel = (t: number) => cap(fDayLong.format(d(t)));
/** "3–9 agosto 2023", "28 luglio – 4 agosto 2023" */
export const rangeLabel = (from: number, to: number) => fDay.formatRange(d(from), d(to));
export const monthLabel = (t: number) => cap(fMonth.format(d(t)));
export const monthYearLabel = (t: number) => cap(fMonthYear.format(d(t)));
export const yearOf = (t: number) => d(t).getUTCFullYear();
export const timeLabel = (t: number) => fTime.format(d(t));

export function duration(sec: number) {
  const s = Math.round(sec);
  const m = Math.floor(s / 60);
  const h = Math.floor(m / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m % 60).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

export function bytes(n: number) {
  if (n < 1024) return `${n} B`;
  const u = ["KB", "MB", "GB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${num(v, v < 10 ? 1 : 0)} ${u[i]}`;
}
