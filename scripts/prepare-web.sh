#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

bash scripts/fetch-models.sh
archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl --fail --location --retry 3 'https://registry.npmjs.org/onnxruntime-web/-/onnxruntime-web-1.22.0.tgz' -o "$archive"
printf '%s  %s\n' 'e293551f9d36d003e293d0f2937fee7b3dfdcef76d71d1449b55e2d4157c7aea' "$archive" | shasum -a 256 -c -
mkdir -p web/ort
# Only the CPU backend and its loader are needed by PrismRef.
tar -xzf "$archive" --strip-components=2 -C web/ort \
  package/dist/ort.wasm.min.mjs \
  package/dist/ort-wasm-simd-threaded.mjs \
  package/dist/ort-wasm-simd-threaded.wasm

license_url='https://cdn.jsdelivr.net/gh/microsoft/onnxruntime@v1.22.0'
curl --fail --location --retry 3 "$license_url/LICENSE" -o web/ort/LICENSE
curl --fail --location --retry 3 "$license_url/ThirdPartyNotices.txt" -o web/ort/ThirdPartyNotices.txt
printf '%s  %s\n'   '2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c' web/ort/LICENSE   'e9e90971a8e75a9a8ac0c6412e29c1202d079998389915aa485f46c816c3b4cc' web/ort/ThirdPartyNotices.txt   | shasum -a 256 -c -
