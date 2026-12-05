# PrismRef

PrismRef is a native Rust tool for studying color, values, and line work from a reference image. It is a standalone desktop application that uses mothRef's colors and typography. Only this repository is needed to build it.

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
