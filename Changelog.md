# Changelog

## Coming Soon™

<!-- ik this needs to be cleaned up... -->

- Rename slice config settings (slice height to layer height, normal layers to layer exposure)
- Improved recent file list
  - Automatically remove broken links
  - Track model/sliced files in addition to projects
  - Allow pinning recents
- Added pause and resume support for SDCP v1
- Improved `.goo` preview scaling
- Fix global first/transition layer counts after variable layer height collapse
- Display larger durations without seconds
- Remote Print
  - Improved panel UI and consistency
  - Improved protocol implementation (based on decompiled printer firmware)
  - Fixed blocking file uploads over SDCP v3
  - Disable uploading to SDCP v1 printers while printing
  - Changed HTTP status API format
- Fix off by one in transition layer interpolation
- Vector Slicing
  - Fix the slice crashing on preview
  - Don't show island detection button
  - Remove slice mode (raster is default), move vector slicing to a tool
- Sidebar
  - Show variable layer height range in sidebar
  - Move estimated print time to sidebar
- Improved printer preset handling
  - Projects will now always load the correct preset name
  - Default printer is now unset
  - Only allow one printer preset popup to open
- Restrict multiple 'Add Text' popups from being opened
- Move bottom/transition layer setting into bottom exposure dropdown
- Show correct keybind in sliced panel
- Rename 'Workspace' panel to 'Preferences'
- Fix remote print alerts and webhooks never firing, was broken in v0.9.0 ([#50](https://github.com/connorslade/mslicer/pull/50))
- Added Machine section to slice config panel
- Don't limit remote print upload filetypes
- Export format specific options
  - Choose between per layer (default) or per file exposure settings
- Merge Chitu v5 and v4 legacy formats
- Multi-thread all layer decoders for all formats
- Consistent default multi stage lift speeds and distances across all formats
- Set print time field in Chitu formats
- Optimize reading of projects, meshes, and sliced files (I measured up to 3.3x faster)
- Fix lots of decimal points causing sliced sidebar layout shifts
- Auto set export options for known printers
- Fix slice config set defaults ignoring post processing parameters
- Added mandelbrot generator

## v0.10.1 &mdash; November 2nd, 2026

- Fix note word wrapping
- Size render textures by viewport side not entire window
- Fix rendering when both viewport and interactive preview are visible
- Support HiDPI viewport rendering
- Set FOV in degrees
- Fix color attachment byte limit ([#45](https://github.com/connorslade/mslicer/issues/45))
- Fix sliced memory usage not considering arc repeated layers
- Fix crash when deleting selected custom printer
- Always open sliced panel next to viewport
- Allow viewing and editing keybinds

## v0.10.0 &mdash; October 21st, 2026

- Merge lift and retract distance settings.
  In practice they should always be the same and the setting was only supported by `.goo`
- Fix auto-layout's previously incorrect handling of scaled and rotated models
- Optimize auto layout (a bit) with NFP bounding box check
- Added anti-aliasing configuration dropdown
- Fix FXAA sampler
- Alow changing XY and Z antialiasing separately
- Added test pattern tool for mslicer debugging / testing
- Fix zero length runs crashing the nanodlp png encoder
- Fix NanoDLP encoder creating invalid results with horizontal dimensions not divisible by three
  - Note that the expected behavior in this case is undefined by the NanoDLP
    documentation, so files sliced with widths that aren't divisible by three
    may not be loadable by other programs.
- Added 'Resin Usage' section to sliced sidebar which shows estimated resin usage, mass, and cost
- Added phonograph record generator
  - mslicer has been my main project for a little while, so I guess anything
    remotely related to resin printing is just getting included in the software.
    But having more features is always good… right?
  - Async mesh generation system
- Make max storage buffer binding size match the max buffer size
- Fix GPU RLE decompression failing on layers with a huge number of runs
- Fix potential crash in remote print
- Add file and layer property dropdowns to sliced sidebar
- Prune unnecessary triangles before slicing (very slight optimization)
- Fix first layer lift distance and speed being loaded incorrectly from .ctb files
- Support layer exposure overrides with .goo files
- Don't overwrite layers with exposure overrides by changing the global exposure config
- Fix loading of .nanodlp sliced files
- Multi-threaded nanodlp loading
- Multi-threaded output layer encoding (mainly for nanodlp where encoding is quite expensive)
- Don't block the main thread while encoding layers
- Show correct duration in sliced panel when loading a sliced file
- Allow exporting meshes
- Rasterize edges using pixel center sampling ([#38](https://github.com/connorslade/mslicer/pull/38))
- Add button to flip model winding order
- Combine 'Split Bodies', 'Flip Winding Order', and 'Export' into a 'Mesh' submenu
- Correctly calculate volume with non-uniform layer height
- Fix the way paths are inflated in the PCB tool
- Allow configuring max allowed circle error in PCB tool
- Don't save big meshes in history when deleted (configurable threshold)
- Show mesh memory usage
- Take mesh warning off of non-manifold but sliceable meshes
- Reorganize workspace panel
- Rename non manifold mesh to defective mesh since some kinds of non-manifold meshes will slice correctly
- Sliced file diff tool
- Mesh repair tool
  - Unwelded vertices
  - Holes
  - Degenerate and repeated faces
  - Inconsistent winding order
- Detect and report slicing defects (caused by mesh defects)
- Added more CLI debugging tools
- More robust mesh deserialization
- Experimental SDF and Boundary Representation (BREP) slicing
- Fix Variable layer height max layers and progress being reported as elephant foot fixer
- Prevent opening the same tool window multiple times
- Allow configuring quick layout min spacing
- Remote print initialize at startup option now runs an initial scan
- Rename 'First Layers' to 'Bottom Layers'
- Allow setting slice config layer counts in millimeters
- Detect clicked model with GPU model pass (No longer requires the BVH to be built)
- Support changing SSAO scale at runtime
- Support generation progress
  - Slice supports
  - Allow clicking on individual supports in the viewport
  - New supports UI
  - Supports track parent model transformations
  - Select multiple supports
  - Delete selected supports
  - Save support config per project
  - Default model lift when supporting automatically
- Show slicing speed in layers/sec and triangles/sec
- Support highlighting selected mesh sections
- Hide Auto Layout annealing settings by default
- Calculate mesh volume asynchronously (helps on models with ~ >10M faces)
- Reduce unnecessary cross-thread memory copies
- Update slicer CLI progress reporting ([#39](https://github.com/connorslade/mslicer/pull/39))
- Fix crash when running auto-layout with no models
- Don't make unnecessary copies of mesh when uploading to GPU
- Show memory usage breakdown and pie chart
- Open sliced panel as tab next to viewport instead of floating
- Print warning instead of crashing on remote print network failure
- Allow removing unresponsive printers (don't wait for confirmation if printer is unresponsive)
- Toolbar for selecting between regular cursor, support placement, and orient to face
- Orient to face tool. No need to fiddle with the rotation settings now!
- Reconstruct mesh with greedy RLE meshing
- Fix remote print (SDCP v1) crashing when timestamp is reported in scientific notation
  (i dont even know... how did they make such a bad protocol before AI?)
- Added support for unencrypted CTBv4 files (called 'Chitu Legacy' in the UI) ([#40](https://github.com/connorslade/mslicer/issues/40))
- Added a ton of printer presets
- Allow rotating the slice preview
- Mark on the printer presets which printers are known to work with mslicer
- Configurable preview image sizes and background color
- Button to unload sliced result
- Interactive preview image! (Drag it to change the camera view angle)
- Height map generator tool
- Fix being unable to uncheck 'Check for Updates at Startup'
- Fix anti-aliasing changing the viewport background color
- Fix some elements rendering over welcome background
- Refresh rendering stats UI
- Notes panel
- Only re-calculate model bounds when they change
- Camera 'View All' button to change the target/distance to show all visible models
- Shift drag to select multiple models
- Combine MeshDefective and MeshVolume into one task (MeshAnalysis)
- Don't build acceleration structures by default
- Use bilinear interpolation when SSAO scale is < 1
- Image Layer tool
- Show tool descriptions on hover

## v0.9.2 &mdash; August 30th, 2026

- Allow ignoring updates to stop the notification on every launch
- Update flatpak banding color
- Track history state on more values
- Show all history actions to undo to
- Change tag naming scheme (0.1.0 → v0.1.0)
- Remote Print now supports SDCP V3.0.0 for newer printers
- Unify remote print status proxy to all versions ([#36](https://github.com/connorslade/mslicer/issues/36))
- Fix remote print initialize at startup
- Fix http status proxy checkbox
- Fix being unable to start new remote print after stopping one
- Allow stopping prints through remote print V1
- Avoid showing noting under remote print printer
- Remove ansi color codes from log file
- Rename log file from `mslicer.log` to `latest.log`
- Switch to full host filesystem access through flatpak. Needed because of an unfortunate change to xdg-desktop-portal.
- Update flatpak description
- Ask if you want to save your project when overwriting it (creating new project, loading a new project)
- Only create mesh acceleration structures once per mesh, not per instance
- Fix rendering of 'Send to Printer' menu
- Add 'Help' menu to toolbar (has links to website, source code, and bug tracker)
- Don't trigger model shortcuts when typing in a text field

## v0.9.1 &mdash; August 28th, 2026

- Fix preview image GPU memory leak
- Fix ⌘+A selecting all models when editing a text box
- Improve ambient occlusion calculations and config
- Fix triangle render style (sometimes neighboring faces would be colored the same)
- Allow reducing ambient occlusion render resolution
- Fix model color changing slightly when opened in the model panel
- Fix crash from config directory not being created ([#35](https://github.com/connorslade/mslicer/issues/35))
- Better ambient occlusion defaults

## v0.9.0 &mdash; August 26th, 2026

- PCB Tool: Pre and post flip offsets
- Toy rasterizer (3d renderer) for some reason /shrug
- Variable layer height (#23)
- Side panel keeps constant width when resizing the viewport
- Add lots more printer presets for Elegoo and Phrozen printers
- Support generation progress
  - Prune auto-generated supports with min distance constraint
  - Allow placing supports manually
- Add anti-aliasing to slice preview
- Reduce output file size (Reported by Jens Holländer)
- Allow loading previously sliced files for inspection
- Convert sliced files back into meshes
- Rename 'Slice Operation' window to 'Sliced'
- Sliced window sidebar
  - Allow changing exposure settings after slicing or to previously sliced files
  - View and edit preview images
  - Show layer surface area plot
  - Edit exposure config
- Update config format
- Rewrite model rendering pipeline
  - Added ambient occlusion
- Optional automatic update checking
- Allow selecting what units your mesh uses
- Add basis vector gizmo
- Support opening into projects, sliced files, and meshes
- Tweak Spacenav controls
- Register file associations
- Windows installer
- More robust slicing!
- Fix crash when slicing to different resolutions in the same session
- Lag free slice preview scrubbing (layer data is decompressed on the gpu)
- Add buttons to reload or replace a model

## v0.8.0 &mdash; June 30th, 2026

- Fix 'First Layers' setting disappearing
- Don't send print completion alert on connection
- Remote print UI refresh
- Show when remote printer is disconnected
- PCB tool
  - Load and rasterize gerber files to expose photoresist
  - Flip over an arbitrary axis
- Load multiple models at once through file dialog
- Exposure remapping
- Send print completion notifs from async thread
  - This fixes them not being sent when the ui isn't getting continuously
    rendered like when the window is not visible on some linux systems
- Allow picking slice preview coordinate space (screen space or world space)
- Automatic model layout
  - Quick layout &mdash; Single pass when models don't have to be packed densely
  - Advanced layout &mdash; Uses simulated annealing to find better layouts
- Slice preview view direction selector (lcd screen vs build plate)
- Support for Spacenav input (3Dconnexion 3D input device)
- Initial camera distance increased
- Fix model properties getting pushed off screen by lots of model entries
- Create model collections for organization
- Split mesh with multiple shells into separate models
- Selection keyboard shortcuts
  - Like when you have selected a model, you can press D to delete it, or R to rename it
- Select old text when renaming model

## v0.7.0 &mdash; May 7th, 2026

- Optimize slicing complex layers
- Allow clicking models in the viewport to select them
- Rerender annotations when updated (island detection finishes)
- Allow dragging to reorder models in Models panel
- Automatic support generation progress
- Internal exposure test tool
- Remote print preferred service ports
- Remote print will use limited broadcast by default to find printers on the network
- Remote print default broadcast address changed to `255.255.255.255`
- Fix crash on macOS (Observed on macOS Sequoia on a laptop with a touch bar)
- Separate slicing from layer encoding
- Native 3D anti-aliasing!
  - Uses supersampling anti-aliasing (SSAA)
  - Replaces the old AA post processing effect
- Fix scanning for printers never ending on linux
- Select save format when exporting, not before slicing
- Modify printer presets within mslicer
- Optimized tools with new slicer/encoder separation
- Fix light direction calculation with nonzero target point
- Encode file in async task
- Fix crash when slicing without ever seeing workspace
- Send custom webhooks on print completion
- Customable exposure delay
- Correctly interpolate between first and normal layer exposures in transition layers

## v0.6.0 &mdash; March 23rd, 2026

- New logo/icon (gnome inspired)
- Better packaging for MacOS (.app bundle) and Windows (.rc file)
- Keyboard shortcuts use ⌘ on MacOS
- Fix panic caused by race condition
- Show annotated layers on slice preview slider
- Show project file name in window title
- Cleanup slice preview scaling
  - Will now always default to 1× scale
  - Zooming is now centered on the cursor position
- Cleanup model panel UI
- Remove accidental doc-tests in [stl.rs](https://github.com/connorslade/mslicer/blob/main/format/mesh_format/src/stl.rs), which blocking nixpkgs-update build
- Make slices at middle of layer height (not bottom)
- Fix volume stored in .nanodlp files
- Add exposure PWM control to slice config ([#21](https://github.com/connorslade/mslicer/issues/21))
- Fix layers rendering flipped in slice preview  ([#20](https://github.com/connorslade/mslicer/issues/20))
- Use standard unit (mm/min) for lift/retract speeds and slice height ([#22](https://github.com/connorslade/mslicer/issues/22))
- Replace about panel with a first time popup that links to the documentation
- Show individual model volume (before slicing)
- Model specific relative exposures ([#18](https://github.com/connorslade/mslicer/pull/18))
- Correctly overwrite render settings when generating preview images
  - Will now use rendered mode without overhang detection, the default fov, and the correct aspect ratio
- Pick between Perspective or Orthographic camera projections
- Camera pitch is no longer locked between (-90°, 90°)
- Exposure test generator ([#24](https://github.com/connorslade/mslicer/pull/24))
- Button to create new project
- Fix numerical precision issues introduced when converting units
- Replace tasks panel with top bar widget

## v0.5.0 &mdash; February 21st, 2026

- Detect and show warnings for
  - Non-manifold meshes
  - Meshes that extend outside the printable volume
- Support generation progress
  - Visualize overhanging faces and vertices
  - Basic (unfinished) manually placed support routing
- Use async tasks for more operations
  - Loading meshes
  - Saving and loading projects
  - Building acceleration structures
  - File pick/save dialogs
  - Exporting sliced files (mostly needed for compressing .nanodlp)
- Color backfaces grey in rendered view
- Don't show multiple copies of layer in slice preview when panning far to the right
- Printer presets (print volume, resolution)
- Reduce memory usage of loaded models
- Reuse GPU buffers when possible (instead of reallocating)
- Don't duplicate mesh data in project save file
- Custom project and mesh (de)serialization with progress monitoring
- Added task panel to view the progress of running async tasks
- Run post processing operations asynchronously with their own progress bars
- Added support for the NanoDLP format (.nanodlp)
- Allow setting/updating default slice config ([#5](https://github.com/connorslade/mslicer/issues/5))
- Remember the file that was opened for future save operations
- Track changes to settings for undo and redo (under edit in the top bar)
- Use metric prefixes for slice config draggers
- Allow using any supported output format with the CLI slicer
- More robust slicing (include scanline boundary hits)
- Show resin volume usage and estimated print time under slice preview
- Island detection task
- Fix invalid unit and color space transformations with type safe systems
- Use the 'windows' subsystem on Windows
- Remove unfinished support for translucent models
- Remove inconsistent slice preview pixel outlines (for now)

## v0.4.0 &mdash; November 25th, 2025

- Added support for the encrypted Chitu format (.ctb)

## v0.3.0 &mdash; November 15th, 2025

- Added support for SVGs as an output format
- Don't show normals for hidden models
- Always open Viewport window on startup
- Show outlines around the pixels when zoomed into the slice preview
- Recompute mesh normals by default (also removed the normal operations button)
- Generated meshes (supports) now have correct normals and face winding order

## v0.2.2 &mdash; June 14th, 2025

- Clamp grid size
- Fix intermittent crash due to mismatched texture formats between egui and renderer pipelines

## v0.2.1 &mdash; April 13, 2025

- Don't produce invalid results when models extend beyond build volume
- Made the slicer system usable as a standalone CLI application

## v0.2.0 &mdash; Feb 19, 2025

- Convert slice operation window to a dockable panel
- Render parts of models that go beyond the print volume red
- Remove the Stats panel and merge it into the Workspace panel
- Add documentation into the About panel
- Add random triangle color mesh render mode
- Persist panel layout between sessions. I also added a button to reset the UI layout in the Workspace panel.

## v0.1.0 &mdash; Feb 12, 2025

First release!

I haven't really changed much in the past like six months, but now mslicer is on Flathub.
