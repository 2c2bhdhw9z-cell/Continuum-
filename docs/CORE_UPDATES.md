# Have any of the emulators been updated?

Checked automatically, weekly. **Last checked: 21 December 2026, 16:20 UTC.**

Written by `scripts/check-core-updates.sh`. Do not edit by hand; it is overwritten.

## What this page is, and is not

Each emulator in Continuum is locked to one exact version. That is deliberate: if the build
took whatever was newest, somebody else's change overnight could break the app with nothing
on this side having changed. The cost is that nothing announces when an emulator has
genuinely improved. This page is that announcement.

It covers every emulator: the ones built here from their author's code, and the ones
downloaded ready-made from the libretro buildbot. For the ones built here it also checks
whether our own patches still fit the author's newest code, so taking an update would not
start with a broken build.

**Nothing here has been taken.** Reading this page changes nothing about the app. Moving a
core to a newer version is a deliberate edit to `scripts/build-core.sh` (or
`scripts/fetch-buildbot-cores.sh` for a downloaded one), then a build, then a test on a
phone. A number in the tables below is an invitation to look, not a problem.

## 23 of 32 have newer code available

Built here. "New changes" counts every commit the author has made since our locked
version. A big number is not automatically important — it can be one real fix among a
hundred tidy-ups.

| Console | New changes since ours | Newest change | Our patches still fit | Our locked version |
| --- | --- | --- | --- | --- |
| **NES** | 26 | 2026-11-22 | — | `ac0d00a7` |
| **NES and SNES, Mesen 2 with Continuum patches** | 22 | 2026-12-20 | no (mesen2) | `4c4e069f` |
| **GBA + GB/GBC** | 3 | 2026-12-08 | — | `7a12d6d4` |
| **SNES, bsnes with a Continuum patch** | 12 | 2026-11-25 | yes | `05439f96` |
| **Master System, Game Gear and SG-1000, Gearsystem with a Continuum patch** (skipped `426d4eb6` on 16 October 2026: only the desktop app and the file-based save code changed; the emulator Continuum builds is the same; newer code since) | 132 | 2026-12-20 | yes | `4a801d22` |
| **Mega Drive, Sega CD and 32X, BlastEm with a Continuum patch** (skipped `2230addc` on 27 October 2026: only its makers' web-browser build changed (a new build job, and two network functions renamed for it, which Continuum never uses); the emulator Continuum builds runs the same code; newer code since) | 6 | 2026-12-10 | no (blastem) | `ab743653` |
| **PS1, interpreter only** | 65 | 2026-12-14 | yes | `c8816799` |
| **PlayStation, Beetle PSX HW (Vulkan) — step 4 proof core** (skipped `e57860d8` on 12 October 2026: 3-7% slower on the software renderer the app uses; newer code since) | 529 | 2026-12-20 | — | `5ec9909f` |
| **Nintendo DS, software renderer** | 10 | 2026-11-15 | — | `66b5d263` |
| **TurboGrafx-16 / PC Engine, software renderer** (skipped `4eee99c4` on 27 October 2026: only the Spanish and Swedish translations of its settings changed, and Continuum always shows them in English; the emulator Continuum builds is the same; newer code since) | 4 | 2026-11-27 | — | `3f946f27` |
| **Nintendo 64, software rasteriser and interpreter** | 589 | 2026-12-10 | no (parallel_n64, parallel_n64_jit) | `a8280501` |
| **Nintendo 3DS, Vulkan, interpreter CPU (no JIT)** | 161 | 2026-12-21 | no (azahar) | `6daa07ab` |
| **PSP, Vulkan, IR interpreter (no JIT, no dynarec)** | 3044 | 2026-12-21 | no (ppsspp) | `a838053e` |
| **Dreamcast, interpreter only (TARGET_NO_REC), optional** | 58 | 2026-12-19 | yes | `80471d57` |

Downloaded. The buildbot's build is a different file from ours; that alone does not say
what changed in it.

| Console | What the buildbot has | Our locked build |
| --- | --- | --- |
| **PC Engine CD** | newer build (`805db202`) | `aa2f4dd3` |
| **Amiga** (skipped `49ef1cd2` on 27 October 2026: same code as ours (5.3.1, 7387937); only rebuilt by the buildbot; newer code since) | newer build (`515bcb3f`) | `6b07a207` |
| **Commodore 64** | newer build (`81de8fa6`) | `4aa92357` |
| **DOS** | newer build (`ee17e574`) | `26d8a1c0` |
| **DOOM** (skipped `b5bed4d7` on 28 October 2026: turns the default sound and music volume to max, so DOOM’s sound clips; newer code since) | newer build (`4f6329dd`) | `e7d16803` |
| **Atari Jaguar** (skipped `024c4337` on 12 October 2026: about 13% slower; newer code since) | newer build (`e338080d`) | `00356c5c` |
| **Virtual Boy** (skipped `2ee0c2c8` on 12 October 2026: about 19% slower; newer code since) | newer build (`4bb38d9c`) | `929bf667` |
| **Saturn** | newer build (`32746d18`) | `0f4c457f` |
| **Saturn Beetle** | newer build (`0b7b6c4d`) | `43b790bd` |

The newest changes, as their authors describe them:

- **NES**
  - sound: high-quality channels add each span between wave steps at once
  - sound: keep the high-quality filter history in savestates
  - ntsc: SSE2 and NEON blitter, bit-exact with the scalar one
  - x6502: a cycle only advances timestamp
  - ntsc: include the intrinsics header before restrict is defined
- **NES and SNES, Mesen 2 with Continuum patches**
  - libretro: don't override SNES high-res blend mode on load
  - libretro: report NES system RAM size
  - libretro: crop 8 lines top and bottom on NES by default
  - libretro: default the sample rate to the frontend's output rate
  - Merge pull request #16 from paperweightorder/libretro-overscan-aspect-cheats
- **GBA + GB/GBC**
  - libretro: add Switch 2 (libounce)
  - fix(gba/audio): rescale the FIFO DMA source offset to 32-bit width
  - Merge pull request #342 from hunterk/master
- **SNES, bsnes with a Continuum patch**
  - cpu: Fix IRQ timing (snes_frame_timing_test)
  - libretro: update dynamic link in switch 2 to latest SDK
  - Fix BSD CI: Let's try a newer version of FreeBSD.
  - libretro: move libounce artifact to correct location
  - Merge remote-tracking branch 'bsnes/master'
- **Master System, Game Gear and SG-1000, Gearsystem with a Continuum patch**
  - Bump version to 3.9.28
  - Isolate build objects and track header and flag changes
  - Show effective addresses in the disassembler
  - Improve symbol navigation in the debugger
  - Open debugger entry dialogs near the pointer
- **Mega Drive, Sega CD and 32X, BlastEm with a Continuum patch**
  - libretro: build the emscripten core as a static archive
  - libretro: save RAM in the Genesis Plus GX layout, converting old saves (#86)
  - libretro: load, format and save Sega CD backup RAM (#87)
  - libretro: Sega CD backup RAM options as in Genesis Plus GX (#88)
  - libretro: disc swap for the Sega CD (disk control interface, m3u playlists, the 
- **PS1, interpreter only**
  - tests: cdrom: Pause resent during a SeekL until it is accepted
  - cdrom: fix seek getting stuck
  - cdrom: lessen effects of reset/init
  - Merge branch 'master' (Dec 07 2026) into libretro
  - cheats: DuckStation 90/A7 code types, code patches reach the dynarec
- **PlayStation, Beetle PSX HW (Vulkan) — step 4 proof core**
  - Ridge Racer: FPS Unlock: what rolls by the race's time turns every field
  - FF7 Fort Condor: FPS Unlock makes its pictures, a field sooner
  - Ridge Racer: README: the widescreen culling read in the code
  - FF7 battle: FPS Unlock's 3D three fields sooner, the target hand in every pictur
  - FF7 battle: FPS Unlock's pictures a present sooner again after a late frame
- **Nintendo DS, software renderer**
  - ci: bundle Windows runtime dependencies
  - ci: install the Qt 5 deployment tools
  - ci: skip optional Qt OpenGL runtime deployment
  - Merge pull request #220 from libretro/codex/fix-build-ci
  - Merge pull request #219 from sunlollyking/load-from-path
- **TurboGrafx-16 / PC Engine, software renderer**
  - Fetch translations & Recreate libretro_core_options_intl.h
  - Fetch translations & Recreate libretro_core_options_intl.h
  - Fetch translations & Recreate libretro_core_options_intl.h
  - Fetch translations & Recreate libretro_core_options_intl.h
- **Nintendo 64, software rasteriser and interpreter**
  - Super Mario 64: Code Optimizations runs two more matrix routines faster
  - Super Mario 64: Code Optimizations runs four more drawing routines faster
  - parallel-RDP binning: sign-extend the start X in the 64-bit edge interpolation
  - parallel-RDP: rebuild the binning fallbacks with the bank's tool, test edges fro
  - parallel-RDP queue: store each primitive's attributes and derived setup once
- **Nintendo 3DS, Vulkan, interpreter CPU (no JIT)**
  - libretro: support the new video views API (#2718)
  - android: allow user to select and copy game info (#2800)
  - renderer_software: Fix a depth buffer edge case and a threading issue (#2802)
  - video_core: Implement multi-sampled texture uploads (#2824)
  - android: Cache the resolved user directory (#2839)
- **PSP, Vulkan, IR interpreter (no JIT, no dynarec)**
  - GPU: Use one version number for the GL, Vulkan and Metal shader caches
  - Reporting: Send the ad hoc state with crash reports
  - Merge pull request #23580 from hrydgard/unify-shader-cache-version
  - Merge pull request #23581 from hrydgard/crash-report-adhoc-state
  - Merge pull request #23579 from hrydgard/coretiming-overdue-report
- **Dreamcast, interpreter only (TARGET_NO_REC), optional**
  - dx11 oit: don't call super::resize() when rendering to texture
  - libretro: pace threaded rendering by vblank with Vblank Pacing
  - Fetch translations & Recreate libretro_core_options_intl.h
  - android: get rid of delayed stopping in !threaded mode
  - Fetch translations & Recreate libretro_core_options_intl.h

## Already on the newest code

| Console | Comes from | Our locked version |
| --- | --- | --- |
| Atari 2600, software renderer | built here | `ba52c43b` |
| Symbian / N-Gage, Continuum Symbian on EKA2L1 (dyncom interpreter, no JIT), optional | built here | `661031f9` |
| WonderSwan | downloaded | `0f3a7249` |
| Neo Geo Pocket | downloaded | `0d9932e1` |
| SuperGrafx | downloaded | `19e3804e` |
| Atari Lynx | downloaded | `b2d2c86e` |
| Atari 7800 | downloaded | `69ff2105` |
| Atari 5200 | downloaded | `3c166167` |
| Pokemon Mini | downloaded | `ea44fd3e` |

