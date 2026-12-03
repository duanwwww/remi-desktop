// Loaded only by the offline exporter, with the user's Spine 3.8 runtime.
async function prepare({ skeleton, atlas, texture, names, fps, size }) {
  const canvas = document.createElement("canvas");
  canvas.height = canvas.width = size;
  const context = new spine.webgl.ManagedWebGLRenderingContext(canvas, {
    alpha: true, premultipliedAlpha: true, preserveDrawingBuffer: true, antialias: true,
  });
  const gl = context.gl;
  if (!gl) throw new Error("Chromium could not initialize WebGL");
  const renderer = new spine.webgl.SceneRenderer(canvas, context);
  const image = new Image();
  image.src = "data:image/png;base64," + texture;
  await image.decode();
  const page = new spine.webgl.GLTexture(context, image);
  // Spine 3.8 blends the color and alpha channels with the same factors. Upload
  // the transparent PNG as premultiplied so the frame retains its edge alpha.
  page.bind();
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
  const textureAtlas = new spine.TextureAtlas(atlas, () => page);
  const loader = new spine.SkeletonJson(new spine.AtlasAttachmentLoader(textureAtlas));
  const data = loader.readSkeletonData(skeleton);
  const actor = new spine.Skeleton(data);
  const clips = names.map(name => {
    const anim = data.findAnimation(name);
    if (!anim) throw new Error("Unknown animation: " + name);
    return { name, duration: anim.duration, frames: Math.max(1, Math.round(anim.duration * fps)) };
  });
  function pose(clip, frame) {
    actor.setToSetupPose();
    data.findAnimation(clip.name).apply(actor, -1, frame * clip.duration / clip.frames,
      false, null, 1, spine.MixBlend.setup, spine.MixDirection.mixIn);
    actor.updateWorldTransform();
  }
  // A single camera for every frame keeps the feet anchored across state changes.
  let left = Infinity, bottom = Infinity, right = -Infinity, top = -Infinity;
  const offset = new spine.Vector2(), extent = new spine.Vector2();
  for (const clip of clips) {
    for (let frame = 0; frame < clip.frames; frame++) {
      pose(clip, frame);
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
  renderer.camera.viewportWidth = renderer.camera.viewportHeight = span;
  renderer.camera.position.x = (left + right) / 2;
  renderer.camera.position.y = (bottom + top) / 2;
  gl.viewport(0, 0, size, size);
  gl.clearColor(0, 0, 0, 0);
  window.renderFrame = ([index, frame]) => {
    pose(clips[index], frame);
    gl.clear(gl.COLOR_BUFFER_BIT);
    renderer.begin();
    renderer.drawSkeleton(actor, true);
    renderer.end();
    return canvas.toDataURL("image/png").split(",")[1];
  };
  return clips;
}
