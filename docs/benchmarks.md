# Benchmarks

How much does a native client save compared with a "YouTube desktop app" that
wraps the website in Electron? These numbers come from one machine and one
scenario; treat them as an indication, rerun them on yours and send results.

## Setup (2026-12-07 — 0.13.0)

- **Machine:** Intel Core i5-12500 (12 threads), Intel UHD Graphics 770 (Mesa
  `iris` `26.2.5`, `intel-media-driver` `26.3.5` VA-API), 16 GiB RAM, Arch
  Linux (kernel `7.2.15-1-omarchy`), Hyprland `0.56.2`.
- **YouTFast `0.13.0`:** the official Linux x86_64 release binary
  (`34,466,536` bytes; `.tar.gz` `15,970,639` bytes; verified against
  `checksums.txt`), system `mpv 0.41.0`, `yt-dlp 2026.10.26` and `deno 2.9.8`.
- **YouTFast `0.7.0` (same-machine baseline):** the official Linux x86_64
  release binary (`28,691,240` bytes; `.tar.gz` `13,086,988` bytes; verified
  against `checksums.txt`), re-run alternately on the same machine and software
  stack so version-to-version changes are isolated from hardware and GPU driver
  differences.
- **Electron baseline:** Electron `44.9.3` (`electron44`, `304.42 MiB` /
  `319 MB` installed size) running [a minimal app](../tools/benchmark/electron-app/main.js)
  whose only window loads `youtube.com` (`--ozone-platform=wayland`), which is
  what website-wrapper apps do. A pre-run parity probe compared default flags
  against explicit VA-API flags (`--ignore-gpu-blocklist --enable-features=AcceleratedVideoDecodeLinuxGL,AcceleratedVideoDecodeLinuxZeroCopyGL,VaapiIgnoreDriverChecks`);
  on this Intel Wayland setup, default flags used slightly less CPU and memory
  (`18.2%` / `641 MiB` vs `19.1%` / `662 MiB`), so the default flags were kept.
- **Isolation:** all contenders ran signed out, each run with a fresh empty
  XDG profile (`config`, `data`, `cache`, `state`) and an isolated
  `XDG_RUNTIME_DIR` (exposing only PipeWire/Pulse/D-Bus and Wayland sockets,
  so YouTFast's single-instance lock could not hand off to another copy), full
  screen at 1920×1080@60 (scale 1) on a headless output (`YTSHOT`), so nothing
  else drew on top of them.
- **Search scenario:** search results for `"blender open movie"`. After the
  window appeared, wait 10 s, then sample CPU for 20 s and read memory.
- **Playback scenario:** `https://www.youtube.com/watch?v=WhWc3b3KhnY` (*Spring*,
  Blender Studio, 1080p). After the window appeared, wait 25 s so playback is
  underway (giving `mpv 0.41` room for yt-dlp extraction and any YT-9 retries),
  then sample CPU for 20 s and read memory.
- **Verification:** a screenshot (`--shot`) was captured at the end of every
  run (30 screenshots total) to verify search results loaded and that every
  playback run was actively playing the same scene of *Spring* with no consent
  banner, bot check or pre-roll ad.
- **Metrics and scope limits:**
  - **Memory:** proportional set size (PSS) summed over the whole process tree
    from `/proc/<pid>/smaps_rollup`, which counts shared libraries fairly
    between processes. GPU/VRAM allocations (OpenGL FBOs, video surfaces,
    textures) are not fully reflected in PSS for either client.
  - **CPU:** average CPU time of the whole process tree per wall-clock second
    (`100%` = one core), measured by periodic per-PID delta sampling every
    0.25 s in [`bench.py`](../tools/benchmark/bench.py) so exiting or newly
    spawned child processes are not dropped. Startup extraction spikes
    (`yt-dlp` + Deno) occur during the 25 s settle period, not the steady-state
    sampling window.
  - **Window:** time until the first window maps (`hyprctl clients -j` polled
    every 10 ms). This measures blank window mapping, not time to first search
    result or first decoded video frame — see [Startup](#startup) for
    `LD_PRELOAD` content/thumbnail timings.
  - **Other workloads:** a short single-tab run on an empty profile does not
    exercise long-running demuxer buffers, post-stop reclamation, large
    libraries or multi-tab playback; see [UI frame cost](#ui-frame-cost-0130)
    and [`watch_bench.rs`](../crates/youtfast-app/src/watch_bench.rs) (`K=3`
    warm pool latency and isolated `RssAnon`).

## Results (0.13.0)

### Search results page

Median of five alternating runs (`YouTFast 0.13.0`, `YouTFast 0.7.0`, `Electron 44`):

| Search results page | YouTFast 0.13.0 | YouTFast 0.7.0 | Electron 44 + youtube.com |
|---|---:|---:|---:|
| Memory (PSS, all processes) | **87 MiB** | 98 MiB | 650 MiB |
| CPU while idle on the page | **0.0%** | **0.0%** | 2.0% |
| Processes | **1** | **1** | 8 |
| First window on screen | **0.11 s** | **0.11 s** | 0.30 s |
| On disk | 34 MB binary (16 MB download) | **29 MB** binary (13 MB download) | 319 MB (304 MiB) Electron runtime |

All runs:

| Run | 0.13.0 PSS | 0.7.0 PSS | Electron PSS | 0.13.0 CPU | 0.7.0 CPU | Electron CPU | 0.13.0 window | 0.7.0 window | Electron window |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 90.6 MiB | 96.5 MiB | 635.4 MiB | 0.0% | 0.0% | 1.9% | 0.342 s | 0.107 s | 0.296 s |
| 2 | 87.6 MiB | 95.3 MiB | 632.6 MiB | 0.1% | 0.0% | 1.9% | 0.113 s | 0.113 s | 0.292 s |
| 3 | 87.4 MiB | 97.9 MiB | 649.6 MiB | 0.0% | 0.0% | 2.0% | 0.110 s | 0.110 s | 0.315 s |
| 4 | 86.7 MiB | 98.1 MiB | 680.0 MiB | 0.0% | 0.0% | 2.0% | 0.109 s | 0.109 s | 0.308 s |
| 5 | 87.2 MiB | 98.5 MiB | 681.4 MiB | 0.0% | 0.0% | 10.0% | 0.109 s | 0.109 s | 0.296 s |

### Video playback (1080p, *Spring*)

Median of five alternating runs (`YouTFast 0.13.0`, `YouTFast 0.7.0`, `Electron 44`):

| Playback (1080p, *Spring*) | YouTFast 0.13.0 | YouTFast 0.7.0 | Electron 44 + youtube.com |
|---|---:|---:|---:|
| Memory (PSS, all processes) | **143 MiB** | 163 MiB | 651 MiB |
| CPU during playback | 5.2% | **5.0%** | 15.2% |
| Processes | **1** | **1** | 8 |
| First window on screen | **0.11 s** | 0.13 s | 0.29 s |

All runs:

| Run | 0.13.0 PSS | 0.7.0 PSS | Electron PSS | 0.13.0 CPU | 0.7.0 CPU | Electron CPU | 0.13.0 window | 0.7.0 window | Electron window |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 142.6 MiB | 162.7 MiB | 651.5 MiB | 5.1% | 5.0% | 15.0% | 0.110 s | 0.129 s | 0.292 s |
| 2 | 143.0 MiB | 161.0 MiB | 650.9 MiB | 5.1% | 4.9% | 15.2% | 0.109 s | 0.129 s | 0.308 s |
| 3 | 142.7 MiB | 162.2 MiB | 661.7 MiB | 6.1% | 5.2% | 14.9% | 0.108 s | 0.109 s | 0.299 s |
| 4 | 146.4 MiB | 166.8 MiB | 648.9 MiB | 5.2% | 4.8% | 15.7% | 0.122 s | 0.126 s | 0.284 s |
| 5 | 143.3 MiB | 162.7 MiB | 647.7 MiB | 5.2% | 5.1% | 17.4% | 0.123 s | 0.132 s | 0.292 s |

### UI frame cost (`0.13.0`)

Measured on the Intel Core i5-12500 with
`cargo test --release --locked -p youtfast-ui --lib frame_cost -- --ignored --nocapture --test-threads=1`
(300 frames per view; UI CPU work per frame, excluding compositor presentation).
Allocations per frame are deterministic and directly comparable with `0.7.0`:

| View | Mean | p50 | p95 | Allocations / frame (`0.13.0`) | Allocations / frame (`0.7.0`) |
|---|---:|---:|---:|---:|---:|
| `results` | 0.061 ms | 0.061 ms | 0.063 ms | **339** | 388 |
| `notifications` | 0.068 ms | 0.064 ms | 0.096 ms | **385** | 697 |
| `home_for_you` | 0.101 ms | 0.100 ms | 0.108 ms | 573 | — |
| `history_search` | 0.104 ms | 0.101 ms | 0.110 ms | **490** | 1414 |
| `watch_later` | 0.106 ms | 0.108 ms | 0.111 ms | 593 | — |
| `home` | 0.108 ms | 0.107 ms | 0.113 ms | **614** | 824 |
| `channel_videos` | 0.109 ms | 0.109 ms | 0.112 ms | 583 | — |
| `history` | 0.110 ms | 0.107 ms | 0.118 ms | **523** | 1440 |
| `palette_open` | 0.130 ms | 0.130 ms | 0.134 ms | 758 | — |
| `playlists` | 0.130 ms | 0.131 ms | 0.133 ms | 1861 | — |
| `watch` | 0.170 ms | 0.167 ms | 0.179 ms | **472** | 558 |
| `subscriptions` | 0.173 ms | 0.176 ms | 0.181 ms | 695 | — |
| `watch_rich` | 0.186 ms | 0.183 ms | 0.198 ms | 515 | — |

## Previous baselines (laptop: AMD Ryzen 7 7735HS / Radeon 680M)

Earlier sessions ran on a different machine — AMD Ryzen 7 7735HS (16 threads),
Radeon 680M (Mesa `radeonsi`, which links `libLLVM` into OpenGL processes),
6 GiB RAM visible to the system, Arch Linux, Hyprland 0.56 — so their absolute
numbers are not directly comparable with the Intel desktop session above.

### `0.7.0` (2026-11-12)

Median of three alternating runs (YouTFast `0.7.0` release binary, `mpv 0.41.0`,
`yt-dlp 2026.08.19`, Electron `44.10.2` / `301.24 MiB`):

| Metric | YouTFast 0.7.0 | Electron 44 + youtube.com |
|---|---:|---:|
| Search: memory (PSS, all processes) | **136 MiB** | 662 MiB |
| Search: CPU while idle | **0.0%** | 5.6% |
| Playback (1080p): memory (PSS) | **206 MiB** | 625 MiB |
| Playback (1080p): CPU | **13.9%** | 41.2% |
| Processes | **1** | 8 |
| First window on screen | **0.5 s** | 0.7 s |

UI frame cost on the laptop (`0.7.0`): `results` 0.074 ms (388 allocs), `home`
0.274 ms (824), `watch` 0.278 ms (558), `notifications` 0.303 ms (697),
`history_search` 0.447 ms (1414), `history` 0.453 ms (1440).

### `0.1.0` (2026-10-17)

Same laptop, YouTFast `0.1.0` release binary (`31 MB`), Electron `44.8`
(`296 MB`), median of three alternating runs on the search results page:

| Search results page | YouTFast 0.1.0 | Electron 44 + youtube.com |
|---|---:|---:|
| Memory (PSS, all processes) | **161 MiB** | 658 MiB |
| CPU while idle on the page | **0%** | 18% |
| Processes | **1** | 8 |
| First window on screen | 1.1 s | **0.4 s** |

## Reading the numbers

- Comparing `0.7.0` and `0.13.0` on the **same machine** isolates software
  changes from the Mesa `radeonsi` (`libLLVM`) vs Intel `iris` driver
  difference. Between `0.7.0` and `0.13.0`, search PSS dropped by **11%**
  (`98 → 87 MiB`) and 1080p playback PSS dropped by **12%** (`163 → 143 MiB`),
  reflecting Linux/glibc allocator tuning (`M_MMAP_THRESHOLD` and bounded
  arenas in `0.11.0`) and workspace memory/allocation work (`0.13.0`), even as
  new features (downloads, device sync, warm video tabs, command palette) grew
  the stripped binary from `29 MB` to `34 MB`.
- Against Electron `44.9.3` on the same desktop, YouTFast `0.13.0` uses roughly
  **7.4× less memory** on search results (`87` vs `650 MiB`) and **4.6× less
  memory** during 1080p playback (`143` vs `651 MiB`), with **2.9× less CPU**
  during playback (`5.2%` vs `15.2%`).
- Electron's idle CPU on search results stays around `1.9%–2.0%` on clean
  pages and spikes when YouTube serves an auto-playing top-slot sponsored ad
  (run 5, `10.0%`, confirmed in its screenshot). YouTFast stays at `0.0%` once
  idle.
- UI frame allocations fell by **13%–65%** across every view shared with
  `0.7.0` (`history` `1440 → 523`, `history_search` `1414 → 490`,
  `notifications` `697 → 385`), keeping even large-library views below
  `0.19 ms` per frame.
- YouTFast's disk figure excludes the system libmpv/FFmpeg, yt-dlp and Deno it
  uses; the Flatpak bundles them. Most Electron apps ship their own copy of the
  runtime instead of sharing the system one.

## Reproduce

The harness is in [tools/benchmark](../tools/benchmark). It relies on Hyprland
(`hyprctl`) and `grim`, and runs the clients on a headless output so the real
screen is untouched:

```sh
hyprctl output create headless YTSHOT
hyprctl eval 'hl.monitor({ output = "YTSHOT", mode = "1920x1080@60", position = "0x5000", scale = 1 })'
ws=$(hyprctl monitors all -j | python3 -c 'import json,sys; print(next(m["activeWorkspace"]["id"] for m in json.load(sys.stdin) if m["name"]=="YTSHOT"))')
hyprctl eval "hl.window_rule({ match = { class = \"^(youtfast|yt-electron-bench|electron)$\" }, workspace = \"${ws} silent\", fullscreen = true })"

profile=$(mktemp -d)
python3 tools/benchmark/bench.py youtfast 10 20 --shot search-youtfast.png -- \
  env XDG_CONFIG_HOME=$profile/config XDG_DATA_HOME=$profile/data \
      XDG_CACHE_HOME=$profile/cache XDG_STATE_HOME=$profile/state \
      ./youtfast "blender open movie"

BENCH_URL='https://www.youtube.com/results?search_query=blender+open+movie' \
  python3 tools/benchmark/bench.py electron 10 20 --shot search-electron.png -- \
  electron --ozone-platform=wayland --user-data-dir="$(mktemp -d)" tools/benchmark/electron-app

hyprctl output remove YTSHOT
```

For playback, pass `25 20` and `https://www.youtube.com/watch?v=WhWc3b3KhnY`.
If another YouTFast window is already open on the desktop, also give the child
an isolated `XDG_RUNTIME_DIR` (with symlinks to `pipewire-0`, `pulse`, `bus`
and an absolute `WAYLAND_DISPLAY`) so the single-instance lock does not hand
the launch over to the running copy.

The Lua `hyprctl eval` lines match Hyprland 0.56 with a Lua configuration; older
versions use `hyprctl keyword monitor` and `windowrule` instead.

## Startup

How long YouTFast takes from launch to a filled page, measured in the
unchanged binary: [`tools/benchmark/startup/probe.c`](../tools/benchmark/startup/probe.c)
is an `LD_PRELOAD` library that timestamps frames (`eglSwapBuffers`), texture
uploads (`glTexImage2D`: icons, the font atlas, thumbnails), files opened,
connections and DNS lookups. Times count from the `exec`:

- **First frame:** the window on screen, with its icons and text.
- **Last thumbnail:** the last thumbnail visible on the page, drawn.
- **Content → last thumbnail:** from the list being drawn (its thumbnails are
  asked for) to the last of them on screen.

Each launch runs signed out, full screen at 1920×1080 on the headless output,
with a profile of its own. *Search* opens `youtfast "blender open movie"` (four
thumbnails visible). *Home* starts from a library of 12 public channels and 8
Blender open movies in the history, so its For you fills (20 thumbnails
visible). *Thumbnails on disk* keeps the profile of an earlier run; *empty
cache* starts each run from nothing; *files out of memory* first drops the
binary, its libraries, Mesa's drivers and the installed fonts from the page
cache ([`evict.py`](../tools/benchmark/startup/evict.py)), as after a while
without opening the app on a machine short of memory.

AMD Ryzen 7 7735HS laptop, `0.7.0` official release binary on 2026-11-12 (4 runs
each, median and min–max in milliseconds; *files out of memory* evicted `1,181`
files):

| Scenario (`0.7.0`) | Libraries loaded | First frame | Content drawn | Last thumbnail | Content → last thumb | TLS connections |
|---|---:|---:|---:|---:|---:|---:|
| Search, empty cache | 215 (107–451) | 590 (350–1250) | 1292 (999–1911) | 1471 (1130–2286) | 181 (127–375) | 6 (6–6) |
| Search, thumbnails on disk | 147 (103–157) | 376 (328–389) | 1067 (1004–1087) | **1112** (1095–1122) | 35 (34–111) | **2** (2–3) |
| Home, empty cache | 119 (102–314) | 364 (331–536) | 1325 (1212–1417) | 2250 (2101–2456) | 974 (684–1148) | **24** (23–25) |
| Home, thumbnails on disk | 132 (108–191) | 355 (326–445) | 1275 (1226–1320) | **1760** (1499–1916) | 458 (272–651) | 23 (23–24) |
| Home, files out of memory | 549 (547–590) | 1044 (1041–1120) | 1995 (1922–1999) | **2663** (2509–3020) | 665 (587–1027) | 23 (23–24) |

Compared with `0.1.0` and the 2026-10-17 optimisation below, `0.7.0` reduces
TLS connections on cold Home from 50 → 36 → **24** (and warm Search to **2–3**),
and lowers median last-thumbnail completion on warm Search from 1740 → 1268 → **1112 ms**.
First-frame latency (`355–376 ms` warm on the release binary vs `153–172 ms` in
the local October build) reflects both three weeks of feature growth and host
stack updates across separate test dates.

Earlier comparison on the same laptop, 2026-10-17. Before is 0.1.0, after is the change that
looks for the installed fonts on a thread and reads kept thumbnails without a
download turn; both built locally with the release profile and run
alternately. Median (minimum–maximum) in milliseconds, 4 or 5 runs each:

| Scenario | First frame before | after | Last thumbnail before | after | Content → last thumbnail before | after |
|---|---:|---:|---:|---:|---:|---:|
| Search, empty cache | 213 (202–264) | **172** (158–219) | 1766 (1618–2246) | **1622** (1443–1717) | 187 (128–571) | **135** (122–181) |
| Search, thumbnails on disk | 202 (201–302) | **153** (151–192) | 1740 (1297–1947) | **1268** (1215–1636) | 34 (34–132) | 34 (34–34) |
| Home, empty cache | 213 (209–214) | **157** (156–162) | 2515 (2035–3248) | **2005** (1944–2310) | 587 (542–599) | **477** (249–528) |
| Home, thumbnails on disk | 207 (200–244) | **154** (152–157) | 2359 (1614–3178) | **1812** (1810–1976) | 391 (256–818) | **250** (167–510) |
| Home, files out of memory | 2472 (2446–2482) | **973** (969–984) | 4522 (4043–6369) | **2671** (2417–3033) | 447 (184–610) | **333** (221–448) |

Reading the numbers:

- The window used to wait for a probe of every installed font (816 files
  here) for the scripts Inter lacks: some 50 ms with the files in memory, 1.5 s
  from disk. The probe now runs on a thread while the window and its OpenGL
  context are made, and the faces are put in once found; Latin, Greek and
  Cyrillic text never waits for them.
- With the window up sooner, the first requests leave sooner, so the page
  fills sooner too: 1.85 s sooner when the files were out of memory.
- Thumbnails already on disk used to wait for download turns held by the
  page's new thumbnails (four at a time, each opening its own TLS
  connection). They now answer at once, and downloads keep their connections
  open: Home with an empty cache opened 36 TLS connections instead of 50.
- When the list arrives depends on YouTube: two round trips signed out, the
  visitor data and the request itself, some 1.2 s here. Not changed.
- Linking libmpv loads about 200 libraries before `main`: 55 ms in memory,
  0.4 s from disk. Not changed either.

To reproduce, build the probe and run each binary in turn, on Hyprland with
`grim` (the same headless output as above, without the window rule: each
launch carries its own):

```sh
cc -O2 -fPIC -shared -o tools/benchmark/startup/probe.so tools/benchmark/startup/probe.c -ldl
hyprctl output create headless YTBENCH
hyprctl eval 'hl.monitor({ output = "YTBENCH", mode = "1920x1080@60", position = "0x5000", scale = 1 })'
for run in 0 1 2 3 4; do
  for build in before after; do
    python3 tools/benchmark/startup/run.py out $build ./youtfast-$build home warm 1 start=$run
  done
done
python3 tools/benchmark/startup/summarize.py out
hyprctl output remove YTBENCH
```

Add `evict` after the run count for the files-out-of-memory case.
