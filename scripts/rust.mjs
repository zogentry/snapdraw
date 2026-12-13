import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, unlinkSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const cwd = fileURLToPath(new URL('../', import.meta.url));
const target = 'wasm32-unknown-unknown';

function cargo() {
  if (process.env.CARGO) return process.env.CARGO;
  if (spawnSync('cargo', ['--version']).status === 0) return 'cargo';
  const root = path.join(process.env.RUSTUP_HOME || path.join(homedir(), '.rustup'), 'toolchains');
  for (const toolchain of existsSync(root) ? readdirSync(root).sort().reverse() : []) {
    const binary = path.join(root, toolchain, 'bin', process.platform === 'win32' ? 'cargo.exe' : 'cargo');
    if (existsSync(binary)) return binary;
  }
  throw Error('Install Cargo with Rust and the wasm32-unknown-unknown target.');
}

const binary = cargo();
const env = { ...process.env };
if (path.isAbsolute(binary)) env.PATH = path.dirname(binary) + path.delimiter + env.PATH;

function runCargo(args) {
  const build = spawnSync(binary, args, { cwd, env, stdio: 'inherit' });
  if (build.error) throw build.error;
  if (build.status !== 0) throw Error('Cargo ' + args[0] + ' failed.');
}

if (process.argv.includes('--lint')) {
  runCargo(['clippy', '--locked', '--workspace', '--all-targets', '--', '-D', 'warnings']);
  runCargo(['clippy', '--locked', '--workspace', '--target', target, '--lib', '--', '-D', 'warnings']);
} else if (process.argv.includes('--test')) {
  runCargo(['test', '--locked', '--workspace']);
} else {
  runCargo(['build', '--locked', '--release', '--target', target, '-p', 'snapdraw-wasm']);
  const wsTarget = env.CARGO_TARGET_DIR || path.join(cwd, 'target');
  const webWasm = path.resolve(cwd, wsTarget, target, 'release/snapdraw_wasm.wasm');
  const webOutDir = path.join(cwd, '.engine/snapdraw-wasm');
  mkdirSync(webOutDir, { recursive: true });
  runCargo([
    'run',
    '--locked',
    '--quiet',
    '--manifest-path',
    'scripts/wasm-bindings/Cargo.toml',
    '--',
    webWasm,
    webOutDir,
    'snapdraw_wasm',
  ]);

  const bgWasm = path.join(webOutDir, 'snapdraw_wasm_bg.wasm');
  const optWasm = path.join(webOutDir, 'snapdraw_wasm_bg.opt.wasm');
  const jsGlue = path.join(webOutDir, 'snapdraw_wasm.js');
  const hasWasmOpt = spawnSync('wasm-opt', ['--version'], { stdio: 'ignore' }).status === 0;
  if (hasWasmOpt && existsSync(bgWasm)) {
    const opt = spawnSync(
      'wasm-opt',
      [
        '-Oz',
        '--enable-bulk-memory',
        '--enable-sign-ext',
        '--enable-nontrapping-float-to-int',
        '--enable-mutable-globals',
        '--enable-reference-types',
        '--enable-multivalue',
        '--strip-debug',
        '--strip-producers',
        '-o',
        optWasm,
        bgWasm,
      ],
      { cwd, env, stdio: 'inherit' },
    );
    let validOpt = false;
    if (opt.status === 0 && existsSync(optWasm) && WebAssembly.validate(readFileSync(optWasm))) {
      try {
        const mod = await import(`${pathToFileURL(jsGlue).href}?v=${Date.now()}`);
        mod.initSync({ module: readFileSync(optWasm) });
        validOpt = true;
      } catch {
        validOpt = false;
      }
    }
    if (validOpt) {
      copyFileSync(optWasm, bgWasm);
    }
    try {
      unlinkSync(optWasm);
    } catch {}
  }
}
