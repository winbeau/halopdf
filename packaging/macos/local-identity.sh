#!/usr/bin/env bash
# Create a self-signed code-signing identity in the login keychain for local builds, once.
#
# Why: an ad-hoc signature ("-") is pinned to the binary's hash, so every rebuild looks like a new
# app to macOS and privacy grants (Downloads, Desktop, Documents…) are asked for again on each
# launch. A build signed with the same certificate keeps one designated requirement across
# rebuilds, so a grant given once is kept. package.sh uses this identity on its own when
# MACOS_SIGN_IDENTITY is unset and the identity exists. It is for this Mac only: Gatekeeper still
# rejects the result elsewhere, and releases are signed in CI with a real identity.
#
# Usage: packaging/macos/local-identity.sh            create it if missing, print its name
#        packaging/macos/local-identity.sh --remove   delete it from the login keychain
set -euo pipefail

NAME="PdfCraft Local Signing"
KEYCHAIN="$HOME/Library/Keychains/login.keychain-db"

has_identity() {
  security find-identity -p codesigning "$KEYCHAIN" 2>/dev/null | grep -q "\"$NAME\""
}

if [[ "${1:-}" = "--remove" ]]; then
  while security find-certificate -c "$NAME" "$KEYCHAIN" >/dev/null 2>&1; do
    security delete-identity -c "$NAME" "$KEYCHAIN" >/dev/null 2>&1 ||
      security delete-certificate -c "$NAME" "$KEYCHAIN" >/dev/null
  done
  echo "removed: $NAME"
  exit 0
fi

if has_identity; then
  echo "$NAME"
  exit 0
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
cat >"$WORK/req.cnf" <<EOF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $NAME
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
EOF
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -config "$WORK/req.cnf" \
  -keyout "$WORK/key.pem" -out "$WORK/cert.pem" 2>/dev/null
# A throwaway transport password: the p12 only carries the key into the keychain.
PASS="$(openssl rand -hex 16)"
openssl pkcs12 -export -legacy -inkey "$WORK/key.pem" -in "$WORK/cert.pem" -name "$NAME" \
  -out "$WORK/id.p12" -passout "pass:$PASS" 2>/dev/null ||
  openssl pkcs12 -export -inkey "$WORK/key.pem" -in "$WORK/cert.pem" -name "$NAME" \
    -out "$WORK/id.p12" -passout "pass:$PASS"
# -T lets codesign use the key without a keychain prompt on every signature.
security import "$WORK/id.p12" -k "$KEYCHAIN" -P "$PASS" -T /usr/bin/codesign >/dev/null

if ! has_identity; then
  echo "error: $NAME was imported but codesign can't find it" >&2
  exit 1
fi
echo "$NAME"
