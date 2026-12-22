import { Terminal } from '@xterm/xterm';
import { SearchAddon } from '@xterm/addon-search';
import { fitFontSize } from './fit';
const FONT = 'Menlo, Consolas, monospace';
/** Padding of #terminal on each side, in px. */
const PADDING = 8;
const term = new Terminal({
  cols: 80,
  rows: 24,
  scrollback: 5000,
  fontSize: 13,
  fontFamily: FONT,
  allowProposedApi: false,
  theme: { background: '#0f131a', foreground: '#f3f6fb', cursor: '#f08a72' },
  screenReaderMode: true,
  disableStdin: true,
});
const search = new SearchAddon();
term.loadAddon(search);
term.open(document.getElementById('terminal')!);
function post(value: object): void {
  (
    window as unknown as {
      ReactNativeWebView: { postMessage(value: string): void };
    }
  ).ReactNativeWebView.postMessage(JSON.stringify(value));
}
term.onData((data) => post({ type: 'input', data }));
/** Width of one character per 1 px of font size, measured once. */
const ratio = (() => {
  const probe = document.createElement('span');
  probe.style.cssText = `position:absolute;visibility:hidden;white-space:pre;font:100px ${FONT}`;
  probe.textContent = 'W'.repeat(100);
  document.body.appendChild(probe);
  const width = probe.getBoundingClientRect().width / 100 / 100;
  probe.remove();
  return width > 0 ? width : 0.6;
})();
// Fit: the font fills the screen width. Manual: the user's size, with scroll.
let fit = true;
function refit(): void {
  const width = window.innerWidth - PADDING * 2;
  const size = fit ? fitFontSize(width, term.cols, ratio) : (term.options.fontSize ?? 13);
  // No sideways scroll when the screen fits: xterm's hidden helpers can be wider.
  document.body.classList.toggle('fits', term.cols * ratio * size <= width);
  if (!fit) return;
  if (term.options.fontSize !== size) term.options.fontSize = size;
  post({ type: 'fit', size });
}
window.addEventListener('resize', refit);
(
  window as unknown as {
    receive: (value: {
      type: string;
      data?: string;
      cols?: number;
      rows?: number;
      size?: number;
      enabled?: boolean;
      fit?: boolean;
    }) => void;
  }
).receive = (value) => {
  if (value.type === 'enabled') term.options.disableStdin = !value.enabled;
  if (value.type === 'reset') term.reset();
  if (value.type === 'write' && typeof value.data === 'string')
    term.write(value.data, () =>
      post({ type: 'written', bytes: value.data!.length }),
    );
  if (value.type === 'resize' && value.cols && value.rows) {
    if (value.cols !== term.cols || value.rows !== term.rows)
      term.resize(value.cols, value.rows);
    refit();
  }
  if (value.type === 'fit') {
    fit = value.fit === true;
    if (!fit && value.size) term.options.fontSize = value.size;
    refit();
  }
  if (value.type === 'bottom') term.scrollToBottom();
  if (value.type === 'focus') term.focus();
  if (value.type === 'selectAll') term.selectAll();
  if (value.type === 'copy') post({ type: 'copy', data: term.getSelection() });
  if (value.type === 'search' && value.data) search.findNext(value.data);
};
post({ type: 'ready' });
