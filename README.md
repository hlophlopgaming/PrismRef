# PrismRef

PrismRef is a native Rust tool for studying color, values, and line work from a reference image. It is a standalone desktop application that uses mothRef's colors and typography. Only this repository is needed to build it.

## Downloads and browser version

The **Build PrismRef** workflow produces portable archives for Windows, macOS and Linux on x64 and ARM64. Download the matching artifact from a successful Actions run, extract the archive and run `prismref` (`prismref.exe` on Windows). The archives include both Drawing models. On Linux, run the executable from a graphical session with OpenGL and either an XDG desktop portal or Zenity for file dialogs.

The **Publish PrismRef web app** workflow deploys the browser version from `main`. Enable **Settings → Pages → Source → GitHub Actions** once in the repository. The deployment run shows the published URL.

## Running

```sh
cargo run --release --locked
cargo run --release --locked -- /path/to/reference.png
```

Open a PNG, JPEG, WebP, GIF, or BMP file through the dialog, or drag it into the window. Paste an image from the clipboard with `Ctrl+V` (`⌘V` on macOS). For GIFs, the first frame is used. The window is highlighted during a drag, and dropping a new image replaces the current reference. When several files are dropped, the first supported image is used. On Linux under Wayland, drag and drop works through XWayland when it is available.

- **Original** — an eyedropper with HEX, RGB, HSL, and Lab, similar-pixel search, extraction of 3–12 main colors, paint mixing recipes, and comparison against an entered HEX value.
- **Values** — 2 to 9 tonal steps, range selection, hue preservation, and brightness adjustment.
- **Simplify** — SLIC-like clusters, edge-based segmentation, and posterization with detail adjustment.
- **Notan** and **Temperature** — a black-and-white silhouette and a map of warm and cool areas.
- **Drawing** — local Sketch and Contours styles powered by Informative Drawings.

The language, theme, custom paint palette, and grid settings are saved locally. The grid can be added to any mode and is included in exports. PNG files are written with a long edge of up to 768 px. Window zoom and pan do not affect the output file.

Dark mode is the default. Choose **Settings → Theme** to switch palettes and **Settings → Language** to switch between English and Russian. The canvas uses a neutral backdrop in both themes.

### Run the browser version locally

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --version 0.21.14 --locked
bash scripts/prepare-web.sh
trunk serve --locked --release
```

Open the URL printed by Trunk. Image processing and Drawing inference run in the browser. The browser downloads the Drawing runtime and the selected model the first time you use that style. The Paste button requires clipboard permission and a secure context such as HTTPS or `localhost`.

### Build from source on Intel macOS

PrismRef uses the ONNX Runtime 1.22 API on Intel macOS. Download the archive below and point `ORT_LIB_PATH` to its static library directory before running Cargo.

```sh
curl -fL 'https://cdn.pyke.io/0/pyke:ort-rs/ms@1.22.0/x86_64-apple-darwin.tgz' -o ort.tgz
printf '%s  %s\n' e0538783248bbb77d2e97556134b8cc47cfc35ac3d762067d51eaf8355c0f48e ort.tgz | shasum -a 256 -c -
tar -xzf ort.tgz
ORT_LIB_PATH="$PWD/onnxruntime/lib" cargo run --release --locked
```

## Checks

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked runs_both_models_on_cpu -- --ignored
```

The last test loads both local models on the CPU.

## Local Drawing models

Download `opensketch.onnx` and `contour.onnx` from [this ONNX conversion](https://huggingface.co/ipsilondev/informative-drawings-onnx/tree/main). Place the files in the project's `models/` directory or in a `models/` directory next to the binary. Release archives already include both models next to the executable. You can also choose a model for the active style through **Choose ONNX model…**. The application runs the models on the CPU without network requests.

| File | SHA-256 |
| --- | --- |
| `opensketch.onnx` | `e4abb6849fc3f3e47ab07dcdc44ee93a7b2b60cb3a841b77c95483633d812cad` |
| `contour.onnx` | `df4e518f3a958d2eba69cbc4e1fea63d3b0feb57f6aa4f8315a7575efcbc5e11` |

[Informative Drawings](https://github.com/carolineec/informative-drawings) — Caroline Chan, Frédo Durand, Phillip Isola, CVPR 2022. The generator code and the selected ONNX conversion are published under the [MIT license](assets/licenses/InformativeDrawings-MIT.txt).

PrismRef is distributed under [GPL-3.0-or-later](LICENSE). The theme colors and typefaces come from [mothRef](https://github.com/hlophlopgaming/mothRef/tree/497509bc79dfb10453ce59eeaf8a5e5ba1ce76dc/crates/moth-ui). Font licenses are located in `assets/fonts/`.
