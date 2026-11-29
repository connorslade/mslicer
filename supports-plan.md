# Support generation plan

## Progress

- **Started:** Stage A now uses one world-coordinate support mesh builder for preview and slicing. Support control points follow model transforms, posts reach the configured raft height, raft dimensions and mesh resolution invalidate cached meshes, and mesh replacement clears old supports and selections. A background generation result is rejected if its source mesh or transform changed; replacing supports clears stale selections.
- **Started:** Stage B now handles empty BVHs, missing half-edge links, zero-length edges, and invalid placement spacing without the previous panic or unbounded loop paths. The Supports tab exposes the active preset and constrains its numeric inputs.
- **Verified:** `cargo check -p tools -p mslicer --offline` passes, and the focused support contact/raft regression test passes. The build reports one unrelated deprecation warning in `mslicer/src/interface/panels/models/mod.rs`.
- **Still needed:** Full Stage B collision/coverage rules, Stage C project persistence and undo/redo, and Stage D print validation.

## Current state

mslicer has an experimental support feature, but it is not yet dependable as a project feature. The Supports tab (`mslicer/src/interface/panels/supports.rs`) can prepare meshes, run automatic placement, place individual supports, select and delete them, and edit placement settings. `GenerateSupports` (`mslicer/src/task/mesh/generate_supports.rs`) runs the algorithm in `tools/src/supports/auto` against a mesh, half-edge graph, and BVH. `Supports` (`mslicer/src/core/project/supports.rs`) builds a support/raft mesh for the viewport; `App::slice` (`mslicer/src/core/slice/runner.rs`) passes that mesh to the same slicer used for models. This is a foundation to finish, rather than a feature to start from zero.

The tab warns that supports are not saved. That is confirmed by `mslicer/src/core/project/storage.rs`: project format v16 serializes model transforms and meshes, but no support data or support configuration. The README still recommends external support placement.

## Work needed, in order

1. **Make the support geometry coherent before exposing it as reliable.** The first implementation pass chose world-space support control points and one identity-transform mesh builder. It replaced two builders that had scaled and translated points a second time, and connected posts to a configurable raft. Continue checking that the face-to-support map stays valid for picking, CPU and GPU caches invalidate on every edit, and model/support geometry remains aligned in viewport and sliced preview. Model duplication still needs an explicit support-copy policy.

2. **Harden placement and routing.** `tools/src/supports/auto/detect.rs` uses downward normals to select faces, a quasi-random grid for face contacts, half-edge runs for edges, and local minima for points. Review these as *candidate* contacts, then reject contacts below the raft/bed, outside the build volume, on already supported areas, or too close to other contacts. Use the model's XY bounds for sampling rather than the entire platform, and make spacing independent of tessellation and hash iteration order. The first pass guards missing half-edge links, empty BVHs, and zero-length directions; more open/non-manifold cases still need testing. `route_support` (`tools/src/supports/auto/mod.rs`) samples only four radial offsets for collision and may route through other models or existing supports because it checks only its own model. Return a failure reason or safely skip an unroutable contact; constrain the full strut and foot to the bed, build volume, and clearance rules. Background results now check mesh identity and transform, but cancellation and version checks for edited settings remain to add.

3. **Make support meshes printable.** Check face winding and watertightness of tips, branches, feet, and raft. `build_raft` uses a convex hull of all feet; the first pass gave it top, bottom, and side faces, plus a configurable offset and height. Verify that its outline remains valid for sharp corners, duplicate points, and one or two feet. Zero-length cylinders are now skipped and mesh resolution has a minimum. Ensure the contact tip intentionally intersects the model and the post intersects the raft, without causing unintended model collisions. Verify that both raster and vector slicing include the support mesh at the intended exposure, and that hidden models exclude their supports.

4. **Persist and edit supports.** Add support configuration and each model's manual/automatic supports to the project format, bump `VERSION` in `mslicer/src/core/project/storage.rs`, and default older projects to no supports and the current preset. Store control points, radii, source (manual/automatic), and stable identities as needed for selection; rebuild transient meshes and buffers after load. Save/load tests must cover multiple models, transforms, edits, and v16 compatibility. Add undo/redo for generation, placement, deletion, and edits through `mslicer/src/core/history.rs`; clear stale selections when replacing or removing supports. Ensure model duplication has a defined support-copy behavior, and mesh reload invalidates supports tied to the old geometry.

5. **Finish the user workflow.** The Supports tab now shows the selected preset, constrains key numeric inputs, and applies raft height/offset and mesh resolution. Finish validation for all settings and provide per-model regenerate/clear controls, progress/cancel feedback, and a clear message when acceleration structures are needed or a candidate cannot be routed. Manual placement preview and final struts now use the same geometry helper; the raft still needs preview coverage. Use sliced island detection (`slicer/src/post_process/island_detection.rs`, currently used for annotations) as a later validation signal for unsupported areas; it should not silently claim a model is fully supported. Update README/help only after the behavior is implemented and verified.

## Suggested delivery slices

| Stage | Deliverable | Check before moving on |
| --- | --- | --- |
| A | Shared mesh builder, consistent coordinates/transforms, safe cache invalidation | A support stays attached after translate, rotate, scale, save preview, and slice; raft and mesh settings take effect. |
| B | Robust automatic/manual placement and routing | Simple overhang, point island, multiple models, open mesh, and unreachable contact finish without panic or misplaced geometry. |
| C | Project persistence and undo/redo | Round-trip and legacy-project tests; generate, add, delete, undo, redo, and reload behave predictably. |
| D | UI polish and print validation | Inspect raster/vector layer output and island annotations on representative meshes; perform a physical resin print before claiming print reliability. |

The first useful milestone is **A + a narrow version of B + C**: generate supports for a simple closed mesh, allow manual correction, save/reopen the project, and slice the same geometry. Advanced tree structures and optimization can follow once that path is sound.
