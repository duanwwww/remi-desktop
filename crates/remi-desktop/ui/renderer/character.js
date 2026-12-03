// A package supplies one portrait and any number of state-specific poses. Rust reads the
// declared files. Blob URLs let every system webview display them without filesystem access.
const images = new Map();
let portrait, element, poses, movePortrait;
let generation = 0;

function load(name) {
  if (!images.has(name)) {
    images.set(name, (async () => {
      const bytes = await window.__TAURI__.core.invoke("character_image", { name });
      const type = "image/" + name.split(".").pop();
      const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type }));
      const probe = new Image();
      try {
        await new Promise((resolve, reject) => {
          probe.onload = resolve;
          probe.onerror = () => reject(new Error(`could not decode ${name}`));
          probe.src = url;
        });
        return url;
      } catch (error) {
        URL.revokeObjectURL(url);
        throw error;
      }
    })());
  }
  return images.get(name);
}

export async function mount(rootEl, manifest) {
  portrait = await load(manifest.default);
  // GIF and WebP defaults can carry their own motion, just like state-specific animations.
  movePortrait = manifest.default.endsWith(".png");
  poses = manifest.poses;
  element = new Image();
  element.alt = "";
  element.style.objectFit = "contain";
  element.src = portrait;
  rootEl.appendChild(element);
}

export async function setState(state) {
  const request = ++generation;
  let url = portrait;
  if (poses[state]) {
    try {
      url = await load(poses[state]);
    } catch (error) {
      console.warn(`could not load character pose "${state}":`, error);
    }
  }
  if (request !== generation || !element) return;
  if (element.src !== url) element.src = url;
  element.classList.toggle("portrait", movePortrait && url === portrait);
}

export function dispose() {
  ++generation;
  for (const image of images.values()) image.then(URL.revokeObjectURL.bind(URL), () => {});
  images.clear();
  element?.remove();
  element = null;
}
