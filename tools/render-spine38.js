// Loaded only by the offline exporter, with the user's Spine 3.8 runtime.
async function prepare({ skeleton, atlas, texture, names, fps, size }) {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = new spine.webgl.ManagedWebGLRenderingContext(canvas, {
    alpha: true, premultipliedAlpha: true, preserveDrawingBuffer: true, antialias: true,
  });
  const gl = context.gl;
  if (!gl) throw new Error("Chromium could not initialize WebGL");
  const renderer = new spine.webgl.SceneRenderer(canvas, context);

  const textureAtlas = await loadTextureAtlas(context, atlas, texture);
  const loader = new spine.SkeletonJson(new spine.AtlasAttachmentLoader(textureAtlas));
  const data = loader.readSkeletonData(skeleton);
  const actor = new spine.Skeleton(data);
  const clips = names.map(name => {
    const animation = data.findAnimation(name);
    if (!animation) throw new Error("Unknown animation: " + name);
    const frames = Math.max(1, Math.round(animation.duration * fps));
    return { animation, frames };
  });

  fitCamera(renderer.camera, actor, clips);
  gl.viewport(0, 0, size, size);
  gl.clearColor(0, 0, 0, 0);
  window.renderFrame = ([clipIndex, frameIndex]) => {
    applyFrame(actor, clips[clipIndex], frameIndex);
    gl.clear(gl.COLOR_BUFFER_BIT);
    renderer.begin();
    renderer.drawSkeleton(actor, true);
    renderer.end();
    return canvas.toDataURL("image/png").split(",")[1];
  };
  return clips.map(({ animation, frames }) => ({
    name: animation.name, duration: animation.duration, frames,
  }));
}

async function loadTextureAtlas(context, atlas, png) {
  const image = new Image();
  image.src = "data:image/png;base64," + png;
  await image.decode();
  const texture = new spine.webgl.GLTexture(context, image);
  // Spine 3.8 blends the color and alpha channels with the same factors. Upload
  // the transparent PNG as premultiplied so the frame retains its edge alpha.
  const gl = context.gl;
  texture.bind();
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
  return new spine.TextureAtlas(atlas, () => texture);
}

function applyFrame(actor, { animation, frames }, frameIndex) {
  const time = frameIndex * animation.duration / frames;
  actor.setToSetupPose();
  animation.apply(actor, -1, time, false, null, 1, spine.MixBlend.setup, spine.MixDirection.mixIn);
  actor.updateWorldTransform();
}

// Fit the union of the sampled poses so the feet stay anchored across state changes.
function fitCamera(camera, actor, clips) {
  let left = Infinity, bottom = Infinity, right = -Infinity, top = -Infinity;
  const offset = new spine.Vector2(), extent = new spine.Vector2();
  for (const clip of clips) {
    for (let frame = 0; frame < clip.frames; frame++) {
      applyFrame(actor, clip, frame);
      actor.getBounds(offset, extent);
      if (!(extent.x > 0 && extent.y > 0)) continue;
      left = Math.min(left, offset.x);
      right = Math.max(right, offset.x + extent.x);
      bottom = Math.min(bottom, offset.y);
      top = Math.max(top, offset.y + extent.y);
    }
  }
  if (!Number.isFinite(left)) throw new Error("No visible attachments");
  const span = Math.max(right - left, top - bottom) * 1.04;
  camera.viewportWidth = span;
  camera.viewportHeight = span;
  camera.position.x = (left + right) / 2;
  camera.position.y = (bottom + top) / 2;
}
