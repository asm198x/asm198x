#!/usr/bin/env bash
# Build an npm package for the assembler.
#
#   scripts/build-npm.sh            -> @asm198x/web,     every architecture
#   scripts/build-npm.sh z80        -> @asm198x/z80,     Z80 only
#   scripts/build-npm.sh mos6502    -> @asm198x/mos6502, 6502 family only
#
# Architecture features let lesson pages download only the assembler they use.
# The linker drops unreferenced entry points; README.md records the measured
# saving and links the browser packaging decision.
#
# wasm-pack derives the package name from the crate, so `--scope asm198x`
# emits `@asm198x/asm198x-web` — the stutter the 198x family's decision
# "Published crates carry their org as a prefix" (private), § "Scoped registries",
# calls the tool's default rather than a decision.
set -euo pipefail

crate_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Flag first, then the positional: `--publish z80` must reach the arch check
# as "z80", not as "--publish".
publish=0
if [ "${1:-}" = "--publish" ]; then
  publish=1
  shift
fi
arch="${1:-}"

# The version follows the release, so every release republishes the assembler
# it ships and the browser can't fall behind the CLI. A hand-bumped version did
# exactly that: 0.4.0 stayed on npm from October while twelve releases went by.
# npm's line was already at 0.4.0 when this started, and 0.0.x sorts below it,
# so 0.M.P publishes as 0.(M+4).P (0.0.84 -> 0.4.84, 0.1.0 -> 0.5.0); from
# 1.0.0 the numbers match. Every architecture build shares the version, so
# @asm198x/z80 0.4.84 and @asm198x/web 0.4.84 are the same release. The release
# version is [workspace.package] version in the root Cargo.toml (this crate is
# outside the workspace), and a prerelease suffix fails here rather than
# publishing a number nobody chose.
package_version="$(python3 - "$crate_dir/../../Cargo.toml" <<'VERSION'
import sys, tomllib
release = tomllib.load(open(sys.argv[1], "rb"))["workspace"]["package"]["version"]
major, minor, patch = (int(part) for part in release.split("."))
print(f"0.{minor + 4}.{patch}" if major == 0 else release)
VERSION
)"

if [ -z "$arch" ]; then
  package_name="@asm198x/web"
  features=()
else
  # Fails here rather than emitting a package that assembles nothing.
  if ! grep -qE "^${arch} = \[\]" "$crate_dir/Cargo.toml"; then
    echo "error: no such architecture feature: ${arch}" >&2
    echo "available:" >&2
    grep -oE "^[a-z0-9]+ = \[\]" "$crate_dir/Cargo.toml" | cut -d' ' -f1 | sed 's/^/  /' >&2
    exit 1
  fi
  package_name="@asm198x/${arch}"
  features=(-- --no-default-features --features "$arch")
fi

cd "$crate_dir"
wasm-pack build --target web --release --out-dir pkg --scope asm198x ${features[@]+"${features[@]}"}

python3 - "$package_name" "$package_version" "${arch:-all}" <<'PY'
import json, shutil, sys
name, version, arch = sys.argv[1], sys.argv[2], sys.argv[3]
path = "pkg/package.json"
with open(path) as f:
    pkg = json.load(f)
pkg["name"] = name
pkg["version"] = version
if arch != "all":
    pkg["description"] = f"asm198x assembler for {arch}, compiled to WebAssembly."
files = pkg.get("files", [])
if "README.md" not in files:
    files.append("README.md")
# The CPC tape loaders `SAVECDT FULL` writes are SjASMPlus's, under its notice.
if arch in ("all", "z80"):
    notice = "LICENSE-SJASMPLUS"
    shutil.copy(f"../../{notice}", f"pkg/{notice}")
    if notice not in files:
        files.append(notice)
pkg["files"] = files
with open(path, "w") as f:
    json.dump(pkg, f, indent=2)
    f.write("\n")
print(f"{name}@{version}")
PY

wasm="$(ls pkg/*_bg.wasm)"
echo "built $(du -h "$wasm" | cut -f1) raw / $(gzip -9 -c "$wasm" | wc -c | tr -d ' ') bytes gzipped"

# Publishing from here rather than leaving a `cd pkg && npm publish` for a
# person to get right. The crate directory has no package.json, so running npm
# in the obvious place does nothing useful and explains little about why.
if [ "$publish" -eq 1 ]; then
  if [ ! -f pkg/package.json ] || [ ! -f pkg/README.md ]; then
    echo "error: pkg/ is missing package.json or README.md; not publishing" >&2
    exit 1
  fi

  cd pkg
  # Already there? Say so and stop. npm would refuse anyway, but with an error
  # that fails a workflow running on every push — and "this version is already
  # published" is a normal outcome for a reconciling job, not a fault.
  if npm view "$package_name@$package_version" version >/dev/null 2>&1; then
    echo "already published: $package_name@$package_version"
    exit 0
  fi

  # --access public because a scoped package defaults to restricted, and a
  # restricted publish looks identical in the output until an install fails.
  npm publish --access public

  # Then wait for the registry to serve it. A new package's first version can
  # take minutes to appear, and "is it there yet" is a question this should
  # answer rather than a person refreshing a page.
  echo "waiting for $package_name@$package_version to be served..."
  for _ in $(seq 1 60); do
    if npm view "$package_name@$package_version" version >/dev/null 2>&1; then
      echo "live: $package_name@$package_version"
      exit 0
    fi
    sleep 10
  done
  echo "warning: publish reported success but the registry is not serving it yet." >&2
  echo "Usually propagation. Confirm with: npm view $package_name versions" >&2
fi
