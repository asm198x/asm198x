#!/usr/bin/env bash
# Signs and notarises the macOS release binary, around `dist build`.
#
#   macos-signing.sh configure   before the build: give dist the certificate
#   macos-signing.sh notarise    after it: check the signature, ask Apple
#   macos-signing.sh cleanup     always: remove dist's temporary keychains
#
# dist 0.34 signs a binary before archiving it when the CODESIGN_* variables
# are set, and does not notarise. The archive never changes after the build,
# because a bare executable cannot carry a stapled ticket: Gatekeeper looks
# the ticket up online. The same steps run in the 198x family's shared
# release workflow (stevehill1981/198x-workflows, binary-release.yml).
set -euo pipefail

fail() {
  echo "::error::$*"
  exit 1
}

configure() {
  local name missing=()
  for name in CODESIGN_CERTIFICATE CODESIGN_CERTIFICATE_PASSWORD CODESIGN_IDENTITY \
    NOTARYTOOL_KEY NOTARYTOOL_KEY_ID NOTARYTOOL_ISSUER; do
    [ -n "${!name:-}" ] || missing+=("$name")
  done
  # A release that quietly went out unsigned would be worse than none.
  [ ${#missing[@]} -eq 0 ] || fail "macOS signing secrets are missing: ${missing[*]}"

  # dist wants the certificate as unwrapped base64.
  local certificate delimiter
  certificate=$(printf '%s' "$CODESIGN_CERTIFICATE" | tr -d '[:space:]')
  delimiter="EOF_$(uuidgen)"
  {
    echo "CODESIGN_IDENTITY<<$delimiter"
    printf '%s\n' "$CODESIGN_IDENTITY"
    echo "$delimiter"
    echo "CODESIGN_CERTIFICATE_PASSWORD<<$delimiter"
    printf '%s\n' "$CODESIGN_CERTIFICATE_PASSWORD"
    echo "$delimiter"
    echo "CODESIGN_CERTIFICATE=$certificate"
    # The hardened runtime, which notarisation requires.
    echo "CODESIGN_OPTIONS=runtime"
  } >> "$GITHUB_ENV"
}

# Developer ID, hardened runtime and secure timestamp: what Apple asks for.
check_signature() {
  local binary=$1 details
  codesign --verify --strict --verbose=2 "$binary" || fail "the signature does not verify"
  details=$(codesign -dvv "$binary" 2>&1)
  grep -q '^Authority=Developer ID Application:' <<< "$details" \
    || fail "not signed with a Developer ID Application certificate"
  grep -Eq 'flags=0x[0-9a-f]+\([^)]*runtime' <<< "$details" || fail "the hardened runtime is off"
  grep -q '^Timestamp=' <<< "$details" || fail "the signature has no secure timestamp"
}

notarise() {
  local archive=target/distrib/asm198x-aarch64-apple-darwin.tar.xz
  local work key binary result status id
  work=$(mktemp -d "$RUNNER_TEMP/notarise.XXXXXX")
  key="$work/AuthKey.p8"
  # shellcheck disable=SC2064 # The path is fixed now; $key is local.
  trap "rm -f '$key'" EXIT
  tar -xf "$archive" -C "$work"
  binary="$work/asm198x-aarch64-apple-darwin/asm198x"
  check_signature "$binary"

  (umask 077 && printf '%s\n' "$NOTARYTOOL_KEY" > "$key")
  ditto -c -k "$binary" "$work/asm198x.zip"
  result=$(xcrun notarytool submit "$work/asm198x.zip" \
    --key "$key" --key-id "$NOTARYTOOL_KEY_ID" --issuer "$NOTARYTOOL_ISSUER" \
    --wait --timeout 1h --output-format json) || true
  echo "$result"
  status=$(jq -r '.status // empty' <<< "$result" 2> /dev/null || true)
  if [ "$status" != Accepted ]; then
    id=$(jq -r '.id // empty' <<< "$result" 2> /dev/null || true)
    [ -z "$id" ] || xcrun notarytool log "$id" \
      --key "$key" --key-id "$NOTARYTOOL_KEY_ID" --issuer "$NOTARYTOOL_ISSUER" || true
    fail "Apple did not notarise the binary: ${status:-no answer}"
  fi
}

# dist deletes its temporary keychain's file but leaves it on the search list
# and as the default. Housekeeping: nothing here fails a release.
cleanup() {
  local keychain remaining=()
  while read -r keychain; do
    case "$keychain" in
      */signing.keychain-db) security delete-keychain "$keychain" 2> /dev/null || true ;;
      *) remaining+=("$keychain") ;;
    esac
  done < <(security list-keychains -d user | tr -d '"' | sed 's/^ *//')
  [ ${#remaining[@]} -eq 0 ] || security list-keychains -d user -s "${remaining[@]}" || true
  security default-keychain -d user -s "$HOME/Library/Keychains/login.keychain-db" || true
}

case "${1:-}" in
  configure | notarise | cleanup) "$1" ;;
  *) fail "usage: macos-signing.sh configure|notarise|cleanup" ;;
esac
