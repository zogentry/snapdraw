import { build as esbuild } from 'esbuild';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { gzipSync } from 'node:zlib';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const base = fileURLToPath(new URL('../', import.meta.url));
process.chdir(base);
await import('./rust.mjs');

const read = p => readFile(path.join(base, p), 'utf8');
const script = code => '<script>' + code.replace(/<\/script/gi, '<\\/script') + '</script>';
const [html, theme, extra] = await Promise.all([
  read('index.html'),
  read('styles/snapdraw.css'),
  read('styles/workspace.css'),
]);
const css = '<style>' + theme + '\n' + extra + '</style>';

const inlineWasmPlugin = {
  name: 'inline-wasm-url',
  setup(b) {
    b.onResolve({ filter: /\.wasm\?url&inline$/ }, args => ({
      path: path.resolve(args.resolveDir, args.path.replace(/\?url&inline$/, '')),
      namespace: 'inline-wasm',
    }));
    b.onLoad({ filter: /.*/, namespace: 'inline-wasm' }, async args => {
      const bytes = await readFile(args.path);
      const gz = gzipSync(bytes, { level: 9 });
      return {
        contents: `export default ${JSON.stringify('data:application/wasm+gzip;base64,' + gz.toString('base64'))};`,
        loader: 'js',
      };
    });
  },
};

const bundle = await esbuild({
  entryPoints: [path.join(base, 'src/boot.js')],
  bundle: true,
  minify: true,
  format: 'iife',
  target: ['chrome114'],
  metafile: true,
  outfile: path.join(base, '.bundle/snapdraw.js'),
  plugins: [inlineWasmPlugin],
});

const inputs = Object.keys(bundle.metafile.inputs).map(p => p.replace(/\\/g, '/'));
const forbidden = inputs.filter(
  p => /(^|\/)(konva|solid-js|@rdkit|dexie)(\/|$)/.test(p) || /\.tsx?$/.test(p),
);
if (forbidden.length > 0) {
  throw new Error(`SnapDraw bundle must remain pure Rust/WASM, found: ${forbidden.join(', ')}`);
}

const appJs = await read('.bundle/snapdraw.js');
const outHtml = html
  .replace('<!--SNAPDRAW_STYLE-->', () => css)
  .replace('<!--SNAPDRAW_APP-->', () => script(appJs));
const sizeBytes = Buffer.byteLength(outHtml, 'utf8');
if (sizeBytes >= 2_000_000) {
  throw new Error(`dist/index.html must be < 2.0 MB (2,000,000 bytes), got ${sizeBytes} bytes`);
}

await mkdir('dist', { recursive: true });
await writeFile('dist/index.html', outHtml);
console.log(`Built dist/index.html (${(sizeBytes / 1024).toFixed(1)} KB)`);
