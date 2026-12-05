const maxFileSize = 256 * 1024 * 1024;
const sessions = new Map();
let runtime;

async function bytes(file) {
  if (file.size > maxFileSize) throw new Error("Choose an image under 256 MiB.");
  return new Uint8Array(await file.arrayBuffer());
}

export function chooseFile(accept) {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = accept;
  input.hidden = true;
  document.body.append(input);
  return new Promise((resolve, reject) => {
    input.addEventListener("change", async () => {
      const file = input.files[0];
      input.remove();
      if (!file) return resolve(null);
      try {
        resolve([file.name, await bytes(file)]);
      } catch (error) {
        reject(error);
      }
    }, { once: true });
    input.addEventListener("cancel", () => {
      input.remove();
      resolve(null);
    }, { once: true });
    input.click();
  });
}

export async function readClipboardImage() {
  const items = await navigator.clipboard.read();
  for (const item of items) {
    const type = item.types.find(type => type.startsWith("image/"));
    if (type) return bytes(await item.getType(type));
  }
  throw new Error("The clipboard does not contain an image.");
}

export function listenForImagePaste(callback) {
  document.addEventListener("paste", async event => {
    const file = Array.from(event.clipboardData?.files ?? []).find(file => file.type.startsWith("image/"));
    if (!file) return;
    event.preventDefault();
    try {
      callback(await bytes(file));
    } catch (error) {
      console.error(error);
    }
  }, { capture: true });
}

export function afterPaint() {
  return new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
}

export function downloadPng(filename, data) {
  const href = URL.createObjectURL(new Blob([data], { type: "image/png" }));
  const link = document.createElement("a");
  link.href = href;
  link.download = filename;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(href), 1000);
}

function ort() {
  if (!runtime) {
    const url = new URL("ort/ort.wasm.min.mjs", document.baseURI);
    runtime = import(url).then(ort => {
      ort.env.wasm.numThreads = 1;
      ort.env.wasm.wasmPaths = new URL(".", url).href;
      return ort;
    }).catch(error => {
      runtime = undefined;
      throw error;
    });
  }
  return runtime;
}

async function createSession(model) {
  const { InferenceSession } = await ort();
  const session = await InferenceSession.create(model, { executionProviders: ["wasm"] });
  if (session.inputNames.length !== 1 || session.outputNames.length !== 1) {
    await session.release();
    throw new Error("Expected an Informative Drawings model with one input and one output.");
  }
  return session;
}

export async function loadDrawingModel(style, bytes) {
  const session = await createSession(bytes);
  const previous = sessions.get(style);
  sessions.set(style, session);
  if (previous) await previous.release();
}

export async function renderDrawing(style, input, width, height) {
  const { Tensor } = await ort();
  let session = sessions.get(style);
  if (!session) {
    session = await createSession(new URL(`models/${style}`, document.baseURI).href);
    sessions.set(style, session);
  }
  const output = await session.run({ [session.inputNames[0]]: new Tensor("float32", input, [1, 3, height, width]) });
  const result = output[session.outputNames[0]];
  return [result.dims, result.data];
}

export function showStartupError(error) {
  const message = document.getElementById("startup-error");
  message.hidden = false;
  console.error(error);
}
