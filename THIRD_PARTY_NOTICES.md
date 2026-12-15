# Third-party notices and corresponding source

YouTFast is distributed under GPL-3.0-only, its release license since 0.1.0;
earlier snapshots declared MIT. Existing upstream notices are retained.
Dependency sources keep their own copyright and licenses.

- libmpv, by mpv contributors: the upstream GPL/LGPL terms depend on build
  options. The native Linux archive links to the distribution's libmpv rather
  than bundling it. Install it through the distribution's package manager.
- egui, winit and fastframe retain their upstream notices and licenses. The
  release's source-with-dependencies archive includes the exact locked crate
  and git dependency sources, their license files and Cargo configuration for
  offline dependency resolution. `dependency-metadata.json` records package
  versions and declared licenses; this inventory is not a substitute for the
  actual license texts or a complete legal assessment.
- Lucide icons are ISC; Feather-derived icons carry the MIT notice. The
  combined original notice is `assets/icons/LICENSE.txt` and accompanies the
  binary archive.
- The binary embeds two fonts under the SIL Open Font License 1.1: Noto
  Emoji 3.002 (`assets/fonts/NotoEmoji-LICENSE.txt`), and a subset of Noto
  Sans, Sans Mono, Sans Symbols, Sans Symbols 2, Sans Math, Sans Yi, Sans
  Kannada, Sans Canadian Aboriginal and Serif Tibetan merged by
  `tools/fonts.py` (`assets/fonts/NotoFallback-LICENSE.txt`). Both notices
  accompany the binary archive.
- `EmojiSupplement.ttf` contains 14 Unicode 16/17 emoji from OpenMoji
  17.0.0 by the OpenMoji contributors at HfG Schwaebisch Gmuend
  (https://openmoji.org/), under CC BY-SA 4.0. YouTFast subsets and renames
  the font with `tools/emoji_supplement.py`; the modified subset retains
  that license. Attribution and the original license accompany the binary
  in `assets/fonts/OpenMoji-LICENSE.txt`.

The `flatpak-sources.flatpak` asset exports the Flatpak manifest and its pinned
build inputs. LuaJIT (MIT), libass (ISC), libplacebo (LGPL), mpv (GPL/LGPL), and
yt-dlp are built from those sources. Deno and yt-dlp-ejs use the upstream binary
ZIP and wheel; the export also includes their matching upstream source archives.
The Deno archive is the upstream source snapshot, not a vendored copy of its
entire dependency tree. The Flatpak installs Deno's MIT license and upstream
notices for rusty_v8, V8, ICU, Node.js types, Undici and the WebGPU bindings.
EJS carries its notices in the installed wheel. Freedesktop runtime components
have their own source distribution.

The separate `source-with-dependencies.tar.gz` supplies the YouTFast application
and all of its locked Rust dependency sources.

Recipients can obtain corresponding source alongside the binaries in the same
GitHub release, without relying only on Cargo registries or moving branches.
Do not redistribute binary-only copies without also meeting the
applicable source and notice obligations.

Windows/macOS candidate bundles include libmpv and linked native libraries.
Their MSYS2/Homebrew inventories and collected notices are review inputs, not
corresponding source. The platform collectors now produce separate source
archives: matching full source packages for MSYS2, and exact installed formula
recipes plus source/resource/patch downloads for Homebrew. Source identities
must match installed binaries; collection fails on a mismatch. Review source
completeness and required notices before publication. The locked Rust archive
alone does not supply those native source trees.
Keep the release in draft until source review and platform QA pass. Candidate
generation does not certify source completeness, signing or notarization.
