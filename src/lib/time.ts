const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/** Row timestamp in local time: `12:40` today, `Yesterday`, otherwise `3 Dec`. */
export function relativeTime(ms: number, now: number = Date.now()): string {
  const d = new Date(ms);
  const today = startOfDay(new Date(now));
  const day = startOfDay(d);
  if (day === today) {
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
  // Date arithmetic, not 24 h subtraction, so DST days still count as one.
  const yesterday = new Date(today);
  yesterday.setDate(yesterday.getDate() - 1);
  if (day === yesterday.getTime()) return 'Yesterday';
  return `${d.getDate()} ${MONTHS[d.getMonth()]}`;
}
