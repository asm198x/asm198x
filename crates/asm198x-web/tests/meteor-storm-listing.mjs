// Verify the released browser package against the matching native CLI.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, readFileSync, realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative, resolve } from 'node:path';
import init, { assemble_project } from '@asm198x/z80';

const [sourceDirectory, asm198x = 'asm198x'] = process.argv.slice(2);
assert(sourceDirectory, 'Usage: node meteor-storm-listing.mjs SOURCE_DIRECTORY [ASM198X]');
const native = asm198x.includes('/') ? resolve(asm198x) : asm198x;
const version = spawnSync(native, ['--version'], { encoding: 'utf8' });
if (version.error) throw version.error;
assert.equal(version.status, 0, version.stderr);
assert.match(version.stdout + version.stderr, /^asm198x v0\.0\.126\s*$/);
const packageEntry = import.meta.resolve('@asm198x/z80');
const packageJson = JSON.parse(readFileSync(new URL('./package.json', packageEntry), 'utf8'));
assert.equal(packageJson.version, '0.4.126');
await init({ module_or_path: readFileSync(new URL('./asm198x_web_bg.wasm', packageEntry)) });

function assembleProject(dialect, root, files) {
  const payload = assemble_project(JSON.stringify({ dialect, target: 'z80', root, files }));
  assert.notEqual(payload, undefined, 'Expected an assembly result or diagnostics');
  return JSON.parse(payload);
}

function listingRows(result) {
  assert.equal(result.version, 1);
  const prefix = result.reserved_prefix ?? 0;
  const spanKey = ({ file = 0, line, offset }) => `${file}:${line}:${offset}`;
  const timings = new Map((result.debug.cycles ?? []).map(record => [spanKey(record), record]));

  return result.debug.lines.map(span => {
    const byteOffset = span.offset - prefix;
    const timing = timings.get(spanKey(span));
    assert(byteOffset >= 0 && byteOffset + span.length <= result.bytes.length);
    return {
      file: result.files[span.file ?? 0],
      line: span.line,
      address: result.origin + byteOffset,
      bytes: result.bytes.slice(byteOffset, byteOffset + span.length),
      cycles: timing && (timing.bounds ?? {
        min: timing.base,
        max: timing.base + timing.page_cross + timing.branch_taken,
      }),
    };
  });
}

const root = 'meteor-storm.asm';
const assets = 'assets.inc';
const files = Object.fromEntries([root, assets].map(file => [
  file, readFileSync(join(sourceDirectory, file), 'utf8'),
]));
const browser = assembleProject('pasmonext', root, files);
const rows = listingRows(browser);
assert.deepEqual(browser.files, [root, assets]);
assert.equal(browser.bytes.length, 11757);
assert.equal(browser.debug.cycle_coverage, 'full');
assert(rows.some(row => row.file === assets && row.bytes.length > 0 && row.cycles === undefined));
assert(rows.some(row => row.file === root && row.cycles?.max > row.cycles?.min));
assert.equal(
  browser.origin + browser.debug.symbols.find(symbol => symbol.name === 'ship_sprites').offset,
  browser.symbols.ship_sprites,
);

const workdir = mkdtempSync(join(realpathSync(tmpdir()), 'meteor-storm-listing-'));
try {
  for (const file of [root, assets]) {
    copyFileSync(join(sourceDirectory, file), join(workdir, file));
  }
  const nativeResult = JSON.parse(execFileSync(native, [
    '--dialect', 'pasmonext', '--cpu', 'z80', '--listing-json=program.lst.json',
    '--message-format=json',
    root, '-o', 'program.bin',
  ], { cwd: workdir, encoding: 'utf8' }));
  const bytes = readFileSync(join(workdir, 'program.bin'));
  const listing = JSON.parse(readFileSync(join(workdir, 'program.lst.json'), 'utf8'));
  assert.deepEqual(bytes, Buffer.from(browser.bytes));
  assert.equal(listing.coverage, browser.debug.cycle_coverage);
  // Native JSON repeats the source-line total on each emitted span for that line.
  const lineTotals = new Map();
  const lineKey = ({ file, line }) => `${file}:${line}`;
  for (const row of rows) {
    if (!row.cycles) continue;
    const key = lineKey(row);
    const previous = lineTotals.get(key) ?? { min: 0, max: 0 };
    const { min, max } = row.cycles;
    lineTotals.set(key, {
      min: previous.min + min,
      max: previous.max === null || max === null ? null : previous.max + max,
    });
  }
  assert.equal(rows.length, listing.lines.length);
  for (const [index, row] of rows.entries()) {
    const listed = listing.lines[index];
    const offset = listed.address - browser.origin;
    assert.deepEqual({
      file: relative(workdir, resolve(workdir, listed.file)),
      line: listed.line,
      address: listed.address,
      bytes: Array.from(bytes.subarray(offset, offset + listed.bytes)),
      cycles: listed.cycles,
    }, { ...row, cycles: lineTotals.get(lineKey(row)) }, `Listing span ${index}`);
  }
  assert.deepEqual(browser.symbols, nativeResult.symbols);
} finally {
  rmSync(workdir, { recursive: true, force: true });
}

const example = {
  'main.asm': ' org $8000\nentry:\n jr nz,entry : nop\n include "assets.inc"\n ret\n',
  'assets.inc': 'asset: db $a5,$f0\n',
};
const project = assembleProject('sjasmplus', 'main.asm', example);
assert.deepEqual(listingRows(project), [
  { file: 'main.asm', line: 3, address: 0x8000, bytes: [0x20, 0xfe], cycles: { min: 7, max: 12 } },
  { file: 'main.asm', line: 3, address: 0x8002, bytes: [0x00], cycles: { min: 4, max: 4 } },
  { file: 'assets.inc', line: 1, address: 0x8003, bytes: [0xa5, 0xf0], cycles: undefined },
  { file: 'main.asm', line: 5, address: 0x8005, bytes: [0xc9], cycles: { min: 10, max: 10 } },
]);
assert.equal(project.symbols.entry, 0x8000);
assert.equal(project.symbols.asset, 0x8003);

const diagnostics = assembleProject('sjasmplus', 'main.asm', {
  ...example,
  'assets.inc': 'asset: db missing_symbol\n',
});
assert(Array.isArray(diagnostics));
assert(diagnostics.some(error =>
  error.severity === 'Error' && error.span.path === 'assets.inc' &&
  error.span.line === 1 && error.message.includes('missing_symbol')
));

console.log(`Verified ${browser.bytes.length} bytes and ${rows.length} listing spans, plus branch and diagnostic examples`);
