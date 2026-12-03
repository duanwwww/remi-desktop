# Vendored runtime

There is no build step, so third-party JS is committed here rather than installed.

| file | what | provenance |
|---|---|---|
| `spine-webgl.js` | Esoteric Software's official Spine WebGL IIFE build with an ES module export for `spine` | `@esotericsoftware/spine-webgl@4.2.120`, `dist/iife/spine-webgl.min.js`, fetched from unpkg 2026-09-14 |

`sha256(spine-webgl.js) = dfab49d58ff01b7ba4cf037ecb5f1385a4d8306649e1ea452817cac4d1b7fcae`

The 4.2 adapter uses this runtime for exports from Spine 4.2.x. Remi was exported from
Spine 4.2.43 and uses physics constraints. The module export keeps the runtime namespace
local to the adapter.

To update:

```sh
curl -sSL -o crates/remi-desktop/ui/vendor/spine-webgl.js \
  https://unpkg.com/@esotericsoftware/spine-webgl@4.2.120/dist/iife/spine-webgl.min.js
printf 'export { spine };\n' >> crates/remi-desktop/ui/vendor/spine-webgl.js
```
