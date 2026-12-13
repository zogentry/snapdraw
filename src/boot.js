import { boot_snapdraw, initSync } from '../.engine/snapdraw-wasm/snapdraw_wasm.js';
import wasmUrl from '../.engine/snapdraw-wasm/snapdraw_wasm_bg.wasm?url&inline';

(async () => {
  const raw = atob(wasmUrl.slice(wasmUrl.indexOf(',') + 1));
  const buf = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) buf[i] = raw.charCodeAt(i);
  const bytes = wasmUrl.startsWith('data:application/wasm+gzip;')
    ? new Uint8Array(await new Response(new Blob([buf]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer())
    : buf;
  initSync({ module: bytes });
  if (document.readyState === 'loading') {
    window.addEventListener('DOMContentLoaded', () => boot_snapdraw(), { once: true });
  } else {
    boot_snapdraw();
  }
})();
