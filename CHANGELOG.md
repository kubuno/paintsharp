# Changelog

All notable changes to **kubuno-paintsharp** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this
project adheres to [Semantic Versioning](https://semver.org/). Entries are added under
`[Unreleased]` **as the change is made**; `_tools/release.sh` stamps them under the version
number at release time, and CI publishes that section as the GitHub Release notes.

## [Unreleased]

### Added
- Native desktop apps, one per editor (Layer, Apex, Vertex, Keyframe, Motion, PdfWriter, FontEditor), built on Kubuno Desktop: each opens on a start page listing your documents of that kind on your Kubuno server, where you can create, open, rename and move them to the trash. Layer also runs on Linux and macOS. The editors are arriving one by one:
- Keyframe desktop: animate rectangles, ellipses and text on a zoomable stage with a timeline of keyframes per property (position, rotation, scale, opacity, colour), seven easing curves, play/pause/loop, onion skin, undo/redo and keyboard shortcuts; opens and saves the same animations as the web editor, from your server or from a local file. Layers it cannot draw yet are kept intact and shown as placeholders.
- Vertex desktop: a shaded 3D viewport with orbit, pan and zoom, grid and axis gizmo; add cubes, spheres, cylinders, planes and cones, move, rotate and scale them by dragging or by value, edit their material (colour, roughness, metalness, opacity), hide, duplicate and delete them in the scene tree, undo/redo, and export OBJ. Scenes open and save in the same format as the web editor; mesh data the desktop does not edit yet (sculpts, vertex colours, textures) is kept on save.
- FontEditor desktop: glyph grid (capitals, lowercase, digits, punctuation, accented letters), a glyph canvas with the em-square and metric guides, node, pen, pencil, rectangle and ellipse tools, flips, 90-degree rotations, simplify, smooth, thicken and thin contours, advance width and side bearings, font info, a live preview string, kerning pairs, undo/redo, and TrueType (TTF) export. Fonts open and save in the same format as the web editor, from your server or from a local file.
- Motion desktop: a media list, a multi-track timeline (titles, video and audio tracks) where clips can be moved between tracks with snapping, trimmed, split at the playhead, deleted (optionally closing the gap), duplicated and cross-faded, track mute and lock, a zoomable ruler, playback of the playhead, an inspector for timing, opacity, fades, speed, volume, transform and text, and undo/redo. Video and audio are not decoded in the desktop app: video clips show their name as a placeholder frame and audio clips a placeholder waveform. Projects open and save in the same format as the web editor.
- Layer desktop (Windows, Linux and macOS): brush (size, hardness, opacity, flow), eraser, paint bucket, eyedropper, rectangle and ellipse selections (fill, clear, crop), layer move, zoom and pan; a layers panel with add, delete, duplicate, reorder, visibility, opacity, rename and the 23 blend modes of the web editor; undo/redo, a new image dialog and PNG export. Images open and save in the same .kblay format as the web editor, from your server or from a local file; text and adjustment layers are kept but not drawn yet.
- PdfWriter desktop: a page list (select, reorder by dragging, add, delete, rotate), a zoomable page view and annotation tools: text box, sticky note, highlight, underline, strike-out, freehand ink, rectangle, ellipse, line, arrow, stamp and drawn signature; move, resize, align with the arrow keys, copy/paste, bring to front or send to back, undo/redo and PDF export. Documents open and save in the same format as the web editor. The content of the original PDF pages is not displayed yet (pages appear blank at the right size).
- Apex desktop: selection and direct selection, rectangle, ellipse, line, polygon, star, pen and text tools, move, resize and rotate handles with snapping, a layers tree, a properties panel (position, size, rotation, corner radius, alignment, fill, stroke, opacity, text), copy/paste, grouping, ordering, locking, undo/redo, zoom and pan, and SVG and PNG export. Drawings open and save in the same format as the web editor, from your server or from a local .kbvec file; only the first page of a project is edited for now.

### Changed
- The web editors' source code is organised by editor (layer, apex, vertex, keyframe, motion, pdfwriter, fonteditor, shell) and the largest editor pages are split into smaller modules, in preparation for the native desktop apps. Nothing changes for users.
- The desktop editors always use the dark theme, like the web editors: there is no light theme and the `--dark` command-line option is gone.

## [0.1.10] - 2026-12-10

### Fixed
- `build_kbpkg.sh` no longer fails on Windows (Git Bash) with "Système non pris en charge : Windows_NT": the `OS` environment variable that Windows sets is now recognised (as are MINGW/MSYS/Cygwin `uname` values) and maps to the `windows` target.

## [0.1.9] - 2026-12-10

### Changed

- Visual Studio web projects (`.esproj`) now reference `Kubuno.Web.Sdk` 1.0.2, the version shipped with the Kubuno Visual Studio extension, which removes the MSB4240 conflicting-version warning when building a solution.
- Rust projects now build with `Kubuno.Rust.Sdk` 1.1.2, which fixes the workspace build arguments being passed to cargo as a single argument.
- **The repository is organised by platform.** The server (its sources, migrations, tests and configuration
  example) moves to `server/` and the web frontend to `web/`, with their history, and `mobile/` is reserved
  for the mobile apps. The `.kbpkg` is unchanged (same files, same contents); the build script, the CI
  workflows, the Makefile and the Visual Studio solution follow.

### Fixed

- **A stale file-store address can no longer break file access.** PaintSharp
  already followed the core's address when started by the platform, but kept a
  second, separate `core.files_url` setting that a configuration file could point
  at the file store's own address, where requests fail with a "not found" error.
  The setting is removed: files are always reached through the core (`core.url`).

## [0.1.8] - 2026-10-05

### Changed

- **Visual Studio solution versioned with the repository** (`Kubuno.Paintsharp.slnx`, generated by vskubuno, the naming of
  every Kubuno repository): the server is the project `Kubuno.Paintsharp.Server`, the frontend `Kubuno.Paintsharp.Web`, in
  the solution folders Server, Libraries and Frontend, with the shared launch profile "Paintsharp (Kubuno Core + browser)".
  The crate and npm names do not change.

- **The database engine is now chosen at run time, not fixed at build time.**
  PaintSharp runs on **PostgreSQL**, **MySQL/MariaDB** or **SQLite** from a
  single binary; the administrator names the engine in `[database] engine` and
  the same install connects to whichever is configured. The `[database]` section
  gains `engine` and, for SQLite, `path`. Existing PostgreSQL instances keep
  working unchanged - their applied migrations are byte-identical, so nothing
  re-runs. This is built on the shared `kubuno-db` foundation.
- **All database access moved into pool-only service modules** (`services/store/*`),
  so every create / list / update / delete path is covered by an engine-by-engine
  portability test (`tests/db_portability.rs`, run against SQLite, MySQL/MariaDB
  and PostgreSQL).

### Added

- **MySQL/MariaDB and SQLite schema migrations** alongside the existing
  PostgreSQL ones, so a fresh install can be created on any of the three engines.

### Security

- **Video and audio in the motion editor, the Lottie export, and images or files loaded from Drive no
  longer rely on the access-token cookie the web client used to keep readable by page scripts**; they
  use short-lived signed tickets, and layers keep storing plain addresses. Requires a Kubuno core that issues signed tickets (`POST /api/v1/auth/tickets`) and `@kubuno/sdk` with the signed-URL helpers.
- **Security fixes from the shared database layer (kubuno-db 0.9.0).** The
  database password can no longer appear in a log through the debug output of
  the database settings.

- **Database driver updated past an unfixable advisory.** The previous line
  pulled in an RSA implementation vulnerable to a timing side-channel
  (RUSTSEC-2023-0071) for which no fix will ever exist. The new line does not
  depend on it at all, and it refuses any SQL string built at run time unless it
  has been audited - every such query here was checked and is now assembled
  at compile time, so none is built at run time at all.
- **XML and PDF readers updated to patched releases.** The XML reader could be
  driven into quadratic time or unbounded memory by a crafted document
  (RUSTSEC-2026-0194, RUSTSEC-2026-0195), and the PDF reader could be made to
  overflow the stack by deeply nested objects (RUSTSEC-2026-0187). Both parse
  files supplied by whoever uses the editor.
- **Input validation library updated.** The version in use carried
  RUSTSEC-2024-0421 through its domain-name parser, which accepted Punycode
  labels that decode to plain ASCII - a mismatch an attacker can use to make two
  different names look like one.

### Fixed

- **Database migrations keep the same checksum on every OS.** The repository now
  pins line endings to LF (`.gitattributes`), so a checkout on Windows no longer
  turns SQL migrations, scripts, manifests or sources into CRLF. A database
  migrated by a Linux build is therefore no longer refused by a Windows or macOS
  build of the same version because its migration checksums differ.

## [0.1.7] - 2026-09-18

### Changed




- **This module now installs as a Kubuno package (`.kbpkg`) only.** Its system
  packages (Debian/RPM and the Windows and macOS installers) are no longer
  built: the module is distributed as one `.kbpkg` per platform (Linux, Windows,
  macOS) that the Kubuno server installs itself - from the admin console, or
  offline with `kubuno modules:install <file>.kbpkg`.
- **The editors keep saving, opening and importing files when the server
  issues a separate internal secret per module.** Every file a PaintSharp editor
  creates, opens, imports or permanently deletes now reaches the Files service
  through the platform core instead of contacting the file service directly. On
  installations hardened so that each module holds its own internal secret, those
  direct calls were refused - silently breaking saving and leaving permanently
  deleted files behind in Drive - and routing them through the core keeps them
  working. Importing a media clip from Files into a Motion project travels the
  same path.
- **Dates are formatted by the platform now, not by a library.** `date-fns` is
  gone from this module: the shared SDK exposes helpers built on `Intl`, which is
  localised for every language we ship and needs no locale bundle loaded. Call
  sites say what a date is FOR - `formatDate(d, 'date')` - and the platform
  decides how to write it, so a reader in Japanese no longer gets a French
  layout. Machine formats (keys, `<input type="date">` values) go through
  `toISODate` and friends, built from local calendar fields so the day cannot
  shift near midnight.
- **Class names are composed by `cn()` from `@ui`**, replacing `clsx`. One less
  dependency for a dozen lines of finished logic; call sites are unchanged.
- **The app table in the README now shows each editor's real logo.** The seven
  editors - Layer, Apex, Vertex, Motion, Keyframe, PdfWriter and FontEditor -
  are listed with the same artwork the applications menu and the browser tab
  use, instead of stand-in emoji. The images ship in-repo under `.github/`.

- **The README now opens with the module's logo.** The public README on
  GitHub now shows the module's designer logo (the same PNG shown as the
  browser tab icon and in the applications menu) at the top of the page - the
  repository landing now matches the icon a signed-in user sees inside the
  platform. The image ships in-repo, under `.github/logo.png`, so it renders
  even when the repo is browsed offline.

- **New logos for every PaintSharp sub-module** - Apex (brown "Ap"), Layer
  (blue "La"), Motion (dark blue "Mo"), Vertex (bronze "Ve"), Keyframe
  (purple "Kf"), PdfWriter (red "Pw") and FontEditor (green "Fe") each get a
  coloured hexagon with their two-letter initials - used as the browser-tab
  icons and in the applications menu. These sub-modules previously had
  generic line icons and no tab icon of their own. They also appear as their
  own logos on the PaintSharp home page cards.

### Changed

- **New PaintSharp logo.** The monogram now sits inside a purple hexagonal
  badge - the same shield shape the rest of the suite uses - so PaintSharp reads
  as one of the platform's applications at a glance in the app launcher, the
  home favourites and its own header and sidebar. (The matching browser-tab
  icon ships from the host.)



### Fixed


- **A withdrawn dependency is no longer used.** A crate deep in the tree
  (`spin` 0.9.8, pulled in through the HTTP stack) was yanked by its authors.
  No vulnerability was announced, but a withdrawn crate has no business in a
  release; the lockfile now takes the version that replaced it.
- **The package could not be built where `zip` is absent.** The Windows job of
  the continuous integration has no `zip`, so the Windows package was simply lost
  the first time it was attempted - a script failure, not a build failure. The
  builder now falls back to 7-Zip, then to PowerShell.
### Added

- **This module now ships a `.kbpkg`** - the single package format a Kubuno
  server installs by itself, the same file on Linux, Windows and macOS. It
  carries the same binary, interface and manifest as the system packages,
  arranged the way the server expects to find a module on disk, plus a
  `SHA256SUMS` so a copy carried offline can be checked without the catalogue.
  Nothing changes for existing installations: the `.deb`, `.rpm`, `.exe` and
  `.pkg` are still published, and a catalogue that sees both simply prefers the
  new one. It is also the only format the server can unpack without an external
  tool, which is what makes one-click installation possible away from
  Debian-like systems.
### Fixed

- **A built package could be thrown away instead of published.** The job that
  attaches a package to the release waited ten minutes for another workflow to
  create that release, then gave up with "release never appeared - build.yml
  likely failed". The diagnosis was wrong: on a repository whose `.deb` takes
  longer than ten minutes to build, the release simply did not exist yet, and a
  package that had built perfectly was discarded. Four modules reached v0.1.6
  with packages missing for some systems because of it. The job now creates the
  release itself when it is missing, so it no longer depends on another workflow
  finishing first.
### Added

- **Security policy and CI quality gate.** A `SECURITY.md` documents how to
  report vulnerabilities, and a CI workflow enforces `clippy -D warnings`, a
  dependency-vulnerability audit (`cargo audit`) and the frontend typecheck/tests.

### Security

- **Paintsharp now authenticates proxied requests from a signed token instead of
  trusting plain headers.** Requests must carry a valid `X-Kubuno-Auth` token
  minted by the core with this module's internal secret (see `kubuno-modauth`),
  rather than reading `X-Kubuno-User-*` headers at face value - which any process
  reaching Paintsharp's loopback port could otherwise forge to act as any user.

### Fixed

- **Deleting a scene, layered image, vector project, animation, video project,
  PDF document or font project now removes its file from Drive.** Permanent
  deletion used to drop only the database record and leave the file behind, so
  Drive kept listing files that could no longer be opened. A PDF you imported
  yourself is still kept.

## [0.1.6] - 2026-08-19

### Changed

- **Pill-shaped buttons are gone from the interface.** Filter chips, view
  segments, tab selectors and action buttons that were drawn as pills now use the
  same 4 px corner radius as every other button - the shape set them apart for no
  reason other than habit. Round buttons that hold a lone icon, avatars, status
  dots and non-clickable badges keep their shape: a circle around a single glyph
  is not a pill.

- Theme tokens: two colours for navigation labels (`--color-text-nav`,
  `--color-text-nav-active`). Every module carries the same token sheet, so the
  values must match across them - whichever bundle loads last would otherwise
  win. No visible change inside this module.

### Changed

- Default application background token aligned with the core (`--body-bg` `#f8fafd`). Only
  visible when the module runs standalone: inside the shell the active theme sets it.

[Unreleased]: https://github.com/kubuno/paintsharp/compare/v0.1.10...HEAD
[0.1.10]: https://github.com/kubuno/paintsharp/releases/tag/v0.1.10
[0.1.9]: https://github.com/kubuno/paintsharp/releases/tag/v0.1.9
[0.1.8]: https://github.com/kubuno/paintsharp/releases/tag/v0.1.8
[0.1.7]: https://github.com/kubuno/paintsharp/releases/tag/v0.1.7
[0.1.6]: https://github.com/kubuno/paintsharp/releases/tag/v0.1.6
