'use strict';
// cargo-dist (still in 0.34) permits skipped custom jobs to reach hosting. Keep
// its full generated workflow, then require qualification, guard the producer
// lock, sign and notarise on macOS alone, make hosting attach and verify the
// release manifest, and tell Homebrew's Intel Mac users which version to use.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const workflow = '.github/workflows/asm198x-release.yml';
const permissive = "(needs.custom-test-linux-packages.result == 'skipped' || needs.custom-test-linux-packages.result == 'success')";
const required = "(needs.custom-test-linux-packages.result == 'success')";
function tighten(text) {
  assert.equal(text.split(permissive).length, 2, 'cargo-dist qualification guard changed; review generation');
  const dependency = '  custom-test-linux-packages:\n    needs:\n      - plan\n      - build-local-artifacts\n';
  assert.equal(text.split(dependency).length, 2, 'cargo-dist qualification dependencies changed');
  return text.replace(permissive, required).replace(dependency, dependency + '      - build-global-artifacts\n');
}
const buildCommand = '          dist build ${{ needs.plan.outputs.tag-flag }} --print=linkage --output-format=json ${{ matrix.dist_args }} > dist-manifest.json';
const guardedBuild = '          node scripts/build-locked-package.cjs "${{ join(matrix.targets, \',\') }}" dist-manifest.json target/distrib -- dist build ${{ needs.plan.outputs.tag-flag }} --print=linkage --output-format=json ${{ matrix.dist_args }}';
function lockBuild(text) {
  const rustStep = '      - name: Install Rust non-interactively if not already installed';
  const upload = "          name: artifacts-build-local-${{ join(matrix.targets, '_') }}\n          path: |\n            ${{ steps.cargo-dist.outputs.paths }}\n            ${{ env.BUILD_MANIFEST_NAME }}";
  for (const anchor of [buildCommand, rustStep, upload]) assert.equal(text.split(anchor).length, 2, 'cargo-dist local build template changed; review lock guard');
  return text.replace(buildCommand, guardedBuild)
    .replace(rustStep, "      - uses: actions/setup-node@v7\n        with:\n          node-version: '24'\n" + rustStep)
    .replace(upload, upload + '\n            target/distrib/asm198x-${{ join(matrix.targets, \',\') }}-source-lock.json');
}
// cargo-dist's host job uploads its manifest as a workflow artifact, then
// downloads every artifact again to build the release. The second download
// lists artifacts, and that listing can miss one uploaded seconds before: it
// found 13 of 14 in the v0.0.79 run, and the release shipped without
// dist-manifest.json while every job passed. Copy the manifest in directly,
// then refuse to finish while the release lacks any file the manifest names.
const cleanup = '          # Remove the granular manifests\n          rm -f artifacts/*-dist-manifest.json\n';
const copyManifest = '          # The host step wrote this manifest; do not rely on listing the artifact\n          # it was uploaded as moments ago, which can miss it.\n          cp dist-manifest.json artifacts/dist-manifest.json\n';
const releaseCreate = '          gh release create "${{ needs.plan.outputs.tag }}" --target "$RELEASE_COMMIT" $PRERELEASE_FLAG --title "$ANNOUNCEMENT_TITLE" --notes-file "$RUNNER_TEMP/notes.txt" artifacts/*\n';
const checkHosted = [
  '      - name: Check the release holds every hosted file',
  '        env:',
  '          TAG: ${{ needs.plan.outputs.tag }}',
  '        run: |',
  "          expected=$( (jq -r '.artifacts | keys[]' dist-manifest.json; echo dist-manifest.json) | sort -u)",
  "          test \"$(jq '.artifacts | length' dist-manifest.json)\" -gt 0",
  "          actual=$(gh release view \"$TAG\" --json assets --jq '.assets[].name' | sort -u)",
  '          missing=$(comm -23 <(printf \'%s\\n\' "$expected") <(printf \'%s\\n\' "$actual"))',
  '          if [ -n "$missing" ]; then',
  '            echo "::error::$TAG is missing hosted files: $(printf \'%s\' "$missing" | tr \'\\n\' \' \')"',
  '            exit 1',
  '          fi',
  '          echo "$TAG holds all $(printf \'%s\\n\' "$expected" | wc -l) hosted files"',
  '',
].join('\n');
function hostManifest(text) {
  for (const anchor of [cleanup, releaseCreate]) assert.equal(text.split(anchor).length, 2, 'cargo-dist host template changed; review the manifest guard');
  return text.replace(cleanup, cleanup + copyManifest).replace(releaseCreate, releaseCreate + checkHosted);
}
// With macos-sign on, cargo-dist gives the signing secrets to every build job on
// every system, and does not notarise. Pass them to the macOS steps alone, and
// have scripts/macos-signing.sh do the rest.
const signingSecrets = ['CODESIGN_CERTIFICATE', 'CODESIGN_CERTIFICATE_PASSWORD', 'CODESIGN_IDENTITY'];
const notarySecrets = ['NOTARYTOOL_KEY', 'NOTARYTOOL_KEY_ID', 'NOTARYTOOL_ISSUER'];
const secretLines = (names, indent) => names.map(name => `${indent}${name}: \${{ secrets.${name} }}\n`).join('');
const jobSecrets = secretLines(signingSecrets, '      ');
const buildStep = '      - name: Build artifacts\n';
const localUpload = '      - name: "Upload artifacts"\n        uses: actions/upload-artifact@v7\n        with:\n          name: artifacts-build-local-';
const configureSigning = "      - name: Configure macOS signing\n        if: runner.os == 'macOS'\n        env:\n"
  + secretLines([...signingSecrets, ...notarySecrets], '          ') + '        run: scripts/macos-signing.sh configure\n';
const notarise = "      - name: Notarise the macOS binary\n        if: runner.os == 'macOS'\n        env:\n"
  + secretLines(notarySecrets, '          ') + '        run: scripts/macos-signing.sh notarise\n'
  + "      - name: Remove signing keychains\n        if: always() && runner.os == 'macOS'\n        run: scripts/macos-signing.sh cleanup\n";
function signMacos(text) {
  for (const anchor of [jobSecrets, buildStep, localUpload]) assert.equal(text.split(anchor).length, 2, 'cargo-dist signing template changed; review macOS signing');
  return text.replace(jobSecrets, '').replace(buildStep, () => configureSigning + buildStep)
    .replace(localUpload, () => notarise + localUpload);
}
// The formula cargo-dist writes has no download for an Intel Mac, and Homebrew
// then stops with "formula requires at least a URL" and a stack trace. Add a
// notice naming the last version that has one.
const lastIntelMac = '0.0.106';
const brewUpdate = '            export PATH="/home/linuxbrew/.linuxbrew/bin:$PATH"\n            brew update\n';
const intelNotice = [
  '            # Name the last version with an Intel Mac package; without this,',
  '            # Homebrew stops there with a stack trace.',
  `            tag="\${name}-v${lastIntelMac}"`,
  '            releases="https://github.com/${GITHUB_REPOSITORY}/releases"',
  '            {',
  "              echo '  if OS.mac? && Hardware::CPU.intel?'",
  '              echo "    url \\"${releases}/download/${tag}/${name}-x86_64-apple-darwin.tar.xz\\""',
  `              echo "    disable! date: \\"2026-12-24\\", because: \\"no longer supports Intel Macs. The last version that does is ${lastIntelMac}: \${releases}/tag/\${tag}\\""`,
  "              echo '  end'",
  '            } > "$RUNNER_TEMP/intel-mac.rb"',
  '            sed -i "/^  license \\"/r $RUNNER_TEMP/intel-mac.rb" "Formula/${filename}"',
  '            [ "$(grep -c \'no longer supports Intel Macs\' "Formula/${filename}")" = 1 ]',
  '',
  '',
].join('\n');
function noticeIntelMacs(text) {
  assert.equal(text.split(brewUpdate).length, 2, 'cargo-dist Homebrew template changed; review the Intel Mac notice');
  return text.replace(brewUpdate, () => intelNotice + brewUpdate);
}
function run(command, args, cwd) {
  const p = spawnSync(command, args, { cwd, encoding: 'utf8', timeout: 120000, maxBuffer: 4 * 1024 * 1024 });
  if (p.error) throw p.error;
  assert.equal(p.status, 0, `${command}: ${p.stderr}`);
  return p.stdout;
}
function generate(root, check) {
  // Generate in a disposable copy so --check never changes the user's checkout.
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'asm198x-release-generation-'));
  try {
    const files = run('git', ['-c', 'core.fsmonitor=false', 'ls-files', '--cached', '--others', '--exclude-standard', '-z'], root).split('\0').filter(Boolean);
    for (const file of new Set(files)) {
      if (!fs.lstatSync(path.join(root, file)).isFile()) continue;
      const destination = path.join(temporary, file);
      fs.mkdirSync(path.dirname(destination), { recursive: true });
      fs.copyFileSync(path.join(root, file), destination);
    }
    // dist refuses generation while allow-dirty=ci is enabled. Remove that
    // exception only in the disposable copy; the full output is still checked.
    const cargo = path.join(temporary, 'Cargo.toml');
    const config = fs.readFileSync(cargo, 'utf8');
    assert.equal(config.split('allow-dirty = ["ci"]').length, 2);
    fs.writeFileSync(cargo, config.replace('allow-dirty = ["ci"]', 'allow-dirty = []'));
    run('dist', ['generate', '--mode', 'ci'], temporary);
    const result = noticeIntelMacs(signMacos(hostManifest(lockBuild(tighten(fs.readFileSync(path.join(temporary, workflow), 'utf8').replaceAll('\r\n', '\n'))))));
    if (check) assert.equal(fs.readFileSync(path.join(root, workflow), 'utf8').replaceAll('\r\n', '\n'), result, 'Release workflow is stale; run node scripts/generate-release-workflow.cjs');
    else fs.writeFileSync(path.join(root, workflow), result);
  } finally { fs.rmSync(temporary, { recursive: true, force: true }); }
}
module.exports = { tighten, generate, permissive, required, lockBuild, buildCommand, guardedBuild, hostManifest, cleanup, releaseCreate, signMacos, jobSecrets, configureSigning, notarise, noticeIntelMacs, intelNotice };
if (require.main === module) generate(path.resolve(__dirname, '..'), process.argv.includes('--check'));
