// Counting with days. They are texts such as “2026-12-18”, and become dates only to be
// written or counted, always in UTC, so the browser's own time zone can't move one.

export const date = (day) => new Date(`${day}T12:00:00Z`);
export const addDays = (day, n) => new Date(date(day).getTime() + n * 86400000).toISOString().slice(0, 10);
export const daysBetween = (from, to) => Math.round((date(to) - date(from)) / 86400000);
export const monday = (day) => addDays(day, -((date(day).getUTCDay() + 6) % 7));
export const monthStart = (day) => `${day.slice(0, 7)}-01`;
export const addMonths = (day, n) => {
  const start = date(monthStart(day));
  start.setUTCMonth(start.getUTCMonth() + n);
  return start.toISOString().slice(0, 10);
};
export const monthEnd = (day) => addDays(addMonths(day, 1), -1);
