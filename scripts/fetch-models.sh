#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

model_url='https://huggingface.co/ipsilondev/informative-drawings-onnx/resolve/8b82fc0163faed5e4e2c002c51cfa9cdaddee1cc'
mkdir -p models

download_model() {
  local name=$1 expected=$2 path="models/$1"
  if [[ -f "$path" && "$(openssl dgst -sha256 -r "$path" | awk '{print $1}')" == "$expected" ]]; then
    return
  fi
  local temp
  temp=$(mktemp "models/$name.XXXXXX")
  if ! curl --fail --location --retry 3 "$model_url/$name" -o "$temp" ||
    [[ "$(openssl dgst -sha256 -r "$temp" | awk '{print $1}')" != "$expected" ]]; then
    rm -f "$temp"
    printf 'Failed to verify %s\n' "$name" >&2
    return 1
  fi
  mv -f "$temp" "$path"
}

download_model opensketch.onnx e4abb6849fc3f3e47ab07dcdc44ee93a7b2b60cb3a841b77c95483633d812cad
download_model contour.onnx df4e518f3a958d2eba69cbc4e1fea63d3b0feb57f6aa4f8315a7575efcbc5e11
