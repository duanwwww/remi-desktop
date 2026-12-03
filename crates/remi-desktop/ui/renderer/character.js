// A package supplies one portrait and any number of state-specific poses. Rust reads the
// declared files. Blob URLs let every system webview display them without filesystem access.
const images = new Map();
let portrait, element, poses;
let generation = 0;

async function decodeImage(name) {
  const bytes = await window.__TAURI__.core.invoke("character_image", { name });
  const type = "image/" + name.split(".").pop();
  const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type }));
  const probe = new Image();
  probe.src = url;
  try {
    await probe.decode();
    return url;
  } catch (error) {
    URL.revokeObjectURL(url);
    throw error;
  }
}

function load(name) {
  if (!images.has(name)) images.set(name, decodeImage(name));
  return images.get(name);
}

export async function mount(rootEl, manifest) {
  portrait = await load(manifest.default);
  poses = manifest.poses;
  element = new Image();
  element.alt = "";
  element.style.objectFit = "contain";
  element.src = portrait;
  rootEl.appendChild(element);
}

export async function setState(state) {
  const request = ++generation;
  let poseUrl;
  if (poses[state]) {
    try {
      poseUrl = await load(poses[state]);
    } catch (error) {
      console.warn(`could not load character pose "${state}":`, error);
    }
  }
  if (request !== generation || !element) return;
  const url = poseUrl ?? portrait;
  if (element.src !== url) element.src = url;
  // A declared pose supplies its own motion, even when it reuses the default image.
  element.classList.toggle("portrait", !poseUrl);
}

export async function dispose() {
  ++generation;
  const pending = Array.from(images.values());
  images.clear();
  element?.remove();
  element = null;
  for (const image of await Promise.allSettled(pending)) {
    if (image.status === "fulfilled") URL.revokeObjectURL(image.value);
  }
}
