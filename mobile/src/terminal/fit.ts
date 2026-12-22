/** Font sizes the terminal can use. */
export const MIN_FONT = 4;
export const MAX_FONT = 24;
/** The smallest font the user can pick by hand. */
export const MIN_MANUAL_FONT = 6;
/** Below this size the text is hard to read: the phone shows a hint. */
export const SMALL_FONT = 8;

/**
 * The largest font size, in steps of 0.5 px, at which `cols` columns fit in
 * `width` px. `ratio` is the width of one character per 1 px of font size.
 */
export function fitFontSize(width: number, cols: number, ratio: number): number {
  if (!(width > 0) || !(cols > 0) || !(ratio > 0)) return 13;
  const size = Math.floor((width / (cols * ratio)) * 2) / 2;
  return Math.min(MAX_FONT, Math.max(MIN_FONT, size));
}

/** Terminal size sent with a screen, when it is valid. */
export function packetSize(packet: { cols?: unknown; rows?: unknown }): { cols: number; rows: number } | null {
  const { cols, rows } = packet;
  const ok = (n: unknown): n is number => Number.isSafeInteger(n) && (n as number) > 0 && (n as number) <= 1000;
  return ok(cols) && ok(rows) ? { cols, rows } : null;
}
