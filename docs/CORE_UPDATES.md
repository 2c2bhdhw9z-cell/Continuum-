# Have any of the emulators been updated?

Checked automatically, weekly. **Last checked: 07 December 2026, 20:16 UTC.**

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

## 22 of 32 have newer code available

Built here. "New changes" counts every commit the author has made since our locked
version. A big number is not automatically important — it can be one real fix among a
hundred tidy-ups.

| Console | New changes since ours | Newest change | Our patches still fit | Our locked version |
| --- | --- | --- | --- | --- |
| **NES** | 26 | 2026-11-22 | — | `ac0d00a7` |
| **NES and SNES, Mesen 2 with Continuum patches** | 11 | 2026-11-27 | no (mesen2) | `4c4e069f` |
| **GBA + GB/GBC** | 1 | 2026-12-02 | — | `7a12d6d4` |
| **SNES, bsnes with a Continuum patch** | 12 | 2026-11-25 | yes | `05439f96` |
| **Master System, Game Gear and SG-1000, Gearsystem with a Continuum patch** (skipped `426d4eb6` on 16 October 2026: only the desktop app and the file-based save code changed; the emulator Continuum builds is the same; newer code since) | 103 | 2026-12-07 | yes | `4a801d22` |
| **Mega Drive, Sega CD and 32X, BlastEm with a Continuum patch** (skipped `2230addc` on 27 October 2026: only its makers' web-browser build changed (a new build job, and two network functions renamed for it, which Continuum never uses); the emulator Continuum builds runs the same code; newer code since) | 5 | 2026-11-25 | no (blastem) | `ab743653` |
| **PS1, interpreter only** | 64 | 2026-12-07 | yes | `c8816799` |
| **PlayStation, Beetle PSX HW (Vulkan) — step 4 proof core** (skipped `e57860d8` on 12 October 2026: 3-7% slower on the software renderer the app uses; newer code since) | 205 | 2026-12-07 | — | `5ec9909f` |
| **Nintendo DS, software renderer** | 10 | 2026-11-15 | — | `66b5d263` |
| **TurboGrafx-16 / PC Engine, software renderer** (skipped `4eee99c4` on 27 October 2026: only the Spanish and Swedish translations of its settings changed, and Continuum always shows them in English; the emulator Continuum builds is the same; newer code since) | 4 | 2026-11-27 | — | `3f946f27` |
| **Nintendo 64, software rasteriser and interpreter** | 565 | 2026-12-06 | no (parallel_n64, parallel_n64_jit) | `a8280501` |
| **Nintendo 3DS, Vulkan, interpreter CPU (no JIT)** | 121 | 2026-12-06 | no (azahar) | `6daa07ab` |
| **PSP, Vulkan, IR interpreter (no JIT, no dynarec)** | 2448 | 2026-12-07 | no (ppsspp) | `a838053e` |
| **Dreamcast, interpreter only (TARGET_NO_REC), optional** | 53 | 2026-12-06 | yes | `80471d57` |

Downloaded. The buildbot's build is a different file from ours; that alone does not say
what changed in it.

| Console | What the buildbot has | Our locked build |
| --- | --- | --- |
| **PC Engine CD** | newer build (`805db202`) | `aa2f4dd3` |
| **Amiga** (skipped `49ef1cd2` on 27 October 2026: same code as ours (5.3.1, 7387937); only rebuilt by the buildbot; newer code since) | newer build (`cc4d6115`) | `6b07a207` |
| **Commodore 64** | newer build (`6cee8f83`) | `4aa92357` |
| **DOS** | newer build (`ee17e574`) | `26d8a1c0` |
| **DOOM** (skipped `b5bed4d7` on 28 October 2026: turns the default sound and music volume to max, so DOOM’s sound clips; newer code since) | newer build (`4f6329dd`) | `e7d16803` |
| **Atari Jaguar** (skipped `024c4337` on 12 October 2026: about 13% slower; newer code since) | newer build (`80a10562`) | `00356c5c` |
| **Virtual Boy** (skipped `2ee0c2c8` on 12 October 2026: about 19% slower; newer code since) | newer build (`4bb38d9c`) | `929bf667` |
| **Saturn Beetle** | newer build (`74027b7f`) | `43b790bd` |

The newest changes, as their authors describe them:

- **NES**
  - sound: high-quality channels add each span between wave steps at once
  - sound: keep the high-quality filter history in savestates
  - ntsc: SSE2 and NEON blitter, bit-exact with the scalar one
  - x6502: a cycle only advances timestamp
  - ntsc: include the intrinsics header before restrict is defined
- **NES and SNES, Mesen 2 with Continuum patches**
  - add RAW palette
  - raw palette fixes, add cropping options
  - fix CPU-gobbling filter behavior
  - libretro: add switch 2 (libounce) build (#15)
  - bring back per-subcore directories for saves but not for configs (#14)
- **GBA + GB/GBC**
  - libretro: add Switch 2 (libounce)
- **SNES, bsnes with a Continuum patch**
  - cpu: Fix IRQ timing (snes_frame_timing_test)
  - libretro: update dynamic link in switch 2 to latest SDK
  - Fix BSD CI: Let's try a newer version of FreeBSD.
  - libretro: move libounce artifact to correct location
  - Merge remote-tracking branch 'bsnes/master'
- **Master System, Game Gear and SG-1000, Gearsystem with a Continuum patch**
  - Share make jobserver with libretro LTO link
  - Add libretro builds for Windows, macOS and Linux
  - Decode legacy ZIP entry names as code page 437
  - Complete file dialogs on the main thread
  - Handle empty and inline file dialog cancels
- **Mega Drive, Sega CD and 32X, BlastEm with a Continuum patch**
  - ci: Add the Emscripten build to Gitlab CI (#84)
  - libretro: build the emscripten core as a static archive
  - libretro: save RAM in the Genesis Plus GX layout, converting old saves (#86)
  - libretro: load, format and save Sega CD backup RAM (#87)
  - libretro: Sega CD backup RAM options as in Genesis Plus GX (#88)
- **PS1, interpreter only**
  - libretro: save states: do not skip a memory block that sits at address 0
  - tests: cdrom: Pause resent during a SeekL until it is accepted
  - cdrom: fix seek getting stuck
  - cdrom: lessen effects of reset/init
  - Merge branch 'master' (Dec 07 2026) into libretro
- **PlayStation, Beetle PSX HW (Vulkan) — step 4 proof core**
  - Patch Manager: Graphics Enhancements for Ridge Racer Revolution (SLUS-00214)
  - Patch Manager: a picture is drawn in an overlay, not in VRAM
  - Patch Manager: the dynarec stops at a hook where it does without it
  - Patch Manager: the dynarec does not stop for a device access at the scan's line 
  - Patch Manager: the dynarec takes an interrupt where the console's GPU event is p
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
  - Killer Instinct Gold's FPS Unlock: the sound steps 60 times a second
  - Patch Manager: parts, and Killer Instinct Gold's Code Optimizations
  - Killer Instinct Gold's FPS Unlock: nothing is shown later than the game shows it
  - Killer Instinct Gold's FPS Unlock: a fight begun between two vertical blanks is 
  - Killer Instinct Gold's FPS Unlock: the menus run at the game's rate; savestates 
- **Nintendo 3DS, Vulkan, interpreter CPU (no JIT)**
  - fix mutex on emu_window_gl.cpp (#2939)
  - core: am: Fix some CIA related issues (#2941)
  - renderer_vulkan: Pass NULL_SAMPLER_ID when binding disabled texture units (#2933
  - renderer_vulkan: Unpack depth-stencil uploads in cached RAM instead of staging m
  - core: ipc: Replace asserts with proper erros and other fixes (#2961)
- **PSP, Vulkan, IR interpreter (no JIT, no dynarec)**
  - Update tr_TR.ini
  - Update tr_TR.ini
  - Merge pull request #23283 from NoobSolid26/patch-1
  - Improvements to Turkish translation (#23284)
  - Switch 2: include kaihen.h before CommonTypes.h (#23287)
- **Dreamcast, interpreter only (TARGET_NO_REC), optional**
  - ci: fix macOS
  - Add www.flyca.st link in README.md
  - Another website link
  - Fetch translations & Recreate libretro_core_options_intl.h
  - libretro: Nintendo Switch 2 (libounce) build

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
| Saturn | downloaded | `0f4c457f` |

