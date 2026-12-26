// Continuum, the Phase 5 Step 2 host app.
//
// Step 10 proved the chain with a stub: the C++ libretro wrapper rendered a rotating colour,
// the Rust engine drove it and composited, and this presented the result on a CAMetalLayer.
// Step 2 swaps that stub for the first real libretro core, PCSX ReARMed (PS1), through the
// same software frame path. If the HUD is counting frames, the loader, the pixel-format
// negotiation and the audio pipeline are all working against a real core.
//
// The stub set SET_SUPPORT_NO_GAME and happily booted with empty content, so the host used
// to declare, load and launch straight from the attach callback. PCSX ReARMed does not: it
// declares need_fullpath and hard-rejects a NULL/empty info->path with
// "retro_load_game rejected the content". So the host does not auto-boot. The surface attach
// only makes the core resident (declare + load); the actual launch waits for the user to
// choose a game, and then hands the core that game's real absolute path.
//
// IMPORT AND COPY, NOT STREAM IN PLACE. This is the architecture that replaced a chain of
// on-device failures, and the reasons matter because they are exactly the dead ends not to
// walk back into:
//
//   * Earlier builds picked a FOLDER through UIDocumentPickerViewController and held a
//     folder-level security scope for the whole session, so the C++ core could fopen a .cue
//     plus its sibling .bin tracks where they lay. On device that failed over and over: the
//     folder pick came back cancelled, or the pick callback never arrived at all.
//   * Security-scoped streaming from outside the app sandbox is simply too fragile on modern
//     iOS to ship. Every read depends on a grant that can be refused, and when it is refused
//     the C++ side just sees a failed fopen.
//   * Asking a user to hand-move folders around in the Files app is not a release-grade
//     experience in the first place.
//
// So the host now behaves the way Delta and Provenance do. The user picks FILES, multi-select,
// so a .cue and every .bin track it names come in together. The app copies them permanently
// into its own Documents directory. Games are launched from there, and inside our own sandbox
// there is no security scope to be denied: the core opens the .cue and each adjacent .bin with
// a plain fopen. A Library view lists what has been imported, which is also the only place the
// launch decision is made now.
//
// MANY CORES, ONE APP, ONE LOADED AT A TIME. The .ipa carries every core in `CoreCatalog.all`:
// the required ones built from source (IOS_CORES in scripts/build-core.sh), and the optional
// ones that may be missing from a good build (flycast from source, the rest prebuilt from the
// libretro buildbot by scripts/fetch-buildbot-cores.sh). All of them are declared to the engine
// when the surface attaches, because declaring is metadata only and loads no code, and then
// exactly one of them is loaded: the one the tapped game needs, chosen through the single
// routing table in `CoreCatalog.routeTable` (resolver first; see `CoreCatalog.route(forPath:)`).
// That is the whole multi-system story, and the two rules that keep it working are that the
// routing table has exactly one copy and that `engine.coreState` is the only thing ever asked
// whether a core is resident.

import Combine
import QuartzCore
import SwiftUI
import UIKit
import UniformTypeIdentifiers

@main
struct ContinuumApp: App {
    /// Answers the orientation lock (SkinFunctions.swift). SwiftUI allows one app delegate, so
    /// anything else that needs one adds its methods to `ContinuumAppDelegate`.
    @UIApplicationDelegateAdaptor(ContinuumAppDelegate.self) private var appDelegate

    init() {
        // Apple's performance HUD switch: the launch-time half (see AppleOverlay.swift).
        AppleOverlay.syncLaunchDefault()
    }

    var body: some Scene {
        WindowGroup {
            // Light or dark is chosen inside `RootView`, which owns the setting (Settings,
            // APPEARANCE). Dark stays the default, and the game's own screen stays black in both:
            // a light letterbox around a dark game is glare rather than design.
            RootView()
                .statusBarHidden(true)
                .ignoresSafeArea()
        }
    }
}

// MARK: - What the picker handed back

/// A `Sendable` snapshot of the file picker's result.
///
/// `UIDocumentPickerDelegate`'s methods carry no actor isolation that the compiler can see, so
/// what they receive has to cross a hop to reach the `@MainActor` engine host. Only Sendable
/// data travels: any failure is flattened to its finished HUD line right where it is received,
/// because `any Error` is not `Sendable`. `URL` is `Sendable`, so the picked URLs pass through
/// untouched, which is what lets the delegate hand the whole multi-file selection to the main
/// actor unchanged and in order.
struct PickerOutcome: Sendable {
    /// Exactly what the picker returned, in order. Empty when the picker failed.
    let urls: [URL]
    /// Nil on success. On failure this is the HUD line, already built.
    let failureText: String?
}

// MARK: - The cores this build ships

/// One libretro core in the bundle, as declared to the engine before anything is loaded.
///
/// THE NUMBERS BELOW ARE PRE-LOAD HINTS, AND THAT IS NOT A DEFECT TO CORRECT LATER.
/// `declareCore` sizes an initial GPU texture from the geometry so the first frame has
/// somewhere to land, and then `sync_descriptor_from_core` overwrites geometry, fps and sample
/// rate from `retro_get_system_av_info` the instant the core loads. The pixel format is
/// renegotiated through `SET_PIXEL_FORMAT` inside `retro_load_game`, and native_core.rs reports
/// whatever the core actually chose. So the two fields that have to be exactly right are
/// `coreId` and `library`: everything else is superseded by the core itself, one call later.
///
/// `pixelFormat` is the BRIDGE's numbering, not libretro's: 0 = RGB565, 1 = XRGB8888,
/// 2 = RGBA8888, matching `PixelFormat::as_u32` in the Rust engine and the `pixel_format`
/// field on `CoreDeclaration`. Do not "fix" these into libretro's RETRO_PIXEL_FORMAT_* values,
/// which number the same three formats differently.
struct CoreSpec: Sendable {
    /// The registry id, and the string every HUD line names so a routing mistake is visible.
    let coreId: String
    let displayName: String
    /// The systems this core claims, as `GameSystem` raw values. The engine registry answers
    /// "which cores can run this system" from these, so they have to agree with the routes in
    /// `CoreCatalog.defaultCoreBySystem` and `CoreCatalog.routeTable`.
    let systems: [String]
    /// The dylib in Frameworks/, dlopened at runtime.
    ///
    /// MUST match the canonical filename scripts/build-core.sh stages, byte for byte.
    /// `scripts/build-core.sh ios-names` prints that list, project.yml embeds it,
    /// package-ipa.sh falls back to it and .github/workflows/ios.yml asserts it. A single
    /// wrong character here reads on the HUD as a core missing from a bundle it is in.
    let library: String
    let width: UInt32
    let height: UInt32
    let maxWidth: UInt32
    let maxHeight: UInt32
    let aspectRatio: Float
    let fps: Double
    let sampleRate: UInt32
    let pixelFormat: UInt32
    /// Higher wins in the engine registry when two cores claim the same system (NES/FDS,
    /// PlayStation and Saturn all have two). The app's launch path does not rely on it:
    /// it picks the core through `CoreCatalog.core(for:)`, from the route and the Settings choice.
    let priority: Int32
    /// BIOS filenames this core looks for in the system directory, most useful first. Empty
    /// for a core that needs none. Never
    /// bundled: shipping a console BIOS is a copyright violation.
    let biosNames: [String]
    /// True when this core cannot boot ANY game without one of `biosNames` (Beetle Saturn).
    /// False, the default, for a core that falls back to a built-in replacement when the file is
    /// absent (PCSX ReARMed's HLE, Handy, a5200, Yabause, Flycast). Only changes the HUD wording;
    /// the launch gate is `CoreCatalog.requiredFirmware`, which is per system.
    var biosRequired: Bool = false
}

/// Every core, and THE extension-to-core routing table.
///
/// Top level rather than nested privately inside `EngineHost` because the Library rows read the
/// same routing table the launch path does. A second copy of that mapping is precisely the bug
/// this type exists to prevent: it would stay invisible until a .sms opened on the wrong core.
enum CoreCatalog {
    /// NES. Note for anyone reading a device log: the iOS makefile for this core forces
    /// WANT_32BPP, so on device it negotiates XRGB8888 even though it is declared RGB565 here
    /// (the core's default elsewhere). The negotiation inside `retro_load_game` settles it and
    /// the renderer converts either, so this is correct rather than a mismatch to fix.
    static let fceumm = CoreSpec(
        coreId: "fceumm",
        displayName: "FCEUmm (NES)",
        // "fds" as well as "nes", because this core declares `fds` in its own valid_extensions and
        // the Disk System is routed to it. The engine uses this list to answer "which cores can run
        // this system", so omitting it would leave a system the app routes here unclaimed by any
        // core as far as the engine is concerned.
        systems: ["nes", "fds"],
        library: "fceumm_libretro_ios.dylib",
        width: 256, height: 240,
        maxWidth: 256, maxHeight: 240,
        aspectRatio: 1.2195,
        fps: 60.0988,
        sampleRate: 48000,
        pixelFormat: 0,
        priority: 100,
        biosNames: []
    )

    /// NES and Famicom Disk System on Mesen 2 (libretro/MesenCE, built here by scripts/build-core.sh
    /// with Continuum's patches: the app keeps the in-game save, and achievements, cheats and RAM
    /// search reach its memory). The DEFAULT NES core since build 153 because it is far more
    /// accurate: AccuracyCoin.nes, run headless on the Linux build of the same core,
    /// passes 142 of 146 tests, against 86 of 146 for FCEUmm on the owner's phone. No JIT.
    /// Also the SECOND SNES core (bsnes stays the default): the SNES patch gives SNES games the
    /// same three things (the app keeps the `.srm`, the same file bsnes keeps; work RAM for RAM
    /// search and achievements; typed Game Genie and Pro Action Replay codes). On the Linux build
    /// it ran SNES homebrew at about 60-70% of bsnes's speed with the fast paths the app gives
    /// bsnes, and about twice as fast as bsnes's accurate ones. The same dylib carries other
    /// systems too; only NES, FDS and SNES are routed to it. Its save states are its own: the app
    /// already refuses a state written by another core (FCEUmm, bsnes). The max geometry is the
    /// SNES's hi-res picture, which the core itself reports as 512x480.
    static let mesen2 = CoreSpec(
        coreId: "mesen2",
        displayName: "Mesen (NES, SNES)",
        systems: ["nes", "fds", "snes"],
        library: "mesen2_libretro_ios.dylib",
        width: 256, height: 240,
        maxWidth: 512, maxHeight: 480,
        aspectRatio: 1.2195,
        fps: 60.0988,
        sampleRate: 48000,
        pixelFormat: 1,
        priority: 90,
        biosNames: []
    )

    /// SNES on bsnes (libretro/bsnes-libretro, built here with Continuum's patch: the app keeps
    /// the battery save, and achievements and RAM search read work RAM). The max geometry is its
    /// hi-res worst case. 48 kHz, XRGB8888. The chip files a few Japan-only games need (DSP-3,
    /// ST011, ST018) can be installed; see `extraFirmwareNames`.
    static let bsnes = CoreSpec(
        coreId: "bsnes",
        displayName: "bsnes (SNES)",
        systems: ["snes"],
        library: "bsnes_libretro_ios.dylib",
        width: 256, height: 224,
        maxWidth: 2048, maxHeight: 1920,
        aspectRatio: 4.0 / 3.0,
        fps: 60.0988,
        sampleRate: 48000,
        pixelFormat: 1,
        priority: 100,
        biosNames: []
    )

    /// GBA plus GB/GBC. 65536 Hz is not a typo: mGBA reports 2^16, and the resampler in the
    /// engine is what turns that into the device's rate.
    static let mgba = CoreSpec(
        coreId: "mgba",
        displayName: "mGBA (GBA, GB, GBC)",
        systems: ["gba", "gb", "gbc"],
        library: "mgba_libretro_ios.dylib",
        width: 240, height: 160,
        maxWidth: 240, maxHeight: 160,
        aspectRatio: 1.5,
        fps: 59.7275,
        sampleRate: 65536,
        pixelFormat: 0,
        priority: 100,
        biosNames: []
    )

    /// Master System, Game Gear and SG-1000 on Gearsystem (built here with Continuum's patch,
    /// which publishes the SG-1000's memory for achievements). The core picks the machine from the
    /// content extension, which is why the launch hands the real filename through.
    static let gearsystem = CoreSpec(
        coreId: "gearsystem",
        displayName: "Gearsystem (Master System, Game Gear, SG-1000)",
        systems: ["sms", "gg", "sg1000"],
        library: "gearsystem_libretro_ios.dylib",
        width: 256, height: 192,
        maxWidth: 320, maxHeight: 288,
        aspectRatio: 4.0 / 3.0,
        fps: 59.9227,
        sampleRate: 44100,
        pixelFormat: 0,
        priority: 100,
        biosNames: []
    )

    /// Mega Drive, Sega CD and 32X on BlastEm (built here with Continuum's patch, which exposes
    /// the Sega CD and 32X memory and the Sega CD's backup RAM). Interpreter only on iPhone. The
    /// Sega CD needs a BIOS (`requiredFirmware`); the 32X starts on Continuum's own start-up code,
    /// or on the player's two files when both are there (`optionalFirmware`). The discs are shared
    /// formats, reached through `systemResolver`. Its buttons are translated in the engine
    /// (crates/emulator-bridge/src/input/core_layout.rs), so the pads send what they always did.
    static let blastem = CoreSpec(
        coreId: "blastem",
        displayName: "BlastEm (Mega Drive, Sega CD, 32X)",
        systems: ["genesis", "segacd", "sega32x"],
        library: "blastem_libretro_ios.dylib",
        width: 320, height: 224,
        maxWidth: 352, maxHeight: 480,
        aspectRatio: 4.0 / 3.0,
        fps: 59.9227,
        sampleRate: 53267,
        pixelFormat: 1,
        priority: 100,
        biosNames: []
    )

    /// PS1, and the first real core this app ever loaded. Values unchanged from the build that
    /// worked: native 320x240, a framebuffer that widens to 640x480 and, with interlace and
    /// overscan, to about 700x576. A real BIOS in the system dir raises compatibility, and
    /// without one PCSX ReARMed falls back to HLE and still boots, which is why a missing BIOS
    /// is a HUD note rather than an error.
    static let pcsxReARMed = CoreSpec(
        coreId: "pcsx_rearmed",
        displayName: "PCSX ReARMed (PS1)",
        systems: ["ps1"],
        library: "pcsx_rearmed_libretro_ios.dylib",
        width: 320, height: 240,
        maxWidth: 700, maxHeight: 576,
        aspectRatio: 4.0 / 3.0,
        fps: 59.94,
        sampleRate: 44100,
        pixelFormat: 0,
        priority: 0,
        biosNames: ["scph1001.bin", "scph5501.bin", "scph7001.bin",
                    "scph1000.bin", "scph5500.bin", "scph5502.bin"]
    )

    /// Beetle PSX HW — step 4 SET_HW_RENDER Vulkan proof core.
    ///
    /// Soft PCSX ReARMed stays the default PlayStation route. This dylib ships in the IPA so a
    /// Mac/CI build can exercise the Vulkan HW path; Settings → PlayStation core switches
    /// launches here. Its own BIOS names, not PCSX's (see `biosNames` below), and no BIOS file is
    /// required: with none installed it boots its own built-in OpenBIOS, so a launch is never
    /// gated on one. Geometry seed matches the soft path; the HW renderer will renegotiate
    /// through SET_HW_RENDER once the MoltenVK context is live on device.
    ///
    /// Priority lower than everyday soft cores on purpose: registry order must not steal PS1
    /// from PCSX when no Settings override is set. File extensions still route to pcsx_rearmed.
    static let mednafenPsxHw = CoreSpec(
        coreId: "mednafen_psx_hw",
        displayName: "Beetle PSX HW (Vulkan)",
        systems: ["ps1"],
        library: "mednafen_psx_hw_libretro_ios.dylib",
        width: 320, height: 240,
        maxWidth: 700, maxHeight: 576,
        aspectRatio: 4.0 / 3.0,
        fps: 59.94,
        sampleRate: 44100,
        pixelFormat: 0,
        priority: -10,
        // Exactly the names Beetle reads at the pinned commit (libretro.c:596-645), per disc
        // region: scph5500 (Japan), scph5501/5503/7003 (USA), scph5502/5552 (Europe).
        // scph1001, scph7001 and scph1000 are PCSX ReARMed names Beetle never opens.
        biosNames: ["scph5501.bin", "scph5500.bin", "scph5502.bin",
                    "scph5503.bin", "scph7003.bin", "scph5552.bin"]
    )

    /// Nintendo DS, and the first system to arrive without any hardware-render work.
    ///
    /// THE FRAMEBUFFER IS BOTH SCREENS. melonDS emits 256x384, which is the two 256x192 screens
    /// already stacked top over bottom in one texture, so the existing composite draws them
    /// correctly with no change: the aspect ratio below is that whole stacked image, 2:3, not one
    /// screen's 4:3. Getting that wrong would letterbox the pair into the shape of a single screen
    /// and squash both.
    ///
    /// Software rendered on iOS, which is why this core is here at all. The plan in
    /// .kiro/notes/docs/SET_HW_RENDER_DESIGN.md put the DS behind ANGLE because melonDS HAS an OpenGL
    /// renderer, and its makefile never enables it for iOS: `HAVE_OPENGL := 0` is the default and
    /// only the unix block changes it. So the DS reaches the same pixel path the other five use.
    ///
    /// BIOS is the open question rather than graphics. melonDS traditionally wants bios7.bin,
    /// bios9.bin and firmware.bin, and newer builds can boot without them. The names are declared
    /// so the Settings BIOS row looks for them and reports what it finds, which is how a missing
    /// file becomes a readable note instead of a silent failure to boot.
    static let melonDS = CoreSpec(
        coreId: "melonds",
        displayName: "melonDS (Nintendo DS)",
        systems: ["ds"],
        library: "melonds_libretro_ios.dylib",
        width: 256, height: 384,
        maxWidth: 256, maxHeight: 384,
        aspectRatio: 256.0 / 384.0,
        fps: 59.8261,
        sampleRate: 32823,
        pixelFormat: 0,
        priority: 0,
        biosNames: ["bios7.bin", "bios9.bin", "firmware.bin"]
    )

    /// The TurboGrafx-16, on the lighter of mednafen's two PC Engine cores.
    ///
    /// "Fast" rather than the full Beetle PCE on purpose. Both play HuCard games identically as far
    /// as this app is concerned; the full core adds PC Engine CD and SuperGrafx, and CD needs a
    /// system card BIOS that cannot ship. So this covers exactly the part of the library that works
    /// with no files from the user.
    ///
    /// Every number here is from the core's own header: `MEDNAFEN_CORE_GEOMETRY_*`,
    /// `MEDNAFEN_CORE_TIMING_FPS` 59.82, a hardcoded 44100 sample rate, and RGB565, which is
    /// pixelFormat 0 in this app's encoding rather than libretro's. The 512 max width is real: the
    /// PC Engine can switch horizontal resolution mid-frame.
    static let mednafenPceFast = CoreSpec(
        coreId: "mednafen_pce_fast",
        displayName: "Beetle PCE Fast (TurboGrafx-16)",
        systems: ["tg16"],
        library: "mednafen_pce_fast_libretro_ios.dylib",
        width: 256, height: 243,
        maxWidth: 512, maxHeight: 243,
        aspectRatio: 6.0 / 5.0,
        fps: 59.82,
        sampleRate: 44100,
        pixelFormat: 0,
        priority: 0,
        biosNames: []
    )

    /// The Atari 2600, on the current upstream Stella.
    ///
    /// THE FIRST CORE IN THIS APP THAT NEEDS THE ROM IN MEMORY. Stella declares `need_fullpath`
    /// false and then `memcpy`s from `retro_game_info::data` with no path fallback, so the host's
    /// habit of handing every core a path and no bytes would have given it a zero-byte ROM. The
    /// engine now reads the file for any core that declares it wants bytes; see
    /// `NativeLibretroCore::load_content`.
    ///
    /// Geometry is from the core: 160 wide before its NTSC filter, and `AtariNTSC::outWidth(160)`
    /// = ((159 / 2) + 1) * 7 + 8 = 568 after it, which is the real maximum and has to be declared
    /// or a filtered frame would not fit. XRGB8888, which is pixelFormat 1 here. The sample rate is
    /// the core's own (262 * 76 * 60) / 38 = 31440.
    static let stella = CoreSpec(
        coreId: "stella2023",
        displayName: "Stella (Atari 2600)",
        systems: ["atari2600"],
        library: "stella2023_libretro_ios.dylib",
        width: 160, height: 210,
        maxWidth: 568, maxHeight: 312,
        aspectRatio: 4.0 / 3.0,
        fps: 60.0,
        sampleRate: 31440,
        pixelFormat: 1,
        priority: 0,
        biosNames: []
    )

    /// The Nintendo 64, on a software rasteriser and an interpreter.
    ///
    /// THE POINT OF THIS ENTRY IS THAT IT NEEDS NEITHER OF THE TWO THINGS THE N64 IS SUPPOSED TO
    /// NEED. parallel-n64's own iOS block sets `HAVE_OPENGL=0` and leaves `WITH_DYNAREC` empty, so
    /// it renders in software through the same path the other eight cores use and executes no
    /// generated code at all. No MoltenVK, and no `get-task-allow`.
    ///
    /// **It will be slow.** A software rasteriser plus an interpreter is slow on any phone, and
    /// that is the expected result rather than a fault to chase. What was in doubt was whether it
    /// runs, and this is what answers it.
    ///
    /// Geometry, aspect ratio and frame rate are ALL dynamic in this core: it sets them from the
    /// loaded ROM's region and its current resolution, and the engine re-reads them after load. The
    /// numbers here are only a seed for the first sizing, so 320x240 with a 640x480 ceiling is the
    /// honest declaration rather than a guess at one resolution. XRGB8888, which is pixelFormat 1
    /// in this app's encoding.
    static let parallelN64 = CoreSpec(
        coreId: "parallel_n64",
        displayName: "ParaLLEl N64 (software)",
        systems: ["n64"],
        library: "parallel_n64_libretro_ios.dylib",
        width: 320, height: 240,
        maxWidth: 640, maxHeight: 480,
        aspectRatio: 4.0 / 3.0,
        fps: 60.0,
        sampleRate: 48000,
        pixelFormat: 1,
        priority: 0,
        biosNames: []
    )

    /// Nintendo 3DS, on Azahar's libretro core.
    ///
    /// Picture path is Vulkan `set_image`, the only hardware hook this host accepts.
    /// Azahar's Apple build compiles OpenGL out (`ENABLE_OPENGL` is off on Apple) and
    /// leaves Vulkan on. With the graphics option left at its default of auto, the core
    /// asks `GET_PREFERRED_HW_RENDER`, this host answers Vulkan, and `retro_load_game`
    /// then calls `SET_HW_RENDER` with `RETRO_HW_CONTEXT_VULKAN`. Frames arrive as
    /// `retro_vulkan_image` with `create_info.image` filled, which is the same adopt
    /// path Beetle already uses. Do not force the Software option: that is the slow
    /// rasterizer, and it is not the picture path this row is here for.
    ///
    /// CPU and shader JIT follow the host: a Continuum patch makes Azahar's `ParseCpuOptions`
    /// use its own `CanUseJIT()` (GET_JIT_CAPABLE) under `IOS` instead of a fixed false, so
    /// dynarmic runs only when JIT is really on (crates/emulator-bridge/src/jit.rs). Otherwise
    /// the fast interpreter, exactly as before. Not device-proven: a retail cartridge often still needs the
    /// 3DS system archives in the system directory, and a missing one can look like a
    /// black screen because `SET_MESSAGE` is not shown. Decrypted `.3ds` / `.3dsx` /
    /// `.cci` / `.cxi` only.
    static let azahar = CoreSpec(
        coreId: "azahar",
        displayName: "Azahar (Nintendo 3DS)",
        systems: ["n3ds"],
        library: "azahar_libretro_ios.dylib",
        width: 400, height: 480,
        maxWidth: 800, maxHeight: 480,
        aspectRatio: 400.0 / 480.0,
        fps: 60,
        sampleRate: 32728,
        pixelFormat: 1,
        priority: 0,
        biosNames: []
    )

    /// PSP, on PPSSPP's libretro core.
    ///
    /// Without JIT the CPU is the IR interpreter: the option value "IR JIT", which
    /// `libretro.cpp` constructs as `IRJit(state, false)`, compile-to-native off. With JIT on
    /// the host answers `RETRO_ENVIRONMENT_GET_JIT_CAPABLE` yes and defaults the option to
    /// "JIT", the real recompiler, and the vertex decoder JIT follows the same answer. PPSSPP
    /// itself forces "JIT" back to the IR interpreter whenever that answer is no.
    ///
    /// Picture is Vulkan `set_image`. The host's preferred hardware context is
    /// Vulkan, and PPSSPP tries that first. Geometry here is the PSP's own
    /// 480x272; the iOS default internal resolution is 2x (960x544), and the
    /// engine re-reads geometry after load. XRGB8888 is pixelFormat 1. 44100 Hz
    /// is the core's `SAMPLERATE`. No BIOS: PPSSPP does not ask for one, and
    /// none is bundled.
    ///
    /// Not device-proven. A game on this phone is the only thing that would
    /// make this row Done.
    static let ppsspp = CoreSpec(
        coreId: "ppsspp",
        displayName: "PPSSPP (PSP)",
        systems: ["psp"],
        library: "ppsspp_libretro_ios.dylib",
        width: 480, height: 272,
        maxWidth: 960, maxHeight: 544,
        aspectRatio: 480.0 / 272.0,
        fps: 59.94,
        sampleRate: 44100,
        pixelFormat: 1,
        priority: 0,
        biosNames: []
    )

    // MARK: Wave two: the prebuilt buildbot cores, and flycast
    //
    // EVERY ONE OF THESE IS OPTIONAL IN THE .ipa (scripts/fetch-buildbot-cores.sh, and
    // IOS_OPTIONAL_CORES in scripts/build-core.sh). A core that did not arrive is simply absent
    // from Frameworks/, `declareAllCores` names it on the cores line as not in the bundle, and a
    // tap on one of its games says that dylib is missing. Nothing here changes for that case.
    //
    // The geometry, rate and pixel format below are pre-load seeds, exactly as the note on
    // `CoreSpec` says: each core reports its own through `retro_get_system_av_info` and
    // SET_PIXEL_FORMAT one call later. The library names are the buildbot's own filenames
    // (`<core>_libretro_ios.dylib`), byte for byte.

    /// WonderSwan and WonderSwan Color. 224x144, rotated to 144x224 for vertical games, so the
    /// ceiling is square. 75.47 Hz is the real refresh.
    static let mednafenWswan = CoreSpec(
        coreId: "mednafen_wswan", displayName: "Beetle WonderSwan",
        systems: ["wswan"], library: "mednafen_wswan_libretro_ios.dylib",
        width: 224, height: 144, maxWidth: 224, maxHeight: 224,
        aspectRatio: 14.0 / 9.0, fps: 75.47, sampleRate: 44100, pixelFormat: 0,
        priority: 0, biosNames: []
    )

    /// Neo Geo Pocket and Pocket Color. No BIOS: the core carries its own.
    static let mednafenNgp = CoreSpec(
        coreId: "mednafen_ngp", displayName: "Beetle NeoPop (Neo Geo Pocket)",
        systems: ["ngp"], library: "mednafen_ngp_libretro_ios.dylib",
        width: 160, height: 152, maxWidth: 160, maxHeight: 152,
        aspectRatio: 160.0 / 152.0, fps: 60.25, sampleRate: 44100, pixelFormat: 0,
        priority: 0, biosNames: []
    )

    /// PC Engine CD on the FULL Beetle PCE. HuCards stay on Beetle PCE Fast (`tg16`). CD games
    /// need a System Card; the core's default option is System Card 3, hence the name order.
    static let mednafenPce = CoreSpec(
        coreId: "mednafen_pce", displayName: "Beetle PCE (PC Engine CD)",
        systems: ["pcecd"], library: "mednafen_pce_libretro_ios.dylib",
        width: 256, height: 243, maxWidth: 512, maxHeight: 243,
        aspectRatio: 4.0 / 3.0, fps: 59.82, sampleRate: 44100, pixelFormat: 0,
        priority: 0,
        biosNames: ["syscard3.pce", "syscard2.pce", "syscard1.pce", "gexpress.pce"],
        biosRequired: true
    )

    /// SuperGrafx HuCards (.sgx). Its own core, because the Fast core does not declare sgx.
    static let mednafenSupergrafx = CoreSpec(
        coreId: "mednafen_supergrafx", displayName: "Beetle SuperGrafx",
        systems: ["sgx"], library: "mednafen_supergrafx_libretro_ios.dylib",
        width: 256, height: 243, maxWidth: 512, maxHeight: 243,
        aspectRatio: 4.0 / 3.0, fps: 59.82, sampleRate: 44100, pixelFormat: 0,
        priority: 0, biosNames: []
    )

    /// Commodore Amiga. Kickstart ROMs are optional: PUAE falls back to the built-in AROS.
    static let puae = CoreSpec(
        coreId: "puae", displayName: "PUAE (Amiga)",
        systems: ["amiga"], library: "puae_libretro_ios.dylib",
        width: 720, height: 568, maxWidth: 1440, maxHeight: 1152,
        aspectRatio: 4.0 / 3.0, fps: 50.0, sampleRate: 44100, pixelFormat: 1,
        priority: 0,
        biosNames: ["kick34005.A500", "kick40063.A600", "kick40068.A1200"]
    )

    /// Commodore 64, cycle-exact VICE. Carries its own ROMs.
    static let viceX64sc = CoreSpec(
        coreId: "vice_x64sc", displayName: "VICE x64sc (Commodore 64)",
        systems: ["c64"], library: "vice_x64sc_libretro_ios.dylib",
        width: 384, height: 272, maxWidth: 800, maxHeight: 600,
        aspectRatio: 4.0 / 3.0, fps: 50.125, sampleRate: 44100, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// DOS. The buildbot's iOS build has DISABLE_DYNAREC set in its makefile, so no JIT.
    static let dosboxPure = CoreSpec(
        coreId: "dosbox_pure", displayName: "DOSBox Pure (DOS)",
        systems: ["dos"], library: "dosbox_pure_libretro_ios.dylib",
        width: 640, height: 400, maxWidth: 1280, maxHeight: 1024,
        aspectRatio: 4.0 / 3.0, fps: 60.0, sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// DOOM engine games. Needs prboom.wad, which is GPL and IS bundled (see
    /// `CoreSupportFiles`), plus the game's own IWAD, which is the file the user taps.
    static let prboom = CoreSpec(
        coreId: "prboom", displayName: "PrBoom (DOOM)",
        systems: ["doom"], library: "prboom_libretro_ios.dylib",
        width: 320, height: 200, maxWidth: 2560, maxHeight: 1600,
        aspectRatio: 4.0 / 3.0, fps: 60.0, sampleRate: 44100, pixelFormat: 0,
        priority: 0, biosNames: []
    )

    /// Atari Jaguar. Both boot ROMs are built into this core, so nothing is needed.
    static let virtualJaguar = CoreSpec(
        coreId: "virtualjaguar", displayName: "Virtual Jaguar",
        systems: ["jaguar"], library: "virtualjaguar_libretro_ios.dylib",
        width: 320, height: 240, maxWidth: 1024, maxHeight: 768,
        aspectRatio: 4.0 / 3.0, fps: 60.0, sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// Atari Lynx. lynxboot.img is optional: Handy boots without it (`!bios_found` in its
    /// retro_load_game hands the system a built-in boot).
    static let handy = CoreSpec(
        coreId: "handy", displayName: "Handy (Atari Lynx)",
        systems: ["lynx"], library: "handy_libretro_ios.dylib",
        width: 160, height: 102, maxWidth: 160, maxHeight: 160,
        aspectRatio: 160.0 / 102.0, fps: 75.0, sampleRate: 22050, pixelFormat: 0,
        priority: 0, biosNames: ["lynxboot.img"]
    )

    /// Atari 7800. The BIOS only adds the Atari logo; ProSystem runs without it.
    static let prosystem = CoreSpec(
        coreId: "prosystem", displayName: "ProSystem (Atari 7800)",
        systems: ["atari7800"], library: "prosystem_libretro_ios.dylib",
        width: 320, height: 223, maxWidth: 320, maxHeight: 292,
        aspectRatio: 4.0 / 3.0, fps: 60.0, sampleRate: 48000, pixelFormat: 0,
        priority: 0, biosNames: ["7800 BIOS (U).rom", "7800 BIOS (E).rom"]
    )

    /// Atari 5200. 5200.rom is optional: a5200's load_bios falls back to its built-in BIOS.
    static let a5200 = CoreSpec(
        coreId: "a5200", displayName: "a5200 (Atari 5200)",
        systems: ["atari5200"], library: "a5200_libretro_ios.dylib",
        width: 336, height: 240, maxWidth: 336, maxHeight: 240,
        aspectRatio: 4.0 / 3.0, fps: 59.92, sampleRate: 44100, pixelFormat: 0,
        priority: 0, biosNames: ["5200.rom"]
    )

    /// Pokemon Mini. bios.min is optional: PokeMini has a free BIOS built in.
    static let pokemini = CoreSpec(
        coreId: "pokemini", displayName: "PokeMini",
        systems: ["pokemini"], library: "pokemini_libretro_ios.dylib",
        width: 96, height: 64, maxWidth: 576, maxHeight: 384,
        aspectRatio: 1.5, fps: 72.0, sampleRate: 44100, pixelFormat: 0,
        priority: 0, biosNames: ["bios.min"]
    )

    /// Pokémon Mini. cMini is Continuum's own Rust emulator and the second choice; PokeMini
    /// remains first and therefore remains the default.
    static let continuumMini = CoreSpec(
        coreId: "continuum_mini", displayName: "cMini (Pokémon Mini)",
        systems: ["pokemini"], library: "continuum_mini_libretro_ios.dylib",
        width: 96, height: 64, maxWidth: 576, maxHeight: 384,
        aspectRatio: 1.5, fps: 72.0, sampleRate: 44100, pixelFormat: 1,
        priority: 0, biosNames: ["bios.min"]
    )

    /// Virtual Boy. The default 3D mode is anaglyph in one 384x224 frame.
    static let mednafenVb = CoreSpec(
        coreId: "mednafen_vb", displayName: "Beetle VB (Virtual Boy)",
        systems: ["vb"], library: "mednafen_vb_libretro_ios.dylib",
        width: 384, height: 224, maxWidth: 768, maxHeight: 448,
        aspectRatio: 384.0 / 224.0, fps: 50.27, sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// Sega Saturn, the default core. A real BIOS is optional: Yabause has an HLE BIOS and says
    /// in its log to expect issues without one. Looked for in this order by its retro_load_game.
    static let yabause = CoreSpec(
        coreId: "yabause", displayName: "Yabause (Saturn)",
        systems: ["saturn"], library: "yabause_libretro_ios.dylib",
        width: 320, height: 224, maxWidth: 704, maxHeight: 512,
        aspectRatio: 4.0 / 3.0, fps: 60.0, sampleRate: 44100, pixelFormat: 0,
        priority: 10, biosNames: ["saturn_bios.bin", "sega_101.bin", "mpr-17933.bin"]
    )

    /// Sega Saturn, the selectable second core. Beetle Saturn has NO HLE BIOS: it opens
    /// sega_101.bin for Japanese discs and mpr-17933.bin for the rest (mednafen/ss/ss.c).
    static let mednafenSaturn = CoreSpec(
        coreId: "mednafen_saturn", displayName: "Beetle Saturn",
        systems: ["saturn"], library: "mednafen_saturn_libretro_ios.dylib",
        width: 320, height: 240, maxWidth: 704, maxHeight: 576,
        aspectRatio: 4.0 / 3.0, fps: 59.88, sampleRate: 44100, pixelFormat: 1,
        priority: 0, biosNames: ["sega_101.bin", "mpr-17933.bin"], biosRequired: true
    )

    /// Dreamcast, built from source because the iOS buildbot does not carry it, interpreter only
    /// (TARGET_NO_REC). dc_boot.bin and dc_flash.bin are optional: Flycast has an HLE BIOS. The
    /// install action puts them in system/dc/, where Flycast looks. OPTIONAL in the .ipa.
    static let flycast = CoreSpec(
        coreId: "flycast", displayName: "Flycast (Dreamcast)",
        systems: ["dreamcast"], library: "flycast_libretro_ios.dylib",
        width: 640, height: 480, maxWidth: 1920, maxHeight: 1440,
        aspectRatio: 4.0 / 3.0, fps: 59.94, sampleRate: 44100, pixelFormat: 1,
        priority: 0, biosNames: ["dc_boot.bin", "dc_flash.bin"]
    )

    /// Symbian / N-Gage. Continuum Symbian: this project's libretro plug around EKA2L1's jitless
    /// iOS port (dyncom interpreter). Needs a Symbian device dump the user supplies, placed in
    /// system/continuum-symbian/ (see .kiro/notes/TESTING.md). OPTIONAL in the .ipa.
    static let continuumSymbian = CoreSpec(
        coreId: "continuum_symbian", displayName: "Continuum Symbian (Symbian / N-Gage)",
        systems: ["symbian"], library: "continuum_symbian_libretro_ios.dylib",
        width: 176, height: 208, maxWidth: 640, maxHeight: 640,
        aspectRatio: 176.0 / 208.0, fps: 60, sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// Game Boy, Game Boy Color and Game Boy Advance. cBoy: this project's own core, written
    /// from scratch in Rust (cores/continuum-gb), one core for all three like mGBA, choosing the
    /// machine from the ROM. Selectable in Settings; mGBA stays the default. OPTIONAL in the .ipa.
    static let continuumGb = CoreSpec(
        coreId: "continuum_gb", displayName: "cBoy (GB, GBC, GBA)",
        systems: ["gb", "gbc", "gba"], library: "continuum_gb_libretro_ios.dylib",
        width: 240, height: 160, maxWidth: 240, maxHeight: 160,
        aspectRatio: 1.5, fps: 59.7275, sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// Arcade. cArcade: this project's own arcade emulator, written from scratch in Rust
    /// (cores/continuum-arcade), the only arcade core. It recognises a set's zip by its chips and
    /// refuses one it can't play with its own plain line. The picture is upright, 3:4. OPTIONAL
    /// in the .ipa: a build without it keeps arcade's "not playable" line (`unplayableSystems`).
    static let continuumArcade = CoreSpec(
        coreId: "continuum_arcade", displayName: "cArcade (Arcade)",
        systems: ["arcade"], library: "continuum_arcade_libretro_ios.dylib",
        width: 224, height: 288, maxWidth: 288, maxHeight: 288,
        aspectRatio: 3.0 / 4.0, fps: 6_144_000.0 / (384.0 * 264.0), sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// Master System, Game Gear and SG-1000. cGear: this project's own Sega 8-bit emulator,
    /// written from scratch in Rust (cores/continuum-sms), a choice next to Gearsystem, which stays
    /// the default. Its spec carries the Master System's 4:3; a Game Gear game on it is 10:9, which
    /// the core reports (`phonePictureAspect` below asks it). OPTIONAL in the .ipa.
    static let continuumSms = CoreSpec(
        coreId: "continuum_sms", displayName: "cGear (SMS, GG, SG-1000)",
        systems: ["sms", "gg", "sg1000"], library: "continuum_sms_libretro_ios.dylib",
        // Up to two Game Gears side by side (320 wide) or a Master System picture with the TV
        // border all round (284 x 294 at 50 Hz).
        width: 256, height: 192, maxWidth: 320, maxHeight: 294,
        aspectRatio: 4.0 / 3.0, fps: 3_579_545.0 / (228.0 * 262.0), sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// Atari 7800. cAtari: this project's own Atari 7800 emulator, written from scratch in Rust
    /// (cores/continuum-atari), a choice next to ProSystem, which stays the default. It reads the
    /// same BIOS file names as ProSystem (optional: it starts games without one), and the player's
    /// own High Score Cartridge file, highscre.bin (optional too). The picture is 224 lines on
    /// NTSC, 260 on PAL, more with "Whole picture"; the core reports the shape
    /// (`phonePictureAspect` below asks it). OPTIONAL in the .ipa.
    static let continuumAtari = CoreSpec(
        coreId: "continuum_atari", displayName: "cAtari (Atari 7800)",
        systems: ["atari7800"], library: "continuum_atari_libretro_ios.dylib",
        width: 320, height: 224, maxWidth: 320, maxHeight: 292,
        aspectRatio: 4.0 / 3.0, fps: 7_159_090.0 / (454.0 * 263.0), sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: ["7800 BIOS (U).rom", "7800 BIOS (E).rom", "highscre.bin"]
    )

    /// GameCube. Continuum's own GameCube emulator, written from scratch in Rust
    /// (cores/continuum-gc). EXPERIMENTAL: hidden until unlocked (GameCubeUnlock.swift), and
    /// OPTIONAL in the .ipa. Uses JIT when the phone has it, its fast interpreter otherwise.
    static let continuumGc = CoreSpec(
        coreId: "continuum_gc", displayName: "Continuum GC (GameCube)",
        systems: ["gamecube"], library: "continuum_gc_libretro_ios.dylib",
        width: 640, height: 480, maxWidth: 720, maxHeight: 576,
        aspectRatio: 4.0 / 3.0, fps: 59.94, sampleRate: 48000, pixelFormat: 1,
        priority: 0, biosNames: []
    )

    /// Every core, in the order the HUD reports them.
    static let all: [CoreSpec] = [
        mesen2, fceumm, bsnes, mgba, gearsystem, blastem, pcsxReARMed, mednafenPsxHw, melonDS,
        mednafenPceFast, stella, parallelN64, azahar, ppsspp,
        mednafenWswan, mednafenNgp, mednafenPce, mednafenSupergrafx, puae, viceX64sc,
        dosboxPure, prboom, virtualJaguar, handy, prosystem, a5200,
        pokemini, continuumMini, mednafenVb, yabause, mednafenSaturn, flycast, continuumSymbian,
        continuumGb, continuumArcade, continuumGc, continuumSms, continuumAtari,
    ]

    /// The fourteen cores every build must carry, by id: IOS_CORES in scripts/build-core.sh, and the
    /// CI verify step fails a build that is missing any one of them. Everything else in `all` is
    /// optional (see "Wave two" above), so a build without one of those is still a good build, and
    /// startup must not call it broken. `declareAllCores` is what reads this.
    static let required: Set<String> = [
        fceumm.coreId, mesen2.coreId, bsnes.coreId, mgba.coreId, gearsystem.coreId,
        blastem.coreId, pcsxReARMed.coreId, mednafenPsxHw.coreId, melonDS.coreId,
        mednafenPceFast.coreId, stella.coreId, parallelN64.coreId, azahar.coreId, ppsspp.coreId,
    ]

    static let byId: [String: CoreSpec] = Dictionary(
        uniqueKeysWithValues: all.map { ($0.coreId, $0) }
    )

    /// Where one file extension goes: which core runs it, and which system it is.
    ///
    /// The system is the part that was missing, and a core id could never have supplied it: mgba
    /// is GBA *and* GB *and* GBC, and gearsystem is Master System *and* Game Gear *and* SG-1000. The on-screen pad has to know which of those it is drawing for, because a Game Gear
    /// pad has two buttons and a SNES pad has nine.
    struct Route: Sendable {
        let coreId: String
        let system: GameSystem
    }

    /// Lowercased file extension to its route. THE routing table, and still the only copy of it.
    ///
    /// Core ids come from the specs rather than from string literals so one cannot be misspelled on
    /// one side of the mapping.
    /// EVERY EXTENSION HERE WAS TAKEN FROM THE CORE'S OWN `valid_extensions` STRING, not from what
    /// a system is usually called. The first-wave cores declare these:
    ///
    ///     fceumm            fds nes unf unif
    ///     bsnes             smc sfc gb gbc bs
    ///     mgba              gba gb gbc sgb
    ///     gearsystem        sms gg sg mv bin rom
    ///     blastem           md gen smd 32x sms gg sg sg1 sc sc3 sf7 col cue toc iso chd vgm
    ///                       vgz flac wav bin rom gz
    ///     pcsx_rearmed      bin cue img mdf pbp toc cbn m3u chd iso exe
    ///     melonDS           nds ids dsi
    ///     ppsspp            elf iso cso prx pbp chd
    ///
    /// Reading those lists is what turned up whole systems this app already had the emulator for
    /// and was refusing to open, like the Famicom Disk System through fceumm. Several alternative
    /// file formats for systems already supported were being refused too, and `.smd` is the one
    /// that matters most in practice, because a Mega Drive ROM downloaded today is as likely to be
    /// interleaved `.smd` as plain `.md`. `.swc` and `.fig` are plain SNES dumps in a copier's
    /// wrapper, which bsnes opens like any `.sfc`.
    ///
    /// Not every declared extension is here, and each omission is a decision:
    ///
    ///   - `bin` is claimed by two cores AND is the companion file of a `.cue`. It stays unrouted
    ///     so a PlayStation track cannot be tapped as though it were a game. See `Route`.
    ///   - `cue`, `iso` and `chd` are claimed by blastem as well, for Sega CD. They are
    ///     `sharedExtensions`, so the resolver looks inside first; the rows below are only the
    ///     fallback when it has no sure answer, and that fallback stays with the PlayStation,
    ///     which is far more common and needs no BIOS to boot.
    ///   - `m3u` has no row at all. It is a playlist naming other files and one of the
    ///     `sharedExtensions`: the resolver reads its first disc (`detect_m3u` in the Rust
    ///     detector) and the playlist routes to that disc's system. With no sure answer it is not
    ///     launchable, rather than guessed.
    ///   - `bs` and `st` are Satellaview and Sufami Turbo, which need a base cartridge to boot, and
    ///     `dsi` needs DSi firmware. An extension that always fails is worse than one that is
    ///     absent, because the first looks like a broken app.
    ///   - `exe` is NOT routed to the PlayStation (homebrew format). It is routed to DOS in wave
    ///     two below, where a DOS program is what someone tapping a `.exe` expects.
    ///   - `mdx`, `68k`, `sgd`, `bms`, `img`, `cbn` and `ids` are rare enough that nobody will miss
    ///     them, and `img` is ambiguous enough to be anything at all.
    static let routeTable: [String: Route] = [
        "nes": Route(coreId: mesen2.coreId, system: .nes),
        // Unheadered NES dumps. Same core, same system, and refusing them was a gap rather than a
        // decision.
        "unf": Route(coreId: mesen2.coreId, system: .nes),
        "unif": Route(coreId: mesen2.coreId, system: .nes),
        // The Famicom's disk drive. A system in its own right; see `GameSystem.fds`. NEEDS the
        // Disk System BIOS, which is why `launch` checks for it by name and says so.
        "fds": Route(coreId: fceumm.coreId, system: .fds),
        "sfc": Route(coreId: bsnes.coreId, system: .snes),
        "smc": Route(coreId: bsnes.coreId, system: .snes),
        // Super Wild Card and Pro Fighter dumps: plain SNES ROMs in a different wrapper, which
        // bsnes reads like any other SNES file.
        "swc": Route(coreId: bsnes.coreId, system: .snes),
        "fig": Route(coreId: bsnes.coreId, system: .snes),
        "gba": Route(coreId: mgba.coreId, system: .gba),
        "gb": Route(coreId: mgba.coreId, system: .gb),
        "gbc": Route(coreId: mgba.coreId, system: .gbc),
        // A Super Game Boy cartridge is a Game Boy game, so it is routed as one rather than given
        // a system of its own: the SNES border it would have drawn on real hardware is not
        // something mgba reproduces here.
        "sgb": Route(coreId: mgba.coreId, system: .gb),
        "sms": Route(coreId: gearsystem.coreId, system: .sms),
        "gg": Route(coreId: gearsystem.coreId, system: .gg),
        // Sega's first console, on the same core. `.mv` is the Othello Multivision's name for the
        // same cartridges, which Gearsystem declares too.
        "sg": Route(coreId: gearsystem.coreId, system: .sg1000),
        "mv": Route(coreId: gearsystem.coreId, system: .sg1000),
        // SC-3000 software (the SG-1000 with a keyboard, BASIC and its programs): only cGear has
        // the keyboard, so it opens there.
        "sc": Route(coreId: continuumSms.coreId, system: .sg1000),
        "md": Route(coreId: blastem.coreId, system: .genesis),
        "gen": Route(coreId: blastem.coreId, system: .genesis),
        // Interleaved Mega Drive dumps, which are extremely common in older ROM sets and were
        // simply being turned away.
        "smd": Route(coreId: blastem.coreId, system: .genesis),
        "cue": Route(coreId: pcsxReARMed.coreId, system: .ps1),
        "chd": Route(coreId: pcsxReARMed.coreId, system: .ps1),
        "pbp": Route(coreId: pcsxReARMed.coreId, system: .ps1),
        "iso": Route(coreId: pcsxReARMed.coreId, system: .ps1),
        // Two more single-file disc images pcsx_rearmed opens itself. Unlike a `.cue` these name
        // no companion track, so they need nothing from the multi-file import path.
        "mdf": Route(coreId: pcsxReARMed.coreId, system: .ps1),
        "toc": Route(coreId: pcsxReARMed.coreId, system: .ps1),
        "nds": Route(coreId: melonDS.coreId, system: .ds),
        // HuCard only. The core also declares cue, ccd, chd, toc and m3u for PC Engine CD, and
        // those are deliberately left out: CD games need a system card BIOS that cannot ship, so
        // routing them would offer a system that always fails. `.sgx` is absent because the FAST
        // core does not declare it; SuperGrafx needs the full Beetle PCE.
        "pce": Route(coreId: mednafenPceFast.coreId, system: .tg16),
        // `.a26` only. Stella also declares `.bin`, and `.bin` belongs to the PlayStation here as a
        // cue sheet's companion track, which must never be tappable. A 2600 ROM named `.bin` has to
        // be renamed, which is a real cost, and it is still the right trade: the alternative is
        // every PlayStation track appearing in the Library as an Atari game.
        "a26": Route(coreId: stella.coreId, system: .atari2600),
        // The three real N64 ROM formats. The core also declares `bin`, `zip`, `u1` and `ndd`:
        // `bin` is a PlayStation cue sheet's companion track here and must never be tappable,
        // `zip` would need archive handling this app does not have, and the other two are rare
        // enough that offering them would be inviting a failure rather than a system.
        "n64": Route(coreId: parallelN64.coreId, system: .n64),
        "z64": Route(coreId: parallelN64.coreId, system: .n64),
        "v64": Route(coreId: parallelN64.coreId, system: .n64),
        // Decrypted 3DS only. Azahar also names elf, axf, app, and the encrypted z* wrappers.
        // elf/axf/app are not a console, and an encrypted cartridge cannot boot here, so none
        // of those is a Library row. `.bin` and `.zip` stay out for the same reason they do
        // on the N64: they already belong to something else, or to an archive this app does
        // not open.
        "3ds": Route(coreId: azahar.coreId, system: .n3ds),
        "3dsx": Route(coreId: azahar.coreId, system: .n3ds),
        "cci": Route(coreId: azahar.coreId, system: .n3ds),
        "cxi": Route(coreId: azahar.coreId, system: .n3ds),
        // PPSSPP declares elf, iso, cso, prx, pbp, chd. cso is routed here and prx in wave two
        // below. elf is not routed: it is a raw executable, the same reason the 3DS does not
        // route it. iso, chd and pbp are `sharedExtensions`: the resolver looks inside, and a PSP
        // disc (PSP_GAME or UMD_DATA.BIN at its root) or a PSP EBOOT routes to the PSP. Only when
        // it has no sure answer do the fallback rows above keep them on the PlayStation, so a PS1
        // disc never looks like a PSP game.
        "cso": Route(coreId: ppsspp.coreId, system: .psp),

        // ---------------------------------------------------------------- wave two
        //
        // Every Manic EMU extension in .kiro/notes/docs/MANIC_PARITY.md that belongs to ONE system, plus the
        // extras for systems already here. Routed through `on(_:)`, so the core is the system's
        // default from `defaultCoreBySystem` rather than restated, and a Settings core choice
        // (Saturn, for one) applies to every extension of that system at once.
        //
        // Extensions SHARED by several systems are not here; they are `sharedExtensions`, decided
        // by `systemResolver` first and only then by the fallback rows above (cue, chd, iso, pbp,
        // toc to the PlayStation, exactly as before).

        // Extras for systems already in the app.
        "fc": on(.nes),
        "snes": on(.snes),
        "ds": on(.ds),
        // Master System BIOS-style images, which Gearsystem opens like any Master System file.
        "bms": on(.sms),
        // 3DS installables. Azahar declares both. A CIA must be decrypted like any 3DS file.
        "app": on(.n3ds),
        "cia": on(.n3ds),
        // A PSP PRX module, which PPSSPP opens directly.
        "prx": on(.psp),
        "32x": on(.sega32x),
        // WonderSwan: ws, wsc, and the Pocket Challenge V2's pc2 and pcv2.
        "ws": on(.wswan),
        "wsc": on(.wswan),
        "pc2": on(.wswan),
        "pcv2": on(.wswan),
        // Neo Geo Pocket and Color.
        "ngp": on(.ngp),
        "ngc": on(.ngp),
        "ngpc": on(.ngp),
        "npc": on(.ngp),
        // SuperGrafx HuCards. Plain .pce HuCards stay on Beetle PCE Fast above.
        "sgx": on(.sgx),
        // Amiga floppies, hard disk images, WHDLoad and CD32. PUAE declares all of them except
        // rp9, which Manic accepts and PUAE opens as a zip.
        "adf": on(.amiga),
        "adz": on(.amiga),
        "dms": on(.amiga),
        "fdi": on(.amiga),
        "ipf": on(.amiga),
        "hdf": on(.amiga),
        "hdz": on(.amiga),
        "lha": on(.amiga),
        "slave": on(.amiga),
        "info": on(.amiga),
        "nrg": on(.amiga),
        "uae": on(.amiga),
        "rp9": on(.amiga),
        // Commodore 64: VICE's own valid_extensions, less the shared ones. prg and cmd are also
        // Jaguar and arcade extensions in Manic's list; the C64 is by far the usual owner, and the
        // resolver is asked first for every file, so it can still say otherwise.
        "d64": on(.c64),
        "d71": on(.c64),
        "d80": on(.c64),
        "d81": on(.c64),
        "d82": on(.c64),
        "g64": on(.c64),
        "g41": on(.c64),
        "x64": on(.c64),
        "t64": on(.c64),
        "tap": on(.c64),
        "prg": on(.c64),
        "p00": on(.c64),
        "crt": on(.c64),
        "gz": on(.c64),
        "d6z": on(.c64),
        "d7z": on(.c64),
        "d8z": on(.c64),
        "g6z": on(.c64),
        "g4z": on(.c64),
        "x6z": on(.c64),
        "cmd": on(.c64),
        "vfl": on(.c64),
        "vsf": on(.c64),
        "nib": on(.c64),
        "nbz": on(.c64),
        "d2m": on(.c64),
        "d4m": on(.c64),
        // DOS. dosz is DOSBox Pure's own zip; exe, com and bat run directly. A .zip of a DOS game
        // is shared with arcade and Amiga and goes through the resolver.
        "dosz": on(.dos),
        "exe": on(.dos),
        "com": on(.dos),
        "bat": on(.dos),
        "ima": on(.dos),
        "vhd": on(.dos),
        "jrc": on(.dos),
        "tc": on(.dos),
        "conf": on(.dos),
        // DOOM IWADs and PWADs. prboom.wad itself is a support file and never a Library row; see
        // `isLaunchable`.
        "wad": on(.doom),
        "iwad": on(.doom),
        "pwad": on(.doom),
        // Atari Jaguar. bin and prg are shared.
        "j64": on(.jaguar),
        "jag": on(.jaguar),
        "rom": on(.jaguar),
        "abs": on(.jaguar),
        "cof": on(.jaguar),
        // Atari Lynx. Handy declares lnx, lyx and o.
        "lnx": on(.lynx),
        "lyx": on(.lynx),
        "o": on(.lynx),
        // Atari 7800 and 5200. Their .bin dumps are shared.
        "a78": on(.atari7800),
        "cdf": on(.atari7800),
        "a52": on(.atari5200),
        "min": on(.pokemini),
        "vb": on(.vb),
        "vboy": on(.vb),
        // Dreamcast disc images that nothing else uses.
        "cdi": on(.dreamcast),
        "gdi": on(.dreamcast),
        // The bundled players, NOT libretro cores: their "core id" is a player id that `byId`
        // does not know, so `core(for:)` is nil for them and `player(forPath:)` below is what the
        // launch reads. See WebPlayers.swift.
        "swf": on(.flash),
        "jar": on(.j2me),
        // Symbian / N-Gage, on Continuum Symbian.
        "sis": on(.symbian),
        "sisx": on(.symbian),
        "n-gage": on(.symbian),
    ]

    /// Extensions more than one system uses. The resolver is asked about these (and about every
    /// other file too); with no answer, a shared extension falls back to the `routeTable` row it
    /// has, if any (the PlayStation's cue, chd, iso, pbp), or stays unlaunchable as it was.
    ///
    /// `bin` is here and has NO fallback row, and that is the rule that keeps a PlayStation cue
    /// sheet's tracks from ever appearing as games. Only a resolver answer naming a CARTRIDGE
    /// system (Atari 2600, 7800, 5200, Jaguar, Virtual Boy, C64, Mega Drive and the like) turns a
    /// .bin into a Library row.
    static let sharedExtensions: Set<String> = [
        "cue", "chd", "iso", "bin", "m3u", "zip", "7z", "ccd", "img", "elf", "pbp", "mds", "toc",
    ]

    /// Systems whose games are disc images, for which a `.bin` is a track and never a game.
    static let discSystems: Set<GameSystem> = [
        .ps1, .psp, .pcecd, .saturn, .segacd, .dreamcast, .amiga, .dos,
    ]

    /// THE SYSTEM HOOK another worker fills in: given a file, the `GameSystem` raw value it is,
    /// or nil when it cannot tell. Nil by default, which leaves today's behaviour exactly as it
    /// was. Consulted FIRST for every file, before the extension table.
    ///
    /// It must be cheap enough to call while the Library is listed (it is called per row), so an
    /// implementation that reads a disc header should cache its answers by path.
    static var systemResolver: ((URL) -> String?)?

    /// The core each system launches on unless Settings chose another one. The single place a
    /// system is tied to a core: the wave-two rows above derive from it through `on(_:)`, and a
    /// resolver answer is turned into a core through it.
    static let defaultCoreBySystem: [GameSystem: String] = [
        .nes: mesen2.coreId, .fds: fceumm.coreId,
        .snes: bsnes.coreId,
        .gb: mgba.coreId, .gbc: mgba.coreId, .gba: mgba.coreId,
        .sms: gearsystem.coreId, .gg: gearsystem.coreId, .sg1000: gearsystem.coreId,
        .genesis: blastem.coreId, .segacd: blastem.coreId, .sega32x: blastem.coreId,
        .ps1: pcsxReARMed.coreId,
        .ds: melonDS.coreId,
        .tg16: mednafenPceFast.coreId,
        .atari2600: stella.coreId,
        .n64: parallelN64.coreId,
        .n3ds: azahar.coreId,
        .psp: ppsspp.coreId,
        .wswan: mednafenWswan.coreId,
        .ngp: mednafenNgp.coreId,
        .pcecd: mednafenPce.coreId,
        .sgx: mednafenSupergrafx.coreId,
        .amiga: puae.coreId,
        .c64: viceX64sc.coreId,
        .dos: dosboxPure.coreId,
        .doom: prboom.coreId,
        .jaguar: virtualJaguar.coreId,
        .lynx: handy.coreId,
        .atari7800: prosystem.coreId,
        .atari5200: a5200.coreId,
        // cArcade, Continuum's own. In a build without it, `unplayableSystems` says why arcade
        // games will not open, and nothing is deleted.
        .arcade: continuumArcade.coreId,
        .pokemini: pokemini.coreId,
        .vb: mednafenVb.coreId,
        .saturn: yabause.coreId,
        .dreamcast: flycast.coreId,
        .symbian: continuumSymbian.coreId,
        // Continuum's own, experimental; nothing routes here until it is unlocked
        // (GameCubeUnlock.swift).
        .gamecube: continuumGc.coreId,
        // Player ids, not core ids (see `player(forPath:)`).
        .flash: WebPlayerKind.flash.engineId,
        .j2me: WebPlayerKind.j2me.engineId,
    ]

    /// Systems with more than one core, default first. Settings offers a choice for each; the
    /// PlayStation keeps its own long-standing `Ps1CoreChoice` control and storage key.
    static let coreChoices: [GameSystem: [String]] = [
        .ps1: [pcsxReARMed.coreId, mednafenPsxHw.coreId],
        .nes: [mesen2.coreId, fceumm.coreId],
        .fds: [fceumm.coreId, mesen2.coreId],
        .snes: [bsnes.coreId, mesen2.coreId],
        .saturn: [yabause.coreId, mednafenSaturn.coreId],
        .gb: [mgba.coreId, continuumGb.coreId],
        .gbc: [mgba.coreId, continuumGb.coreId],
        .gba: [mgba.coreId, continuumGb.coreId],
        .sms: [gearsystem.coreId, continuumSms.coreId],
        .gg: [gearsystem.coreId, continuumSms.coreId],
        .sg1000: [gearsystem.coreId, continuumSms.coreId],
        .atari7800: [prosystem.coreId, continuumAtari.coreId],
        .pokemini: [pokemini.coreId, continuumMini.coreId],
    ]

    /// Every core that can run a system: the curated order in `coreChoices` (default first), then
    /// any other core in `all` that lists the system. What both the Settings CORES chooser and a
    /// game card's "Runs on" picker offer.
    static func coreOptions(for system: GameSystem) -> [String] {
        var ids = coreChoices[system] ?? (defaultCoreBySystem[system].map { [$0] } ?? [])
        for spec in all where spec.systems.contains(system.rawValue) && !ids.contains(spec.coreId) {
            ids.append(spec.coreId)
        }
        // A system with no core has nothing to offer, not an empty choice.
        return ids.filter { !$0.isEmpty }
    }

    /// Systems that list in the Library but cannot be played in this build, and the one line a
    /// player sees when they open one. Their games stay in the Library and are never deleted.
    /// Arcade is one only when this build has no cArcade: it is optional, so a build where it
    /// did not compile ships without it. A zip cArcade can't play gets cArcade's own line.
    static var unplayableSystems: [GameSystem: String] {
        var lines: [GameSystem: String] = [:]
        if !bundledLibraries.contains(continuumArcade.library) {
            lines[.arcade] = "Arcade games aren\u{2019}t playable right now. We\u{2019}re building our own arcade emulator."
        }
        // GameCube unlock: until it is unlocked GameCube is in no picker and nothing routes to it.
        if !GameCubeUnlock.isOn {
            lines[.gamecube] = "GameCube games aren\u{2019}t playable yet."
        } else if !bundledLibraries.contains(continuumGc.library) {
            lines[.gamecube] = "This build doesn\u{2019}t have the GameCube emulator. The next one should."
        }
        return lines
    }

    /// The systems with more than one core, in GameSystem order.
    static var switchableSystems: [GameSystem] {
        GameSystem.allCases.filter { $0 != .ps1 && coreOptions(for: $0).count > 1 }
    }

    /// The UserDefaults key a system's core choice is stored under (not the PlayStation's).
    static func coreChoiceKey(for system: GameSystem) -> String {
        "continuum.coreChoice.\(system.rawValue)"
    }

    /// The stored core choice for a system, when it is a valid alternative for that system.
    static func storedCoreChoice(for system: GameSystem) -> String? {
        let options = coreOptions(for: system)
        guard system != .ps1,
              let stored = UserDefaults.standard.string(forKey: coreChoiceKey(for: system)),
              options.contains(stored) else { return nil }
        return stored
    }

    /// The UserDefaults key a single game's core choice is stored under. Keyed by file name, not
    /// the full path, because the app's container path changes across reinstalls.
    static func gameCoreChoiceKey(forPath path: String) -> String {
        "continuum.coreChoice.game.\((path as NSString).lastPathComponent)"
    }

    /// The core one game is set to, when it has its own choice and that is still valid for it.
    static func gameCoreChoice(forPath path: String, system: GameSystem) -> String? {
        let options = coreOptions(for: system)
        guard let stored = UserDefaults.standard.string(forKey: gameCoreChoiceKey(forPath: path)),
              options.contains(stored) else { return nil }
        return stored
    }

    /// A route for a system on its default core. An unknown system gets an empty core id, which
    /// `byId` does not know, so the launch says "no core is mapped" instead of crashing.
    private static func on(_ system: GameSystem) -> Route {
        Route(coreId: defaultCoreBySystem[system] ?? "", system: system)
    }

    /// Extension to core id, DERIVED from the table above and never restated.
    ///
    /// Kept as its own property because everything that already routed a launch or labelled a
    /// Library row reads it, and because deriving it is what makes a second copy impossible: there
    /// is no edit that can add a system without also having a core, or a core without a system.
    static let routes: [String: String] = routeTable.mapValues { $0.coreId }

    /// A .bin is a CD track that a cue sheet names literally, never a launch target. It has to
    /// be importable so those references resolve, and it must never appear in the Library.
    static let trackExtension = "bin"

    /// Files that belong to a game without being one: Rikki & Vikki's music (the sample package,
    /// the instrument package and the songs its .cdf names, which cAtari's music player plays).
    /// Importable and backed up with the games, never a Library row.
    static let companionExtensions: [String] = ["smp", "ins", "mus"]

    /// Extensions the Library offers as a launch target: exactly the routing table's keys.
    ///
    /// DERIVED, AND IT USED NOT TO BE. This list and the one below were both written out by hand,
    /// which made them a second copy of the routing table, and the drift that invites had already
    /// happened silently in the other direction: routing an extension was not enough to make it
    /// work, because a file whose extension was missing from the hardcoded list was never copied in
    /// and so never appeared. Adding the Disk System, the SG-1000 and the alternative Mega Drive and
    /// SNES formats would have looked like routing them and changed nothing on screen.
    ///
    /// Sorted, because a `Dictionary`'s key order is not defined and this list is shown to the user
    /// in the Library's empty state and in the "nothing launchable" status line. An arbitrary order
    /// is acceptable there; one that reshuffles between launches is not.
    static let launchableExtensions: [String] = CoreCatalog.routeTable.keys.sorted()

    /// Extensions that may be copied into Documents.
    ///
    /// Wider than the launchable set, for two reasons that are both about files that are not games:
    ///
    ///   - a CD game is a set of files, so the .bin tracks must come in alongside the .cue that
    ///     names them. `bin` is importable and deliberately absent from `routeTable`, which is what
    ///     keeps a track out of the Library;
    ///   - firmware has to get into the visible folder before the install action can move it to the
    ///     one the cores read. That already worked for the PlayStation by accident, its BIOS being
    ///     a `.bin`, and did NOT work for `disksys.rom`: the picker refused the file outright, so
    ///     the Disk System's instructions could not be followed even in principle.
    ///
    /// Derived from the firmware list rather than restated, so adding a system whose firmware has a
    /// new extension does not need this line edited too.
    static let importableExtensions: [String] = {
        var seen = Set<String>()
        var names: [String] = []
        let firmwareExtensions = installableFirmwareNames.map {
            ($0 as NSString).pathExtension.lowercased()
        }
        // The shared extensions too (zip, 7z, m3u, ccd, img, elf, mds...), so a file the resolver
        // can place gets into Documents to be asked about at all. Sorted so the list shown to
        // the user is stable.
        for ext in launchableExtensions + [trackExtension] + companionExtensions
            + sharedExtensions.sorted() + firmwareExtensions
        where !ext.isEmpty && seen.insert(ext).inserted {
            names.append(ext)
        }
        return names
    }()

    /// Every BIOS filename any core in this build looks for, deduplicated, in declaration order.
    ///
    /// DERIVED from the specs rather than restated, for the same reason `routes` is derived from
    /// `routeTable`: a second list would drift, and a name that drifted would send the user hunting
    /// for a file the core is not looking for. Read by the Settings BIOS row and by the copy-across
    /// action, so both name exactly what the loader names.
    static let biosNames: [String] = {
        var seen = Set<String>()
        var names: [String] = []
        for spec in all {
            for name in spec.biosNames where seen.insert(name.lowercased()).inserted {
                names.append(name)
            }
        }
        return names
    }()

    /// Firmware a SYSTEM needs that is not declared against its core.
    ///
    /// One entry, and it exists because the two lists answer different questions. `CoreSpec`'s list
    /// drives the HUD's "BIOS (core):" line, so a name belongs there only if every game that core
    /// runs might want it. fceumm runs the NES, which needs nothing, and the Disk System, which
    /// cannot start without `disksys.rom`; putting that name on the core would put a missing-firmware
    /// line on every NES game, and leaving it off entirely meant the copy-across below did not
    /// recognise the file at all. So the user could follow the instructions exactly, drop the file
    /// in the visible folder, press the button, and be told nothing was found.
    ///
    /// The copy-across reads BOTH lists for that reason. Anything a system might need has to be
    /// here or the file can never reach the directory the cores actually read.
    static let extraFirmwareNames: [String] = {
        // disksys.rom, and every name a system-level list has (the Mega-CD BIOSes, the 32X files
        // and prboom.wad are not declared on a core for the same reason disksys.rom is not).
        var names = ["disksys.rom"]
        for system in GameSystem.allCases {
            names += (requiredFirmware[system] ?? []).flatMap { $0.names }
            names += optionalFirmware[system] ?? []
        }
        // BlastEm's optional 32X file (the 68000 side; it starts without it).
        names.append("32X_G_BIOS.bin")
        // The chip files bsnes opens from the system folder for three Japan-only games: SD Gundam
        // GX (DSP-3), Morita Shougi (ST011) and Morita Shougi 2 (ST018). Named by its program.cpp
        // as `<identifier>.program.rom` and `<identifier>.data.rom`. Installable, not a launch gate.
        names += ["dsp3.program.rom", "dsp3.data.rom", "st011.program.rom", "st011.data.rom",
                  "st018.program.rom", "st018.data.rom"]
        return names
    }()

    /// cBoy's own optional files: the boot files its "Start from a boot ROM" option plays, the
    /// Advance BIOS its "From file" choices use, and the custom palette. All optional, so they are
    /// not on its CoreSpec (that would put a BIOS line on every cBoy game), but the install action
    /// must know them or those options could never work on a phone. cBoy reads them from the
    /// `cboy` subfolder first (cores/continuum-gb `system_file`; palette.txt only from there), and
    /// they go ONLY there: a gba_bios.bin at the top of the system folder would also switch mGBA
    /// over to the real BIOS.
    static let cboyFirmwareNames: [String] = [
        "dmg_boot.bin", "dmg0_boot.bin", "mgb_boot.bin", "sgb_boot.bin", "sgb2_boot.bin",
        "cgb_boot.bin", "gba_bios.bin", "palette.txt",
    ]

    /// cGear's optional start-up programs ("Console start-up screen"), read from the top of the
    /// system folder under the names Gearsystem uses too. Optional, so not on its CoreSpec.
    static let cgearFirmwareNames: [String] = ["bios.sms", "bios.gg"]

    /// Every firmware filename the install action will move across, from any of the lists.
    static let installableFirmwareNames: [String] = {
        var seen = Set<String>()
        var names: [String] = []
        for name in biosNames + extraFirmwareNames + cboyFirmwareNames + cgearFirmwareNames
        where seen.insert(name.lowercased()).inserted {
            names.append(name)
        }
        return names
    }()

    /// "scph1001.bin, scph5501.bin, ..." for the lines that have to say what is recognised.
    ///
    /// Reports the INSTALLABLE set rather than the per-core one, because this string is shown next
    /// to the install button and has to name everything that button will act on.
    static func biosNameList() -> String {
        installableFirmwareNames.isEmpty ? "none" : installableFirmwareNames.joined(separator: ", ")
    }

    static func core(id: String) -> CoreSpec? {
        byId[id]
    }

    /// The core that will run a file with this extension, or nil when nothing is mapped.
    ///
    /// `ps1CoreId` overrides the PlayStation route when Settings asks for Beetle PSX HW
    /// (step 4). Other systems ignore it. An unknown or non-PS1 override id is ignored so a
    /// bad preference cannot blank the launch.
    static func core(forExtension ext: String, ps1CoreId: String? = nil) -> CoreSpec? {
        guard let route = routeTable[ext.lowercased()] else { return nil }
        return core(for: route, ps1CoreId: ps1CoreId)
    }

    /// The core a route launches on, after the Settings choice for its system.
    ///
    /// `ps1CoreId` overrides the PlayStation (the long-standing Beetle switch); other systems with
    /// two cores read their stored choice. An unknown or foreign override is ignored, so a bad
    /// preference cannot blank the launch.
    static func core(for route: Route, ps1CoreId: String? = nil) -> CoreSpec? {
        if route.system == .ps1,
           let overrideId = ps1CoreId,
           let override = byId[overrideId],
           override.systems.contains("ps1") {
            return override
        }
        if let chosen = storedCoreChoice(for: route.system), let spec = byId[chosen] {
            return spec
        }
        guard let spec = byId[route.coreId] else { return nil }
        // The system's DEFAULT core can be a download from the libretro buildbot (Yabause for the
        // Saturn), and a build ships without one that did not arrive. Then the system's next core
        // that IS in this build runs it (the fallback the core notes promise) instead of every
        // game stopping on "... is missing from the bundle" (review finding IOS-10). A core the
        // player picked in Settings is never swapped.
        if !bundledLibraries.isEmpty, !bundledLibraries.contains(spec.library),
           let fallback = coreChoices[route.system]?.lazy
               .compactMap({ byId[$0] })
               .first(where: { bundledLibraries.contains($0.library) }) {
            return fallback
        }
        return spec
    }

    /// The core dylibs in this build's Frameworks folder, read once (the bundle never changes
    /// while the app runs). Empty when the folder cannot be read, which turns the fallback above
    /// off rather than guessing.
    static let bundledLibraries: Set<String> = {
        guard let dir = Bundle.main.privateFrameworksPath,
              let names = try? FileManager.default.contentsOfDirectory(atPath: dir) else { return [] }
        return Set(names)
    }()

    /// Which system a file with this extension is, or nil when nothing is mapped.
    ///
    /// Extension only, with no resolver. Prefer `system(forPath:)` wherever there is a file,
    /// because a shared extension (.zip, .cue, .bin) can only be told apart by looking at it.
    static func system(forExtension ext: String) -> GameSystem? {
        routeTable[ext.lowercased()]?.system
    }

    // MARK: Routing a FILE, resolver first

    /// Where one file goes: the resolver's answer first, then the extension table.
    ///
    /// THIS is what launch, the Library rows, the pad and cover art all read, so a resolver answer
    /// changes every one of them together. A resolver answer naming a system this build has no
    /// core for, or an unknown id, is ignored and the extension decides, as it always did.
    ///
    /// `.bin`: with no answer it has no route at all (a cue sheet's track). With an answer it is
    /// routed ONLY when the system is a cartridge system; a resolver that says "ps1" about a .bin
    /// still gets nothing, because the launch target for a disc is its .cue.
    static func route(forPath path: String) -> Route? {
        let url = URL(fileURLWithPath: path)
        let ext = url.pathExtension.lowercased()
        // A J2ME .jad only describes a game; the .jar beside it is what plays. The resolver
        // names .jad as j2me, so it is stopped here rather than listed as a game of its own.
        if ext == "jad" { return nil }
        if let resolver = systemResolver,
           let answer = resolver(url),
           let system = GameSystem(rawValue: answer),
           GameCubeUnlock.allows(system), // GameCube unlock
           let coreId = defaultCoreBySystem[system] {
            if ext == trackExtension && discSystems.contains(system) {
                return nil
            }
            return Route(coreId: coreId, system: system)
        }
        // GameCube unlock: its own file types, only once unlocked.
        if let gamecube = GameCubeUnlock.route(forExtension: ext) {
            return gamecube
        }
        return routeTable[ext]
    }

    /// The bundled player a file opens in (Flash, J2ME), or nil for a libretro game. Read from the
    /// SAME route as everything else, so a .swf's pad, plate and launch cannot disagree.
    static func player(forPath path: String) -> WebPlayerKind? {
        guard let route = route(forPath: path) else { return nil }
        return WebPlayerKind(engineId: route.coreId)
    }

    /// Which system a file is, resolver first. Nil when nothing claims it.
    static func system(forPath path: String) -> GameSystem? {
        route(forPath: path)?.system
    }

    /// Which system a Library row is. The same answer the launch path gets.
    static func system(for entry: LibraryEntry) -> GameSystem? {
        system(forPath: entry.path)
    }

    /// The core a file launches on, resolver first, then the Settings choice for its system.
    static func core(forPath path: String, ps1CoreId: String? = nil) -> CoreSpec? {
        guard let route = route(forPath: path) else { return nil }
        // A per-game choice (the game card's CORE block) beats the system's Settings choice.
        if let chosen = gameCoreChoice(forPath: path, system: route.system), let spec = byId[chosen] {
            return spec
        }
        return core(for: route, ps1CoreId: ps1CoreId)
    }

    /// Whether a file in Documents is a Library row: something routes it, and it is not a
    /// firmware or support file a core reads from the system folder (disksys.rom is a .rom,
    /// bios.min is a .min, prboom.wad is a .wad, and none is a game).
    static func isLaunchable(path: String) -> Bool {
        let name = (path as NSString).lastPathComponent.lowercased()
        if firmwareNameSet.contains(name) { return false }
        return route(forPath: path) != nil
    }

    private static let firmwareNameSet: Set<String> = Set(
        installableFirmwareNames.map { $0.lowercased() }
    )

    /// Is this filename one of the BIOS files a core looks for? A BIOS is not a game.
    ///
    /// Exposes `firmwareNameSet` for the cloud sync's optional `Games/` category, which must not
    /// treat a BIOS sitting in Documents as something to copy to the user's cloud folder.
    static func isFirmwareName(_ name: String) -> Bool {
        firmwareNameSet.contains((name as NSString).lastPathComponent.lowercased())
    }

    /// Every extension that is a game OR PART OF ONE, for the cloud sync's optional `Games/`
    /// category.
    ///
    /// DERIVED from the same three sources the import picker uses, for the reason every list in
    /// this type is derived: a second hand-written list would drift, and an extension that
    /// drifted out of it would be a game that silently stopped being backed up.
    ///
    /// Wider than `isLaunchable` ON PURPOSE, and `trackExtension` is why. A PlayStation `.bin` is
    /// a disc track, never a Library row, so `isLaunchable` refuses it — and a `.cue` restored
    /// without its tracks is a game that cannot load. Firmware extensions are deliberately NOT
    /// added: those files are excluded by name through `isFirmwareName` instead, because `.bin`
    /// is both a disc track and the extension of half the BIOS files in existence.
    static let syncableGameExtensions: Set<String> = {
        var out = Set(launchableExtensions.map { $0.lowercased() })
        out.insert(trackExtension)
        out.formUnion(companionExtensions)
        out.formUnion(sharedExtensions)
        // GameCube unlock: GameCube's own file types are backed up and restored whether or not
        // GameCube is unlocked. They are not in `routeTable` while it is hidden, so they were left
        // out, and a GameCube game was lost every time the app was deleted (owner, build 224:
        // Animal Crossing gone after the reinstall). Only listing them waits for the unlock.
        out.formUnion(GameCubeUnlock.fileTypes)
        return out
    }()

    /// What a Library row shows, so a wrong route is legible before anything is launched.
    ///
    /// `ps1CoreId` is the same override launch uses. Without it a PlayStation row always
    /// named `pcsx_rearmed`, including while Beetle was the core that actually ran.
    static func routeLabel(forExtension ext: String, ps1CoreId: String? = nil) -> String {
        core(forExtension: ext, ps1CoreId: ps1CoreId)?.coreId ?? "no core"
    }

    /// The same label for a file, resolver first.
    static func routeLabel(forPath path: String, ps1CoreId: String? = nil) -> String {
        if let player = player(forPath: path) { return player.engineId }
        if let system = system(forPath: path), unplayableSystems[system] != nil {
            return "not playable yet"
        }
        return core(forPath: path, ps1CoreId: ps1CoreId)?.coreId ?? "no core"
    }

    // MARK: Firmware a system cannot start without

    /// One firmware requirement: ANY of `names` in the system folder (or in `subfolder` of it)
    /// satisfies it, and the first name is the one the launch failure names.
    struct FirmwareNeed: Sendable {
        let names: [String]
        let subfolder: String?
        /// What the file is, for the failure line.
        let what: String
    }

    /// Per SYSTEM, like the Disk System's check always was, because a core like BlastEm runs
    /// cartridges that need nothing and the Mega-CD that cannot start without its file.
    /// Systems whose core falls back to a built-in replacement are deliberately absent (the 32X
    /// is in `optionalFirmware`). Every need in a system's list must be met.
    /// Names read from each core's own source: BlastEm's libblastem.c (bios_CD_U/E/J.bin),
    /// beetle-pce's System Card option (syscard3.pce default), beetle-saturn's mednafen/ss/ss.c
    /// (sega_101.bin Japan, mpr-17933.bin elsewhere), and prboom's I_FindFile (system/prboom,
    /// then system).
    static let requiredFirmware: [GameSystem: [FirmwareNeed]] = [
        .fds: [FirmwareNeed(names: ["disksys.rom"], subfolder: nil,
                            what: "the Disk System's startup file")],
        .segacd: [FirmwareNeed(names: ["bios_CD_U.bin", "bios_CD_E.bin", "bios_CD_J.bin"],
                               subfolder: nil,
                               what: "a Sega CD BIOS (U is USA, E is Europe, J is Japan)")],
        .pcecd: [FirmwareNeed(names: ["syscard3.pce", "syscard2.pce", "syscard1.pce",
                                      "gexpress.pce"],
                              subfolder: nil, what: "the PC Engine CD System Card 3")],
        .doom: [FirmwareNeed(names: ["prboom.wad"], subfolder: "prboom",
                             what: "DOOM's data file, which the app normally adds by itself")],
    ]

    /// Firmware a SYSTEM uses when it is there and starts without: not a launch gate, but Settings
    /// lists it and the install action moves it across. A system's files are used all together or
    /// not at all. The 32X: BlastEm runs the player's own pair of start-up files when both are
    /// installed, and Continuum's own start-up code otherwise
    /// (scripts/patches/blastem-32x-startup.patch), so a 32X cartridge needs neither.
    static let optionalFirmware: [GameSystem: [String]] = [
        .sega32x: ["32X_M_BIOS.bin", "32X_S_BIOS.bin"],
    ]

    /// Firmware the chosen CORE needs regardless of system: Beetle Saturn has no HLE BIOS.
    static let requiredCoreFirmware: [String: FirmwareNeed] = [
        mednafenSaturn.coreId: FirmwareNeed(names: ["sega_101.bin", "mpr-17933.bin"],
                                            subfolder: nil,
                                            what: "a Saturn BIOS (sega_101.bin for Japanese "
                                                + "discs, mpr-17933.bin for the rest)"),
    ]

    /// Where the install action ALSO puts a firmware file, because that core looks in a
    /// subfolder of the system directory rather than at its top.
    static let firmwareSubfolders: [String: String] = [
        "dc_boot.bin": "dc",
        "dc_flash.bin": "dc",
        "prboom.wad": "prboom",
    ]

    /// ".nes, .sfc, .smc, ..." for the HUD lines that have to say what is accepted.
    static func extensionList(_ extensions: [String]) -> String {
        extensions.map { ".\($0)" }.joined(separator: ", ")
    }
}

/// Support files that are FREELY LICENSED and therefore DO ship inside the .ipa, unlike a
/// console BIOS. Fetched in CI by scripts/fetch-buildbot-cores.sh into native/ios/build/support,
/// bundled by project.yml as the app's support/ folder, and copied into the system folder by
/// `EngineHost.installBundledSupportFiles` when the cores are declared.
enum CoreSupportFiles {
    /// File name, and the subfolder of the system directory its core reads it from.
    /// prboom.wad is GPL, from libretro-prboom; PrBoom's I_FindFile looks in system/prboom first.
    static let bundled: [(name: String, subfolder: String?)] = [
        (name: "prboom.wad", subfolder: "prboom"),
    ]
}

// MARK: - One row of the Library

/// A game the Library can launch, as found in the app's own Documents directory.
///
/// `id` is the absolute path, which is stable across rescans and unique within a directory.
/// That matters: `List`/`ForEach` identity must never be an array index here, because the
/// array is rebuilt from disk after every import and every delete, and index identity would
/// animate the wrong rows and, worse, could launch the wrong file after a reorder.
struct LibraryEntry: Identifiable, Hashable, Sendable {
    /// The absolute path on disk, inside our sandbox. This is what the core is handed.
    let path: String
    /// The filename exactly as it sits on disk, extension included.
    let name: String
    /// The lowercased extension, already normalised for comparison and display.
    let ext: String
    /// The size of the GAME in bytes, or -1 when nothing about it could be read.
    ///
    /// For a cue sheet this is the sheet's own size PLUS the size of every unique track file it
    /// names that is on disk, because a sheet is a text file of a few dozen bytes and the tracks
    /// sitting beside it are the actual game: Crash Bandicoot is an 87-byte .cue next to a
    /// 632 MB .bin, and the 87 bytes are not what anyone means by the size of the game. For
    /// every other supported format, the cartridge ROMs and the self-contained disc images
    /// alike, it is simply that one file's own size.
    let byteCount: Int64
    /// What scanning the cue sheet for its tracks found, `.notApplicable` for a non-cue entry.
    let cueScan: CueScan
    /// When the file arrived, or nil when the filesystem would not say.
    ///
    /// Read so the library can order a "Recently added" shelf and pick a featured game
    /// DETERMINISTICALLY. That matters more than it sounds: the library array is rebuilt from disk
    /// after every import and every delete, so a hero chosen at random would change on every
    /// rescan. The modification date is used rather than the creation date because a copy into
    /// Documents sets both, and a file dropped in through the Files app is more reliably stamped
    /// with the former. It never takes part in identity, which is still the path alone.
    let addedAt: Date?

    var id: String { path }

    /// What a scan of a cue sheet's FILE lines found.
    ///
    /// Only a `.cue` is ever anything but `.notApplicable`: every other supported format is one
    /// self-contained file whose own size is the whole game. Each way the scan can come up short
    /// is its own case so the row can name it out loud, because "the tracks are not here" is the
    /// exact shape of the commonest import mistake, importing the .cue and leaving the .bin
    /// behind, and it is worth catching in the list rather than as a failed launch.
    enum CueScan: Hashable, Sendable {
        /// Not a cue sheet, so there was nothing to scan.
        case notApplicable
        /// A cue sheet whose own text could not be read, so its tracks could not be counted.
        case unreadable
        /// A cue sheet that was read but names no track file at all.
        case noTracksNamed
        /// A cue sheet naming `present + missing` unique track files.
        case tracks(present: Int, missing: Int)
    }

    init(url: URL) {
        path = url.path
        name = url.lastPathComponent
        let normalisedExtension = url.pathExtension.lowercased()
        ext = normalisedExtension
        let ownBytes = Self.fileSize(of: url)
        addedAt = Self.arrivalDate(of: url)

        // Every format but the cue sheet is one self-contained file, so its own size is the
        // game and there is nothing to add up.
        guard normalisedExtension == "cue" else {
            byteCount = ownBytes
            cueScan = .notApplicable
            return
        }

        guard let sheet = Self.cueText(at: url) else {
            // The sheet itself will not read, so the tracks behind it cannot be counted at all.
            // Its own size alone would read as a complete 87-byte game, which is why the row
            // says this instead of showing that number unqualified.
            byteCount = ownBytes
            cueScan = .unreadable
            return
        }

        let tracks = Self.trackURLs(
            inCueSheet: sheet,
            relativeTo: url.deletingLastPathComponent()
        )
        guard !tracks.isEmpty else {
            byteCount = ownBytes
            cueScan = .noTracksNamed
            return
        }

        // Add up what is actually on disk and count what is not. Each track is only ever
        // stat'ed, never opened.
        var total: Int64 = 0
        var readAnything = false
        var present = 0
        var missing = 0
        if ownBytes >= 0 {
            total = ownBytes
            readAnything = true
        }
        for track in tracks {
            let size = Self.fileSize(of: track)
            if size >= 0 {
                total += size
                present += 1
                readAnything = true
            } else {
                missing += 1
            }
        }

        // -1, and so "size unknown", only when not one single file could be measured. A total
        // built from some of them is still worth showing, and the missing count says what it
        // is missing.
        byteCount = readAnything ? total : -1
        cueScan = .tracks(present: present, missing: missing)
    }

    /// Human-sized size. Hand-rolled rather than routed through a formatter because this is a
    /// diagnostic read-out: it must not be localised and it must not vary by locale.
    var sizeText: String {
        if byteCount < 0 { return "size unknown" }
        let megabytes = Double(byteCount) / (1024.0 * 1024.0)
        if megabytes >= 1.0 {
            return String(format: "%.1f MB", megabytes)
        }
        let kilobytes = Double(byteCount) / 1024.0
        if kilobytes >= 1.0 {
            return String(format: "%.0f KB", kilobytes)
        }
        // Rounding a sub-kilobyte file to "0 KB" reads as an empty or broken import when the
        // file is perfectly fine, so the real byte count goes out instead. A cue sheet with its
        // tracks present no longer lands here, because its size is now the whole game, but a
        // sheet whose tracks are missing still does, and a bare 87 bytes next to the missing
        // note is exactly the read-out that case deserves.
        return "\(byteCount) bytes"
    }

    /// The secondary row line, built as a `String` so `Text` takes its verbatim initialiser.
    ///
    /// It names the core the row will launch on, read from the same `CoreCatalog.routes` the
    /// launch path uses. That is deliberate: a routing mistake shows up in the list, before a
    /// tap, instead of as a game that boots on the wrong emulator. Whatever else gets inserted,
    /// the core name stays LAST, so that affordance is where it has always been.
    var detail: String {
        routedDetail(ps1CoreId: nil)
    }

    /// Same line as `detail`, but a PlayStation row names the core Settings will launch.
    ///
    /// Nil keeps the table default, which is PCSX ReARMed. Passing the Settings choice is
    /// what stops a Beetle session from being labelled ReARMed on the game page and in the
    /// Library. Every other system ignores the override, inside `routeLabel`.
    func routedDetail(ps1CoreId: String?) -> String {
        var parts = [ext.uppercased(), sizeText]
        parts.append(contentsOf: cueNotes)
        parts.append(CoreCatalog.routeLabel(forPath: path, ps1CoreId: ps1CoreId))
        return parts.joined(separator: " · ")
    }

    /// The cue-specific notes that sit between the size and the core name.
    ///
    /// Empty for a format that is one file, and empty for a cue sheet whose every track was
    /// found: a healthy row reads exactly as it did before. Anything else is spelled out, since
    /// a size that quietly excludes a track the game needs is worse than no size at all.
    var cueNotes: [String] {
        switch cueScan {
        case .notApplicable:
            return []
        case .unreadable:
            return ["cue sheet unreadable, tracks not counted"]
        case .noTracksNamed:
            return ["cue names no track file"]
        case let .tracks(_, missing):
            if missing < 1 { return [] }
            return [missing == 1 ? "1 track missing" : "\(missing) tracks missing"]
        }
    }

    // MARK: Measuring a game that is more than one file

    /// The size of one file in bytes, or -1 when it could not be read.
    ///
    /// Stats the file and never opens it. That is not an optimisation, it is the constraint: a
    /// PlayStation track is hundreds of megabytes, and reading one just to measure it would
    /// stall the UI on every rescan and could be fatal on memory. The only file this type ever
    /// reads the contents of is the cue sheet, which is well under a kilobyte.
    private static func fileSize(of url: URL) -> Int64 {
        guard let values = try? url.resourceValues(forKeys: [.fileSizeKey]),
              let size = values.fileSize
        else { return -1 }
        return Int64(size)
    }

    /// When the file arrived, modification date first and creation date as the fallback.
    ///
    /// Stats only, like `fileSize`, so a rescan of a library of PlayStation discs still opens
    /// nothing. Nil is a perfectly good answer: the shelf and the hero both fall back to name
    /// order, which is stable for the same reason a date is.
    private static func arrivalDate(of url: URL) -> Date? {
        guard let values = try? url.resourceValues(forKeys: [.contentModificationDateKey,
                                                            .creationDateKey])
        else { return nil }
        return values.contentModificationDate ?? values.creationDate
    }

    /// The text of a cue sheet, or nil when it cannot be read at all.
    ///
    /// UTF-8 first, then Latin-1, because a sheet written by an older Windows ripper is not
    /// always UTF-8 and a single stray high byte would otherwise make the whole sheet
    /// unreadable. Latin-1 cannot fail on any byte sequence, so nil here means the read itself
    /// failed, not that the text was merely odd.
    ///
    /// Without a byte-order mark at the front (Notepad writes one): left on, it became part of
    /// the first line's FILE keyword, so a sheet's first track was never counted.
    private static func cueText(at url: URL) -> String? {
        if let utf8 = try? String(contentsOf: url, encoding: .utf8) {
            return GameShare.droppingByteOrderMark(utf8)
        }
        return (try? String(contentsOf: url, encoding: .isoLatin1))
            .map(GameShare.droppingByteOrderMark)
    }

    /// Every unique track file a cue sheet names, resolved against the sheet's own directory.
    ///
    /// Resolution is relative to the SHEET, not to Documents. Imports land flat today so the two
    /// are the same directory, but the filenames in a sheet are written relative to the sheet,
    /// and resolving them that way is what stays correct if that ever changes.
    ///
    /// Deduplicated by resolved path, and that is not a nicety: a sheet may name the same .bin
    /// on more than one FILE line, and counting it twice would report a 632 MB game as 1.2 GB.
    /// A genuine multi-track dump names several DIFFERENT files, and every one of those counts.
    static func trackURLs(inCueSheet text: String, relativeTo directory: URL) -> [URL] {
        var seen = Set<String>()
        var tracks: [URL] = []

        // Splitting on `isNewline` handles CRLF as well as LF, because Swift treats "\r\n" as
        // one grapheme, and cue sheets are very often CRLF.
        for line in text.split(whereSeparator: { $0.isNewline }) {
            // Every line is offered, and anything that does not name a file comes back nil:
            // TRACK, INDEX and PREGAP name none, and a malformed FILE line is skipped rather
            // than guessed at. A half-written sheet must not take the whole Library down.
            guard let filename = cueFilename(inCueLine: String(line)) else { continue }

            let resolved = directory.appendingPathComponent(filename).standardizedFileURL
            // Keyed on the RESOLVED path rather than the name as written, so two spellings of
            // one file cannot both be counted.
            if seen.insert(resolved.path).inserted {
                tracks.append(resolved)
            }
        }

        return tracks
    }

    /// The track filename a single cue-sheet line names, or nil when it names none.
    ///
    /// Pure and self-contained, which is what lets the cases that cannot be reproduced on a
    /// device, a quoted name with spaces, an unquoted one, a lone quote, each be reasoned about
    /// in isolation. The FILE test lives here rather than in the caller so there is exactly one
    /// of it, and so that handing this function any other line is safe.
    static func cueFilename(inCueLine line: String) -> String? {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        let tokens = trimmed.split(whereSeparator: { $0.isWhitespace })
        // Case-insensitive on the first token: sheets in the wild write FILE, and some rippers
        // write file.
        guard let keyword = tokens.first, keyword.lowercased() == "file" else { return nil }

        // Normally quoted, and that is the case that matters. Everything between the FIRST quote
        // and the LAST quote on the line, which is what keeps a name with spaces in it whole:
        //     FILE "Crash Bandicoot (USA).bin" BINARY
        if let firstQuote = trimmed.firstIndex(of: "\"") {
            guard let lastQuote = trimmed.lastIndex(of: "\""), firstQuote < lastQuote else {
                // A single lone quote. Anything read out of that would be a guess, so the line
                // is skipped rather than turned into a filename that was never written.
                return nil
            }
            let quoted = trimmed[trimmed.index(after: firstQuote)..<lastQuote]
                .trimmingCharacters(in: .whitespaces)
            return quoted.isEmpty ? nil : quoted
        }

        // Unquoted: the name is what sits between FILE and the trailing format keyword, which is
        // one of BINARY, MOTOROLA, AIFF, WAVE or MP3. So the last token is dropped and the rest
        // rejoined, which keeps an unquoted name with spaces in it intact:
        //     FILE my game.bin BINARY  ->  my game.bin
        // Fewer than three tokens means there is no name between the keyword and the format, so
        // there is nothing to take.
        guard tokens.count >= 3 else { return nil }
        let filename = tokens.dropFirst().dropLast().joined(separator: " ")
        return filename.isEmpty ? nil : filename
    }
}

// MARK: - The engine, owned once

/// How an engine refusal reads on screen. Without this, `"\(error)"` and
/// `error.localizedDescription` (UniFFI's `errorDescription` is `String(reflecting:)`, which
/// falls back to this) print the generated enum as code, `SaveState(reason: "…")`, in the middle
/// of a sentence read on the phone. The sentence around it already says what was being done, so
/// most cases are the engine's own reason and nothing else.
extension EngineError: CustomStringConvertible {
    public var description: String {
        switch self {
        case .NoSession:
            return "no game is running"
        case let .CoreUnavailable(coreId, reason):
            return "the \(coreId) emulator is unavailable: \(reason)"
        case let .ContentRejected(reason):
            return "the game file was refused: \(reason)"
        case let .SaveState(reason), let .Cheat(reason), let .CoreOption(reason),
             let .Memory(reason), let .Achievements(reason), let .Graphics(reason),
             let .Other(reason):
            return reason
        }
    }
}

/// Which PlayStation core a Library launch uses.
///
/// Soft PCSX ReARMed remains the everyday default. Beetle PSX HW is the step 4
/// SET_HW_RENDER proof core: it ships in the IPA when Mac CI builds ios-all, and this
/// preference is how a device session selects it without rewriting the extension table.
enum Ps1CoreChoice: String, CaseIterable, Identifiable {
    case pcsxReARMed = "pcsx_rearmed"
    case beetlePsxHw = "mednafen_psx_hw"

    var id: String { rawValue }

    /// Core id handed to `CoreCatalog.core(forExtension:ps1CoreId:)`.
    var coreId: String { rawValue }

    var label: String {
        switch self {
        case .pcsxReARMed: return "PCSX ReARMed"
        case .beetlePsxHw: return "Beetle PSX HW"
        }
    }
}

/// Holds the engine for the app's lifetime.
///
/// One instance, created once. The engine is `Send + Sync` on the Rust side, it is a
/// `Mutex<EmulatorBridge>`, so it is safe to reach from any actor, which is exactly why
/// `RefCell` was not an option there.
@MainActor
final class EngineHost: ObservableObject {
    let engine: ContinuumEngine

    /// Fit, filter, fast-forward multiplier, volume and the rewind budget.
    ///
    /// Its own object rather than more properties here, following `artwork`: it owns its own
    /// storage keys and defaults, and re-asserts them into an engine whose pacer and frame
    /// target do not survive a session. See `EmulationSettings`.
    let emulation: EmulationSettings

    /// DS / 3DS layout and swap, the TV, and trackpad mode. See ScreenModes.swift.
    let screenModes: ScreenModes

    /// Bumped whenever the engine moved a screen (layout, swap, orientation, a TV), so the picture
    /// area and the touch screen are asked for again.
    @Published var screenLayoutVersion = 0

    /// Per-frame telemetry, written by the display link on EVERY frame, so deliberately NOT
    /// @Published: each assignment told every view watching the host to redraw, and the library
    /// watches the host, so it redrew 60-120 times a second even with no game running.
    /// `publishTelemetryIfDue()` tells the views about all of these at most four times a second,
    /// and only while a game is on screen. The same goes for `hardwareFrameLive` and the audio
    /// read-outs further down.
    var frameCount: UInt64 = 0
    var displayFps: Double = 0
    var dropped: UInt32 = 0
    @Published var status: String = "waiting for the surface" {
        // Every line, with its time, into the activity log a feedback report sends (Feedback.swift).
        didSet { FeedbackCenter.record(status) }
    }
    /// A line for the player that pops up over the Library, just above the tabs, and fades
    /// (LibraryShell's `popUpLine`): "Moved 23 files that aren't games to the Not games folder in
    /// Files.", and an import's result ("Added 3 games."). It is kept apart from `status`, because
    /// at launch "surface ready" and the sync write over that line straight away, and the pop-up
    /// only takes problem lines from `status`. The Library takes it and clears it, so the same line
    /// can come again later; one that arrives while a game is open waits for the Library.
    @Published var libraryNotice: String = ""
    @Published var gpu: String = ""
    /// The on-screen BIOS/HLE line. Written when the cores are declared at attach, and
    /// refreshed whenever a core loads, so a missing BIOS is a legible condition BEFORE a game
    /// is tapped rather than a silent drop in compatibility afterwards. Empty for a core that
    /// declares no BIOS names (see `CoreSpec.biosNames`).
    @Published var bios: String = ""
    /// The on-screen core line: how many cores were declared, and which dylibs are not
    /// in the bundle.
    ///
    /// Written once when the surface attaches. Its whole job is to answer "is the core even
    /// shipped" before the user taps a game, because a dylib that failed to embed and a core
    /// that fails to load look identical from the Library otherwise.
    @Published var cores: String = ""
    /// True once a ROM has been launched. Drives the HUD affordance label and re-entrancy.
    @Published var running = false

    /// Set after parallel_n64 `retro_load_game` returns; cleared after the first `retro_run`.
    ///
    /// The display-link tick reads this so a freeze on the first frame leaves "N64 first tick…"
    /// on the status line instead of "N64 load ok", which is how we tell load from tick without
    /// guessing at core options.
    var n64AwaitingFirstTick = false

    /// Last N64 diagnostic crumb restored from disk. Empty when the previous N64 attempt reached
    /// "tick ok" (cleared on success) or when N64 has never been tapped. Surfaced in the Library
    /// (its pop-up line when it reads as a problem, and the diagnostic block) and in Settings
    /// without starting a game, so a freeze → force-quit still leaves a readable line.
    @Published var lastN64Crumb: String = ""

    /// The game currently on screen, or nil when the Library is showing.
    ///
    /// This is what switches between the two screens, and it is the ENTRY rather than a `Bool` on
    /// purpose: the player screen needs the filename for its title bar and the extension to decide
    /// which pad to draw, and holding the entry means neither has to be looked up a second time or
    /// stored twice. Set only on `launch`'s success path, cleared only in `stopSession`.
    ///
    /// Also the one place play time is recorded (`PlayHistory`, LookTheme.swift): every way a game
    /// opens or closes passes through this property, the bundled players included.
    @Published var activeEntry: LibraryEntry? {
        didSet {
            guard oldValue?.id != activeEntry?.id else { return }
            if oldValue != nil { PlayHistory.shared.ended() }
            if let entry = activeEntry { PlayHistory.shared.began(entry.name) }
        }
    }
    /// The bundled player (Flash, J2ME) running the active game, or nil. See WebPlayers.swift.
    @Published var webPlayer: WebPlayerSession?
    /// That player's picture aspect (movie stage or phone screen), 0 when none.
    @Published var webPlayerAspect: CGFloat = 0
    /// The Flash / J2ME settings sheet.
    @Published var webPlayerSettingsOpen = false
    /// Forwards the volume and mute settings to the running player.
    var webPlayerVolumeWatch: AnyCancellable?

    /// Whether the engine is paused. Kept in step with `engine.pause()` and `engine.resume(...)`
    /// so the control can show which of the two it will do next.
    @Published var paused = false

    /// Whether the full diagnostic block is on screen.
    ///
    /// The block itself is unchanged and nothing in it was dropped; it simply stopped being
    /// permanently in front of the game. A failure is still legible with this off: a problem line
    /// pops up over the Library (LibraryShell's `popUpLine`) and over a game (`StatusFlash`).
    @Published var showDiagnostics = false

    /// Which PlayStation core launches `.cue` / `.chd` / `.pbp` / `.iso` and friends.
    ///
    /// Default stays PCSX ReARMed (software). Beetle PSX HW is for step 4 SET_HW_RENDER on a
    /// device IPA; flipping this does not change the file-extension table, only the core id
    /// `launch` hands to `ensureCoreLoaded`. Persisted so a step-4 test session survives relaunch.
    @Published var ps1CoreChoice: Ps1CoreChoice = .pcsxReARMed {
        didSet {
            guard oldValue != ps1CoreChoice else { return }
            UserDefaults.standard.set(ps1CoreChoice.rawValue, forKey: Self.ps1CoreKey)
            // BIOS line must name Beetle vs ReARMed honestly when the picker flips.
            refreshBiosReadoutForSelectedPs1()
        }
    }

    /// Bumped when a non-PlayStation core choice changes, so rows that name a core re-read it.
    /// The choice itself lives in UserDefaults (`CoreCatalog.storedCoreChoice`), because the
    /// routing functions that read it are static and run outside this object.
    @Published private(set) var coreChoiceVersion: UInt = 0

    /// The core a system with two cores launches on: the stored choice, or its default.
    func coreChoice(for system: GameSystem) -> String {
        if system == .ps1 { return ps1CoreChoice.coreId }
        return CoreCatalog.storedCoreChoice(for: system)
            ?? CoreCatalog.coreOptions(for: system).first
            ?? ""
    }

    /// Chooses the core a system launches on from its `CoreCatalog.coreChoices` list. Takes
    /// effect at the next launch, and says so, including when the choice was refused.
    func setCoreChoice(_ coreId: String, for system: GameSystem) {
        if system == .ps1 {
            if let choice = Ps1CoreChoice(rawValue: coreId) { ps1CoreChoice = choice }
            return
        }
        guard CoreCatalog.coreOptions(for: system).contains(coreId) else {
            status = "\(coreId) is not a core for \(system.displayName); the choice is unchanged"
            return
        }
        guard coreChoice(for: system) != coreId else { return }
        UserDefaults.standard.set(coreId, forKey: CoreCatalog.coreChoiceKey(for: system))
        coreChoiceVersion &+= 1
        FeedbackCenter.step("core choice: \(system.rawValue) -> \(coreId)")
        // "Mesen", not "Mesen (NES, SNES)": the line already names the system.
        let name = SaveStates.shortCoreName(coreId)
        status = "\(system.displayName) games now launch on \(name), from the next launch"
    }

    /// The cores one game can run on (its system's choices), or empty when it has only one.
    func coreOptions(for entry: LibraryEntry) -> [String] {
        guard let system = CoreCatalog.system(for: entry) else { return [] }
        return CoreCatalog.coreOptions(for: system)
    }

    /// "" means "follow the system's Settings choice".
    func gameCoreChoice(for entry: LibraryEntry) -> String {
        guard let system = CoreCatalog.system(for: entry) else { return "" }
        return CoreCatalog.gameCoreChoice(forPath: entry.path, system: system) ?? ""
    }

    func setGameCoreChoice(_ coreId: String, for entry: LibraryEntry) {
        let key = CoreCatalog.gameCoreChoiceKey(forPath: entry.path)
        if coreId.isEmpty {
            UserDefaults.standard.removeObject(forKey: key)
        } else {
            UserDefaults.standard.set(coreId, forKey: key)
        }
        coreChoiceVersion &+= 1
        let name = coreId.isEmpty ? "the Settings choice" : SaveStates.shortCoreName(coreId)
        status = "\(entry.name) now launches on \(name), from the next launch"
        FeedbackCenter.step("core choice: \(entry.name) -> \(coreId.isEmpty ? "system default" : coreId)")
    }

    /// One line per system or core that uses firmware, for the Settings BIOS section, in plain
    /// words: "Sega CD: needs bios_CD_U.bin, bios_CD_E.bin or bios_CD_J.bin", "DOOM: ready",
    /// "Handy (Atari Lynx): works without a BIOS (looks for lynxboot.img)". Read fresh from the
    /// system folder each time Settings asks.
    func firmwareChecklist() -> [(label: String, value: String)] {
        let dir = systemDirectory()
        func present(_ names: [String], _ subfolder: String?) -> [String] {
            guard let dir else { return [] }
            return names.filter { Self.firmwarePresent($0, subfolder: subfolder, in: dir) }
        }
        /// "a, b or c": any one of them will do.
        func anyOf(_ names: [String]) -> String {
            guard names.count > 1, let last = names.last else { return names.first ?? "" }
            return names.dropLast().joined(separator: ", ") + " or " + last
        }
        var rows: [(label: String, value: String)] = []
        // One line per system, so the 32X's two files read as one line rather than as a "using"
        // beside a "works without" for the same system.
        for system in GameSystem.allCases {
            let needs = CoreCatalog.requiredFirmware[system] ?? []
            if needs.isEmpty, let optional = CoreCatalog.optionalFirmware[system] {
                // All of them or none: one 32X file without the other is not used.
                let all = present(optional, nil).count == optional.count
                rows.append((label: system.displayName,
                             value: all
                                ? "using \(optional.joined(separator: " and "))"
                                : "works without a BIOS (looks for \(optional.joined(separator: " and ")))"))
                continue
            }
            guard !needs.isEmpty else { continue }
            let missing = needs.filter { present($0.names, $0.subfolder).isEmpty }
            rows.append((label: system.displayName,
                         value: missing.isEmpty
                            ? "ready"
                            : "needs " + missing.map { anyOf($0.names) }.joined(separator: " and ")))
        }
        for spec in CoreCatalog.all where !spec.biosNames.isEmpty {
            let found = spec.biosNames.filter { name in
                present([name], CoreCatalog.firmwareSubfolders[name]).isEmpty == false
            }
            let value: String
            if !found.isEmpty {
                value = "using \(found.joined(separator: ", "))"
            } else if spec.biosRequired {
                value = "needs \(anyOf(spec.biosNames))"
            } else {
                value = "works without a BIOS (looks for \(spec.biosNames.joined(separator: ", ")))"
            }
            rows.append((label: spec.displayName, value: value))
        }
        return rows
    }

    /// What the SAFE half of the JIT probe found, read once at startup.
    ///
    /// Safe means it maps an executable page and releases it without writing to it or running it.
    /// The half that runs code is behind a button in Settings, because it can get the app killed
    /// and used to do that ON LAUNCH: see `EmulatorBridge.jitProbe` and `jitProbeExecution`.
    ///
    /// Read ONCE rather than on demand, and kept, because the answer cannot change while the app
    /// is running: it is a property of the installed binary's entitlements and the signature that
    /// carried them. Probing repeatedly would map and unmap a page for an answer already known.
    ///
    /// It is here at all because it decides whether N64 is possible. An N64 interpreter is far too
    /// slow to be playable, so every usable N64 core needs a recompiler, and a recompiler needs to
    /// be able to write instructions into memory and jump to them. The entitlements have been in
    /// the build since the beginning and had never been exercised.
    @Published var jitLine: String = ""

    /// Where JIT stands right now (Settings, Technical details). Read again whenever the app comes
    /// back to the front and before a core loads, because a JIT app can switch it on at any time.
    @Published var jitReport: JitReport?

    /// What happened to the last "Turn on JIT with StikDebug" tap, shown under the button. Empty
    /// until it is tapped. Without it a phone with no StikDebug showed nothing at all (owner,
    /// build 224: "it does nothing absolutely nothing").
    @Published var jitAskLine: String = ""

    /// "Use JIT when it's available". On unless the user turns it off; applies from the next game.
    @Published var useJitWhenAvailable: Bool =
        UserDefaults.standard.object(forKey: "continuum.useJit") as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(useJitWhenAvailable, forKey: "continuum.useJit")
            engine.setJitAllowed(allowed: useJitWhenAvailable)
            refreshJit()
        }
    }

    /// Reads the JIT state again, and finishes turning JIT on if this phone needed a second step
    /// and the app is the one that asked for it.
    ///
    /// Cheap: two flag reads and two sysctls. The second step only ever runs on a phone that needs
    /// it, with a JIT app attached that the app itself asked for; see `crate::jit::prepare_now`.
    func refreshJit() {
        let report = engine.prepareJit(askedForIt: false)
        jitReport = report
        if report.on { jitAskLine = "" }
        let frameworks = Bundle.main.privateFrameworksURL
        let present = Self.jitBuilds.filter { build in
            frameworks.map {
                FileManager.default.fileExists(atPath: $0.appendingPathComponent(build.library).path)
            } ?? false
        }.map { $0.system }
        jitLine = readableJitLine(report.technical + "; JIT builds in this copy: "
            + (present.isEmpty ? "none" : present.joined(separator: ", "))
            + " (PSP and 3DS use JIT from their regular build)")
    }

    /// The second builds of the cores whose recompiler is chosen when they are compiled
    /// (scripts/build-core.sh, "THE JIT BUILDS"). The engine loads one in place of the regular
    /// build only when JIT is on (`EmulatorBridge.coreLibraryFor`).
    static let jitBuilds: [(system: String, library: String)] = [
        ("PlayStation", "pcsx_rearmed_jit_libretro_ios.dylib"),
        ("N64", "parallel_n64_jit_libretro_ios.dylib"),
        ("Dreamcast", "flycast_jit_libretro_ios.dylib"),
    ]

    /// Finishes turning JIT on, on a phone that needs its code memory blessed first. The button
    /// for this says what it needs, because the step only works with the right JIT app attached.
    func setUpJitNow() {
        status = "setting JIT up..."
        let report = engine.prepareJit(askedForIt: true)
        jitReport = report
        jitLine = readableJitLine(report.technical)
        status = report.on ? "JIT is on. Open a game to use it." : report.sentence
    }

    /// Asks StikDebug to attach and turn JIT on for this copy, the way StikJIT's guide describes:
    /// the bundle id, this process's id, and on a phone that needs its code memory blessed, the
    /// name of the script that does the blessing. If StikDebug is not installed iOS does nothing.
    func askStikDebugForJit() {
        guard let bundleId = Bundle.main.bundleIdentifier else { return }
        // Told before the app leaves the front, so that when it comes back the engine knows the
        // right script was asked for and may finish the job by itself.
        engine.noteJitEnablerAsked()
        var parts = URLComponents()
        parts.scheme = "stikdebug"
        parts.host = "enable-jit"
        var items = [
            URLQueryItem(name: "bundle-id", value: bundleId),
            URLQueryItem(name: "pid", value: String(getpid())),
        ]
        if let script = jitReport?.stikdebugScript, !script.isEmpty {
            items.append(URLQueryItem(name: "script-name", value: script))
        }
        parts.queryItems = items
        guard let url = parts.url else {
            jitAskLine = "Couldn't ask StikDebug. Try again."
            return
        }
        jitAskLine = "Opening StikDebug..."
        UIApplication.shared.open(url) { [weak self] opened in
            Task { @MainActor in
                if !opened {
                    let line = "StikDebug didn't open. Install StikDebug, open it once, then tap this again."
                    self?.status = line
                    self?.jitAskLine = line
                }
            }
        }
    }

    /// Whether MoltenVK loaded and answered, read once at startup.
    ///
    /// The gate on every system that renders through a GPU rather than in software: Dreamcast, PSP,
    /// the 3DS, and an N64 that runs at a playable speed. All four are unreachable while the app can
    /// only show pixels a core rasterised on the CPU. See `vulkan_probe.rs`.
    @Published var vulkanLine: String = ""

    /// True once this session has seen `TickTelemetry.hardwareFrame` (Beetle set_image path).
    @Published var sawHardwareFrame = false
    /// Live HW-frame bit from the latest tick. Soft cores stay false. Not @Published, like the
    /// other per-frame values; see `frameCount`. `sawHardwareFrame` above stays published, because
    /// it changes at most once a session.
    var hardwareFrameLive = false

    /// Per-system on-screen pad layouts (Manic/Delta-style: a GBA skin must not overwrite PS1).
    ///
    /// Keyed by `GameSystem.rawValue`. Absent key means that system still uses
    /// `touchLayoutFallback` (migrated from the old single global layout) or `.standard`.
    /// `touchLayoutsVersion` bumps so SwiftUI re-reads without republishing a fat dictionary
    /// on every drag; the editor still commits only on settle.
    private var touchLayoutsBySystem: [String: TouchLayout] = [:]
    /// Pre-v2 single layout, kept as the default for systems the user has not customized yet.
    private var touchLayoutFallback: TouchLayout?
    @Published private(set) var touchLayoutsVersion: UInt = 0

    /// Layout for one console. Player and editor both go through here.
    func touchLayout(for system: GameSystem) -> TouchLayout {
        let raw = touchLayoutsBySystem[system.rawValue] ?? touchLayoutFallback ?? .standard
        return raw.sanitised
    }

    /// Writes one system's layout and persists the whole map.
    func setTouchLayout(_ layout: TouchLayout, for system: GameSystem) {
        let clean = layout.sanitised
        if clean.isStandard {
            if touchLayoutsBySystem.removeValue(forKey: system.rawValue) == nil {
                // Still standard and no override — nothing to persist.
                return
            }
        } else if touchLayoutsBySystem[system.rawValue] == clean {
            return
        } else {
            touchLayoutsBySystem[system.rawValue] = clean
        }
        persistTouchLayouts()
        touchLayoutsVersion &+= 1
    }

    /// Clears every per-system override and the migrated global fallback.
    func resetAllTouchLayouts() {
        let hadLayouts = !touchLayoutsBySystem.isEmpty || touchLayoutFallback != nil
        let hadSkins = !touchSkinsByID.isEmpty
        guard hadLayouts || hadSkins else { return }
        touchLayoutsBySystem.removeAll()
        touchLayoutFallback = nil
        UserDefaults.standard.removeObject(forKey: Self.touchLayoutsKey)
        UserDefaults.standard.removeObject(forKey: Self.touchLayoutKey)
        touchLayoutsVersion &+= 1
        if hadSkins {
            for key in Array(touchSkinsByID.keys) {
                removeSkinFiles(id: key)
            }
            touchSkinsByID.removeAll()
            touchSkinImages.removeAll()
            UserDefaults.standard.removeObject(forKey: Self.touchSkinsKey)
            skinLibrary = SkinLibraryIndex()
            UserDefaults.standard.removeObject(forKey: Self.skinLibraryKey)
            skinEditsByID.removeAll()
            UserDefaults.standard.removeObject(forKey: Self.skinEditsKey)
            touchSkinsVersion &+= 1
        }
    }

    private func persistTouchLayouts() {
        var payload: [String: Data] = [:]
        for (key, layout) in touchLayoutsBySystem {
            guard let data = layout.storedRepresentation else {
                status = "could not save the \(key) control layout; it still applies to this session"
                continue
            }
            payload[key] = data
        }
        if payload.isEmpty {
            UserDefaults.standard.removeObject(forKey: Self.touchLayoutsKey)
            return
        }
        guard let encoded = try? JSONEncoder().encode(payload) else {
            status = "could not save control layouts; they still apply to this session"
            return
        }
        UserDefaults.standard.set(encoded, forKey: Self.touchLayoutsKey)
    }

    // MARK: The skin library (many skins per system, one per game, Manic and Delta files)
    //
    // Every imported skin is stored under its own id: its visual here, its art, pieces and sound
    // under Skins/ named after the id. `skinLibrary` (SkinLibrary.swift) says which id a system
    // or a game uses. Every reader below takes a `GameSystem` and resolves the id through the
    // library, so the player, the layout editor and the skin editor all draw the same skin.
    //
    // Skins from before the library were keyed by system id. That key is now their skin id, so
    // their files (Skins/gba.pdf, Skins/pieces/gba/...) are found where they always were.

    private var touchSkinsByID: [String: DeltaSkinVisual] = [:]
    /// Decoded UIImage cache keyed by skin id. Cleared when a skin is replaced or removed.
    private var touchSkinImages: [String: UIImage] = [:]
    @Published private(set) var touchSkinsVersion: UInt = 0
    /// Which skin each system and each game uses. Persisted beside the visuals.
    private(set) var skinLibrary = SkinLibraryIndex()

    /// The skin drawn on `system` right now: the running game's own choice when that game is on
    /// this system, then the system's default, then the sharing rules. Nil is the built-in pad.
    func activeSkinID(for system: GameSystem) -> String? {
        let gameKey: String?
        if let entry = activeEntry, activeSystem == system {
            gameKey = Self.skinGameKey(entry)
        } else {
            gameKey = nil
        }
        guard let id = skinLibrary.resolve(system: system.rawValue, gameKey: gameKey),
              touchSkinsByID[id] != nil else { return nil }
        return id
    }

    /// Games are keyed by file name, which survives a reinstall that moves the sandbox path.
    static func skinGameKey(_ entry: LibraryEntry) -> String { entry.name }

    private func activeVisual(for system: GameSystem) -> (id: String, visual: DeltaSkinVisual)? {
        guard let id = activeSkinID(for: system), let visual = touchSkinsByID[id] else { return nil }
        return (id, visual)
    }

    func skinVisual(for system: GameSystem) -> DeltaSkinVisual? {
        activeVisual(for: system)?.visual
    }

    func skinImage(for system: GameSystem) -> UIImage? {
        let _ = touchSkinsVersion
        guard let found = activeVisual(for: system) else { return nil }
        let id = found.id
        let visual = found.visual
        if let cached = touchSkinImages[id] {
            return cached
        }
        guard let kind = visual.assetKind else { return nil }
        let url = skinAssetURL(id: id, kind: kind)
        guard let data = try? Data(contentsOf: url), !data.isEmpty else { return nil }
        let mapping = CGSize(width: visual.mappingWidth, height: visual.mappingHeight)
        guard let image = DeltaSkinImporter.makeUIImage(from: data, kind: kind, mappingSize: mapping)
        else { return nil }
        touchSkinImages[id] = image
        return image
    }

    func skinScreenOutput(for system: GameSystem) -> DeltaSkinNormalizedRect? {
        // Through the edit overlay, so a hole moved in the skin editor is where the picture goes.
        if let face = skinEditableFace(for: system, landscape: false, edited: true),
           let first = face.screens.first {
            return first.output
        }
        return skinVisual(for: system)?.screenOutput
    }

    func skinMapping(for system: GameSystem) -> CGSize {
        guard let visual = skinVisual(for: system),
              visual.mappingWidth > 0, visual.mappingHeight > 0 else { return .zero }
        return CGSize(width: visual.mappingWidth, height: visual.mappingHeight)
    }

    func skinLandscapeImage(for system: GameSystem) -> UIImage? {
        let _ = touchSkinsVersion
        guard let found = activeVisual(for: system) else { return nil }
        let id = found.id
        let visual = found.visual
        let key = landscapeSkinCacheKey(id)
        if let cached = touchSkinImages[key] {
            return cached
        }
        guard let face = visual.landscape, let kind = face.assetKind else { return nil }
        let url = skinAssetURL(id: id, kind: kind, landscape: true)
        guard let data = try? Data(contentsOf: url), !data.isEmpty else { return nil }
        let mapping = CGSize(width: face.mappingWidth, height: face.mappingHeight)
        guard let image = DeltaSkinImporter.makeUIImage(from: data, kind: kind, mappingSize: mapping)
        else { return nil }
        touchSkinImages[key] = image
        return image
    }

    func skinLandscapeScreen(for system: GameSystem) -> DeltaSkinNormalizedRect? {
        if let face = skinEditableFace(for: system, landscape: true, edited: true),
           let first = face.screens.first {
            return first.output
        }
        return skinVisual(for: system)?.landscape?.screenOutput
    }

    func skinLandscapeMapping(for system: GameSystem) -> CGSize {
        guard let face = skinVisual(for: system)?.landscape,
              face.mappingWidth > 0, face.mappingHeight > 0 else { return .zero }
        return CGSize(width: face.mappingWidth, height: face.mappingHeight)
    }

    func skinLandscapeLayout(for system: GameSystem) -> TouchLayout? {
        skinVisual(for: system)?.landscape?.layout.sanitised
    }

    func setLandscapeSkinLayout(_ layout: TouchLayout, for system: GameSystem) {
        guard let found = activeVisual(for: system) else { return }
        let id = found.id
        var visual = found.visual
        guard var face = visual.landscape else { return }
        let clean = layout.sanitised
        if face.layout == clean { return }
        face.layout = clean
        visual.landscape = face
        touchSkinsByID[id] = visual
        persistTouchSkins()
        touchSkinsVersion &+= 1
    }

    private func landscapeSkinCacheKey(_ id: String) -> String {
        id + "#landscape"
    }

    /// Adds an imported .manicskin or .deltaskin to the library and makes it `system`'s default
    /// (and, unless another console was chosen for it, the default of every other system the file
    /// names that has none yet).
    ///
    /// Importing a skin whose `identifier` is already in the library for the same systems
    /// replaces that one rather than adding a twin, so an updated skin file is an update.
    func applyImportedSkin(_ result: DeltaSkinImportResult, for system: GameSystem) {
        // A console other than the file's own means "Import for" chose it, and then the skin goes
        // to that console ONLY. Its controls are mapped for that console just below, so handing it
        // to every console the file names as well made a GBA skin imported "for N64" GBA's default
        // with N64 buttons. Every caller that does not choose passes `previewSystem`, so this is
        // the signal the callers already give.
        let chosenConsole = system != result.previewSystem
        let result = result.applying(system: system)
        var systems = [system.rawValue]
        if !chosenConsole {
            for other in result.systemIDs where !systems.contains(other) {
                systems.append(other)
            }
        }
        let id: String
        // Older copies of this same named skin, removed only after the new files have landed.
        var retire: [String] = []
        if let stable = SkinLibraryIndex.stableID(identifier: result.identifier, systems: systems) {
            // The same file names itself the same way on every phone, so the id is the same too.
            id = stable
            let incomingSystems = Set(systems.map { $0.lowercased() })
            for old in Array(skinLibrary.records.keys) where old != stable {
                guard let existing = skinLibrary.records[old] else { continue }
                let sameName = existing.identifier.compare(
                    result.identifier, options: [.caseInsensitive, .diacriticInsensitive]
                ) == .orderedSame
                let sameSystems = Set(existing.systems.map { $0.lowercased() }) == incomingSystems
                guard sameName, sameSystems else { continue }
                retire.append(old)
            }
        } else {
            id = SkinLibraryIndex.newID()
        }

        var visual = result.visual
        // Drop asset metadata if bytes failed to load — avoid a "present" skin with no picture.
        if result.assetData == nil {
            visual.assetFileName = nil
            visual.assetKind = nil
        }
        var portraitSaved = true
        var portraitImage: UIImage?
        if let data = result.assetData, let kind = visual.assetKind {
            do {
                try persistSkinAsset(data, id: id, kind: kind, landscape: false)
                let mapping = CGSize(width: visual.mappingWidth, height: visual.mappingHeight)
                portraitImage = DeltaSkinImporter.makeUIImage(from: data, kind: kind, mappingSize: mapping)
            } catch {
                portraitSaved = false
                status = "skin art could not be saved for \(system.displayName): \(error.localizedDescription)"
            }
        }
        // A replacement that did not land must not drop the copy already in the library.
        if !portraitSaved, skinLibrary.records[id] != nil || !retire.isEmpty {
            status = "skin art could not be saved for \(system.displayName). "
                + "The skin already in the library was left as it was."
            return
        }
        if !portraitSaved {
            visual.assetFileName = nil
            visual.assetKind = nil
        }
        // A re-import under the same id must not keep drawing the previous file's landscape art
        // when the new file has none, or when saving it fails below.
        touchSkinImages.removeValue(forKey: landscapeSkinCacheKey(id))
        if var face = visual.landscape {
            if let data = result.landscapeAssetData, let kind = face.assetKind {
                do {
                    try persistSkinAsset(data, id: id, kind: kind, landscape: true)
                    let mapping = CGSize(width: face.mappingWidth, height: face.mappingHeight)
                    if let image = DeltaSkinImporter.makeUIImage(from: data, kind: kind, mappingSize: mapping) {
                        touchSkinImages[landscapeSkinCacheKey(id)] = image
                    }
                } catch {
                    status = "landscape skin art could not be saved for \(system.displayName): \(error.localizedDescription)"
                    face.assetFileName = nil
                    face.assetKind = nil
                    visual.landscape = face
                }
            }
        }
        writeSkinPieces(result.pieces, id: id)
        var hasSound = false
        if let sound = result.soundData {
            do {
                let url = soundURL(id: id)
                try FileManager.default.createDirectory(at: url.deletingLastPathComponent(),
                                                        withIntermediateDirectories: true)
                try sound.write(to: url, options: .atomic)
                hasSound = true
            } catch {
                status = "the skin's button sound could not be saved: \(error.localizedDescription)"
            }
        }
        for old in retire {
            retargetSkinChoices(from: old, to: id)
            skinLibrary.delete(old)
            touchSkinsByID.removeValue(forKey: old)
            touchSkinImages.removeValue(forKey: old)
            touchSkinImages.removeValue(forKey: landscapeSkinCacheKey(old))
        }
        touchSkinsByID[id] = visual
        if let portraitImage {
            touchSkinImages[id] = portraitImage
        } else {
            touchSkinImages.removeValue(forKey: id)
        }
        let record = SkinRecord(id: id, name: result.skinName, identifier: result.identifier,
                                gameTypeIdentifier: result.gameTypeIdentifier, systems: systems,
                                importedAt: Date(), sourceFileName: result.sourceName,
                                format: result.format, hasSound: hasSound)
        let newDefaults = systems.filter { $0 == system.rawValue || skinLibrary.defaults[$0] == nil }
        skinLibrary.add(record, makeDefaultFor: newDefaults)
        persistTouchSkins()
        // A new file: the old overlay's indices point into a skin that is gone.
        dropSkinEdits(id: id)
        for old in retire {
            dropSkinEdits(id: old)
            removeSkinFiles(id: old)
        }
        touchSkinsVersion &+= 1
        if !result.refused.isEmpty {
            status = "skin \(result.skinName): " + result.refused.joined(separator: "; ")
        }
    }

    /// Points defaults and per-game choices that named `old` at `new`, before `old` is deleted.
    private func retargetSkinChoices(from old: String, to new: String) {
        let systems = skinLibrary.defaults.filter { $0.value == old }.map(\.key)
        for system in systems { skinLibrary.defaults[system] = new }
        let games = skinLibrary.perGame.filter { $0.value == old }.map(\.key)
        for game in games { skinLibrary.perGame[game] = new }
    }

    /// The layout editor's "clear": this system goes back to the built-in pad. The skin stays in
    /// the library, where it can be deleted or chosen again.
    func clearSkin(for system: GameSystem) {
        skinLibrary.setDefault(.none, for: system.rawValue)
        persistTouchSkins()
        touchSkinsVersion &+= 1
    }

    // MARK: Library management (the skin library screen, the game card, the player)

    /// Every skin that may be drawn on `system`, its own first.
    func skinRecords(for system: GameSystem) -> [SkinRecord] {
        let _ = touchSkinsVersion
        return skinLibrary.skins(for: system.rawValue).filter { touchSkinsByID[$0.id] != nil }
    }

    /// Every skin, newest first.
    var allSkinRecords: [SkinRecord] {
        let _ = touchSkinsVersion
        return skinLibrary.records.values
            .filter { touchSkinsByID[$0.id] != nil }
            .sorted { $0.importedAt > $1.importedAt }
    }

    func skinRecord(id: String) -> SkinRecord? { skinLibrary.records[id] }

    func defaultSkinChoice(for systemID: String) -> SkinChoice {
        skinLibrary.defaultChoice(for: systemID)
    }

    func setDefaultSkin(_ choice: SkinChoice, for systemID: String) {
        skinLibrary.setDefault(choice, for: systemID)
        persistTouchSkins()
        touchSkinsVersion &+= 1
    }

    func gameSkinChoice(for entry: LibraryEntry) -> SkinChoice {
        skinLibrary.gameChoice(for: Self.skinGameKey(entry))
    }

    /// The game card's and the player's choice. Mid-game it takes effect on the next frame.
    func setGameSkin(_ choice: SkinChoice, for entry: LibraryEntry) {
        skinLibrary.setGame(choice, for: Self.skinGameKey(entry))
        persistTouchSkins()
        touchSkinsVersion &+= 1
        let words: String
        switch choice {
        case .automatic: words = "the system default skin"
        case .none: words = "the built-in pad"
        case .skin(let id): words = "skin \(skinLibrary.records[id]?.name ?? id)"
        }
        status = "\(entry.name) now uses \(words)"
    }

    func renameSkin(id: String, to name: String) {
        guard skinLibrary.rename(id, to: name) else {
            status = "rename refused: a skin name cannot be empty"
            return
        }
        if var visual = touchSkinsByID[id] {
            visual.skinName = skinLibrary.records[id]?.name ?? visual.skinName
            touchSkinsByID[id] = visual
        }
        persistTouchSkins()
        touchSkinsVersion &+= 1
        status = "skin renamed to \(skinLibrary.records[id]?.name ?? name)"
    }

    func deleteSkin(id: String) {
        let name = skinLibrary.records[id]?.name ?? id
        guard touchSkinsByID.removeValue(forKey: id) != nil || skinLibrary.records[id] != nil else {
            status = "delete refused: that skin is no longer in the library"
            return
        }
        skinLibrary.delete(id)
        removeSkinFiles(id: id)
        dropSkinEdits(id: id)
        persistTouchSkins()
        touchSkinsVersion &+= 1
        status = "deleted skin \(name)"
    }

    /// The active skin's `sound.caf` for `system`, when it has one.
    func skinSoundURL(for system: GameSystem) -> URL? {
        guard let id = activeSkinID(for: system), skinLibrary.records[id]?.hasSound == true
        else { return nil }
        let url = soundURL(id: id)
        return FileManager.default.fileExists(atPath: url.path) ? url : nil
    }

    /// Portrait or landscape controls, with images loaded from the pieces saved at import.
    func skinPadFace(for system: GameSystem, landscape: Bool) -> SkinPadFace {
        let _ = touchSkinsVersion
        // The file's values with the in-app skin editor's overlay laid over them. The stored
        // import is never rewritten; see SkinEdits.swift.
        guard let face = skinEditableFace(for: system, landscape: landscape, edited: true),
              let id = activeSkinID(for: system) else {
            return SkinPadFace()
        }
        var made = makePadFace(screens: face.screens, buttons: face.buttons,
                               sticks: face.sticks, dpadFrame: face.dpadFrame,
                               id: id, mapping: face.mapping)
        made.opacity = face.opacity
        made.skinID = id
        made.soundURL = skinSoundURL(for: system)
        return made
    }

    // MARK: Skin edits (an overlay on the imported file)

    /// Keyed by skin id, so each skin in the library keeps its own edits.
    private var skinEditsByID: [String: SkinEdits] = [:]

    /// One orientation of the imported skin, as the file has it (`edited` false) or with the
    /// overlay applied (`edited` true). Nil when there is no skin, or no such orientation.
    func skinEditableFace(for system: GameSystem, landscape: Bool,
                          edited: Bool) -> SkinEditableFace? {
        guard let found = activeVisual(for: system) else { return nil }
        let id = found.id
        let visual = found.visual
        let original: SkinEditableFace
        if landscape {
            guard let face = visual.landscape, face.mappingWidth > 0, face.mappingHeight > 0
            else { return nil }
            original = SkinEditableFace(
                mapping: CGSize(width: face.mappingWidth, height: face.mappingHeight),
                screens: face.effectiveScreens, buttons: face.buttons,
                sticks: face.sticks, dpadFrame: face.dpadFrame)
        } else {
            guard visual.mappingWidth > 0, visual.mappingHeight > 0 else { return nil }
            original = SkinEditableFace(
                mapping: CGSize(width: visual.mappingWidth, height: visual.mappingHeight),
                screens: visual.effectiveScreens, buttons: visual.buttons,
                sticks: visual.sticks, dpadFrame: visual.dpadFrame)
        }
        guard edited, let edits = skinEditsByID[id]?.face(landscape: landscape)
        else { return original }
        return edits.applied(to: original)
    }

    func skinEdits(for system: GameSystem, landscape: Bool) -> SkinFaceEdits {
        guard let id = activeSkinID(for: system) else { return SkinFaceEdits() }
        return skinEditsByID[id]?.face(landscape: landscape) ?? SkinFaceEdits()
    }

    /// Stores one orientation's overlay and tells the pad. An empty overlay is the same as none.
    func setSkinEdits(_ edits: SkinFaceEdits, for system: GameSystem, landscape: Bool) {
        guard let id = activeSkinID(for: system) else {
            status = "skin edit ignored: \(system.displayName) has no skin in use"
            return
        }
        var all = skinEditsByID[id] ?? SkinEdits()
        guard all.face(landscape: landscape) != edits else { return }
        all.setFace(edits, landscape: landscape)
        if all.isEmpty {
            skinEditsByID.removeValue(forKey: id)
        } else {
            skinEditsByID[id] = all
        }
        persistSkinEdits()
        touchSkinsVersion &+= 1
    }

    private func dropSkinEdits(id: String) {
        guard skinEditsByID.removeValue(forKey: id) != nil else { return }
        persistSkinEdits()
    }

    private func persistSkinEdits() {
        if skinEditsByID.isEmpty {
            UserDefaults.standard.removeObject(forKey: Self.skinEditsKey)
            return
        }
        guard let data = try? JSONEncoder().encode(skinEditsByID) else {
            status = "skin edits could not be saved; they still apply until the app quits"
            return
        }
        UserDefaults.standard.set(data, forKey: Self.skinEditsKey)
    }

    private func loadSkinEdits(from defaults: UserDefaults) {
        guard let data = defaults.data(forKey: Self.skinEditsKey),
              let decoded = try? JSONDecoder().decode([String: SkinEdits].self, from: data)
        else {
            skinIDRenames = [:]
            skinFileWinners = [:]
            return
        }
        var moved = decoded
        var didMove = false
        for (old, new) in skinIDRenames {
            guard let edits = moved[old] else { continue }
            if moved[new] == nil || skinFileWinners[new] == old {
                moved[new] = edits
            }
            moved.removeValue(forKey: old)
            didMove = true
        }
        // Save the renamed overlays even when the art metadata could not be read. Filtering them
        // out in that case would throw away every edit, which is the wipe this guards against.
        if didMove {
            skinEditsByID = moved
            persistSkinEdits()
        }
        if skinVisualsLoaded {
            skinEditsByID = moved.filter { touchSkinsByID[$0.key] != nil }
        } else {
            skinEditsByID = moved
        }
        skinIDRenames = [:]
        skinFileWinners = [:]
    }

    private var pieceImageCache: [String: UIImage] = [:]
    /// Last hole list sent to the renderer. Empty means the picture is aspect-fit again.
    private var skinHoleSignature = ""

    /// True while a skin hole, not the fallback strip, is where the picture is drawn.
    /// Debug text stays off the picture for that whole time.
    @Published var skinHolesActive = false

    func applySkinHoles(_ screens: [DeltaSkinScreen]) {
        let signature = screens.map { screen in
            "\(screen.output.x),\(screen.output.y),\(screen.output.width),\(screen.output.height),"
                + "\(screen.inputX),\(screen.inputY),\(screen.inputWidth),\(screen.inputHeight)"
        }.joined(separator: "|")
        let active = !screens.isEmpty
        if skinHolesActive != active {
            skinHolesActive = active
        }
        guard signature != skinHoleSignature else { return }
        skinHoleSignature = signature
        let placements = screens.map { screen in
            SkinScreenPlacement(
                destX: Float(screen.output.x),
                destY: Float(screen.output.y),
                destW: Float(screen.output.width),
                destH: Float(screen.output.height),
                srcX: Float(screen.inputX),
                srcY: Float(screen.inputY),
                srcW: Float(screen.cropsFramebuffer ? screen.inputWidth : 0),
                srcH: Float(screen.cropsFramebuffer ? screen.inputHeight : 0)
            )
        }
        engine.setSkinScreens(screens: placements)
    }

    private func makePadFace(screens: [DeltaSkinScreen], buttons: [DeltaSkinButton],
                             sticks: [DeltaSkinStick], dpadFrame: DeltaSkinNormalizedRect?,
                             id: String, mapping: CGSize) -> SkinPadFace {
        var images: [String: SkinButtonImages] = [:]
        var byIndex: [Int: SkinButtonImages] = [:]
        var dpadImage: UIImage?
        var dpadPressed: UIImage?
        for (index, button) in buttons.enumerated() {
            let point = CGSize(width: max(button.width * mapping.width, 1),
                               height: max(button.height * mapping.height, 1))
            let normal = pieceImage(id: id, fileName: button.normalFileName,
                                    kind: button.normalKind, pointSize: point)
            let pressed = pieceImage(id: id, fileName: button.pressedFileName,
                                     kind: button.pressedKind, pointSize: point)
            if button.slot == "dpad" {
                dpadImage = normal
                dpadPressed = pressed
            } else {
                var selected: UIImage?
                if let toggle = button.toggle, let name = toggle.selectedFileName {
                    let kind: DeltaSkinAssetKind = name.lowercased().hasSuffix(".pdf") ? .pdf : .png
                    // The "on" picture is drawn at the knob's END frame, so it is rendered at
                    // that size rather than the whole item's.
                    let knob = toggle.end ?? DeltaSkinNormalizedRect(x: 0, y: 0, width: 1, height: 1)
                    let knobPoint = CGSize(width: max(point.width * knob.width, 1),
                                           height: max(point.height * knob.height, 1))
                    selected = pieceImage(id: id, fileName: name, kind: kind, pointSize: knobPoint)
                }
                let set = SkinButtonImages(normal: normal, pressed: pressed, selected: selected)
                byIndex[index] = set
                if !button.isSpecial {
                    images[button.slot] = set
                }
            }
        }
        var stickImages: [String: UIImage] = [:]
        for stick in sticks {
            let point = CGSize(width: max(stick.width * mapping.width, 1),
                               height: max(stick.height * mapping.height, 1))
            if let image = pieceImage(id: id, fileName: stick.assetFileName,
                                      kind: stick.assetKind, pointSize: point) {
                stickImages[stick.side] = image
            }
        }
        var face = SkinPadFace(screens: screens, buttons: buttons, sticks: sticks,
                               dpadFrame: dpadFrame, buttonImages: images,
                               stickImages: stickImages, dpadImage: dpadImage,
                               dpadPressedImage: dpadPressed)
        face.imagesByIndex = byIndex
        return face
    }

    private func pieceImage(id: String, fileName: String?, kind: DeltaSkinAssetKind?,
                            pointSize: CGSize) -> UIImage? {
        guard let fileName, let kind else { return nil }
        let key = "\(id)/\(fileName)/\(Int(pointSize.width))x\(Int(pointSize.height))"
        if let cached = pieceImageCache[key] { return cached }
        let url = pieceURL(id: id, fileName: fileName)
        guard let data = try? Data(contentsOf: url), !data.isEmpty else { return nil }
        guard let image = DeltaSkinImporter.makeUIImage(from: data, kind: kind, mappingSize: pointSize)
        else { return nil }
        pieceImageCache[key] = image
        return image
    }

    private func writeSkinPieces(_ pieces: [DeltaSkinPiece], id: String) {
        guard let root = skinsDirectory() else { return }
        let finalDir = root.appendingPathComponent("pieces/\(id)", isDirectory: true)
        let fm = FileManager.default
        if pieces.isEmpty {
            try? fm.removeItem(at: finalDir)
            pieceImageCache.removeAll()
            return
        }
        // Build the new set beside the old one and swap only when every piece has been written.
        let staging = root.appendingPathComponent("pieces/.\(id).incoming", isDirectory: true)
        try? fm.removeItem(at: staging)
        do {
            try fm.createDirectory(at: staging, withIntermediateDirectories: true)
            for piece in pieces {
                let cleaned = piece.fileName.replacingOccurrences(of: "..", with: "")
                let url = staging.appendingPathComponent(cleaned)
                try fm.createDirectory(at: url.deletingLastPathComponent(),
                                      withIntermediateDirectories: true)
                try piece.data.write(to: url, options: .atomic)
            }
            if fm.fileExists(atPath: finalDir.path) {
                _ = try fm.replaceItemAt(finalDir, withItemAt: staging)
            } else {
                try fm.moveItem(at: staging, to: finalDir)
            }
        } catch {
            try? fm.removeItem(at: staging)
        }
        pieceImageCache.removeAll()
    }

    private func pieceURL(id: String, fileName: String) -> URL {
        let cleaned = fileName.replacingOccurrences(of: "..", with: "")
        let root = (skinsDirectory() ?? FileManager.default.temporaryDirectory)
            .appendingPathComponent("pieces/\(id)", isDirectory: true)
        return root.appendingPathComponent(cleaned)
    }

    private func removePieceFiles(id: String) {
        let root = (skinsDirectory() ?? FileManager.default.temporaryDirectory)
            .appendingPathComponent("pieces/\(id)", isDirectory: true)
        try? FileManager.default.removeItem(at: root)
    }

    private func soundURL(id: String) -> URL {
        (skinsDirectory() ?? FileManager.default.temporaryDirectory)
            .appendingPathComponent("sounds/\(id).caf", isDirectory: false)
    }

    /// Moves one skin's files onto another id. Used when two copies of the same named skin collapse
    /// onto the shared id.
    ///
    /// `overwrite` is for the copy that should win: its files replace whatever is already at `to`.
    /// A spare copy never overwrites. Returns whether `from` can be deleted. A move that failed
    /// leaves the only copy where it was.
    private func relocateSkinFiles(from old: String, to new: String, overwrite: Bool) -> Bool {
        guard old != new else { return false }
        let fm = FileManager.default
        var safeToDelete = true
        func move(_ from: URL, _ to: URL) {
            guard fm.fileExists(atPath: from.path) else { return }
            if fm.fileExists(atPath: to.path) {
                guard overwrite else { return }
                do {
                    _ = try fm.replaceItemAt(to, withItemAt: from)
                } catch {
                    safeToDelete = false
                }
                return
            }
            do {
                try fm.createDirectory(at: to.deletingLastPathComponent(),
                                      withIntermediateDirectories: true)
                try fm.moveItem(at: from, to: to)
            } catch {
                safeToDelete = false
            }
        }
        for landscape in [false, true] {
            for kind in [DeltaSkinAssetKind.png, DeltaSkinAssetKind.pdf] {
                move(skinAssetURL(id: old, kind: kind, landscape: landscape),
                     skinAssetURL(id: new, kind: kind, landscape: landscape))
            }
        }
        if let root = skinsDirectory() {
            move(root.appendingPathComponent("pieces/\(old)", isDirectory: true),
                 root.appendingPathComponent("pieces/\(new)", isDirectory: true))
            move(root.appendingPathComponent("sounds/\(old).caf"),
                 root.appendingPathComponent("sounds/\(new).caf"))
        }
        if overwrite || touchSkinsByID[new] == nil {
            if let visual = touchSkinsByID.removeValue(forKey: old) {
                touchSkinsByID[new] = visual
            }
        } else {
            touchSkinsByID.removeValue(forKey: old)
        }
        touchSkinImages.removeValue(forKey: old)
        touchSkinImages.removeValue(forKey: landscapeSkinCacheKey(old))
        if overwrite {
            touchSkinImages.removeValue(forKey: new)
            touchSkinImages.removeValue(forKey: landscapeSkinCacheKey(new))
        }
        return safeToDelete
    }

    /// Every file a skin id owns: art in both orientations, pieces and sound.
    private func removeSkinFiles(id: String) {
        removeSkinAssetFiles(id: id, landscape: false)
        removeSkinAssetFiles(id: id, landscape: true)
        removePieceFiles(id: id)
        try? FileManager.default.removeItem(at: soundURL(id: id))
        touchSkinImages.removeValue(forKey: id)
        touchSkinImages.removeValue(forKey: landscapeSkinCacheKey(id))
        pieceImageCache.removeAll()
    }

    private func persistTouchSkins() {
        if touchSkinsByID.isEmpty {
            UserDefaults.standard.removeObject(forKey: Self.touchSkinsKey)
        } else if let encoded = try? JSONEncoder().encode(touchSkinsByID) {
            UserDefaults.standard.set(encoded, forKey: Self.touchSkinsKey)
        } else {
            status = "could not save skin art metadata; it still applies to this session"
        }
        if let index = try? JSONEncoder().encode(skinLibrary) {
            UserDefaults.standard.set(index, forKey: Self.skinLibraryKey)
        } else {
            status = "could not save the skin library; it still applies to this session"
        }
    }

    /// Old skin id to the shared id, filled while the library loads and applied to the editor
    /// overlays, which are read just after.
    private var skinIDRenames: [String: String] = [:]
    /// Shared id to the copy whose edits should win when two overlays collapse onto one skin.
    private var skinFileWinners: [String: String] = [:]
    /// False when the saved art metadata could not be read. The editor overlays must not be
    /// thrown away just because that map was unreadable.
    private var skinVisualsLoaded = true

    /// Re-reads the skin index, visuals and editor overlays from UserDefaults. Used right after a
    /// restore merged them in, so the restored skins show without closing the app. Only called
    /// when no game is running. Returns how many skins the library lists afterwards.
    @discardableResult
    func reloadSkinsFromDefaults() -> Int {
        let defaults = UserDefaults.standard
        touchSkinImages.removeAll()
        loadTouchSkins(from: defaults)
        loadSkinEdits(from: defaults)
        touchSkinsVersion &+= 1
        objectWillChange.send()
        return skinLibrary.records.count
    }

    private func loadTouchSkins(from defaults: UserDefaults) {
        var visualsTrusted = true
        if let blob = defaults.data(forKey: Self.touchSkinsKey) {
            if let decoded = Self.storedVisuals(blob) {
                touchSkinsByID = decoded
            } else {
                // Unreadable. Leaving the in-memory map empty is fine for this launch; saving
                // that emptiness is what used to delete every skin.
                visualsTrusted = false
            }
        }
        skinVisualsLoaded = visualsTrusted
        var libraryTrusted = true
        if let blob = defaults.data(forKey: Self.skinLibraryKey) {
            if let decoded = SkinLibraryIndex.stored(blob) {
                skinLibrary = decoded
            } else {
                libraryTrusted = false
            }
        }
        guard libraryTrusted else { return }
        let before = skinLibrary
        if visualsTrusted {
            let systems = Set(GameSystem.allCases.map(\.rawValue))
            skinLibrary.adoptLegacy(touchSkinsByID.mapValues(\.skinName), knownSystems: systems)
            for id in skinLibrary.dropFakeConsoles(knownSystems: systems) {
                touchSkinsByID.removeValue(forKey: id)
            }
            skinLibrary.keepOnly(Set(touchSkinsByID.keys))
        }
        let folded = skinLibrary.coalesceNamedSkins()
        // The newest copy's files first, so a spare cannot overwrite them.
        var placed: Set<String> = []
        for (stable, source) in folded.winners where source != stable {
            let safe = relocateSkinFiles(from: source, to: stable, overwrite: true)
            if safe { removeSkinFiles(id: source) }
            placed.insert(source)
        }
        for (old, new) in folded.renames where !placed.contains(old) {
            let safe = relocateSkinFiles(from: old, to: new, overwrite: false)
            if safe { removeSkinFiles(id: old) }
        }
        skinIDRenames = folded.renames
        skinFileWinners = folded.winners
        if skinLibrary != before || !folded.renames.isEmpty {
            if visualsTrusted {
                persistTouchSkins()
            } else if let index = try? JSONEncoder().encode(skinLibrary) {
                UserDefaults.standard.set(index, forKey: Self.skinLibraryKey)
            }
        }
    }

    /// The saved skin art, keeping every entry that will read. Nil when nothing in the file
    /// would read: the caller must not save an empty map over it.
    private static func storedVisuals(_ data: Data) -> [String: DeltaSkinVisual]? {
        guard let raw = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let wrapped = try? JSONDecoder().decode(
                [String: LossyDecodable<DeltaSkinVisual>].self, from: data) else { return nil }
        let visuals = wrapped.compactMapValues(\.value)
        if !raw.isEmpty, visuals.isEmpty { return nil }
        return visuals
    }

    private func skinsDirectory() -> URL? {
        guard let root = FileManager.default.urls(for: .applicationSupportDirectory,
                                                  in: .userDomainMask).first else { return nil }
        let dir = root.appendingPathComponent("Continuum/Skins", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func skinAssetURL(id: String, kind: DeltaSkinAssetKind, landscape: Bool = false) -> URL {
        let ext = kind == .pdf ? "pdf" : "png"
        let suffix = landscape ? "-landscape" : ""
        let base = skinsDirectory() ?? FileManager.default.temporaryDirectory
        return base.appendingPathComponent("\(id)\(suffix).\(ext)", isDirectory: false)
    }

    private func persistSkinAsset(_ data: Data, id: String, kind: DeltaSkinAssetKind, landscape: Bool) throws {
        guard skinsDirectory() != nil else {
            throw NSError(domain: "ContinuumSkins", code: 1,
                          userInfo: [NSLocalizedDescriptionKey: "no Application Support directory"])
        }
        try data.write(to: skinAssetURL(id: id, kind: kind, landscape: landscape), options: .atomic)
        // The other extension goes only after the new file is in place, so a failed write keeps
        // the picture that was already there.
        let fm = FileManager.default
        for other in [DeltaSkinAssetKind.pdf, .png] where other != kind {
            try? fm.removeItem(at: skinAssetURL(id: id, kind: other, landscape: landscape))
        }
    }

    private func removeSkinAssetFiles(id: String, landscape: Bool) {
        let fm = FileManager.default
        for kind in [DeltaSkinAssetKind.pdf, .png] {
            let url = skinAssetURL(id: id, kind: kind, landscape: landscape)
            try? fm.removeItem(at: url)
        }
    }

    /// Whatever the control surface last had to report, which today is only a layout overlap.
    @Published var controlNote: String = ""

    /// The rect the picture may draw into without a control sitting on it, published by the
    /// control surface after every layout. Nil means the whole screen, which is what the Library
    /// wants and what the player falls back to before the first layout pass.
    @Published var pictureArea: CGRect?

    /// Queued audio frames and underruns in the ENGINE's ring, from the last tick.
    ///
    /// These are only half the latency now. `drain_audio` is exported and the display link
    /// empties this ring into `audio`'s every frame, so the engine side sits near zero in steady
    /// state and the device side carries the buffer. Both halves are added up in `audioLine`,
    /// because what a player hears is the sum.
    /// Per frame, so not @Published; see `frameCount`.
    var audioQueued: UInt32 = 0
    var audioUnderruns: UInt32 = 0

    /// The device audio path: the session, the graph, and the lock-free ring between the display
    /// link and the render block.
    ///
    /// Owned here for the app's lifetime, for the same reason `padInput` is: SwiftUI rebuilds
    /// views freely, and neither the display link nor a live `AVAudioEngine` may be left holding
    /// an object that was replaced underneath them. Built with the SAME engine instance, because
    /// the whole design rests on the drain happening on the display link's thread.
    let audio: AudioOutput

    /// Mirrored from `audio` once per frame so the HUD can read it without touching the audio
    /// object from a view body. Every one of these is measured rather than assumed. Not
    /// @Published, for the reason `frameCount` is not.
    var audioRunning = false
    var audioStatus = "audio: not started"
    var audioDeviceRate: Double = 0
    var audioDeviceBuffered: Int = 0
    var audioRenderUnderruns: Int = 0
    var audioRenderedFrames: Int = 0
    var audioDroppedFrames: Int = 0

    /// The engine's own view of its ring, polled once a second rather than once a frame.
    ///
    /// `engine.audioStats()` takes the engine mutex, and the telemetry strip re-renders on every
    /// tick, so reading it per frame would take that lock sixty times a second on the same thread
    /// that already holds it for the whole of each tick. Once a second is plenty for numbers that
    /// only matter when they are non-zero.
    ///
    /// Plain rather than @Published: written once a second, game or no game, which still redrew
    /// the library once a second. See `frameCount`.
    var audioOverruns: UInt64 = 0
    var audioSourceRate: UInt32 = 0
    var audioCapacityFrames: UInt32 = 0
    private var audioStatsCountdown = 0

    /// The live read-through the render loop uses to fetch pad state.
    ///
    /// Owned here, for the app's lifetime, rather than by the player screen, because SwiftUI
    /// rebuilds views freely and the display link must never be left holding a box that was
    /// replaced. The box is a plain reference type with a weak link to whichever control surface is
    /// on screen, so "no controls" is a released pad rather than a missing value.
    let padInput = PadInputSource()

    /// Physical controllers: MFi, Xbox, DualShock and DualSense, through GameController.
    ///
    /// Owned here for the app's lifetime for the same two reasons `padInput` and `audio` are. It
    /// registers notification observers that must not be torn down and rebuilt by a SwiftUI view
    /// update, and the display link polls it every frame, so it may not be an object that a view
    /// rebuild can replace underneath the tick.
    ///
    /// Its own object rather than more properties here, following `EmulationSettings`: it owns one
    /// stored preference with its own key, and the Settings and player screens observe it directly
    /// so a pad being plugged in changes what is on screen without this type mirroring every field.
    let controllers: PhysicalControllers

    /// The microphone, the camera and the Amiibo folder. Owned here for the app's lifetime for the
    /// same reasons `audio` and `controllers` are: it holds an input tap, a capture session and
    /// observers that a SwiftUI rebuild must never replace, and the display link polls it every
    /// frame. See Peripherals.swift.
    let peripherals: Peripherals

    /// The launchable games found in Documents, newest scan wins.
    @Published var library: [LibraryEntry] = []
    /// The Library's own status line, kept separate from `status` on purpose.
    ///
    /// An import writes its summary to `status`, and the rescan that follows must not wipe
    /// that summary out. Two independent lines mean the user reads both the import result and
    /// the state of the Library at the same time, which is the whole point of a HUD that is
    /// also the only debugger on a sideloaded build.
    @Published var libraryStatus: String = "library: not scanned yet"

    // MARK: The library shell's own state

    /// Cover art: the catalogue, the fetching, the disk store and the negative cache.
    ///
    /// Owned here, once, for the app's lifetime. That is what keeps the tier 5 picker's delegate
    /// alive long enough to be called back, for exactly the reason `importPickerDelegate` below
    /// exists.
    let artwork = ArtworkStore()

    /// Cloud folder sync of saves, cheats, cover choices and settings. See `CloudSync.swift`.
    let cloudSync = CloudSync()

    /// Every import method (Wi-Fi, clipboard, drag and drop, Open in, WebDAV, SMB), archives,
    /// system detection and save formats, in front of `importFiles`. See
    /// `ImportCenter.swift`.
    let importCenter = ImportCenter()

    /// Whether the Import screen (the library's + button) is up.
    @Published var showImportScreen = false

    /// Two-player online play: the transport over the engine's lockstep protocol. See
    /// `Netplay.swift`.
    let netplay: NetplayController

    /// True while online play is live, so the player hides rewind, fast forward, reset and state
    /// loading. The engine refuses all of them anyway; this keeps the buttons honest.
    @Published var netplayLive = false

    /// Set when this phone joined another phone's game: the running state is the host's from then
    /// until the session stops, so the auto-save must not write it over this player's own slot.
    var suppressAutoSave = false

    /// The game whose detail sheet is open, or nil. The sheet is presented from this, so setting it
    /// to nil is what closes it.
    @Published var detailEntry: LibraryEntry?

    /// The Pokémon Box (PokemonBox.swift) while it is open, presented from this like the detail
    /// sheet; and the game to open again when it closes (it was opened from that game's pause menu).
    @Published var pokemonBox: PokemonBoxRequest?
    var pokemonBoxReturn: LibraryEntry?
    /// Games whose own saves the Box changed while it was open.
    var pokemonBoxChanged: Set<String> = []

    /// Which library tab is showing, and what is in the search field.
    ///
    /// HELD HERE RATHER THAN AS VIEW STATE, because the shell is removed from the view tree while a
    /// game is running: `RootView` shows either the shell or the player, which is what keeps the
    /// one Metal canvas mounted underneath both. View state would be discarded with it, so leaving
    /// a game would drop the user back on Home with their search cleared, having started from
    /// Favorites.
    @Published var libraryTab: LibraryTab = .home
    @Published var librarySearch: String = ""

    /// The favourited games, keyed by FILE NAME (`continuum.favourites.v2`), not by path.
    ///
    /// Not an array index, because the library array is rebuilt from disk after every import and
    /// delete. Ids are never pruned on a rescan either: a file that is temporarily absent, because
    /// it is being replaced or because the Files app is mid-copy, is not a reason to forget it was
    /// a favourite. `favouriteEntries` simply shows the ones that are currently there.
    @Published private(set) var favourites: Set<String> = []

    /// When each game arrived, by file name. See `gameArrivalsKey` for why this exists.
    ///
    /// Published so the Home shelves rebuild when an import stamps new entries, and `private(set)`
    /// because the only things that may write it are `stampArrivals(_:)` and `forgetArrivals(_:)`.
    @Published private(set) var gameArrivals: [String: Date] = [:]

    /// Record that these file names have just arrived.
    ///
    /// Each gets its own instant, a millisecond apart, so a batch of eighty imports has a strict
    /// order instead of eighty identical timestamps that tie and fall back to alphabetical. The
    /// FIRST file gets the newest stamp: the shelf sorts newest first, so giving later files later
    /// stamps showed every batch back to front and featured its last file. An existing stamp is
    /// overwritten, because re-importing a game is the file arriving again.
    private func stampArrivals(_ names: [String]) {
        guard !names.isEmpty else { return }
        var updated = gameArrivals
        let now = Date()
        for (offset, name) in names.enumerated() {
            updated[name] = now.addingTimeInterval(-Double(offset) / 1000.0)
        }
        gameArrivals = updated
        // Stored as epoch seconds: a plist of Dates round-trips, but seconds are what the sync's
        // settings export can carry without caring about date formats.
        let plain = updated.mapValues { $0.timeIntervalSince1970 }
        UserDefaults.standard.set(plain, forKey: Self.gameArrivalsKey)
    }

    /// Forget when these file names arrived, because the games were deleted. Stored the way
    /// `stampArrivals` stores, so a deleted game's stamp does not linger, and sync, forever.
    private func forgetArrivals(_ names: [String]) {
        var updated = gameArrivals
        for name in names { updated.removeValue(forKey: name) }
        if updated.count != gameArrivals.count {
            gameArrivals = updated
            UserDefaults.standard.set(updated.mapValues { $0.timeIntervalSince1970 }, forKey: Self.gameArrivalsKey)
        }
    }

    /// How All Games arranges itself, and whether Home carries a shelf per system.
    ///
    /// Both persist, and both are about the LIBRARY. Moving the on-screen game controls is a
    /// different setting with a confusingly similar name: game controls live in the
    /// per-system touch layout store above.
    @Published var libraryLayout: LibraryLayout = .consoles {
        didSet {
            guard oldValue != libraryLayout else { return }
            UserDefaults.standard.set(libraryLayout.rawValue, forKey: Self.layoutKey)
        }
    }

    @Published var showsSystemShelves: Bool = true {
        didSet {
            guard oldValue != showsSystemShelves else { return }
            UserDefaults.standard.set(showsSystemShelves, forKey: Self.systemShelvesKey)
        }
    }

    /// How big the game cards are on Home, All Games and Favorites (Settings, LAYOUT, "Game card
    /// size"). Medium, the default, is the size they always were. A plain `continuum.` key, so it
    /// is synced and backed up with the other settings.
    @Published var libraryCardSize: LibraryCardSize = .medium {
        didSet {
            guard oldValue != libraryCardSize else { return }
            UserDefaults.standard.set(libraryCardSize.rawValue, forKey: Self.cardSizeKey)
        }
    }

    /// Settings, APPEARANCE: Dark, Light or System (`AppAppearance`). Dark, the default, is how
    /// the app always looked. `RootView` applies it to the whole app as it changes. A plain
    /// `continuum.` key, so it is synced and backed up with the other settings.
    @Published var appearance: AppAppearance = .dark {
        didSet {
            guard oldValue != appearance else { return }
            UserDefaults.standard.set(appearance.rawValue, forKey: Self.appearanceKey)
        }
    }

    /// Favourites, BY FILE NAME.
    ///
    /// v1 held absolute paths, and that was the reason favourites were the one library setting
    /// that could not be synced and did not survive a reinstall: a path contains this install's
    /// own container id, so on a reinstalled app it matched no game at all and on another phone it
    /// would have replaced that phone's own list. The owner deletes the app before every install,
    /// so "favourites are gone again" was the guaranteed outcome, every build.
    ///
    /// A file name is the identity the rest of the app already uses for exactly this reason
    /// (`skinGameKey`, `import.systemChoices.v1`, `manuals.attached.v1`), and games live flat in
    /// Documents so a name is unique. v2 is a NEW key rather than a rewrite of v1 so that an older
    /// build on another phone, which would read these names as paths and match nothing, cannot be
    /// handed them by the sync: v1 stays excluded from sync forever, v2 is a plain `continuum.`
    /// key and syncs.
    private static let favouritesKey = "continuum.favourites.v2"
    /// Read once, to carry an existing list over. Never written again.
    private static let favouritesPathKey = "continuum.favourites.v1"
    /// When each game arrived, stamped by the app at import time and KEYED BY FILE NAME.
    ///
    /// Not a cosmetic addition. "Recently added" and the featured game were ordered by the ROM
    /// file's own modification date, which is wrong in two ways that both showed up the first time
    /// eighty games were imported at once. A copy into Documents can carry the source file's date,
    /// so a game imported today can sort as though it were years old and never appear in the
    /// shelf; and when a batch of copies all land inside the same second, every entry ties and the
    /// shelf silently degenerates into alphabetical order. Stamping arrival ourselves, once per
    /// file as it lands, fixes both: the order is the order they were imported in.
    ///
    /// Keyed by file name rather than by absolute path, which is the scheme `skinGameKey` already
    /// uses and for the same stated reason — a path contains a container id that does NOT survive
    /// the app being deleted and reinstalled, and this owner deletes the app before every install.
    /// Being a `continuum.` key it also rides along in the settings half of cloud sync for free,
    /// so the ordering comes back with everything else.
    private static let gameArrivalsKey = "continuum.library.arrivedAt.v1"
    private static let layoutKey = "continuum.library.layout.v1"
    private static let systemShelvesKey = "continuum.library.systemShelves.v1"
    private static let cardSizeKey = "continuum.library.cardSize.v1"
    private static let appearanceKey = "continuum.appearance.v1"
    private static let ps1CoreKey = "continuum.cores.ps1.v1"
    /// Named for the GAME controls, not for the library layout `layoutKey` holds. The two are
    /// unrelated settings with confusingly similar names, and a key that did not say which it meant
    /// would be the first thing a later reader got wrong.
    private static let touchLayoutKey = "continuum.controls.touchLayout.v1"
    /// Per-system map. v1 global key above becomes `touchLayoutFallback` when v2 is absent.
    private static let touchLayoutsKey = "continuum.controls.touchLayouts.v2"
    /// Per-system Delta skin visuals (screens + asset metadata). Bytes live under Skins/.
    private static let touchSkinsKey = "continuum.controls.touchSkins.v1"
    /// In-app skin editor overlays, per skin and orientation. Never merged into the key above.
    private static let skinEditsKey = "continuum.controls.skinEdits.v1"
    /// The skin library index (SkinLibrary.swift): records, defaults per system, choice per game.
    private static let skinLibraryKey = "continuum.skins.library.v1"
    /// Last N64 start-path crumb, flushed synchronously so a hard freeze still leaves it on disk.
    private static let lastN64CrumbKey = "continuum.n64.lastCrumb.v1"

    /// The favourites that are on disk right now, in the library's own order.
    var favouriteEntries: [LibraryEntry] {
        library.filter { favourites.contains($0.name) }
    }

    /// Adds or removes a favourite and persists the set immediately.
    ///
    /// Immediately rather than on some later flush, because a sideloaded build can be killed by the
    /// OS at any moment and a favourite that did not survive would look like the feature not
    /// working.
    func toggleFavourite(_ entry: LibraryEntry) {
        if favourites.contains(entry.name) {
            favourites.remove(entry.name)
            status = "removed \(entry.name) from favorites"
        } else {
            favourites.insert(entry.name)
            status = "added \(entry.name) to favorites"
        }
        UserDefaults.standard.set(Array(favourites), forKey: Self.favouritesKey)
    }

    /// Stars (or unstars) several games as ONE change: one write of the set, persisted at once
    /// like a single star, and one status line. `toggleFavourite` for each game made a write, a
    /// status line and a Library redraw per game (the select bar's star; joining discs).
    func setFavourite(_ starred: Bool, for entries: [LibraryEntry]) {
        let names = Set(entries.map(\.name))
        var updated = favourites
        if starred {
            updated.formUnion(names)
        } else {
            updated.subtract(names)
        }
        guard updated != favourites else { return }
        let changed = starred ? updated.subtracting(favourites) : favourites.subtracting(updated)
        favourites = updated
        UserDefaults.standard.set(Array(favourites), forKey: Self.favouritesKey)
        let what = changed.count == 1 ? (changed.first ?? "1 game") : "\(changed.count) games"
        status = starred ? "added \(what) to favorites" : "removed \(what) from favorites"
    }

    /// The indices in `library` of the entries with these ids.
    ///
    /// The bridge between a filtered view and `deleteEntries(at:)`, which indexes the real array. A
    /// filtered list's offsets are NOT the library's offsets, and handing them over directly would
    /// delete a different game. An id that is no longer in the library contributes nothing, and
    /// `deleteEntries` already reports an empty selection as its own condition.
    func indices(matching ids: Set<String>) -> IndexSet {
        IndexSet(library.indices.filter { ids.contains(library[$0].id) })
    }

    // MARK: What the engine says about itself

    /// The core the engine reports as resident, if any, with the state it reported.
    ///
    /// ASKED OF `engine.coreState` EVERY TIME, never cached. That is the same rule
    /// `ensureCoreLoaded` follows and for the same reason: `engine.stop()` unloads the core behind
    /// Swift's back under the Drop retention policy, so any Swift flag remembering residency is
    /// wrong the moment a session ends.
    func residentCore() -> (spec: CoreSpec, state: String)? {
        for spec in CoreCatalog.all {
            let state = engine.coreState(coreId: spec.coreId) ?? "unknown"
            if Self.usableCoreStates.contains(state) {
                return (spec: spec, state: state)
            }
        }
        return nil
    }

    /// The options the resident core declared about itself, read fresh.
    ///
    /// Empty when no core is resident, which is the normal state while the library is on screen:
    /// leaving a game hands the core back to the registry and it is unloaded. Settings says so
    /// rather than showing an empty list with no explanation.
    func coreOptionRecords() -> [CoreOptionRecord] {
        guard residentCore() != nil else { return [] }
        return engine.coreOptions()
    }

    /// The part number in a JIT line (`iPhone18,2`) swapped for the phone's name, with the part
    /// number kept in brackets. The part number still decides the JIT rules; the name is so a
    /// person can read the line.
    private func readableJitLine(_ raw: String) -> String {
        let id = FeedbackDetails.deviceModel
        let named = FeedbackDetails.deviceDescription
        guard named != id, raw.contains(id) else { return raw }
        return raw.replacingOccurrences(of: id, with: named)
    }

    /// Runs the half of the JIT probe that executes code, on request only.
    ///
    /// Writes the result into `jitLine` so it lands in the same place the safe answer did, and into
    /// the status line so it is visible without opening the diagnostics panel.
    ///
    /// IF THE APP CLOSES DURING THIS, THAT IS THE ANSWER. The kernel refuses a forbidden execute by
    /// terminating the process, so there is nothing to catch and nothing to report; reopening the
    /// app is safe and nothing is lost. The button that calls this says so.
    func runJitExecutionProbe() {
        status = "running the JIT test; if the app closes, that IS the result and reopening is safe"
        let line = readableJitLine(engine.jitProbeExecution())
        jitLine = line
        status = line
    }

    /// Sets one core option, and names the outcome either way.
    func applyCoreOption(key: String, value: String, label: String) {
        let shown = label.isEmpty ? key : label
        do {
            try engine.setCoreOption(key: key, value: value)
            status = "core option \(shown) set to \(value)"
        } catch {
            status = "core option \(shown) could not be set to \(value): \(error)"
        }
    }

    /// Continuum Symbian reads its firmware from `<system>/continuum-symbian/firmware`, which is
    /// in Application Support, where the Files app cannot look. Testers are told to put it in the
    /// Continuum folder under `system/continuum-symbian/firmware` (TESTING S1 and the core's own
    /// message), so before every Symbian launch that folder is copied across: new and changed files
    /// only (size and date), as clones on the same disk, so a 100 MB dump costs next to nothing
    /// after the first time. Without this no Symbian game could ever start (review finding RUST-01).
    func installSymbianFirmwareFromDocuments() {
        guard let documents = documentsDirectory(), let systemDir = systemDirectory() else { return }
        let fm = FileManager.default
        let relative = "system/continuum-symbian/firmware"
        let source = documents.appendingPathComponent(relative, isDirectory: true)
        let target = systemDir.appendingPathComponent("continuum-symbian/firmware", isDirectory: true)
        guard fm.fileExists(atPath: source.path),
              let walker = fm.enumerator(at: source, includingPropertiesForKeys: [.isRegularFileKey],
                                         options: [.skipsHiddenFiles]) else { return }
        let base = source.standardizedFileURL.resolvingSymlinksInPath().path
        var copied = 0
        var failed: [String] = []
        for case let file as URL in walker {
            guard (try? file.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true
            else { continue }
            let full = file.standardizedFileURL.resolvingSymlinksInPath().path
            guard full.hasPrefix(base + "/") else { continue }
            let destination = target.appendingPathComponent(String(full.dropFirst(base.count + 1)))
            let from = try? fm.attributesOfItem(atPath: file.path)
            let to = try? fm.attributesOfItem(atPath: destination.path)
            if let from, let to,
               (from[.size] as? NSNumber) == (to[.size] as? NSNumber),
               (from[.modificationDate] as? Date) == (to[.modificationDate] as? Date) {
                continue
            }
            do {
                try fm.createDirectory(at: destination.deletingLastPathComponent(),
                                       withIntermediateDirectories: true)
                if fm.fileExists(atPath: destination.path) { try fm.removeItem(at: destination) }
                try fm.copyItem(at: file, to: destination)
                copied += 1
            } catch {
                failed.append("\(file.lastPathComponent): \(error.localizedDescription)")
            }
        }
        if copied > 0 || !failed.isEmpty {
            FeedbackCenter.step("symbian firmware: copied \(copied) file(s) from \(relative)"
                                + (failed.isEmpty ? "" : "; failed: \(failed.joined(separator: "; "))"))
        }
    }

    /// Copies any recognised BIOS file out of Documents and into the directory the cores read.
    ///
    /// THIS EXISTS BECAUSE THE TWO DIRECTORIES ARE NOT THE SAME ONE, which is easy to miss and
    /// impossible to diagnose from the outside. `UIFileSharingEnabled` exposes DOCUMENTS as the
    /// Continuum folder in the Files app, and that is where an import lands, but the system
    /// directory handed to a core through GET_SYSTEM_DIRECTORY is APPLICATION SUPPORT, which the
    /// Files app does not show at all. So a user can put scph1001.bin somewhere perfectly sensible
    /// and the core will never see it. This is the one step across.
    ///
    /// Copies rather than moves, so the file the user put in the visible folder stays where they
    /// can see it. Overwrites, because re-installing a BIOS is a normal thing to do. Every outcome
    /// gets its own line, including the two that are conditions rather than errors.
    func installBiosFromDocuments() {
        guard let documents = documentsDirectory() else {
            status = "BIOS install failed: no Documents directory"
            return
        }
        guard let systemDir = systemDirectory() else {
            status = "BIOS install failed: no Application Support directory for the core to "
                + "read from"
            return
        }

        var installed: [String] = []
        var failures: [String] = []

        for name in CoreCatalog.installableFirmwareNames {
            // Matched case-insensitively on the name the LOADER looks for, then copied under that
            // exact spelling, because the core opens the name it declared and iOS filesystems are
            // case-preserving. A file called SCPH1001.BIN is the right file with the wrong case.
            let source = documents.appendingPathComponent(name)
            var resolved: URL?
            if FileManager.default.fileExists(atPath: source.path) {
                resolved = source
            } else if let contents = try? FileManager.default.contentsOfDirectory(
                at: documents,
                includingPropertiesForKeys: nil,
                options: [.skipsHiddenFiles]
            ) {
                resolved = contents.first {
                    $0.lastPathComponent.lowercased() == name.lowercased()
                }
            }
            guard let resolved else { continue }

            // The top of the system folder always, and ALSO the subfolder its core reads when it
            // has one (the Dreamcast files in dc/, prboom.wad in prboom/).
            // cBoy's files go only into cboy/ (see `cboyFirmwareNames`).
            let cboyOnly = CoreCatalog.cboyFirmwareNames.contains { $0.lowercased() == name.lowercased() }
            var destinations = cboyOnly
                ? [systemDir.appendingPathComponent("cboy").appendingPathComponent(name)]
                : [systemDir.appendingPathComponent(name)]
            if !cboyOnly, let subfolder = CoreCatalog.firmwareSubfolders[name] {
                destinations.append(systemDir.appendingPathComponent(subfolder)
                    .appendingPathComponent(name))
            }
            do {
                for destination in destinations {
                    try FileManager.default.createDirectory(
                        at: destination.deletingLastPathComponent(),
                        withIntermediateDirectories: true
                    )
                    if FileManager.default.fileExists(atPath: destination.path) {
                        try FileManager.default.removeItem(at: destination)
                    }
                    try FileManager.default.copyItem(at: resolved, to: destination)
                }
                installed.append(name)
            } catch {
                failures.append("\(name): \(error.localizedDescription)")
            }
        }

        if installed.isEmpty && failures.isEmpty {
            status = "no BIOS file found in the Continuum folder; the recognised names are "
                + CoreCatalog.biosNameList()
            return
        }
        if failures.isEmpty {
            status = "installed BIOS: \(Self.nameList(installed)); relaunch the game to use it"
        } else if installed.isEmpty {
            status = "BIOS install failed: \(Self.nameList(failures))"
        } else {
            status = "installed BIOS: \(Self.nameList(installed)); "
                + "failed: \(Self.nameList(failures))"
        }

        // Refresh the read-out so the BIOS line reflects what was just copied rather than what was
        // true at attach. Through the PlayStation core Settings selects, NOT "the first core that
        // lists a BIOS": that is always PCSX ReARMed, so with Beetle PSX HW selected the line
        // flipped to ReARMed's "HLE fallback" wording, a soft boot Beetle does not have.
        refreshBiosReadoutForSelectedPs1()
    }

    /// The import picker's delegate, retained here for the app's lifetime.
    ///
    /// THIS PROPERTY IS A FIX, NOT A STYLE CHOICE. `UIDocumentPickerViewController.delegate`
    /// is a WEAK reference, so the delegate object must be owned by something else for as long
    /// as the picker is on screen. A delegate created as a local inside the presenting function
    /// is released the moment that function returns, the picker's weak reference goes nil, and
    /// the callback never fires: the sheet then dismisses and nothing happens. This host is
    /// owned by a `@StateObject` on the root view of the only `WindowGroup`, so it lives as
    /// long as the app does, and this strong reference therefore provably outlives any picker
    /// it is handed to.
    private lazy var importPickerDelegate = ImportPickerDelegate(host: self)

    /// The picker that is currently on screen, retained for as long as it is up.
    ///
    /// UIKit owns a presented view controller, so this is belt and braces against the one
    /// remaining invisible failure: if anything releases or tears the picker down early, it
    /// disappears without a word and its delegate is never called, which reads on the HUD
    /// exactly like a delegate that refuses to fire. Holding a strong reference here means an
    /// early release cannot be what happened, so the HUD's silence has to mean something else.
    /// Cleared through `releaseActivePicker()` the moment any callback reports back.
    private var activePicker: UIDocumentPickerViewController?

    /// The content types the picker offers: `public.item`, which every file conforms to.
    ///
    /// DO NOT "TIGHTEN" THIS INTO A LIST OF ROM TYPES. It was learned the hard way, twice, and
    /// shipping four more cores made it worse rather than better: iOS ships no built-in
    /// `UTType` for .nes, .sfc, .smc, .gba, .sms, .md, .gen, .gg, .cue, .bin, .chd or .pbp, so
    /// `UTType(filenameExtension: "cue")` and friends return nil, and a picker whose
    /// `allowedContentTypes` is built from them GREYS THOSE EXACT FILES OUT: the user opens
    /// the picker, sees their game, and cannot tap it. Declaring the types properly would mean
    /// exporting a dozen custom UTIs from the Info.plist, which is more moving parts than a
    /// sideloaded build needs.
    ///
    /// So the picker stays permissive and NOTHING is greyed out, and acceptance is enforced
    /// AFTER the pick, by extension, in `importFiles`. Rejected files are named on the HUD
    /// along with their extension, so a wrong pick is legible rather than mysterious.
    /// Directories nominally conform to `public.item` too; one picked by accident has no
    /// importable extension and is reported by that same rejection path.
    private static let pickerContentTypes: [UTType] = [UTType.item]

    /// How many filenames the HUD names before it starts counting instead. Enough to identify
    /// what happened, short enough to stay on screen.
    private static let reportedNameLimit = 6

    /// Save states: the index, the compatibility gate, the auto-save and the resume.
    ///
    /// A separate object for the same reason `EmulationSettings` is one, and it is `let` rather than
    /// `@Published` because the object never changes; the views that need it observe it directly.
    let saveStates: SaveStates

    /// The per-game cheat lists, and the one path that pushes them into a core.
    let cheats: CheatStore

    /// RetroAchievements: the account, the HTTP loop for rcheevos, unlock notices.
    let achievements: AchievementsStore

    init() {
        engine = ContinuumEngine()
        // First, so the activity log has the whole session and the last one is judged before
        // anything can crash this one. See Feedback.swift.
        FeedbackCenter.shared.start()
        // Settings a cloud sync brought down last time are applied BEFORE any store below reads
        // its stored values, which is the only moment that cannot race them. See `CloudSync`.
        CloudSync.applyPendingSettings()
        netplay = NetplayController(engine: engine)
        // Built here, with that engine, and never rebuilt. The graph itself is not started until
        // a game launches: holding an active `AVAudioSession` while the user browses their
        // library would duck whatever music they had playing for no reason at all.
        audio = AudioOutput(engine: engine)
        // Reads its own stored preferences and pushes them into the engine as it is built, so
        // the first frame of the first game already looks and sounds the way the user left it.
        emulation = EmulationSettings(engine: engine)
        screenModes = ScreenModes(engine: engine)
        // Step 3 of the graphics road, and the question everything above software rendering waits
        // on. Safe here for the same reason the line above now is: a dlopen and two reads, with
        // every failure arriving as a string rather than as a dead app.
        vulkanLine = engine.vulkanProbe(
            frameworksDir: Bundle.main.privateFrameworksPath ?? ""
        )
        // Scans for already-paired controllers as it is built, because a pad connected before the
        // app launched has already sent its connect notification to nobody. Given the engine so
        // that a disconnect can release the gamepad input layer immediately, which is not something
        // that can wait for a frame: a pad unplugged mid-press has no further poll coming, so
        // whatever it was holding would stay held for the rest of the session.
        controllers = PhysicalControllers(engine: engine)
        // Reads its two switches and pushes them into the engine as it is built. Nothing is
        // captured here: the microphone and camera only start when a running core asks.
        peripherals = Peripherals(engine: engine)
        // Reads its metadata index as it is built, so the library can tell which games have an
        // auto-save before anything is launched, and registers the two notification observers that
        // write the auto-save when the app stops being the thing in front of the user.
        saveStates = SaveStates(engine: engine)
        // Reads the stored cheat lists as it is built. Nothing is pushed to a core here: a cheat
        // table belongs to a session, so the push happens on launch.
        cheats = CheatStore(engine: engine)
        // Logs back in with a stored token, if there is one, as it is built. Nothing else: a game
        // is identified on launch.
        achievements = AchievementsStore(engine: engine)

        // The remembered preferences, read before anything can display. Each one falls back to its
        // default rather than to nil, so a first launch and a corrupted value behave the same way.
        let defaults = UserDefaults.standard
        // v2 if it is there. If not, carry v1's absolute paths over by taking the file name off
        // each one, which is all a path was ever used for, and write the result as v2. A path from
        // a previous install points at a folder that no longer exists, but its LAST COMPONENT is
        // still the game's filename, so even favourites set before a reinstall survive this.
        if let names = defaults.stringArray(forKey: Self.favouritesKey) {
            favourites = Set(names)
        } else if let paths = defaults.stringArray(forKey: Self.favouritesPathKey) {
            favourites = Set(paths.map { ($0 as NSString).lastPathComponent })
            defaults.set(Array(favourites), forKey: Self.favouritesKey)
        }
        // Epoch seconds back to Dates. A game with no stamp (imported before this build, or
        // dropped straight into Documents through the Files app, which never goes through
        // importFiles) simply has no entry, and the shelf falls back to its file date as before.
        if let stored = defaults.dictionary(forKey: Self.gameArrivalsKey) as? [String: Double] {
            gameArrivals = stored.mapValues { Date(timeIntervalSince1970: $0) }
        }
        if let stored = defaults.string(forKey: Self.layoutKey),
           let layout = LibraryLayout(rawValue: stored) {
            libraryLayout = layout
        }
        if let stored = defaults.object(forKey: Self.systemShelvesKey) as? Bool {
            showsSystemShelves = stored
        }
        if let stored = defaults.string(forKey: Self.cardSizeKey),
           let size = LibraryCardSize(rawValue: stored) {
            libraryCardSize = size
        }
        if let stored = defaults.string(forKey: Self.appearanceKey),
           let choice = AppAppearance(rawValue: stored) {
            appearance = choice
        }
        if let stored = defaults.string(forKey: Self.ps1CoreKey),
           let choice = Ps1CoreChoice(rawValue: stored) {
            ps1CoreChoice = choice
        }
        // Assigned unconditionally, because `restored(from:)` already answers absent, unreadable
        // and out of range with the default. The extra `didSet` write the other preferences avoid
        // by testing first does not happen here either: `didSet` does not fire for an assignment
        // made inside `init`, which is also why this cannot loop back through the encode above.
        // v2 per-system map first; v1 single layout becomes the fallback for untouched systems.
        if let blob = defaults.data(forKey: Self.touchLayoutsKey),
           let decoded = try? JSONDecoder().decode([String: Data].self, from: blob) {
            var loaded: [String: TouchLayout] = [:]
            for (key, data) in decoded {
                let layout = TouchLayout.restored(from: data)
                if !layout.isStandard {
                    loaded[key] = layout
                }
            }
            touchLayoutsBySystem = loaded
        }
        let legacy = TouchLayout.restored(from: defaults.data(forKey: Self.touchLayoutKey))
        touchLayoutFallback = legacy.isStandard ? nil : legacy
        loadTouchSkins(from: defaults)
        loadSkinEdits(from: defaults)
        // Restored before surface attach so a force-quit mid-N64 leaves a readable line on reopen.
        // Status is set to the "Last N64: …" form here; surfaceAttached keeps it when present.
        lastN64Crumb = defaults.string(forKey: Self.lastN64CrumbKey) ?? ""
        if !lastN64Crumb.isEmpty {
            status = "Last N64: \(lastN64Crumb)"
        }

        // Scan up front so the Library is populated even if the Metal attach later fails.
        // An attach failure must not also hide the games the user already imported.
        refreshLibrary()
        // Cover choices from the cloud are re-keyed onto this phone's paths now that the library
        // is known, and before the artwork store attaches.
        CloudSync.applyPendingArtwork(library: library)

        // Wired last, because it hands the store a reference to a fully initialised host. The store
        // keeps its read-out in its own `line`, and writes a network failure through `status`, so an
        // artwork problem pops up over the Library rather than only showing behind the Settings tab.
        artwork.attach(host: self)

        // Same reason, and these two need more from the host than the artwork store does: which
        // game is running, which only the launch path knows, and the status line, which is where a
        // refused load or a failed auto-save has to be said out loud.
        saveStates.attach(host: self)
        cheats.attach(host: self)
        achievements.attach(host: self)

        // Extra on-screen buttons that run an app action rather than press a game button. Wired
        // here because the actions reach the save states, the emulation settings and the status
        // line, all of which the host owns. See `performPadAction`.
        padInput.onAppAction = { [weak self] action, pressed in
            self?.performPadAction(action, pressed: pressed)
        }
        // Skin function buttons, switch states and the skin's button sound. SkinFunctions.swift.
        wireSkinFunctions()
        // The save-format screens reach the bundled players through this (SaveFormats.swift).
        EngineHost.shared = self

        // JIT, once `self` is complete: read the signing flags (nothing is mapped, written or run), and again each time the
        // app comes back to the front, because a JIT app such as StikDebug can switch it on while
        // Continuum is open. NEVER run code from a page here: an early build did that on launch
        // and was killed by iOS on every install whose signature could not allow it.
        engine.setJitAllowed(allowed: useJitWhenAvailable)
        refreshJit()
        NotificationCenter.default.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.refreshJit() }
        }
        // A hold on fast forward or rewind cannot be let go while the app is not in front: Control
        // Centre, a call or the app switcher takes the touch away without a lift. So leaving the
        // front releases both, the way `stopSession` does when a game ends.
        NotificationCenter.default.addObserver(
            forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.emulation.releaseHeldControls() }
        }

        // Wired after `init` has finished with `self`, for the same reason. A pad connecting or
        // disconnecting is exactly the kind of thing the always-visible status line is for: it is
        // the one line a player reads when a controller does nothing, and it says whether the app
        // saw the pad at all. Nil during the scan above, deliberately, so a pad already attached at
        // launch cannot overwrite the surface-attach message with a line about itself.
        controllers.onChange = { [weak self] line in
            self?.status = line
        }

        cloudSync.attach(host: self)
        netplay.attach(host: self)
        importCenter.attach(host: self)
        // Where core settings live, and the TV's own fit and layout. See CoreSettingsScreen.swift.
        configureCoreActions()
        // Sync trigger one of three: the app opening. The others are returning to the library
        // (`leavePlayer`) and the Sync now button in Settings.
        cloudSync.syncIfConfigured(reason: "the app opened")
    }

    // MARK: Directories

    /// Where the core reads its BIOS and writes its savedata. Created if absent so the core
    /// always has a real, writable directory to hand back through GET_SYSTEM_DIRECTORY.
    private func systemDirectory() -> URL? {
        guard let dir = FileManager.default.urls(for: .applicationSupportDirectory,
                                                 in: .userDomainMask).first else {
            return nil
        }
        if !FileManager.default.fileExists(atPath: dir.path) {
            try? FileManager.default.createDirectory(at: dir,
                                                     withIntermediateDirectories: true)
        }
        return dir
    }

    /// The app's own Documents directory: the one and only home for imported content.
    ///
    /// Everything the user imports is copied in here, flat, so a .cue and the .bin tracks it
    /// names are always siblings and the cue's relative FILE references resolve. It is inside
    /// the sandbox, so nothing read from it needs a security scope.
    ///
    /// `UIFileSharingEnabled` and `LSSupportsOpeningDocumentsInPlace` are already set in this
    /// app (see project.yml info.properties, which is what actually reaches the built app), so
    /// this directory is visible as "Continuum" in the Files app and over Finder file sharing.
    /// Anything a user drags in there by hand shows up in the Library scan with no extra code:
    /// a free fallback for the picker, and a way to fix up a half-imported game.
    private func documentsDirectory() -> URL? {
        FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
    }

    /// The firmware this game cannot start without, when it is absent: the exact file name to
    /// ask for and what that file is. Nil when nothing is missing.
    ///
    /// Two tables, both in `CoreCatalog`: `requiredFirmware` per SYSTEM (Disk System, Mega-CD,
    /// PC Engine CD, DOOM; every need listed must be met) and `requiredCoreFirmware` per CORE (Beetle Saturn, which has no HLE
    /// BIOS while Yabause does). Beetle PSX HW is not in either table: see the note at the end.
    func missingFirmware(for entry: LibraryEntry) -> (name: String, what: String)? {
        let system = CoreCatalog.system(for: entry)
        var needs: [CoreCatalog.FirmwareNeed] = []
        if let system {
            needs += CoreCatalog.requiredFirmware[system] ?? []
        }
        if let spec = CoreCatalog.core(forPath: entry.path, ps1CoreId: ps1CoreChoice.coreId),
           let need = CoreCatalog.requiredCoreFirmware[spec.coreId] {
            needs.append(need)
        }
        for need in needs {
            guard let first = need.names.first else { continue }
            guard let dir = systemDirectory() else { return (first, need.what) }
            let found = need.names.contains { name in
                Self.firmwarePresent(name, subfolder: need.subfolder, in: dir)
            }
            if !found { return (first, need.what) }
        }
        // Beetle PSX HW is NOT gated: at the pinned commit it boots its built-in OpenBIOS when
        // no BIOS file is found (beetle-psx libretro.c:3246). The old gate refused every Beetle
        // launch without a file, and passed over scph1001.bin, which Beetle never reads.
        return nil
    }

    /// A SNES cartridge with a second processor inside it needs that chip's own file, and which
    /// file depends on the GAME rather than the system, so it cannot be a `FirmwareNeed`: the
    /// engine reads the cartridge header and names the file (`snes_chips.rs`). Nil when the game
    /// needs nothing, or when the file it needs is already installed.
    func missingSnesChip(for entry: LibraryEntry) -> String? {
        guard CoreCatalog.system(for: entry) == .snes,
              let need = snesChipNeed(path: entry.path, gameName: entry.name) else { return nil }
        guard let dir = systemDirectory() else { return need.line }
        let found = need.files.contains { name in
            Self.firmwarePresent(name, subfolder: nil, in: dir)
        }
        return found ? nil : need.line
    }

    /// Whether a firmware file is in the system folder, at its top or in the subfolder its core
    /// reads, matched case-insensitively in both (a user's SEGA_101.BIN is the right file). The
    /// ONE lookup for "is this BIOS here": the Settings checklist, the launch gate and the HUD's
    /// BIOS line all go through it, so no two of them can disagree about the same folder.
    static func firmwarePresent(_ name: String, subfolder: String?, in dir: URL) -> Bool {
        let manager = FileManager.default
        var places = [dir]
        if let subfolder { places.append(dir.appendingPathComponent(subfolder)) }
        for place in places {
            if manager.fileExists(atPath: place.appendingPathComponent(name).path) { return true }
            if let contents = try? manager.contentsOfDirectory(atPath: place.path),
               contents.contains(where: { $0.lowercased() == name.lowercased() }) {
                return true
            }
        }
        return false
    }

    /// Reports whether one of a core's BIOS files is present in the system dir.
    ///
    /// Returns an empty string for a core that declares none, which the HUD then hides. Several
    /// cores list BIOS names; most still boot without one (HLE or a built-in replacement), so a
    /// missing BIOS is a note here unless the core is `biosRequired` or Beetle PSX HW.
    private func biosStatus(for spec: CoreSpec, in systemDir: URL?) -> String {
        guard !spec.biosNames.isEmpty else { return "" }
        // Every branch names the core. The line is cleared when a core with no BIOS list loads
        // and repopulated when one with a list does, so a line that appears and disappears has
        // to say whose it is or it reads as noise.
        guard let dir = systemDir else {
            if spec.coreId == CoreCatalog.mednafenPsxHw.coreId {
                return "BIOS (\(spec.coreId)): no system dir, built-in OpenBIOS"
            }
            return "BIOS (\(spec.coreId)): no system dir, HLE only"
        }
        // The same lookup as the Settings checklist and the launch gate (`firmwarePresent`): any
        // case, top folder or the core's subfolder. An exact-case look here said "none" over a
        // SCPH1001.BIN that the checklist, reading the same folder, called "found".
        let present = spec.biosNames.first { name in
            Self.firmwarePresent(name, subfolder: CoreCatalog.firmwareSubfolders[name], in: dir)
        }
        if let present {
            return "BIOS (\(spec.coreId)): \(present)"
        }
        // Beetle has no HLE BIOS: with no file it boots its own built-in OpenBIOS. Saying
        // "HLE fallback" here sent Brett looking for a soft boot this core does not have.
        if spec.coreId == CoreCatalog.mednafenPsxHw.coreId {
            return "BIOS (\(spec.coreId)): none, built-in OpenBIOS (some games need a real "
                + "scph5501.bin / scph5500.bin / scph5502.bin)"
        }
        if spec.biosRequired {
            return "BIOS (\(spec.coreId)): none, and this core needs one of "
                + spec.biosNames.joined(separator: ", ")
        }
        if spec.coreId == CoreCatalog.pcsxReARMed.coreId {
            return "BIOS (\(spec.coreId)): none, HLE fallback"
        }
        return "BIOS (\(spec.coreId)): none, the core's built-in replacement is used"
    }

    /// Prefers the PlayStation core Settings currently selects so Beetle never inherits a false
    /// "HLE fallback" line from ReARMed while that core is the one a disc would launch on.
    private func refreshBiosReadoutForSelectedPs1() {
        let spec: CoreSpec
        switch ps1CoreChoice {
        case .beetlePsxHw:
            spec = CoreCatalog.mednafenPsxHw
        case .pcsxReARMed:
            spec = CoreCatalog.pcsxReARMed
        }
        bios = biosStatus(for: spec, in: systemDirectory())
    }

    /// The engine core states in which a session can actually be started.
    ///
    /// `"loaded"` is resident and idle. `"bound"` is resident and already checked out by a
    /// session, which is usable too: `engine.launch` stops the previous session as its first
    /// act, and that hands the core back to the registry. Reloading a bound core would tear
    /// down a session the engine is about to unwind properly by itself.
    private static let usableCoreStates = ["loaded", "bound"]

    /// Builds the engine declaration for one core spec.
    ///
    /// One place, so the up-front declaration and the re-declaration inside
    /// `ensureCoreLoaded(coreId:)` cannot fill a field in differently. `modulePath` is passed in
    /// rather than derived here because it is the caller that has already resolved and checked
    /// the bundle path.
    private func declaration(for spec: CoreSpec, modulePath: String) -> CoreDeclaration {
        CoreDeclaration(
            id: spec.coreId,
            displayName: spec.displayName,
            systems: spec.systems,
            modulePath: modulePath,
            baseWidth: spec.width,
            baseHeight: spec.height,
            maxWidth: spec.maxWidth,
            maxHeight: spec.maxHeight,
            aspectRatio: spec.aspectRatio,
            targetFps: spec.fps,
            audioSampleRate: spec.sampleRate,
            pixelFormat: spec.pixelFormat,
            priority: spec.priority
        )
    }

    /// Copies the freely licensed support files the .ipa bundles (support/ in the app, filled by
    /// scripts/fetch-buildbot-cores.sh) into the system folder, where the cores read them. Today
    /// that is prboom.wad for DOOM. Copies only a file that is not there yet, so a user's own
    /// copy is never overwritten, and returns a line for the cores readout when it did anything.
    @discardableResult
    func installBundledSupportFiles() -> String {
        guard let support = Bundle.main.resourceURL?.appendingPathComponent("support"),
              let systemDir = systemDirectory() else { return "" }
        let manager = FileManager.default
        var installed: [String] = []
        var failed: [String] = []
        for (name, subfolder) in CoreSupportFiles.bundled {
            let source = support.appendingPathComponent(name)
            guard manager.fileExists(atPath: source.path) else { continue }
            let folder = subfolder.map { systemDir.appendingPathComponent($0) } ?? systemDir
            let destination = folder.appendingPathComponent(name)
            if manager.fileExists(atPath: destination.path) { continue }
            do {
                try manager.createDirectory(at: folder, withIntermediateDirectories: true)
                try manager.copyItem(at: source, to: destination)
                installed.append(name)
            } catch {
                failed.append("\(name): \(error.localizedDescription)")
            }
        }
        var line = ""
        if !installed.isEmpty { line += "installed bundled \(Self.nameList(installed))" }
        if !failed.isEmpty {
            line += (line.isEmpty ? "" : "; ") + "bundled file copy failed: \(Self.nameList(failed))"
        }
        return line
    }

    /// Declares every core in `CoreCatalog.all`, and loads none of them.
    ///
    /// DECLARING IS NOT LOADING, WHICH IS WHY DOING THEM ALL UP FRONT IS FREE. `declare_core`
    /// stores a descriptor in the registry and touches no filesystem: it does not dlopen, does
    /// not read the dylib, and does not allocate a core. Only the core a tapped game needs is
    /// ever loaded, in `ensureCoreLoaded(coreId:)`, which is what keeps this build honest about
    /// dynamic loading. Every core resident at once would be dozens of emulators' worth of
    /// memory for systems nobody asked to play.
    ///
    /// The existence check is the other half of the point. A core whose dylib did not make it
    /// into Frameworks/ is named here, on the HUD, before the user taps anything, because from
    /// the Library a missing dylib and a broken core look exactly the same.
    @discardableResult
    func declareAllCores() -> Bool {
        let supportLine = installBundledSupportFiles()
        guard let frameworks = Bundle.main.privateFrameworksURL else {
            cores = "cores: no Frameworks directory in the bundle, so none could be declared"
            return false
        }

        var declared: [String] = []
        var missing: [String] = []
        var optionalMissing: [String] = []
        var failed: [String] = []

        for spec in CoreCatalog.all {
            let module = frameworks.appendingPathComponent(spec.library)
            guard FileManager.default.fileExists(atPath: module.path) else {
                // Deliberately NOT declared. An id that was never declared reads back from the
                // engine as nil, so a later tap takes the reload path and reports the missing
                // dylib by name instead of failing inside the loader.
                //
                // Split in two, because only one of them means the build is broken. A required
                // core missing is a fault worth shouting about at startup; an optional one that did
                // not arrive on the day is normal, and calling it a broken bundle trained the eye
                // to ignore the warning that matters.
                if CoreCatalog.required.contains(spec.coreId) {
                    missing.append("\(spec.coreId) (\(spec.library))")
                } else {
                    optionalMissing.append(spec.coreId)
                }
                continue
            }
            do {
                try engine.declareCore(
                    declaration: declaration(for: spec, modulePath: module.path)
                )
                declared.append(spec.coreId)
            } catch {
                failed.append("\(spec.coreId): \(error.localizedDescription)")
            }
        }

        var line = "cores: \(declared.count) of \(CoreCatalog.all.count) declared"
        if !missing.isEmpty {
            line += " | MISSING, this build is broken: \(Self.nameList(missing))"
        }
        if !optionalMissing.isEmpty {
            line += " | optional, not in this build: \(Self.nameList(optionalMissing))"
        }
        if !failed.isEmpty {
            line += " | declare failed: \(Self.nameList(failed))"
        }
        if !supportLine.isEmpty {
            line += " | \(supportLine)"
        }
        cores = line

        // The BIOS readout is written HERE, at attach, and not only when a core loads. It used
        // to arrive as a side effect of loading PCSX ReARMed at attach; nothing is loaded at
        // attach any more, and a BIOS line that only appears after a disc has been tapped is
        // useless, because knowing the BIOS is absent is what would have changed what the user
        // did. Prefer the PlayStation core Settings currently selects so Beetle does not inherit
        // a false "HLE fallback" line from ReARMed. `ensureCoreLoaded` still refreshes per core.
        refreshBiosReadoutForSelectedPs1()

        // `missing` holds required cores only; `optionalMissing` is not a fault. See above.
        return missing.isEmpty && failed.isEmpty
    }

    /// Makes one core resident, and re-makes it resident whenever the engine has dropped it.
    ///
    /// THE ENGINE IS THE ONLY SOURCE OF TRUTH HERE, AND THAT IS THE FIX. This method used to
    /// cache its success in a Swift `Bool` and early-return on it. That bool went stale, because
    /// the engine unloads the core behind Swift's back: `EmulatorBridge::stop()` returns the core
    /// to the registry and, under the `Drop` retention policy, unloads it, which puts the
    /// registry slot back to `declared`. Every `engine.stop()` therefore invalidated a cached
    /// `true`, whether it came from `stopSession()` or from the canvas teardown that SwiftUI can
    /// run whenever it re-creates the view tree. The next launch then failed with
    /// `CoreUnavailable(reason: "declared but not loaded (state: declared)")` while Swift still
    /// believed the core was loaded, and nothing on screen said otherwise.
    ///
    /// So no bool is kept at all, for any core. The state is read back from the engine on every
    /// call, and the declare + load sequence is re-run whenever that core is not usable, which
    /// makes this path self-healing rather than one-shot. Re-declaring is safe to repeat:
    /// `CoreRegistry::declare` keeps an existing loaded instance and only refreshes metadata, so
    /// it cannot yank a core that is already resident.
    ///
    /// Declare + load only, never a launch: safe to run before any ROM exists, because no core
    /// here touches a game path until `retro_load_game`. Returns `false`, and leaves a specific
    /// reason on the HUD naming the core, if it cannot be made resident.
    @discardableResult
    private func ensureCoreLoaded(coreId: String) -> Bool {
        // An id with no spec is a programming error in the routing table, not a user error, so
        // it gets its own line rather than being reported as a missing dylib.
        guard let spec = CoreCatalog.core(id: coreId) else {
            status = "no core called \(coreId) is shipped in this build"
            return false
        }

        // Ask the engine, never a local flag. `coreState` is Optional and returns nil when the id
        // is unknown to the registry, i.e. nothing has been declared yet, which needs the same
        // reload as an unloaded "declared". Collapsing that nil to "unknown" right here keeps one
        // non-optional string for both the comparison and the HUD, and "unknown" is never a
        // usable state, so an unknown id always takes the reload path below.
        let observed = engine.coreState(coreId: coreId) ?? "unknown"
        if Self.usableCoreStates.contains(observed) {
            // Already usable. No HUD write here on purpose: this is the hot path on every tap,
            // and `launch` names the state it observed in its own breadcrumb, so the state
            // machine stays visible without this stomping on the "opening ..." line.
            return true
        }

        // Name the state that prompted the reload, so the HUD shows the transition and not just
        // its outcome. "failed" gets its own line because a core that loaded and then broke is a
        // different condition from one that was never loaded.
        if observed == "failed" {
            status = "core state is failed; retrying load of \(coreId)..."
        } else {
            status = "core state was \(observed); loading \(coreId)..."
        }

        // The core's JIT build when JIT is usable right now and that build is in the bundle;
        // otherwise its regular build, exactly as before. The engine decides (crate::jit).
        refreshJit()
        let library = engine.coreLibraryFor(
            coreId: coreId,
            frameworksDir: Bundle.main.privateFrameworksPath ?? "",
            library: spec.library
        )
        guard let core = Bundle.main.privateFrameworksURL?
            .appendingPathComponent(library) else {
            status = "no Frameworks directory in the bundle; \(coreId) cannot be loaded"
            return false
        }
        guard FileManager.default.fileExists(atPath: core.path) else {
            status = "\(spec.library) is missing from the bundle, so \(coreId) cannot load"
            return false
        }

        let systemDir = systemDirectory()
        bios = biosStatus(for: spec, in: systemDir)

        do {
            // Declared before loaded, always: `loadNativeCore` refuses an undeclared id
            // rather than inventing geometry for it.
            try engine.declareCore(declaration: declaration(for: spec, modulePath: core.path))
            try engine.loadNativeCore(
                coreId: coreId,
                libraryPath: core.path,
                systemDir: systemDir?.path,
                saveDir: systemDir?.path
            )
        } catch {
            // The HUD is the only diagnostic on a sideloaded build, so the error text lands
            // there rather than throwing into a blank screen. The core id goes with it: with
            // dozens of cores, "it failed" is not enough to know what failed.
            status = "\(coreId) failed to load: \(error)"
            return false
        }

        // Confirm against the engine rather than concluding success from "the two calls above
        // did not throw". Believing a local success signal over the registry is exactly the
        // mistake the cached bool made, so the result is verified where it actually lives.
        let reloaded = engine.coreState(coreId: coreId) ?? "unknown"
        guard Self.usableCoreStates.contains(reloaded) else {
            status = "\(coreId) load did not take: state is \(reloaded)"
            return false
        }
        return true
    }

    // MARK: The Library

    /// Rescans Documents and republishes the launchable games it holds.
    ///
    /// Writes to `libraryStatus`, and to `status` and `libraryNotice` only when it moved a file
    /// that isn't a game to Not games (see `moveNotGames`), so it can be called straight after an
    /// import without erasing that import's summary. Every outcome, including both failures,
    /// gets its own distinct line: no Documents directory, an unreadable directory (with the
    /// real error), an empty directory, a directory with files but nothing launchable, and a
    /// populated Library. There is no silent branch.
    func refreshLibrary() {
        guard let documents = documentsDirectory() else {
            library = []
            libraryStatus = "library unavailable: no Documents directory"
            return
        }

        let contents: [URL]
        do {
            contents = try FileManager.default.contentsOfDirectory(
                at: documents,
                // The date keys are prefetched alongside the size so a rescan of a library of
                // PlayStation discs is still one directory read rather than one stat per file.
                includingPropertiesForKeys: [.fileSizeKey, .contentModificationDateKey,
                                             .creationDateKey, .isDirectoryKey],
                options: [.skipsHiddenFiles]
            )
        } catch {
            // Propagated rather than swallowed by `try?`: the real error text is the only
            // thing that tells an I/O fault apart from an empty Documents directory.
            library = []
            libraryStatus = "library scan failed: \(error.localizedDescription) [\(error)]"
            return
        }
        // Folders are never scanned: Not games, Older copies, Manuals, Amiibo, Screenshots and
        // Game Boy Printer
        // all live here, and nothing in them is a Library row.
        let files = contents.filter {
            (try? $0.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory != true
        }

        // Only launch targets are listed. The .bin tracks are still right there on disk and
        // the core still opens them; they are simply not things to tap. A text file with a ROM
        // extension (README.md) is never listed: it goes to Not games.
        //
        // A game on several discs shows ONCE, as its playlist: the discs an .m3u names beside it
        // are left out (owner, 16 October 2026; the game card's "Join it with its other discs").
        // Only by a playlist that can start: one whose system nothing can tell isn't listed, and
        // hiding its discs as well made the game vanish. See `MultiDisc.namedByPlaylists`.
        MultiDisc.placePlaylistsByTheirFirstDisc(files)
        let inPlaylists = MultiDisc.namedByPlaylists(files)
        let launchable = files.filter {
            CoreCatalog.isLaunchable(path: $0.path)
                && !inPlaylists.contains($0.lastPathComponent.lowercased())
        }
        let entries = moveNotGames(launchable, documents: documents)
            .map { LibraryEntry(url: $0) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        library = entries

        if entries.isEmpty {
            libraryStatus = files.isEmpty
                ? "library: empty, no files in Documents yet"
                : "library: nothing launchable among \(files.count) file(s) in Documents "
                    + "(need one of "
                    + "\(CoreCatalog.extensionList(CoreCatalog.launchableExtensions)))"
        } else {
            libraryStatus = "library: \(entries.count) game(s) of "
                + "\(files.count) file(s) in Documents"
        }

        // Cover art for EVERY game, not only the ones that scroll into view, and without any game
        // being opened. The sweep waits, coalesces the burst of rescans an import produces, and
        // takes one of the three lookup slots so the cards on screen stay ahead of it. See
        // `ArtworkStore.sweepLibrary`. It writes to the artwork line, never to `status` or to
        // `libraryStatus`, so neither an import summary nor the line above is disturbed.
        artwork.sweepLibrary(entries)
    }

    /// Moves the Library files that are text, not games (README.md is a Mega Drive extension too),
    /// to Documents/Not games, and returns the rest. Build 181 and older let them in.
    ///
    /// The engine decides and re-checks every file before it moves it, so a binary file never
    /// moves. The cache, kept between launches, means a rescan (a cold launch too) only reads
    /// files that are new or changed. The open game is never moved. A flagged file is not listed
    /// even when its move failed; the next rescan tries again. Nothing is deleted.
    private func moveNotGames(_ launchable: [URL], documents: URL) -> [URL] {
        let openPath = activeEntry?.path
        let flagged = launchable.filter {
            $0.path != openPath && DetectionCache.shared.notAGame(for: $0) != nil
        }
        let flaggedPaths = Set(flagged.map(\.path))
        let kept = launchable.filter { !flaggedPaths.contains($0.path) }
        // Saved, so the next cold launch only reads files that are new or changed.
        DetectionCache.shared.saveCheckedGames(keeping: Set(launchable.map(\.lastPathComponent)))
        // A real game under a name moved earlier is a game again, and syncs as usual.
        NotGames.forget(kept.map(\.lastPathComponent))
        guard !flagged.isEmpty else { return kept }

        let moves = importMoveNotGames(paths: flagged.map(\.path),
                                       folder: NotGames.folder(in: documents).path)
        for move in moves {
            FeedbackCenter.step("library: moved \((move.fromPath as NSString).lastPathComponent) "
                + "to Not games as \((move.toPath as NSString).lastPathComponent): \(move.reason)")
        }
        guard !moves.isEmpty else { return kept }
        let movedPaths = Set(moves.map(\.fromPath))
        let gone = flagged.filter { movedPaths.contains($0.path) }.map { LibraryEntry(url: $0) }
        forgetMovedNotGames(gone)
        let line = NotGames.movedLine(moves.count)
        libraryNotice = line
        status = line
        return kept
    }

    /// Forgets what the app kept about files moved to Not games: the stored cover and its details,
    /// the arrival stamp, the favourite, the per-game core and skin choices, the remembered system
    /// answer and guess, and the detection cache. Then remembers their names, so the sync never
    /// brings them back. Save states, battery saves, cheats and manuals are left alone on purpose:
    /// they are the player's own data, like any save.
    private func forgetMovedNotGames(_ entries: [LibraryEntry]) {
        guard !entries.isEmpty else { return }
        let names = entries.map(\.name)
        artwork.forgetArtwork(for: entries)
        forgetArrivals(names)
        forgetGameChoices(entries)
        NotGames.remember(names)
    }

    /// What the app keeps about a game that is gone: its star, its own core and skin, and what
    /// it was taken for. For a game deleted (`deleteEntries`) as for one moved to Not games.
    /// Deleting used to leave them, so a game imported again came back already starred, on the
    /// core and skin picked for the old one.
    private func forgetGameChoices(_ entries: [LibraryEntry]) {
        guard !entries.isEmpty else { return }
        let names = entries.map(\.name)
        if !favourites.isDisjoint(with: names) {
            favourites.subtract(names)
            UserDefaults.standard.set(Array(favourites), forKey: Self.favouritesKey)
        }
        var skinsChanged = false
        for entry in entries {
            UserDefaults.standard.removeObject(forKey: CoreCatalog.gameCoreChoiceKey(forPath: entry.path))
            if skinLibrary.perGame[Self.skinGameKey(entry)] != nil {
                skinLibrary.setGame(.automatic, for: Self.skinGameKey(entry))
                skinsChanged = true
            }
            SystemChoices.forget(fileName: entry.name)
            SystemGuesses.forget(fileName: entry.name)
            DetectionCache.shared.forget(entry.name)
        }
        if skinsChanged {
            persistTouchSkins()
            touchSkinsVersion &+= 1
        }
    }

    /// Deletes the tapped-away rows from Documents, then rescans.
    ///
    /// Deliberately shallow: it removes the launch target that was swiped, and when that target
    /// was a cue sheet it says out loud that the .bin tracks the sheet named are still on disk.
    /// Guessing which .bin files belonged to a deleted .cue would mean parsing the cue sheet,
    /// and a wrong guess deletes a track another game needs. A cartridge ROM is one file, so
    /// that note is only written when a .cue was actually among the deletions.
    ///
    /// A JOINED GAME (an .m3u) TAKES ITS DISCS WITH IT. They are hidden behind it in the Library,
    /// so deleting the playlist alone brought every disc back as a game of its own. They go
    /// through exactly the same steps as the rows asked for, their save states and cheats with
    /// them, and a .cue disc's .bin tracks stay as they do for any .cue. A disc another playlist
    /// still names stays, and so does anything outside the Continuum folder itself
    /// (`MultiDisc.discsGoingWith`).
    func deleteEntries(at offsets: IndexSet) {
        var removed: [String] = []
        var failures: [String] = []
        var leftTracksBehind = false

        var statesRemoved = 0
        // The games actually deleted, so the artwork store can forget them in one pass.
        var deleted: [LibraryEntry] = []

        let asked: [LibraryEntry] = offsets.compactMap { index in
            library.indices.contains(index) ? library[index] : nil
        }
        let targets = asked + MultiDisc.discsGoingWith(asked, library: library)

        for entry in targets {
            do {
                try FileManager.default.removeItem(atPath: entry.path)
                removed.append(entry.name)
                if entry.ext == "cue" { leftTracksBehind = true }
                // The save states go with the game. NOT for tidiness: a state is keyed by the
                // game's filename, so leaving them behind means the next import of a file with the
                // same name inherits states written by a different dump of that game, and the byte
                // length check is the only thing standing between that and a corrupted machine.
                // Counted so the deletion says what else it took.
                let gameId = SaveStates.gameId(for: entry)
                statesRemoved += saveStates.states(forGameId: gameId).count
                saveStates.deleteAll(forGameId: gameId)
                // The cheats too, and for the plainer reason: they are a list about a game that is
                // no longer here, and a reimport would silently inherit codes for another dump.
                cheats.deleteAll(forGameId: gameId)
                // The manual attachment too, keyed by the same filename; the PDF itself goes only
                // when this app wrote it for this game alone. See `GameplayManuals.forget`.
                GameplayManuals.forget(entry)
                deleted.append(entry)
            } catch {
                failures.append("\(entry.name): \(error.localizedDescription)")
            }
        }

        // A deleted game's arrival stamp goes with it. See `forgetArrivals`.
        forgetArrivals(removed)
        // And its star, its own core and skin, and its play history.
        forgetGameChoices(deleted)
        PlayHistory.shared.forget(removed)
        // And a patched copy's patch name, so a later file of that name isn't called patched.
        PatchedGames.forget(removed)
        var trackNote = leftTracksBehind
            ? "; any .bin tracks it named are still in Documents"
            : ""
        if statesRemoved > 0 {
            trackNote += "; \(statesRemoved) save state(s) went with it"
        }

        if removed.isEmpty && failures.isEmpty {
            // Only reachable if the swipe resolved to nothing at all, which would mean the
            // list and the offsets had drifted apart. Say so rather than looking successful.
            status = "delete matched no library row; the list was rescanned"
        } else if failures.isEmpty {
            status = "deleted \(Self.nameList(removed))\(trackNote)"
        } else if removed.isEmpty {
            status = "delete failed: \(Self.nameList(failures))"
        } else {
            status = "deleted \(Self.nameList(removed)); "
                + "delete failed: \(Self.nameList(failures))"
        }

        // Before the rescan, so a deleted game's cover, choice and any lookup still running for
        // it are gone before another game can arrive under its path. See `ArtworkStore.forgetArtwork`.
        artwork.forgetArtwork(for: deleted)
        refreshLibrary()
    }

    // MARK: Import

    /// Copies everything the picker handed back into Documents, permanently.
    ///
    /// This is the whole import architecture in one method, and three of its decisions are
    /// load-bearing:
    ///
    ///   1. FILENAMES ARE PRESERVED EXACTLY. A .cue sheet names its tracks literally, for
    ///      example `FILE "Crash Bandicoot (Track 1).bin" BINARY`, so renaming a .bin to dodge
    ///      a collision would leave a cue pointing at a file that no longer exists and the
    ///      game would simply not load, with nothing on screen to explain why. So there is no
    ///      rename path here at all. A collision REPLACES the existing file, but only after the
    ///      new copy is complete: the new bytes go to a hidden temporary file and the swap
    ///      happens in one step. A failed copy leaves the game that was already there.
    ///   2. EVERY FILE LANDS IN THE SAME DIRECTORY, flat in Documents, so a cue and its tracks
    ///      are siblings and the cue's relative references resolve.
    ///   3. EVERY FILE IS COPIED INDEPENDENTLY, in its own do/catch. One unreadable file in a
    ///      selection of ten must not abort the other nine; it reports itself and the batch
    ///      carries on.
    func importFiles(_ incoming: [URL]) {
        guard let documents = documentsDirectory() else {
            status = "cannot import: no Documents directory"
            return
        }

        // Skins, cheats, saves and manuals go to their own stores, and archives are unpacked (or
        // kept whole for arcade, DOS and Amiga) before anything is copied. See ImportCenter.
        FeedbackCenter.step("import: preparing \(incoming.count) file(s) (archives, skins, saves)")
        let (urls, handledElsewhere) = importCenter.prepare(incoming)
        FeedbackCenter.step("import: \(urls.count) to copy, \(handledElsewhere) handled elsewhere")
        if urls.isEmpty && handledElsewhere > 0 {
            refreshLibrary()
            // Only skins, cheats, saves or manuals: what ImportCenter said about them pops up.
            noticeForLibrary(importCenter.lastNote)
            return
        }

        var imported: [String] = []
        var replaced: [String] = []
        var rejected: [String] = []
        // A rejected Switch or Wii game is still a game, never "a file that isn't a game".
        var rejectedGame = false
        var notGames: [String] = []
        var failures: [String] = []

        for url in urls {
            let name = url.lastPathComponent
            let ext = url.pathExtension.lowercased()

            // Acceptance is by extension, here, because the picker is deliberately permissive
            // (see `pickerContentTypes`). A rejected file is named on the HUD together with
            // its extension, so "I picked the wrong thing" never looks like "the import broke".
            guard CoreCatalog.importableExtensions.contains(ext)
                    || ImportCenter.extraContentExtensions.contains(ext)
                    || GameCubeUnlock.importable(ext) else { // GameCube unlock
                let extLabel = ext.isEmpty ? "no extension" : ".\(ext)"
                rejected.append("\(name) [\(extLabel)]")
                if NotGames.gameTypesThisBuildCantRun.contains(ext) { rejectedGame = true }
                status = "skipped \(name): \(extLabel) is not content this build can run "
                    + "(want one of "
                    + "\(CoreCatalog.extensionList(CoreCatalog.importableExtensions)))"
                continue
            }

            // The picker was built with asCopy: true, so these URLs are app-owned copies iOS
            // placed in a temporary directory and no security scope should be involved. The
            // pair below is purely defensive, for the case where a provider hands back a
            // scoped URL anyway. Its result is deliberately NOT treated as a failure: an
            // unscoped URL simply returns false and there is then nothing to release, which
            // is why only a true result is balanced with a stop.
            let scoped = url.startAccessingSecurityScopedResource()
            defer {
                if scoped { url.stopAccessingSecurityScopedResource() }
            }

            // A ROM extension holding plain text (README.md, LICENSE.md) is not a game, loose or
            // out of a zip: skipped and counted, never copied. A binary file always goes through.
            if let reason = NotGames.reason(for: url) {
                notGames.append(name)
                FeedbackCenter.step("import: skipped \(name): \(reason)")
                continue
            }

            // The original filename, untouched. See point 1 above.
            let destination = documents.appendingPathComponent(name)

            // Copy beside the old file and swap only after the new copy is whole. Deleting first
            // meant a failed copy (full disk, a cloud file that would not download) left no game.
            let replacing = FileManager.default.fileExists(atPath: destination.path)
            let temporary = destination.deletingLastPathComponent().appendingPathComponent(
                ".\(name).\(UUID().uuidString).incoming")
            FeedbackCenter.step("import: copying \(name)\(replacing ? " (replacing)" : "")")
            do {
                if replacing {
                    try FileManager.default.copyItem(at: url, to: temporary)
                    _ = try FileManager.default.replaceItemAt(destination, withItemAt: temporary)
                } else {
                    try FileManager.default.copyItem(at: url, to: destination)
                }
                imported.append(name)
                if replacing { replaced.append(name) }
            } catch {
                try? FileManager.default.removeItem(at: temporary)
                let kept = replacing ? " The game already in the library was left as it was." : ""
                failures.append("\(name): \(error.localizedDescription)")
                FeedbackCenter.step("import: copy failed for \(name): \(error)")
                status = "import failed for \(name): "
                    + "\(error.localizedDescription).\(kept) [\(error)]"
            }
        }

        // Stamp arrival before the rescan, so the shelves are built with the new order already in
        // place rather than reshuffling a moment later. `imported` is in the order the files were
        // copied, which is the order the shelf will show them in, newest first.
        stampArrivals(imported)

        // The summary replaces whatever per-file line was last written. Per-file lines are for
        // the case where the app dies mid-import; this is the line the user reads afterwards.
        var summary = "imported \(imported.count) of \(urls.count): "
            + Self.nameList(imported)
        if !replaced.isEmpty {
            summary += " | replaced \(replaced.count)"
        }
        if !rejected.isEmpty {
            summary += " | skipped: \(Self.nameList(rejected))"
        }
        if !notGames.isEmpty {
            summary += " | not games: \(Self.nameList(notGames))"
        }
        if !failures.isEmpty {
            summary += " | failed: \(Self.nameList(failures))"
        }
        if !importCenter.lastNote.isEmpty {
            summary += " | \(importCenter.lastNote)"
        }

        // Shared extensions are read now, and the user is asked about the unsure ones once.
        let asking = Set(importCenter.finishImport(imported, documents: documents))

        // Files that aren't games get the tester's casual line ("Added 3 games. Skipped 41 files
        // that aren't games."), and the technical one goes to the activity log. The technical
        // line stays when a copy failed (it says "failed" and shows red), when a game for a
        // console this build can't run was skipped (it names the file type), and when a skin,
        // save or archive went wrong. Anything else ImportCenter said (a save's "your old save is
        // in Older copies") follows the casual line. A game waiting for "Which system?" counts.
        let skipped = notGames.count + rejected.count
        let otherNote = importCenter.lastOtherNote
        let added = imported.filter {
            asking.contains($0)
                || CoreCatalog.isLaunchable(path: documents.appendingPathComponent($0).path)
        }.count
        let wentRight = failures.isEmpty && !rejectedGame
            && StatusTint.isEveryday(otherNote)
        // What pops up over the Library afterwards (`libraryNotice`): the casual line, or with
        // nothing skipped the same line without its second half ("Added 3 games."). An import that
        // went wrong leaves this empty: its summary reads as a problem, so it pops up from `status`.
        var notice = ""
        if skipped > 0 && wentRight {
            FeedbackCenter.step("import: \(summary)")
            let line = NotGames.importLine(added: added, skipped: skipped)
            status = otherNote.isEmpty ? line : "\(line) | \(otherNote)"
            notice = status
        } else {
            status = summary
            if wentRight {
                // No game among the files (only a disc's tracks, say): the summary names them.
                let line = added > 0 ? NotGames.importLine(added: added, skipped: 0) : summary
                notice = otherNote.isEmpty || added == 0 ? line : "\(line) | \(otherNote)"
            }
        }

        // Refresh last, so a freshly imported .cue is tappable straight away. This writes
        // `libraryStatus`, not `status`, so the summary above survives.
        refreshLibrary()
        // After the rescan, so a Not games move it made follows the import's own line.
        noticeForLibrary(notice)
    }

    /// Hands the Library a line to pop up for the player (`libraryNotice`). A line already
    /// waiting there (a Not games move from the same rescan) follows it instead of being replaced.
    private func noticeForLibrary(_ line: String) {
        guard !line.isEmpty else { return }
        libraryNotice = libraryNotice.isEmpty ? line : "\(line) \(libraryNotice)"
    }

    /// Joins names for the HUD, capped so one line cannot push the rest of the HUD off screen.
    private static func nameList(_ names: [String]) -> String {
        if names.isEmpty { return "none" }
        if names.count <= reportedNameLimit {
            return names.joined(separator: ", ")
        }
        let shown = names.prefix(reportedNameLimit).joined(separator: ", ")
        return "\(shown) +\(names.count - reportedNameLimit) more"
    }

    // MARK: Launch

    /// Flushes an N64 crumb to UserDefaults before any call that may hang the process.
    ///
    /// `synchronize()` is deliberate: a freeze inside `retro_load_game` / `retro_run` must leave
    /// the last write on disk, not only in the in-memory cache. Appends the last core log line
    /// when the log interface has one, so a force-quit → reopen still shows what the core said.
    private func setN64Crumb(_ line: String) {
        status = line
        var persisted = line
        let coreLog = engine.lastCoreLogLine()
        if !coreLog.isEmpty {
            persisted = "\(line) · \(coreLog)"
        }
        lastN64Crumb = persisted
        let defaults = UserDefaults.standard
        defaults.set(persisted, forKey: Self.lastN64CrumbKey)
        defaults.synchronize()
    }

    /// Drops the persisted N64 crumb after a successful first tick. A clean boot should not haunt
    /// the next launch; only a stuck crumb (load / first tick) is worth keeping.
    private func clearPersistedN64Crumb() {
        lastN64Crumb = ""
        let defaults = UserDefaults.standard
        defaults.removeObject(forKey: Self.lastN64CrumbKey)
        defaults.synchronize()
    }

    /// Writes a status crumb and gives SwiftUI one chance to paint before a call that may hang.
    ///
    /// Without the run-loop spin, a freeze inside `retro_load_game` / `retro_run` leaves the
    /// *previous* breadcrumb on screen and the diagnostic is useless. Fifty milliseconds is enough
    /// for one frame and short enough not to matter on the success path. The UserDefaults flush
    /// happens first so a hang during the spin still leaves the crumb on disk.
    private func paintStatusNow(_ line: String) {
        setN64Crumb(line)
        RunLoop.current.run(mode: .default, before: Date(timeIntervalSinceNow: 0.05))
    }

    /// Prepares the N64 first-tick crumb. Returns `true` when THIS display-link fire should
    /// skip `engine.tick` so the crumb can paint.
    ///
    /// A hang inside `retro_run` on the same turn as the status write would leave the previous
    /// line on screen (SwiftUI commits after the callback). Skipping one frame after writing
    /// "N64 first tick…" is what makes a freeze name the tick rather than "N64 load ok".
    func prepareN64FirstTickProbe() -> Bool {
        guard n64AwaitingFirstTick else { return false }
        if status != "N64 first tick…" {
            setN64Crumb("N64 first tick…")
            return true
        }
        return false
    }

    /// Status crumb after the first N64 `retro_run` returns. Appends the last core log line when
    /// the log interface captured one, so Console and the HUD agree. Clears the persisted crumb:
    /// a successful tick means the next launch does not need a "Last N64" haunt.
    func finishN64FirstTickProbeIfNeeded() {
        guard n64AwaitingFirstTick else { return }
        n64AwaitingFirstTick = false
        let coreLog = engine.lastCoreLogLine()
        if coreLog.isEmpty {
            status = "N64 tick ok"
        } else {
            status = "N64 tick ok · \(coreLog)"
        }
        clearPersistedN64Crumb()
    }

    /// Launches a game the user tapped in the Library, on the core its extension routes to.
    ///
    /// The path is inside our own Documents directory, so there is NO security scope here and
    /// nothing to acquire, hold or release. That is the entire point of the import step: the
    /// core opens the file, and for a CD game each adjacent .bin the .cue references, with a
    /// plain fopen on files this app owns, and the OS has no grant to refuse. Every core is
    /// handed empty ROM bytes and the real absolute path, which is what the CD cores need
    /// (`need_fullpath`) and what a multi-system core needs for a different reason: the Rust side
    /// splits the real extension into a `ContentHint`, and that is what tells Gearsystem an SG-1000
    /// cart from a Master System one, and BlastEm a Mega Drive cart from a 32X one. So `entry.path` is
    /// exactly what the engine wants, and the Rust launch signature did not change to ship
    /// four more cores.
    ///
    /// `resumingAuto` exists for exactly one caller: loading a specific save state from a game's
    /// detail sheet, which launches the game and then loads that state. Restoring the auto-save
    /// first would serialize a megabyte, load it, and throw it away one line later, and the status
    /// line would claim a resume that the next call immediately overwrote. Every other caller wants
    /// the default, which is why it has one.
    ///
    /// `forcedCoreId` is set by exactly one caller: the safety net in the `catch` below, when the
    /// system's default core refused the game and the engine named another core to try once
    /// (launch_retry.rs). A forced launch never retries again.
    /// Set only for the length of `restartForCoreSettings`' call to `launch`.
    var restartResumesAnyway = false

    func launch(entry: LibraryEntry, resumingAuto: Bool = true, forcedCoreId: String? = nil,
                jitWaited: Bool = false) {
        // Breadcrumb, written before the re-entrancy stop and before ANY guard below can
        // return. A tap that reaches this method therefore always changes the HUD. If the HUD
        // ever stays on the previous line, this method provably was not reached, which narrows
        // the fault to the Library row rather than to anything in here.
        let opening = "opening \(entry.name)..."
        status = opening
        // A TAP THAT OPENS NO GAME SAYS WHY, OVER THE LIBRARY. Every way out of here that leaves
        // no game running hands its last line to the Library's pop-up (`libraryNotice`), whatever
        // its wording: the pop-up only takes status lines that read as problems, and many refusals
        // below do not (a missing BIOS, a chip file, "won't start", arcade without cArcade), so
        // the tap used to change nothing on screen. Not for the one retry, whose caller says how
        // it went, nor while a bundled player is still opening (its "opening ..." line).
        defer {
            if forcedCoreId == nil, activeEntry == nil, !status.hasPrefix("opening ") {
                noticeForLibrary(status)
            }
        }

        // A sync that is still copying battery saves and save-state lists must finish before a
        // core starts writing the same files. A sync that is only moving games touches neither,
        // and can take minutes, so it no longer blocks play. See `CloudSync.allowsGameLaunch`.
        if !cloudSync.allowsGameLaunch {
            status = "the folder sync is still running; tap \(entry.name) again in a moment"
            return
        }

        // THE BUNDLED PLAYERS (Flash, J2ME) branch off here and never reach `engine.launch`: they
        // are not libretro cores, they run in their own web view (WebPlayers.swift). Taking them
        // out before the core lookup is what keeps the one `engine.launch` call below the only one,
        // and keeps everything libretro-only (firmware, ensureCoreLoaded, cheats, save states)
        // away from them.
        if let player = CoreCatalog.player(forPath: entry.path) {
            launchWebPlayer(entry: entry, kind: player)
            return
        }

        // A system this build cannot play (arcade, in a build without cArcade): one plain line,
        // before anything is torn down, and the game stays in the Library.
        if let system = CoreCatalog.system(for: entry),
           let line = CoreCatalog.unplayableSystems[system] {
            status = line
            FeedbackCenter.step("launch refused: \(entry.name) [\(system.rawValue)] has no core in this version")
            return
        }

        // JIT FIRST, WHEN IT IS BUILT IN (BuiltInJIT.swift). With the pairing file imported and
        // "Turn JIT on when a game starts" on, the first game of a run waits the few seconds the
        // helper takes, then opens, the way Manic does it. Only once per tap: whatever happened
        // (on, or a failure, which Settings explains), the game then opens. The status keeps its
        // "opening " start so the wait is not shown as a refusal.
        if !jitWaited, BuiltInJIT.shared.shouldTurnOnBeforeGame(self) {
            status = "opening \(entry.name)... turning JIT on first"
            FeedbackCenter.step("launch: turning JIT on before \(entry.name)")
            BuiltInJIT.shared.turnOn(self) { [weak self] on in
                FeedbackCenter.step("launch: JIT \(on ? "on" : "did not come on"); opening \(entry.name)")
                self?.launch(entry: entry, resumingAuto: resumingAuto, forcedCoreId: forcedCoreId, jitWaited: true)
            }
            return
        }

        // Routing, from the one table the Library row also reads. Resolved BEFORE the stop
        // below on purpose: an unmapped extension is a tap that should change nothing, so a
        // running game is not torn down to report it. A retry names its core instead.
        if let forcedCoreId, CoreCatalog.core(id: forcedCoreId) == nil {
            status = "\(forcedCoreId) isn\u{2019}t in this version, so \(entry.name) cannot be launched on it"
            return
        }
        guard let spec = forcedCoreId.flatMap({ CoreCatalog.core(id: $0) }) ?? CoreCatalog.core(
            forPath: entry.path,
            ps1CoreId: ps1CoreChoice.coreId
        ) else {
            let extLabel = entry.ext.isEmpty ? "no extension" : ".\(entry.ext)"
            status = "no core is mapped to \(extLabel), so \(entry.name) cannot be launched"
            return
        }
        // Only a refusal by the core the player didn't pick gets the retry below.
        let chosenByDefault: Bool
        do {
            let system = CoreCatalog.system(for: entry)
            let source: String
            if forcedCoreId != nil {
                source = "a retry after a refusal"
            } else if let system, CoreCatalog.gameCoreChoice(forPath: entry.path, system: system) != nil {
                source = "this game's own choice"
            } else if let system, system == .ps1 || CoreCatalog.storedCoreChoice(for: system) != nil {
                source = "the Settings choice for \(system.displayName)"
            } else {
                source = "the default"
            }
            chosenByDefault = forcedCoreId == nil && source == "the default"
            FeedbackCenter.step("launch core: \(spec.coreId) (\(spec.displayName)) for "
                + "\(entry.name) [\(system?.rawValue ?? "?")], from \(source)")
        }
        // Checked BEFORE anything is torn down, for the same reason the routing above is: this is a
        // tap that should change nothing but the status line.
        //
        // The Disk System is the only system here that cannot boot without a file we are not
        // allowed to ship. Its BIOS is Nintendo's own code, so there is no legal way to put it in
        // the app and no free reimplementation of it the way melonDS carries FreeBIOS for the DS.
        // Without this check the core simply refuses the content and the HUD says "retro_load_game
        // rejected the content", which names neither the cause nor the cure.
        if spec.coreId == CoreCatalog.continuumSymbian.coreId {
            installSymbianFirmwareFromDocuments()
        }
        if let missing = missingFirmware(for: entry) {
            // Names the file AND the two steps, because the folder the Files app shows is not the
            // folder the core reads: dropping the file in is necessary but not sufficient, and
            // Settings has the one button that crosses the gap. See `installBiosFromDocuments`.
            let launchSystem = CoreCatalog.system(for: entry)
            //
            // Each line keeps the word that colours it (`StatusTint`): "cannot" for the refusals,
            // and none for DOOM and the PlayStation, which always read as everyday lines.
            if launchSystem == .ps1 {
                status = "\(entry.name) needs \(missing.name), a PlayStation BIOS, on Beetle PSX HW "
                    + "(PCSX ReARMed doesn't). Put it in the Continuum folder in Files, then tap "
                    + "Install a BIOS from the Continuum folder in Settings."
            } else if launchSystem == .fds {
                status = "\(entry.name) cannot start without \(missing.name), \(missing.what). Put "
                    + "it in the Continuum folder in Files, then tap Install a BIOS from the "
                    + "Continuum folder in Settings."
            } else if launchSystem == .doom {
                status = "\(entry.name) needs \(missing.name), \(missing.what). Put it in the "
                    + "Continuum folder in Files, then tap Install a BIOS from the Continuum folder "
                    + "in Settings."
            } else if launchSystem == .saturn {
                status = "\(entry.name) cannot start on Beetle Saturn without \(missing.name) or "
                    + "mpr-17933.bin, but Yabause can. Put one in the Continuum folder in Files, "
                    + "then tap Install a BIOS from the Continuum folder in Settings."
            } else {
                status = "\(entry.name) cannot start without \(missing.name), \(missing.what). Put "
                    + "it in the Continuum folder in Files, then tap Install a BIOS from the "
                    + "Continuum folder in Settings."
            }
            return
        }
        // The SNES chip cartridges, which are per game rather than per system: the engine reads
        // the header and names the file, instead of the player getting a game that will not start.
        if let chipLine = missingSnesChip(for: entry) {
            status = chipLine
            FeedbackCenter.step("launch refused: \(entry.name) needs a SNES chip file that is not "
                                + "in the system folder")
            return
        }
        // Name the core in the breadcrumb, so a routing bug is one glance rather than a
        // deduction: a .sms that says gearsystem is right, and one that says anything
        // else is the bug.
        status = "\(opening) on \(spec.coreId)"

        // Re-entrancy: a fresh tap replaces any running session, a bundled player's included.
        if running || webPlayer != nil {
            stopSession()
        }
        // On EVERY launch, not only after a stop: a swipe-away, or iOS closing the app, runs no
        // app code, so on the next cold start nothing is running, the stop above is skipped, and
        // the last session's Amiibo hand-over files are still there. The core starts with no stamp
        // seen, so without this the first 3DS game to look for a tag got that old Amiibo without a
        // tap (review finding RUST-03). Before the core loads; a second call after a stop finds
        // nothing and does nothing. What a game wrote to the tag still goes back to its file first.
        peripherals.endAmiiboSession()

        // ORDER IS LOAD-BEARING: THE STOP MUST COME FIRST, AND `ensureCoreLoaded` MUST FOLLOW IT.
        // `stopSession()` calls `engine.stop()`, which under the `Drop` retention policy unloads
        // the core and puts the registry slot back to `declared`. Verifying the core before the
        // stop would therefore verify a core that the stop then invalidates, and the launch below
        // would fail with `state: declared` having just been told the core was fine. Checking
        // after the stop means the state read is the state `engine.launch` will actually see.
        guard ensureCoreLoaded(coreId: spec.coreId) else {
            // ensureCoreLoaded writes its own specific reason on every failure path. Belt
            // and braces: if the status is somehow still the breadcrumb, say plainly that
            // the core is not resident rather than leaving a line that reads like progress.
            if status == opening || status == "\(opening) on \(spec.coreId)" {
                status = "core not loaded: \(spec.library) could not be made resident"
            }
            return
        }

        // Record the state the engine reports at the moment of launch, so a launch that still
        // fails cannot leave the core state as the one unobservable fact in the sequence. This
        // is the line that would have named "declared" out loud instead of costing device trips.
        status = "\(opening) on \(spec.coreId), state "
            + "\(engine.coreState(coreId: spec.coreId) ?? "unknown")"

        // The row was built from a directory scan that may be a few seconds old, and Documents
        // is user-visible through the Files app, so the file can genuinely be gone. Reporting
        // that here keeps it from arriving as an opaque "retro_load_game rejected the content".
        guard FileManager.default.fileExists(atPath: entry.path) else {
            status = "missing on disk: \(entry.name); it was removed since the last scan"
            refreshLibrary()
            return
        }

        let isN64 = spec.coreId == CoreCatalog.parallelN64.coreId
        // N64 freeze diagnosis: paint "N64 load…" *before* retro_load_game so a hang inside
        // launch leaves that crumb visible. Other cores keep the existing breadcrumb path.
        if isN64 {
            paintStatusNow("N64 load…")
        }

        // The two-screen layout for THIS system goes in before the launch, so the first frame is
        // already drawn where the user left it. Harmless for one-screen systems.
        let launchingSystem = CoreCatalog.system(for: entry)
        screenModes.apply(for: launchingSystem)

        // Flushed to disk before the launch, so a crash anywhere inside it leaves the game, its
        // system and core as the last lines of the log the next crash report sends. The engine
        // adds each step (core load, retro_init, retro_load_game, HW context, first frame).
        feedbackLaunchStep(line: "game \(entry.path) · system \(launchingSystem.map { "\($0)" } ?? "unknown") · core \(spec.coreId)")
        // Clean start (the game card): this start skips the game's own core settings.
        let cleanStart = CleanStart.pendingPath == entry.path
        if cleanStart {
            engine.skipGameSettingsNextStart(skip: true)
        }
        // Every core gets the file the player tapped. A Sega CD .m3u goes to BlastEm as it is: its
        // Continuum patch reads the playlist and offers the discs to "Next disc", like PlayStation.
        do {
            try engine.launch(
                coreId: spec.coreId,
                contentId: entry.name,
                rom: Data(),
                filename: entry.path
            )
            running = true
            // Set HERE, on the success path only, next to `running`. A tap that failed anywhere
            // above must leave the Library on screen with its reason showing, not open a player
            // over a session that does not exist.
            activeEntry = entry
            activeCoreId = spec.coreId
            // Whether this game's online play is a link cable (cBoy offers one for Game Boy games).
            netplay.gameStarted()
            // So a crash report can say which game was running.
            feedbackSessionGame(game: entry.name)
            // The system's own filter and brightness. See CoreSettingsScreen.swift.
            applyCoreActionPreferences()
            // Beetle device-proof crumb: stay Partial until hardwareFrame flips on a phone.
            // Soft cores leave this false; telemetry paints the first Vulkan frame when it arrives.
            sawHardwareFrame = false
            hardwareFrameLive = false
            paused = false
            // Told AFTER `activeEntry`, because `activeSystem` is derived from it. This is what
            // stops "hide the on-screen pad" unmounting the overlay for a system whose touch
            // screen lives on it; see `PhysicalControllers.runningSystemNeedsOverlay`.
            controllers.noteRunningSystem(activeSystem)
            // The remap profile and controller types for this system, after the load (the core
            // declares its controller types while loading). See InputExtras.swift.
            inputSessionDidStart()
            if spec.coreId == CoreCatalog.mednafenPsxHw.coreId {
                status = "\(entry.name) on Beetle PSX HW — waiting for first Vulkan frame"
            }
            // AFTER the launch, on the success path only. The session is what decides the real
            // output rate, and `audio.start()` reports that rate to the engine, so the sink has
            // to already exist: `launch` is what builds it. Audio that failed to come up does
            // NOT fail the launch, because a silent game is still a playable game, and the reason
            // is on the HUD either way.
            audio.start()
            // Read once here, right after the rate has been reported, so the HUD has a fallback
            // figure even if `AVAudioSession` gave us nothing usable. Not read per frame: the
            // telemetry strip re-renders on every tick and this takes the engine lock.
            engineOutputRate = engine.outputSampleRate()
            refreshAudioReadout()
            if isN64 {
                // Load returned. Next crumb is around the first display-link tick / retro_run.
                // Flush before the display link can fire: a hang on the first retro_run must leave
                // "N64 load ok" (or the later first-tick crumb) on disk for the next open.
                setN64Crumb("N64 load ok")
                n64AwaitingFirstTick = true
            } else {
                status = "running: \(entry.name) on \(spec.coreId)"
            }
            // Trackpad mode switches the core's first port to a mouse it declared, and says what
            // happened either way, including when the core has none.
            if let launchingSystem, screenModes.trackpad(for: launchingSystem) {
                let line = engine.setMouseMode(port: 0, enabled: true)
                if isN64 {
                    controlNote = line
                } else {
                    status += "; \(line)"
                }
            }
            screenLayoutVersion &+= 1

            // Which region this copy is running as, from the rate the core reported once it had
            // read the game (game_region.rs). It goes in the (i) read-out and, once, in the
            // activity log, so "why does this say 49.8 frames a second" has an answer in the app
            // rather than needing one asked for. Not on the player's own status line: a line about
            // frames a second is not what someone starting a game wants read out to them.
            regionNote = engine.sessionRegionNote()
            if !regionNote.isEmpty {
                FeedbackCenter.record(regionNote)
            }

            // AFTER the launch, because a cheat table belongs to a session: the core builds it on
            // `retro_load_game` and it dies with the session, so it has to be pushed again every
            // time. Before the resume below on purpose, so that a state restored into this session
            // is restored into a machine that already has the cheats the user expects. The engine
            // re-pushes the table itself after a reset and after a state load, so this is the only
            // place Swift has to do it.
            //
            // The battery save first: libretro leaves persisting SAVE_RAM to the frontend, and it
            // has to be back in the cartridge before the first frame, when the game reads it.
            saveStates.restoreBatterySave(for: entry)
            if cleanStart {
                // No cheats this time, and the auto-save is held so leaving can't write over it.
                let gameId = SaveStates.gameId(for: entry)
                if saveStates.autoState(forGameId: gameId) != nil {
                    saveStates.autoSaveHeldFor = gameId
                }
                FeedbackCenter.step("clean start: \(entry.name) with no cheats, no auto-save and "
                                    + "no settings of its own")
            } else {
                cheats.push(for: entry)
            }
            // Identify the game for RetroAchievements when someone is logged in. Asynchronous: the
            // answer arrives as a notice and is shown on the status line and in the player.
            achievements.gameStarted(entry: entry, system: CoreCatalog.system(for: entry))

            // The resume, LAST, so it can overwrite the "running" line above with what actually
            // happened. It is synchronous: see `SaveStates.load` for why nothing here is awaited.
            // A refusal is never fatal, it writes its reason and the game carries on from the
            // beginning, which is the only sensible outcome when the alternative is a state that
            // might corrupt the machine.
            saveStates.noteSessionOptions()
            // Before any resume, and whether or not one happens: an auto-save this core may not
            // load (another core made it, or one this version no longer has) is moved into a
            // free slot first, so this session can never write over it.
            saveStates.protectAutoSaveFromAnotherCore(entry: entry)
            if resumingAuto {
                // "Restart the game now" (Core settings) resumes from the auto-save it just wrote,
                // even with "Pick up where you left off" off: it is the same session, restarted.
                let resumeEvenIfOff = restartResumesAnyway
                if spec.coreId == CoreCatalog.ppsspp.coreId {
                    // PPSSPP builds its GPU only once frames have run with the Vulkan context
                    // (`retro_unserialize` before that restores a machine with no GPU state,
                    // which played sound over a black screen). Resume after ~30 real frames.
                    let startFrame = engine.frameCount()
                    let path = entry.path
                    let gameId = SaveStates.gameId(for: entry)
                    // Until the resume has happened, the auto-save on disk is the player's
                    // progress and this session's boot must not be written over it.
                    if saveStates.autoState(forGameId: gameId) != nil {
                        saveStates.autoSaveHeldFor = gameId
                    }
                    Task { @MainActor [weak self] in
                        for _ in 0..<80 {
                            try? await Task.sleep(nanoseconds: 125_000_000)
                            guard let self, self.running, self.activeEntry?.path == path else { return }
                            if self.engine.frameCount() >= startFrame + 30 {
                                if self.saveStates.autoSaveHeldFor == gameId {
                                    self.saveStates.autoSaveHeldFor = nil
                                }
                                self.saveStates.resumeIfPossible(entry: entry,
                                                                 evenIfResumeIsOff: resumeEvenIfOff)
                                return
                            }
                        }
                        // Gave up: the auto-save stays held for this session, so it survives.
                        if let self, self.running, self.activeEntry?.path == path {
                            self.status = "Could not pick up \(entry.name) where you left off. Your "
                                + "auto-save is safe, and this session won't save over it."
                        }
                    }
                } else {
                    saveStates.resumeIfPossible(entry: entry, evenIfResumeIsOff: resumeEvenIfOff)
                }
            }
            showCoreUpdateHeadsUp(entry: entry, coreId: spec.coreId)
        } catch {
            running = false
            activeEntry = nil
            activeCoreId = ""
            regionNote = ""
            n64AwaitingFirstTick = false
            let failed = "launch failed on \(spec.coreId): \(entry.name): \(error)"
            // The technical sentence goes to the activity log; the player reads the engine's
            // plain line, which says which of the three things went wrong (the file, another
            // file it needs, or this phone's graphics). See launch_failure.rs.
            FeedbackCenter.step(failed)
            var isGraphicsFault = false
            if case EngineError.Graphics = error { isGraphicsFault = true }
            var plainFailure = launchFailureLine(
                gameName: entry.name,
                coreName: SaveStates.shortCoreName(spec.coreId),
                reason: "\(error)",
                graphics: isGraphicsFault
            )
            // cArcade's refusal is already the line to show ("This one needs mspacman.zip next
            // to it."); the engine says which cores speak for themselves.
            if case EngineError.ContentRejected(let refusal) = error,
               let own = launchRefusalLine(coreId: spec.coreId, refusal: refusal) {
                plainFailure = own
            }
            // The owner's safety net: the system's default core refused this game, so the engine
            // names the system's other core and it gets exactly one try (the forced launch never
            // comes back here). It is a normal launch, so saves follow the usual rules.
            if forcedCoreId == nil, case EngineError.ContentRejected = error, chosenByDefault,
               let system = CoreCatalog.system(for: entry),
               let fallback = launchRetryCore(systemCores: CoreCatalog.coreOptions(for: system),
                                              refusedCore: spec.coreId, refusedWasDefault: true),
               CoreCatalog.core(id: fallback) != nil {
                FeedbackCenter.step("launch retry: \(spec.coreId) refused \(entry.name); trying \(fallback) once")
                // jitWaited: the retry is checked the moment it returns, so it must not wait for JIT.
                launch(entry: entry, resumingAuto: resumingAuto, forcedCoreId: fallback, jitWaited: true)
                if running && activeCoreId == fallback {
                    status = launchRetryLine(refusedName: SaveStates.shortCoreName(spec.coreId),
                                             fallbackName: SaveStates.shortCoreName(fallback))
                } else {
                    status = plainFailure
                }
                return
            }
            if isN64 {
                // The N64 crumb is a diagnostic file, not a line anyone reads, so it keeps the
                // technical sentence.
                setN64Crumb(failed)
            }
            status = plainFailure
        }
    }

    /// The owner's rule: the first game opened on an emulator that changed since the last install
    /// gets one short heads-up, once per emulator version. The engine decides whether there is
    /// one and what it says (core_updates.rs); this only shows it on the player's fade line, 6 s
    /// in so the launch or resume line is read first, and only if the same game is still running.
    private func showCoreUpdateHeadsUp(entry: LibraryEntry, coreId: String) {
        let path = entry.path
        Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 6_000_000_000)
            guard let self, self.running, self.activeEntry?.path == path,
                  let dir = FeedbackCenter.directory()?.path,
                  let line = coreUpdatesTakeHeadsUp(dir: dir, coreId: coreId) else { return }
            self.status = line
        }
    }

    /// Stops the current session.
    ///
    /// Nothing else to unwind. This used to also release the picked folder's security scope,
    /// which no longer exists anywhere in this file: imported content lives in our own sandbox,
    /// so there is no scope to balance and no half-wired lifecycle left behind.
    func stopSession() {
        // Online play first, while the session still exists, so the other phone is told why rather
        // than timing out ten seconds later.
        netplay.endForLeavingGame()
        // A bundled player (Flash, J2ME) saves and closes its own view. Nothing below applies to
        // it, because it never started the engine; it is here so leaving, quitting and a new
        // launch all end it through the one stop.
        stopWebPlayer()
        // Audio down FIRST, before `engine.stop()` frees the sink. Ordering matters for the same
        // reason the teardown order inside the bridge does: stopping the engine first would leave
        // a render block being called against a ring whose contents belong to a session that no
        // longer exists. Unconditional, and outside the `running` guard, so a half-started launch
        // cannot leave a live audio graph behind it.
        //
        // The microphone and camera go first of all, so the session leaves record mode while it is
        // still active and the output graph below is torn down in the plain playback category.
        peripherals.stopCapture()
        audio.stop()
        // Both held controls released before the engine stops, for the same reason the pad state
        // is cleared below: a finger still down on fast-forward or rewind when a session ends
        // would leave the engine in that mode with no button on screen to leave it, and the next
        // game would start fast-forwarding or winding backwards on its first frame.
        emulation.releaseHeldControls()
        // CoreMotion off and the on-screen keyboard's latched Shift/Ctrl/Alt let go, before the
        // engine stops, for the same reason as the held controls above. Without it the motion
        // sensor kept sampling a hundred times a second in the Library after a tilt game.
        // See InputExtras.swift.
        inputSessionDidEnd()
        // THE AUTO-SAVE, AND IT HAS TO BE HERE RATHER THAN ANYWHERE LATER IN THIS FUNCTION.
        // `engine.stop()` below tears the session down and, under the Drop retention policy,
        // unloads the core: after that line there is nothing left to serialize and
        // `retro_serialize` has no session to answer for. The store checks `running` itself and
        // does nothing when there is no session, so a half-started launch that reaches here writes
        // nothing. It is silent on success on purpose, because the line a user is reading when they
        // leave a game is the one `leavePlayer` is about to write.
        // The game's own battery save, before the core is unloaded, for the same reason.
        saveStates.persistBatterySave(reason: "the game was left")
        saveStates.writeAutoSave(reason: "the game was left")
        saveStates.sessionEnded()
        if running {
            engine.stop()
            running = false
            // A picture still in the Game Boy Printer is finished as the core goes.
            collectPrints()
        }
        // After the core is gone, so the 3DS has written all it will to a tapped Amiibo. This only
        // covers a session that ends inside the app; what a swipe-away or iOS closing the app
        // leaves behind is cleared by `launch(entry:)`, which calls this before every core load.
        peripherals.endAmiiboSession()
        // Cleared whether or not a session was running, so a half-started launch cannot leave the
        // player screen up over nothing. The pad state goes with it: a finger still down when a
        // session ends must not be pushed into the next one.
        activeEntry = nil
        activeCoreId = ""
        regionNote = ""
        feedbackSessionGame(game: "")
        n64AwaitingFirstTick = false
        paused = false
        pictureArea = nil
        applySkinHoles([])
        // After `activeEntry` is cleared, so a DS session ending releases the hold it had on the
        // overlay and the setting starts working again for the next game.
        controllers.noteRunningSystem(nil)
        padInput.view?.releaseAll()
        // Hidden controls and an open function sheet belong to the game that just ended.
        SkinRuntime.shared.gameEnded()
        refreshAudioReadout()
        suppressAutoSave = false
    }

    // MARK: The player session

    /// Which pad the player screen should draw, from the running game's extension.
    ///
    /// Resolved through the SAME routing table the core was resolved through, so the controls on
    /// screen and the core behind them cannot disagree about what console this is.
    var activeSystem: GameSystem? {
        guard let entry = activeEntry else { return nil }
        return CoreCatalog.system(for: entry)
    }

    /// The display aspect ratio of the running game, or nil when nothing is running.
    ///
    /// Read from the SAME `CoreSpec` the core was declared to the engine with, so the shape the
    /// picture is given and the shape the engine was told about come from one number rather than
    /// two — except where the core itself knows better, which it does when one core runs more
    /// than one machine (cBoy, below): the engine is then asked, because that is the number the
    /// engine draws the picture with. Nil while the Library is up, which is what keeps the canvas
    /// full bleed behind it exactly as it always was. See `PictureFit` for what this is used for.
    var activePictureAspect: CGFloat? {
        // A bundled player's picture: the movie's stage (Flash) or the phone screen (J2ME).
        if webPlayer != nil, webPlayerAspect > 0 {
            return webPlayerAspect
        }
        // Read so SwiftUI re-asks when a layout, a swap or a TV changed the shape.
        let _ = screenLayoutVersion
        // A two-screen layout (or a TV taking the top screen) changes the shape the phone shows.
        // The engine says what it is; nil means the core's own aspect below.
        if !activeCoreId.isEmpty, let arranged = engine.phonePictureAspect(), arranged > 0 {
            return CGFloat(arranged)
        }
        guard !activeCoreId.isEmpty,
              let spec = CoreCatalog.core(id: activeCoreId),
              spec.aspectRatio > 0 else { return nil }
        // cBoy is one core for three machines: its spec carries the Advance's 3:2, and a Game
        // Boy or Game Boy Color game on it is 10:9 — or 256x224 (8:7) with a Super Game Boy
        // border around it. Which of the two it is comes from the core itself, because the
        // settings cannot tell: under "Auto (Super Game Boy)" only the cartridge decides, and
        // the core is what reads it. 10:9 if the core has nothing to say: a plain Game Boy.
        var aspect = spec.aspectRatio
        if spec.coreId == CoreCatalog.continuumGb.coreId,
           let system = activeSystem, system == .gb || system == .gbc {
            if let reported = engine.corePictureAspect(), reported > 0 {
                aspect = reported
            } else {
                aspect = 10.0 / 9.0
            }
        }
        // cGear is one core for three machines too: a Master System picture is 4:3 (or 31:24 with
        // its left column cut off), a Game Gear's 10:9. The core says which.
        if spec.coreId == CoreCatalog.continuumSms.coreId,
           let reported = engine.corePictureAspect(), reported > 0 {
            aspect = reported
        }
        // cAtari's shape changes with the TV system and its "Whole picture" setting; it says which.
        if spec.coreId == CoreCatalog.continuumAtari.coreId,
           let reported = engine.corePictureAspect(), reported > 0 {
            aspect = reported
        }
        // Mesen is one core for the NES and the SNES too: its spec carries the NES's shape, and an
        // SNES game on it gets the 4:3 bsnes gives every SNES game (the Mesen patch reports 4:3).
        if spec.coreId == CoreCatalog.mesen2.coreId, activeSystem == .snes {
            aspect = CoreCatalog.bsnes.aspectRatio
        }
        // A quarter turn (SET_ROTATION or the rotate action) stands the picture on its side.
        if engine.screenRotation() % 2 == 1 {
            return CGFloat(1 / aspect)
        }
        return CGFloat(aspect)
    }

    /// The last thing the external display did, for the diagnostics panel.
    @Published var displayLine = ""

    /// True while the engine is drawing the game on a TV.
    @Published var externalDisplayActive = false

    /// Whether the running game has two screens, so the player can offer the swap.
    var activeSystemHasTwoScreens: Bool {
        guard let system = activeSystem else { return false }
        return ScreenModes.dualScreenSystems.contains(system)
    }

    /// The player's swap button.
    func swapScreens() {
        guard running, let system = activeSystem else {
            status = "swap ignored: no game is running"
            return
        }
        guard ScreenModes.dualScreenSystems.contains(system) else {
            status = "swap ignored: \(system.displayName) has one screen"
            return
        }
        status = screenModes.toggleSwap(for: system)
    }

    /// Whether the running system uses the picture as a trackpad.
    var activeTrackpad: Bool {
        guard running, let system = activeSystem else { return false }
        return screenModes.trackpad(for: system)
    }

    /// The engine's answer for the source area a finger controls: the DS/3DS digitizer or the
    /// full visible picture used by the Master System and Atari 7800 light guns.
    func touchMapper(for system: GameSystem) -> TouchScreenMapper? {
        guard let surface = system.picturePointerSurface else { return nil }
        let engine = self.engine
        switch surface {
        case .digitizer(_):
            return TouchScreenMapper(
                rect: { size in
                    guard let rect = engine.touchScreenRect(viewWidth: Float(size.width),
                                                            viewHeight: Float(size.height)) else {
                        return nil
                    }
                    return CGRect(x: CGFloat(rect.x), y: CGFloat(rect.y),
                                  width: CGFloat(rect.width), height: CGFloat(rect.height))
                },
                map: { size, point in
                    guard let mapped = engine.mapTouch(viewWidth: Float(size.width),
                                                       viewHeight: Float(size.height),
                                                       x: Float(point.x), y: Float(point.y),
                                                       clamp: true) else {
                        return nil
                    }
                    return CGPoint(x: CGFloat(mapped.x), y: CGFloat(mapped.y))
                }
            )
        case .wholePicture:
            return TouchScreenMapper(
                rect: { size in
                    guard let rect = engine.pictureRect(viewWidth: Float(size.width),
                                                        viewHeight: Float(size.height)) else {
                        return nil
                    }
                    return CGRect(x: CGFloat(rect.x), y: CGFloat(rect.y),
                                  width: CGFloat(rect.width), height: CGFloat(rect.height))
                },
                map: { size, point in
                    guard let mapped = engine.mapPicture(viewWidth: Float(size.width),
                                                         viewHeight: Float(size.height),
                                                         x: Float(point.x), y: Float(point.y),
                                                         clamp: true) else {
                        return nil
                    }
                    return CGPoint(x: CGFloat(mapped.x), y: CGFloat(mapped.y))
                }
            )
        }
    }

    /// Leaves the running game and goes back to the Library.
    ///
    /// Delegates to `stopSession()` rather than calling `engine.stop()` itself, so there is still
    /// exactly one place that stops a session and the Drop retention policy's unload happens on the
    /// path the launch sequence already depends on.
    func leavePlayer() {
        let leaving = activeEntry?.name
        stopSession()
        // A distinct line either way. "Stopped nothing" is a real condition worth seeing: it means
        // the back control was reached with no session, which points at the launch path rather than
        // at this one.
        if let leaving {
            status = "stopped \(leaving); back in the library"
        } else {
            status = "left the player with no session running"
        }
        refreshLibrary()
        // Back in the library is when battery saves and the auto-save are freshly on disk.
        cloudSync.syncIfConfigured(reason: "back in the library")
    }

    func togglePause() {
        if let player = webPlayer {
            player.setPaused(!player.paused)
            paused = player.paused
            status = (paused ? "paused " : "resumed ") + (activeEntry?.name ?? "the game")
            return
        }
        guard running else {
            status = "pause ignored: no game is running"
            return
        }
        if paused {
            // The same clock MetalCanvas hands the engine on didBecomeActive. The pacer takes a
            // timestamp and never reads a clock of its own, so resuming from a different time base
            // would make it think every frame was late.
            engine.resume(nowMillis: CACurrentMediaTime() * 1000.0)
            paused = false
            status = "resumed \(activeEntry?.name ?? "the session")"
        } else {
            engine.pause()
            paused = true
            status = "paused \(activeEntry?.name ?? "the session")"
        }
    }

    func resetGame() {
        if webPlayer != nil {
            status = "restarting \(activeEntry?.name ?? "the game"); its save is kept"
            restartWebPlayer()
            return
        }
        guard running else {
            status = "reset ignored: no game is running"
            return
        }
        do {
            try engine.reset()
            status = "reset \(activeEntry?.name ?? "the session")"
        } catch {
            status = "reset failed on \(activeEntry?.name ?? "the session"): \(error)"
        }
    }

    /// Saves the running game into its next free numbered slot.
    ///
    /// A one-line delegation, and the shape is the point. This used to be the whole save-state
    /// feature: it wrote ONE file per game, `<filename>.state`, into Documents, and nothing in the
    /// app ever read it back. Documents looked like the right home because `UIFileSharingEnabled`
    /// already exposes it, so a state could be copied off the device, but a slot system cannot live
    /// somewhere its files can be renamed or deleted underneath the index that describes them. See
    /// the header of SaveStates.swift for that argument and for the compatibility gate, which is the
    /// part that could not exist at all while a state carried no metadata.
    func saveStateToSlot() {
        if let player = webPlayer {
            status = player.kind.saveStatesUnavailable
            return
        }
        saveStates.saveToNewSlot()
    }

    /// Runs an extra on-screen button's app action. `pressed` is true on the press and false on
    /// the release; only fast forward and rewind act on the release, the rest act once, on press.
    ///
    /// Every branch says what happened on the status line, including the refusals, because a
    /// button that silently does nothing is the failure this app has a rule against.
    func performPadAction(_ action: PadAppAction, pressed: Bool) {
        // Every action but pause is a skin function, and there is ONE dispatcher for those
        // (SkinFunctions.swift), shared with skin buttons.
        guard let function = action.skinFunction else {
            guard pressed else { return }
            guard running || webPlayer != nil else {
                status = "\(action.title): no game is running"
                return
            }
            togglePause()
            return
        }
        performSkinFunction(function, pressed: pressed)
    }

    private var printsLookedAt: CFTimeInterval = 0

    /// The folder cBoy leaves printed pictures in (its save directory), and the name of the one in
    /// Files they are moved to.
    private static let printsFolderName = "Game Boy Printer"

    /// Moves what the Game Boy Printer has printed to Files, Continuum, Game Boy Printer, next to
    /// Screenshots and for the same reason. Looked for once a second while a cBoy game plays, and
    /// once more when it is left.
    func collectPrintsIfDue() {
        guard activeCoreId == CoreCatalog.continuumGb.coreId else { return }
        let now = CACurrentMediaTime()
        guard now - printsLookedAt >= 1 else { return }
        printsLookedAt = now
        collectPrints()
    }

    private func collectPrints() {
        let files = FileManager.default
        guard let made = SaveFolders.saveDirectory()?
                .appendingPathComponent(Self.printsFolderName, isDirectory: true),
              let found = try? files.contentsOfDirectory(at: made, includingPropertiesForKeys: nil),
              let documents = files.urls(for: .documentDirectory, in: .userDomainMask).first else { return }
        let folder = documents.appendingPathComponent(Self.printsFolderName, isDirectory: true)
        for picture in found where picture.pathExtension == "png" {
            do {
                try files.createDirectory(at: folder, withIntermediateDirectories: true)
                var target = folder.appendingPathComponent(picture.lastPathComponent)
                if files.fileExists(atPath: target.path) {
                    let stem = picture.deletingPathExtension().lastPathComponent
                    target = folder.appendingPathComponent("\(stem) \(UUID().uuidString.prefix(4)).png")
                }
                try files.moveItem(at: picture, to: target)
                status = "printed! saved to Files, Continuum/\(Self.printsFolderName)/\(target.lastPathComponent)"
            } catch {
                status = "the printed picture could not be saved: \(error.localizedDescription)"
            }
        }
    }

    /// Saves the picture as a PNG in Documents/Screenshots, where the Files app can reach it
    /// (`UIFileSharingEnabled` is already on). No Photos permission is needed for that, which is
    /// why it goes there rather than to the photo library.
    func captureScreenshot(of entry: LibraryEntry) {
        if let player = webPlayer {
            captureWebPlayerScreenshot(player, of: entry)
            return
        }
        let frame: CapturedFrame
        do {
            frame = try engine.captureFrame(width: 0, height: 0)
        } catch {
            status = "screenshot failed: the frame could not be captured (\(error))"
            return
        }
        let name = entry.name
        Task {
            let (png, failure) = await CapturedCover.pngData(width: frame.width,
                                                             height: frame.height,
                                                             rgba: frame.rgba)
            guard let png else {
                self.status = "screenshot failed: \(failure ?? "the picture could not be encoded")"
                return
            }
            guard let documents = FileManager.default.urls(for: .documentDirectory,
                                                           in: .userDomainMask).first else {
                self.status = "screenshot failed: there is no Documents folder"
                return
            }
            let folder = documents.appendingPathComponent("Screenshots", isDirectory: true)
            let formatter = DateFormatter()
            formatter.dateFormat = "yyyy-MM-dd HH.mm.ss"
            let safe = name.replacingOccurrences(of: "/", with: "-")
            let url = folder.appendingPathComponent("\(safe) \(formatter.string(from: Date())).png")
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                try png.write(to: url, options: .atomic)
                self.status = "screenshot saved to Files, Continuum/Screenshots/\(url.lastPathComponent)"
            } catch {
                self.status = "screenshot failed: \(error.localizedDescription)"
            }
        }
    }

    /// Launches a game and immediately loads one of its states.
    ///
    /// The detail sheet's "play from this state", and the reason `launch` takes `resumingAuto`. A
    /// launch is synchronous all the way to a running session, so by the time it returns there is a
    /// core to load into; if it failed, `running` is false and the store refuses with its own
    /// reason rather than this method inventing one.
    func launchAndLoad(entry: LibraryEntry, record: SaveStateRecord) {
        // jitWaited: the state is loaded the moment launch returns, so it must not wait for JIT.
        launch(entry: entry, resumingAuto: false, jitWaited: true)
        guard running else { return }
        saveStates.load(record)
    }

    /// Takes a line from the control surface.
    ///
    /// Only reachable today when two controls were laid out on top of each other, which is the one
    /// failure the layout arithmetic cannot rule out by itself and exactly the bug
    /// `mobile-player.png` (an old web app screenshot, removed in e3c185b) captured. It lands in its own field so it cannot be overwritten by
    /// the next status line.
    func noteControlLayout(_ line: String) {
        // Hopped to the next run loop turn and skipped when unchanged, for the same reason as
        // `updatePictureArea`: this arrives from inside a UIKit layout pass, and a published write
        // there re-renders the player, which lays the pad out again, which reports again.
        DispatchQueue.main.async { [weak self] in
            guard let self, self.controlNote != line else { return }
            self.controlNote = line
            // Surfaced on the always-visible line too, because a layout fault is not something to
            // find only after opening the diagnostics panel.
            self.status = line
        }
    }

    /// Records the area the picture may use, as reported by the control surface.
    ///
    /// Hopped to the next run loop turn because it arrives from a UIKit layout pass, and writing
    /// published state in the middle of one is how a SwiftUI update loop starts. The control
    /// surface already suppresses unchanged values, so this does not fire every frame.
    func updatePictureArea(_ rect: CGRect) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            // A rect from an overlay that is on its way off the screen is not the truth about the
            // picture, and because this write is deferred by a run loop turn it would land AFTER
            // `PlayerScreen` cleared the area for exactly that reason. The result would be a
            // letterbox held open for controls nobody can see, until the next time something else
            // changed. The unmount path cannot be relied on to stay silent: a view being removed can
            // still be laid out on the way out.
            guard !self.controllers.hidesOnScreenPadNow else { return }
            // The big + small layouts put the small screen beside the big one when there is more
            // width than height. The free area is the honest measure of that.
            self.screenModes.setLandscape(rect.width > rect.height)
            guard self.pictureArea != rect else { return }
            self.pictureArea = rect
        }
    }

    // MARK: The read-outs

    /// The banner line, unchanged in substance from the one the HUD carried.
    /// Counted from the catalogue rather than written out, because this line is the first thing
    /// read in every screenshot and a hardcoded number goes stale the moment a core is added. It
    /// said "five" while six were shipping.
    var buildLine: String {
        "\(Self.versionLabel) - \(CoreCatalog.all.count) libretro cores"
    }

    /// Version and build number of the copy that is actually running, e.g. `0.8.0 (76)`.
    ///
    /// THE POINT OF THIS IS TO TELL A NEW INSTALL FROM A FAILED ONE AT A GLANCE. CFBundleVersion
    /// was a hardcoded "1" for this project's whole life, so every build was 0.8.0 (1) under one
    /// bundle id, and an installer that compares those numbers treats a new .ipa as the copy
    /// already present and skips it. It now carries the CI run number, which means this line
    /// changes when an install genuinely replaced the app and stays put when it did not. An evening
    /// went into a core that was in the bundle the whole time and simply was not installed.
    static var versionLabel: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "?"
        let build = info?["CFBundleVersion"] as? String ?? "?"
        return "Continuum \(short) (\(build))"
    }

    var frameLine: String {
        let fps = String(format: "%.0f", displayFps)
        return "\(frameCount) frames - \(fps) fps - \(dropped) dropped"
    }

    /// Audio, end to end, with nothing assumed.
    ///
    /// This line used to say "no output path yet" and derive its milliseconds from a hard-coded
    /// 48000, because nothing drained the engine's ring and nothing could tell the engine what
    /// rate the device ran at. Both are now false, so every number here is measured:
    ///
    /// - the rate is the one `AVAudioSession` reported after the session was activated, passed
    ///   into the engine so the resampling happens in Rust;
    /// - the latency is BOTH rings added together, because the engine's ring is drained into the
    ///   device's ring every tick and what a player hears is the sum of the two;
    /// - the underruns are counted separately at each end, since an engine underrun means the
    ///   core did not produce in time while a device underrun means the tick did not push in
    ///   time, and those have completely different causes;
    /// - "silent" is reported when the graph is up but the render block has never run, which is
    ///   the one failure that would otherwise look exactly like working audio.
    var audioLine: String {
        guard audioRunning else {
            return "audio: not running - \(audioStatus)"
        }
        let rate = audioDeviceRate > 0 ? audioDeviceRate : Double(engineOutputRate)
        let frames = Int(audioQueued) + audioDeviceBuffered
        let ms = rate > 0 ? Double(frames) / rate * 1000.0 : 0
        let played = audioRenderedFrames > 0
            ? "playing"
            : "SILENT (the render block has not run)"
        var line = "audio: \(played), \(frames) frames buffered ("
            + String(format: "%.0f", ms) + " ms) at \(Int(rate)) Hz, "
            + "\(audioUnderruns) engine + \(audioRenderUnderruns) device underrun(s)"
        // Shown only when it says something. A core at the device's own rate is a passthrough and
        // does not need announcing; a core at 32040 Hz being stretched to 48000 does, because that
        // is the path any pitch or quality complaint would start at.
        if audioSourceRate > 0, audioSourceRate != engineOutputRate {
            line += ", resampling \(audioSourceRate) to \(engineOutputRate) Hz"
        }
        if audioOverruns > 0 {
            line += ", \(audioOverruns) engine overrun(s)"
        }
        // The early warning that precedes an overrun. In steady state the tick empties the engine
        // ring every frame, so a half-full one means the pump is not keeping up and audio is about
        // to start being dropped: worth seeing BEFORE the overrun counter moves.
        if audioCapacityFrames > 0, audioQueued * 2 > audioCapacityFrames {
            line += ", engine ring \(audioQueued)/\(audioCapacityFrames) and filling"
        }
        if audioDroppedFrames > 0 {
            line += ", \(audioDroppedFrames) frame(s) dropped at the device"
        }
        return line + " - \(audioStatus)"
    }

    /// Copies the audio object's state into the read-out properties (plain, not published).
    ///
    /// Called from the telemetry callback, which runs on the main thread inside the display link,
    /// and from the launch and stop paths so the line is right the moment either happens. Reading
    /// the ring's counters is a handful of word loads with no lock and no allocation; the strings
    /// are only reassigned when they differ, so a running game does not rebuild them sixty times
    /// a second.
    func refreshAudioReadout() {
        if audioRunning != audio.isRunning { audioRunning = audio.isRunning }
        if audioStatus != audio.status { audioStatus = audio.status }
        if audioDeviceRate != audio.sampleRate { audioDeviceRate = audio.sampleRate }
        audioDeviceBuffered = audio.ring.bufferedFrames
        audioRenderUnderruns = audio.ring.underruns
        audioRenderedFrames = audio.ring.renderedFrames
        audioDroppedFrames = audio.ring.droppedFrames

        // The engine's half, on a one second timer. See `audioOverruns` for why this is not read
        // every frame. Counted down rather than derived from the frame number, so it keeps working
        // at 120 Hz and across a session that restarted the counter.
        audioStatsCountdown -= 1
        if audioStatsCountdown <= 0 {
            audioStatsCountdown = 60
            let stats = engine.audioStats()
            audioOverruns = stats.overruns
            audioSourceRate = stats.sourceRate
            audioCapacityFrames = stats.capacityFrames
            // Re-read rather than trusted from launch time: a route change reconfigures the sink
            // behind Swift's back, and a stale rate here would silently make the latency figure
            // wrong again.
            engineOutputRate = stats.outputRate
        }
    }

    /// When the per-frame read-outs last told the views they changed. See `publishTelemetryIfDue`.
    private var lastTelemetryPublish: CFTimeInterval = 0

    /// Tells the views watching the host that the per-frame read-outs moved: at most four times a
    /// second, and only while a game is on screen. Called by the display link after each tick.
    ///
    /// The values are plain stored properties (see `frameCount`), so a view reads fresh numbers
    /// whenever it redraws for any reason; this is only the nudge for the player's strip and panel.
    /// With no game running nothing is sent, so the library never redraws for telemetry.
    func publishTelemetryIfDue() {
        guard activeEntry != nil else { return }
        let now = CACurrentMediaTime()
        guard now - lastTelemetryPublish >= 0.25 else { return }
        lastTelemetryPublish = now
        objectWillChange.send()
    }

    /// What is driving input right now: the on-screen pad, and every physical controller.
    ///
    /// The two are reported separately because they are separate ENGINE LAYERS, and telling them
    /// apart is the whole diagnosis when input misbehaves. The overlay writes the `.touch` layer
    /// and controllers write `.gamepad`; the engine merges them when the core reads input. A
    /// controller that shows here and still does nothing in the game is a mapping or a core
    /// problem, while a controller that does not show here never reached the app at all, and
    /// without both halves on one line those two look identical.
    ///
    /// `physicalPads` is deliberately NOT what the controller half is built from. See its own note.
    var inputLine: String {
        var pads = controllers.diagnosticLine
        // Appended only when it says something, the way `audioLine` treats its resampling note. The
        // engine's own pad table cannot be written from Swift today, so a zero here is the expected
        // value and printing it beside a real controller count would read as a contradiction.
        if physicalPads > 0 {
            pads += ", engine pad table \(physicalPads)"
        }
        guard let system = activeSystem else {
            return "input: no pad on screen (no game running), \(pads)"
        }
        guard !controllers.hidesOnScreenPadNow else {
            return "input: on-screen pad hidden by the controller setting, \(pads)"
        }
        return "input: \(system.badge) pad on port 0, \(system.controlCount) button(s) plus the "
            + "D-pad, \(pads)"
    }

    /// True when Reset should stay enabled (custom layouts and/or imported skins).
    var hasCustomControlsOrSkins: Bool {
        let _ = touchLayoutsVersion
        let _ = touchSkinsVersion
        return !touchLayoutsBySystem.isEmpty || touchLayoutFallback != nil || !touchSkinsByID.isEmpty
    }

    /// The on-screen pad's arrangement in one line, for the Settings row that opens the editor.
    ///
    /// Reports how many systems have a custom layout. Details live in the editor per preview
    /// console; a single global dump no longer fits once GBA and PS1 can differ.
    var touchLayoutLine: String {
        let _ = touchLayoutsVersion
        let custom = touchLayoutsBySystem.count
        let hasFallback = touchLayoutFallback != nil
        if custom == 0 && !hasFallback {
            return "default on every system"
        }
        if custom == 0 {
            return "one older global layout (open editor per system to split)"
        }
        let names = touchLayoutsBySystem.keys.sorted().joined(separator: ", ")
        let fallbackBit = hasFallback ? "; older global still fills the rest" : ""
        return "\(custom) system(s) customized (\(names))" + fallbackBit
    }

    /// The thin strip on the player screen.
    ///
    /// The audio figure is the SUM of both rings over the device's real rate, same as
    /// `audioLine`. When the graph is not up it says so in a word rather than printing a
    /// millisecond figure for a buffer nothing is reading, which is what the old strip did.
    var telemetryLine: String {
        let fps = String(format: "%.0f", displayFps)
        let core = activeCoreId.isEmpty ? "no core" : activeCoreId
        let audioPart: String
        if !audioRunning {
            audioPart = "no audio"
        } else if audioRenderedFrames == 0 {
            audioPart = "audio silent"
        } else {
            let rate = audioDeviceRate > 0 ? audioDeviceRate : Double(engineOutputRate)
            let frames = Int(audioQueued) + audioDeviceBuffered
            let ms = rate > 0 ? Double(frames) / rate * 1000.0 : 0
            audioPart = String(format: "%.0f", ms) + " ms audio"
        }
        let hwPart = hardwareFrameLive ? " - HW" : ""
        return "\(fps) fps - \(frameCount) frames - \(dropped) dropped - "
            + "\(audioPart) - \(core)" + hwPart
    }

    /// What the engine says it is resampling to, read once when audio comes up.
    ///
    /// A fallback for the read-outs above, used only before the session has reported a rate.
    /// Read once rather than per frame for the same mutex reason as `activeCoreId`: the strip
    /// re-renders on every tick, and `outputSampleRate()` takes the engine lock. Not @Published:
    /// `refreshAudioReadout` writes it once a second, game or no game; see `frameCount`.
    var engineOutputRate: UInt32 = 0

    /// The core id of the running session, cached at launch.
    ///
    /// Cached rather than read from `engine.currentCoreId()` where it is displayed, and that is not
    /// premature: the telemetry strip re-renders on every tick, so a read there would take the
    /// engine's mutex sixty times a second, on the same thread that holds it for the whole of each
    /// tick. The id cannot change without going through `launch` or `stopSession`, both of which
    /// set this.
    @Published var activeCoreId: String = ""

    /// Which region the running game is in, in plain words, or "" when there is nothing to say.
    ///
    /// The owner read 49.8 frames a second off Apple's overlay on an NES game and could not tell
    /// whether that was a fault; it was a European copy, which runs at 50. The engine works the
    /// answer out from the rate the core itself reports (game_region.rs). Read once at launch, like
    /// `activeCoreId`, because it only changes when the core changes its own refresh rate.
    @Published var regionNote: String = ""

    /// How many pads the ENGINE'S OWN connection table has registered, read once when the surface
    /// attaches.
    ///
    /// Expected to be 0 forever, still, and that is correct rather than broken. `connect_pad` is
    /// not exported through UniFFI, so nothing in Swift can register a pad in that table, and
    /// `apply_gamepad_from` writes an input layer without consulting it. Real controllers are
    /// therefore tracked on this side, in `PhysicalControllers`, and `inputLine` reports that
    /// instead. This figure is kept because the day `connect_pad` is exported, a non-zero value
    /// here is how you will know it worked. Read once rather than per frame for the same mutex
    /// reason as `activeCoreId`.
    @Published var physicalPads: UInt32 = 0

    // MARK: Presenting the picker

    /// Presents the import picker directly from the live UIKit hierarchy.
    ///
    /// This replaces SwiftUI's `.fileImporter`, which was proven on device not to call its
    /// completion closure at all: the sheet dismissed and the HUD, whose very first statement
    /// in that closure was an unconditional breadcrumb, did not change. SwiftUI's presentation
    /// machinery is therefore the thing that failed, so the picker is presented straight from
    /// the window's topmost view controller instead of being routed back through a SwiftUI
    /// sheet.
    func presentImportPicker() {
        // Breadcrumb written BEFORE anything else, so the button press itself is observable
        // even if resolving a presenter fails. If the HUD never reaches this line, the button
        // action is not running at all.
        status = "presenting import picker..."
        FeedbackCenter.step("import: + tapped, presenting the Files picker")
        // One picker at a time: a second tap while one is up or on its way out used to build
        // and present a second picker over the first.
        if let open = activePicker, open.presentingViewController != nil || open.isBeingPresented {
            FeedbackCenter.step("import: + tapped while a picker is still up; ignored")
            return
        }

        guard let presenter = Self.topmostViewController() else {
            status = "cannot present picker: no root view controller"
            return
        }

        // asCopy: true is the architecture. iOS hands back app-owned copies in a temporary
        // directory, which is precisely what an import flow wants, and it removes the
        // security-scope dependency that kept failing when the app tried to read the user's
        // original files in place. `importFiles` then moves those copies to their permanent
        // home in Documents.
        let picker = UIDocumentPickerViewController(
            forOpeningContentTypes: Self.pickerContentTypes,
            asCopy: true
        )
        // The weak delegate is pointed at the property that owns it, never at a local. See
        // `importPickerDelegate` for why that distinction is a bug rather than a detail.
        picker.delegate = importPickerDelegate
        // Multi-select is the point: a CD game is a .cue plus its .bin tracks, and they have
        // to arrive together or the cue's references dangle.
        picker.allowsMultipleSelection = true
        // Show extensions so the user can confirm by eye that they have the .cue AND the .bin.
        picker.shouldShowFileExtensions = true

        // Watches for a dismissal that yields no pick at all: a swipe-away, or something else
        // tearing the sheet down. Without this, "the user or the system closed the sheet" and
        // "the pick callback never fired" are the same blank HUD, which is the one ambiguity
        // still open. `presentationController` is created on demand from
        // `modalPresentationStyle` for a controller that has not been presented yet, so it is
        // expected to be non-nil; the pre-present line below reports whether the watch was
        // actually wired rather than leaving a silently unhooked callback.
        picker.presentationController?.delegate = importPickerDelegate
        let dismissalWatch = picker.presentationController == nil
            ? "no dismissal watch"
            : "dismissal watch on"

        // Arm the delegate for this picker: clears the flag that suppresses the dismissal
        // notice, so a second pick attempt is tracked as carefully as the first.
        importPickerDelegate.prepareForNewPicker()

        // Hold the picker so an early release cannot be the invisible cause of a silent HUD.
        activePicker = picker

        // Naming the presenter is the point of this line. If the picker is being presented
        // from something unexpected or already detached from the window, this is the smoking
        // gun, and it is only readable BEFORE the call in case the call itself never returns.
        let presenterName = String(describing: type(of: presenter))
        status = "presenting import picker from \(presenterName) (\(dismissalWatch))..."

        // The completion handler is the fix to a LYING diagnostic. `present` is asynchronous,
        // so an next-line "picker presented" claim is written whether or not the presentation
        // ever finished, which made "stuck waiting for the delegate" mean two different things:
        // a silent delegate, or a picker that never truly came up. Only the completion handler
        // runs once UIKit has actually finished presenting, so only a HUD line written in here
        // can honestly claim the sheet is up.
        // Never presented while another controller is still animating in or out.
        Self.whenPresentationSettled("import picker") { top in
        top.present(picker, animated: true) { [weak self] in
            FeedbackCenter.step("import: Files picker on screen")
            // UIKit runs this on the main thread, but the closure carries no isolation the
            // compiler can see under SWIFT_VERSION 5.0, so the hop is explicit. `EngineHost`
            // is global-actor isolated and therefore Sendable, so a weak capture of it is
            // safe to carry across.
            Task { @MainActor in
                self?.status = "picker is up; select the .cue and every .bin track"
            }
        }
        }
    }

    /// Drops the strong reference to the presented picker once it has reported back.
    ///
    /// Called from every delegate callback. Not private: `ImportPickerDelegate` is a separate
    /// type by necessity (a UIKit delegate must be an `NSObject`) and is the only caller.
    func releaseActivePicker() {
        activePicker = nil
    }

    /// Resolves the view controller to present from: the topmost one in the active window.
    ///
    /// Walks `connectedScenes` for the foreground window scene, takes its key window, then
    /// follows `presentedViewController` to the top so the picker is presented from whatever
    /// is actually on screen rather than from a controller that is already covered, which
    /// UIKit would refuse. Returns nil only when there is genuinely no window to present
    /// from; the caller turns that into its own HUD line rather than failing silently.
    ///
    /// Internal rather than private only so the artwork picker can reuse it. Writing a second
    /// presenter resolver would be two copies of the one piece of UIKit plumbing in this app that
    /// cannot be tested anywhere but a device, and the second copy is always the one that is wrong.
    static func topmostViewController() -> UIViewController? {
        let windowScenes = UIApplication.shared.connectedScenes.compactMap {
            $0 as? UIWindowScene
        }
        let scene = windowScenes.first { $0.activationState == .foregroundActive }
            ?? windowScenes.first
        guard let scene else { return nil }

        let window = scene.keyWindow
            ?? scene.windows.first { $0.isKeyWindow }
            ?? scene.windows.first
        guard var top = window?.rootViewController else { return nil }

        // A controller on its way out (a picker that was just cancelled) is not presented from:
        // presenting on top of a dismissing controller is a classic UIKit crash.
        while let presented = top.presentedViewController, !presented.isBeingDismissed {
            top = presented
        }
        return top
    }

    /// Runs `body` with the topmost controller once no presentation or dismissal is in flight,
    /// checking every 0.25 s for up to 3 s, so a picker is never put up while another sheet is
    /// still animating in or out.
    static func whenPresentationSettled(_ what: String, attempt: Int = 0,
                                        _ body: @escaping @MainActor (UIViewController) -> Void) {
        guard let top = topmostViewController() else {
            FeedbackCenter.step("present \(what): no window to present from")
            return
        }
        let busy = top.isBeingPresented || top.isBeingDismissed
            || top.transitionCoordinator != nil
            || top.presentedViewController?.isBeingDismissed == true
        if busy && attempt < 12 {
            if attempt == 0 { FeedbackCenter.step("present \(what): waiting for a transition to end") }
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: 250_000_000)
                EngineHost.whenPresentationSettled(what, attempt: attempt + 1, body)
            }
            return
        }
        body(top)
    }

    /// Handles what the import picker handed back, on the main actor.
    ///
    /// Split out of the delegate callback on purpose. `UIDocumentPickerDelegate`'s methods
    /// carry no actor isolation the compiler can see, so anything they do to this `@MainActor`
    /// object has to cross an actor hop first; mutating a `@Published` property from off the
    /// main actor may never reach the UI, which is one way a pick can dismiss the sheet and
    /// change nothing on screen. The delegate only flattens what it received and hops here.
    func handlePicked(_ outcome: PickerOutcome) {
        // Unconditional breadcrumb: the first statement of the first main-actor code that runs
        // after a pick, ahead of every guard and early return. It proves the handler fired and
        // shows the raw shape of what came back. A failure line below replaces it immediately;
        // that is intended, because a specific error beats a breadcrumb.
        status = "picked \(outcome.urls.count) file(s): "
            + "\(outcome.urls.first?.lastPathComponent ?? "none")"

        if let failure = outcome.failureText {
            status = failure
            return
        }
        guard !outcome.urls.isEmpty else {
            status = "picker returned no files"
            return
        }
        importFiles(outcome.urls)
    }

    func surfaceAttached(_ result: Result<String, Error>) {
        switch result {
        case .success(let summary):
            gpu = summary
            // The engine has a renderer now, so a TV that is (or becomes) connected can take the
            // picture. Every line it writes is a HUD line.
            screenModes.onLayoutChanged = { [weak self] in
                self?.screenLayoutVersion &+= 1
            }
            ExternalDisplayHub.shared.bind(
                engine: engine,
                wanted: { [weak self] in self?.screenModes.useTV ?? false },
                report: { [weak self] line in
                    self?.status = line
                    self?.displayLine = line
                },
                onRetarget: { [weak self] in
                    guard let self else { return }
                    self.externalDisplayActive = self.engine.externalDisplayActive()
                    self.screenLayoutVersion &+= 1
                }
            )
            // Step 3 of the graphics road, the half that needs the MTLDevice. The startup line
            // only asked whether MoltenVK loads; this draws a triangle into an MTLTexture and
            // hands it to the compositor. Safe: every failure is a string. Replaces the startup
            // Vulkan line so the panel shows the stronger result once Metal is up.
            let frameworks = Bundle.main.privateFrameworksPath ?? ""
            let triangle = engine.vulkanTriangleProbe(frameworksDir: frameworks)
            // Step 4: long-lived MoltenVK VkDevice for SET_HW_RENDER / Beetle PSX HW.
            // Must run after attachMetal so wgpu's MTLDevice is the one MoltenVK shares.
            // Install into vulkan_hw happens here if a core already accepted SET_HW_RENDER,
            // otherwise on the next SET_HW_RENDER accept.
            let prepare = engine.prepareVulkanHw(frameworksDir: frameworks)
            vulkanLine = "\(triangle) | \(prepare)"
            // Read once, here, so the diagnostics panel can show it without the telemetry strip
            // taking the engine's mutex on every frame. Expected to be 0; see `physicalPads`.
            physicalPads = engine.connectedPads()
            // The engine's default output rate, before any session has said otherwise. Shown so
            // the audio line has a rate to print while the Library is up, and so a device whose
            // session later reports something else makes the change visible rather than silent.
            engineOutputRate = engine.outputSampleRate()
            // Declare every core and LOAD NONE OF THEM. Which core is needed is not known
            // until a game is tapped, and nothing here can be auto-booted anyway: these cores
            // need real content and hard-reject empty content. Declaring costs no dlopen, so
            // the Library tap goes straight to loading exactly one core. False only when a
            // REQUIRED core is missing or would not declare; an optional one that did not arrive
            // is named on the cores line and is not a broken build.
            let allCoresPresent = declareAllCores()
            refreshLibrary()
            if !lastN64Crumb.isEmpty {
                // Prefer the stuck crumb over the cheerful ready line: Brett force-quit after an
                // N64 freeze and reopened specifically to read this. Visible in the Library's
                // diagnostic block (and its pop-up line, if it reads as a problem) without
                // starting a game.
                status = "Last N64: \(lastN64Crumb)"
            } else if !allCoresPresent {
                // The `cores` line already names what is wrong. Say out loud that it is worth
                // reading rather than leaving a cheerful ready line above a broken bundle.
                status = "surface ready, but a core this build must carry is missing - read the "
                    + "cores line"
            } else {
                status = library.isEmpty
                    ? "surface ready - tap + to add a game"
                    : "surface ready - tap a game in the Library"
            }
        case .failure(let error):
            status = "attach failed: \(error)"
        }
    }
}

// MARK: - The picker's delegate

/// The `UIDocumentPickerViewController` delegate.
///
/// A separate `NSObject` subclass rather than a conformance on `EngineHost`, because a UIKit
/// delegate must be an `NSObject` while `EngineHost` is a plain `@MainActor` `ObservableObject`.
///
/// LIFETIME, which is the whole point of this type: the picker holds its `delegate` WEAKLY, so
/// this object only survives long enough to be called back because `EngineHost` owns it through
/// its `importPickerDelegate` property, and `EngineHost` is itself owned by a `@StateObject` for
/// the app's lifetime. The reference back to the host is `unowned` so the two do not form a
/// retain cycle; it is safe because this object cannot outlive the host that owns it.
/// Both pick callbacks are implemented, and both name themselves on the HUD. The modern iOS 14+
/// array form is the one that should fire, and it is also the one that carries a multi-file
/// selection; the deprecated single-URL form is kept alongside it, never instead of it, purely
/// as a diagnostic. If the array selector genuinely is not being delivered on this OS build,
/// the single-URL one will fire and the HUD will say which, so the question "is the selector
/// wrong, or is the callback never sent at all" is answered by reading the screen rather than
/// by another round of guessing. Every callback is `@objc` explicitly: these are optional
/// protocol requirements, dispatched by selector from Objective-C, and none of them should
/// depend on the compiler inferring an `@objc` entry point.
///
/// `UIAdaptivePresentationControllerDelegate` is here for the same reason: it separates "the
/// sheet was closed without a pick" from "the pick callback stayed silent".
final class ImportPickerDelegate: NSObject, UIDocumentPickerDelegate,
                                  UIAdaptivePresentationControllerDelegate {
    private unowned let host: EngineHost

    /// Set as soon as any pick or cancel callback fires, and read only by the dismissal notice.
    ///
    /// The picker dismisses itself after a pick and after a cancel, so the dismissal callback can
    /// arrive on a perfectly successful run. Without this flag it would overwrite the import
    /// summary with "dismissed without a pick" and manufacture exactly the sort of false report
    /// this file exists to eliminate. Written synchronously on the thread UIKit calls back on,
    /// never inside the actor hop, so it is always set before any later callback can read it.
    private var outcomeDelivered = false

    init(host: EngineHost) {
        self.host = host
        super.init()
    }

    /// Re-arms dismissal tracking for a freshly built picker. Called by `presentImportPicker`.
    func prepareForNewPicker() {
        outcomeDelivered = false
    }

    /// The modern iOS 14+ callback, and the one that is expected to fire. Its first act is a
    /// HUD write, before any processing. This is the callback that carries a multi-file
    /// selection, which is the whole reason `allowsMultipleSelection` is on.
    @objc func documentPicker(_ controller: UIDocumentPickerViewController,
                              didPickDocumentsAt urls: [URL]) {
        // Unconditional breadcrumb, built from nothing but what was handed in, ahead of every
        // branch below. It proves the delegate fired and shows the shape of what came back, so
        // "the callback never ran" and "the callback ran and then something failed" can never
        // again be confused for each other. It names itself multi-url so it is distinguishable
        // at a glance from the single-url fallback.
        let fired = "delegate fired (multi-url): \(urls.count) url(s): "
            + "\(urls.first?.lastPathComponent ?? "none")"
        // An empty pick is its own reported condition, not a silent no-op.
        let outcome = PickerOutcome(
            urls: urls,
            failureText: urls.isEmpty ? "delegate fired with 0 urls: nothing to import" : nil
        )
        deliver(fired, outcome)
    }

    /// The deprecated iOS 8 single-URL callback, kept ALONGSIDE the array form above.
    ///
    /// This is not the primary path and is not expected to fire. It exists so that the failure
    /// mode "the array selector is not being delivered" cannot hide: if this one runs, the HUD
    /// says so by name, and if neither runs then no pick callback is being sent at all and the
    /// signature was never the problem. It forwards into the SAME outcome and import path with
    /// the single URL wrapped in an array, so there is exactly one downstream behaviour.
    @objc func documentPicker(_ controller: UIDocumentPickerViewController,
                              didPickDocumentAt url: URL) {
        let fired = "delegate fired (single-url): \(url.lastPathComponent)"
        deliver(fired, PickerOutcome(urls: [url], failureText: nil))
    }

    /// Distinguishes "the user backed out" from "the callback never fired".
    ///
    /// Without this line those two look identical on the HUD, which is exactly the ambiguity
    /// that made earlier iterations impossible to diagnose.
    @objc func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        FeedbackCenter.step("import: picker Cancel tapped")
        outcomeDelivered = true
        let host = self.host
        Task { @MainActor in
            host.status = "picker cancelled: no files chosen"
            // Let go only after the picker has finished animating away; UIKit is still using it.
            try? await Task.sleep(nanoseconds: 800_000_000)
            host.releaseActivePicker()
            FeedbackCenter.step("import: picker released after cancel")
        }
    }

    /// Reports a sheet that went away without producing a pick.
    ///
    /// This is the other half of the "stuck waiting for the delegate" ambiguity: a picker that
    /// was swiped away, or torn down by something else, versus a picker that is still up with a
    /// silent delegate. Those now read differently on the HUD.
    @objc func presentationControllerDidDismiss(
        _ presentationController: UIPresentationController
    ) {
        // A pick or a cancel has already spoken for this picker and the picker dismisses itself
        // afterwards, so staying quiet here is deliberate: the real result must not be replaced
        // by a "no pick" line. Every other branch of this type writes to the HUD.
        if outcomeDelivered {
            FeedbackCenter.step("import: picker dismissed after its result")
            return
        }
        FeedbackCenter.step("import: picker dismissed with no pick")
        let host = self.host
        Task { @MainActor in
            host.status = "picker dismissed without a pick (swipe or programmatic)"
            host.releaseActivePicker()
        }
    }

    /// The one path from a pick to the main actor, shared by both pick callbacks.
    ///
    /// UIKit calls the callbacks on the main thread, but the compiler cannot know that under
    /// SWIFT_VERSION 5.0, so the hop to the `@MainActor` host is explicit. `EngineHost` is
    /// global-actor isolated and therefore Sendable, so it is bound to a local first and the
    /// non-Sendable delegate itself is never captured by the task.
    private func deliver(_ fired: String, _ outcome: PickerOutcome) {
        FeedbackCenter.step("import: picker returned \(outcome.urls.count) file(s): "
            + outcome.urls.map { $0.lastPathComponent }.joined(separator: ", "))
        outcomeDelivered = true
        let host = self.host
        Task { @MainActor in
            host.status = fired
            host.releaseActivePicker()
            host.handlePicked(outcome)
        }
    }
}

// MARK: - The view

/// The app's one root: the drawing surface, plus whichever screen is in front of it.
///
/// THE METAL CANVAS IS MOUNTED ONCE AND NEVER UNMOUNTED, AND THAT IS THE REASON THIS VIEW IS
/// SHAPED LIKE THIS RATHER THAN AS A NavigationStack. `attachMetal` hands the engine this view's
/// `CAMetalLayer` and the engine then owns the surface, its device, its queue and its swapchain
/// configuration. Pushing a player screen that replaced the canvas would tear that layer down and
/// force a second attach against a new one, on the one path in this app that cannot be tested
/// anywhere but a device. So the canvas stays at the bottom of this stack for the app's lifetime
/// and the screens cover it: the Library opaquely, the player around the picture.
struct RootView: View {
    /// Owns the engine host for the app's lifetime, which is also what keeps the picker's
    /// delegate alive long enough to be called back. See `EngineHost.importPickerDelegate`.
    @StateObject private var host = EngineHost()
    /// Settings, LOOK: Current or New (LookTheme.swift). Observed here so a change redraws the
    /// whole app at once. The New look is always dark, so it overrides APPEARANCE while it is on.
    @ObservedObject private var looks = LookStore.shared
    /// The New look's colours: its accent is the tint of every system control (Done buttons,
    /// menus, alerts, list buttons) while New is on, instead of iOS blue.
    @ObservedObject private var newLookColors = NewLookColors.shared

    /// The colour scheme the app is drawn in: the New look's dark, or the Appearance setting.
    private var effectiveAppearance: AppAppearance {
        looks.look == .newLook ? .dark : host.appearance
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            // Black under everything, so the letterbox the renderer leaves around a 4:3 picture is
            // black rather than whatever the compositor had there.
            Color.black.ignoresSafeArea()

            canvas

            if host.activeEntry == nil {
                // The library shell, opaque over the canvas. See LibraryShell.swift for why it
                // covers the canvas rather than replacing it.
                LibraryShell(host: host, artwork: host.artwork,
                             artworkGeneration: host.artwork.generationOnly)
                    // A new identity when the look changes, so every card, row and Settings
                    // section is drawn again with the other look's colours at once. The shell's
                    // state that matters (tab, search, layout) lives on the host and survives.
                    // Colour picks do NOT change it: the library redraws its tabs itself (see
                    // `LibraryShell`), so Settings keeps its place while a colour is being picked.
                    .id(looks.look.rawValue)
            } else {
                PlayerScreen(host: host,
                             emulation: host.emulation,
                             // Observed by the player screen rather than read through the host,
                             // because a pad connecting has to redraw it: it decides whether the
                             // on-screen controls are mounted at all.
                             controllers: host.controllers,
                             // Observed for the same kind of reason: the save button's menu lists
                             // this game's states, so writing one has to change the menu without
                             // anything else on the player redrawing.
                             saveStates: host.saveStates,
                             system: host.activeSystem)
            }
        }
        .background(.black)
        // Settings, APPEARANCE, applied ONCE, here, so every screen, sheet and menu follows at
        // once with no restart: SwiftUI's own preference (nil is System, the iPhone's own setting),
        // and the same choice on the app's windows for everything UIKit presents by itself. See
        // `AppAppearance.applyToWindows`. The black above stays black in both: it is the
        // letterbox around a game.
        .preferredColorScheme(effectiveAppearance.colorScheme)
        // The New look's accent on every system control, in every sheet (they inherit it), and on
        // the windows for what UIKit presents (alerts, menus, pickers). Nil in the Current look:
        // it keeps the system's own colours, exactly as before.
        .tint(looks.look == .newLook ? newLookColors.accent : nil)
        .onAppear { applyWindowLook() }
        .onChange(of: host.appearance) { _ in applyWindowLook() }
        .onChange(of: looks.look) { _ in applyWindowLook() }
        .onChange(of: newLookColors.version) { _ in applyWindowLook() }
        // The "which system is this?" picker, over the library or the player.
        .background(ImportCenterPresenter(center: host.importCenter))
        // Open in / Share to Continuum, from Files, Mail, Safari and AirDrop.
        .onOpenURL { url in host.importCenter.open(url: url) }
        // The app closed unexpectedly last time: offer a crash report. See Feedback.swift.
        .modifier(CrashReportPrompt(host: host))
        // Offers a backup folder, ONCE, the first time there are games to lose. See CloudSync.swift.
        .modifier(BackupFolderPrompt(host: host, sync: host.cloudSync))
    }

    /// The appearance on the app's windows, and in the New look its accent as their tint.
    private func applyWindowLook() {
        effectiveAppearance.applyToWindows()
        AppAppearance.applyTint(looks.look == .newLook ? UIColor(newLookColors.accent) : nil)
    }

    /// The one canvas, sized to the area the controls left free.
    ///
    /// `pictureArea` is nil until a player screen has laid its controls out, and while the Library
    /// is up, in which case the canvas takes the whole window exactly as it always did. When it is
    /// set, the canvas is positioned into that rect and `MetalCanvas.layoutSubviews` forwards the
    /// new extent through the `resizeSurface` path it already used for rotation. Nothing about the
    /// attach changes; only the size does.
    private var canvas: some View {
        let padInput = host.padInput
        let controllers = host.controllers
        return GeometryReader { proxy in
            let region = host.pictureArea ?? CGRect(origin: .zero, size: proxy.size)
            // A skin hole already says which part of this view is the picture, and the
            // renderer crops each framebuffer into those holes. Letterboxing the whole
            // stacked frame inside the canvas would put both screens in the top hole.
            let area = host.skinHolesActive
                ? region
                : (host.activePictureAspect
                    .map { PictureFit.rect(aspect: $0, in: region) } ?? region)
            MetalCanvasView(
                engine: host.engine,
                // Captured as a local reference so this closure touches the box and nothing else,
                // which keeps the display link's read away from the main-actor host entirely.
                gamepadSource: { padInput.currentFrame() },
                // The other input source, on the engine's other layer. Captured as a local for half
                // the reason the line above is: so the closure does not reach through `host` and
                // republish the library shell from inside the render loop. The isolation half does
                // not apply, because unlike the pad box this object IS main-actor isolated, and the
                // display link is the main thread. Empty while nothing is attached, which is what
                // keeps the gamepad layer untouched rather than being told "nothing held" sixty
                // times a second.
                controllerSource: { controllers.poll() },
                mouseSource: { padInput.takeMouse() },
                // Handed over so the display link can pump it immediately after each step. The
                // object is owned by the host, so a SwiftUI rebuild of this view cannot take the
                // audio graph down with it.
                audio: host.audio,
                onAttach: { host.surfaceAttached($0) },
                onBeforeTick: { host.prepareN64FirstTickProbe() },
                onAfterTick: { host.finishN64FirstTickProbeIfNeeded() },
                onTelemetry: { telemetry in
                    host.frameCount = telemetry.frameCount
                    host.displayFps = telemetry.displayFps
                    host.dropped = telemetry.dropped
                    host.audioQueued = telemetry.audioQueuedFrames
                    host.audioUnderruns = telemetry.audioUnderruns
                    host.hardwareFrameLive = telemetry.hardwareFrame
                    if telemetry.hardwareFrame, !host.sawHardwareFrame {
                        host.sawHardwareFrame = true
                        if host.activeCoreId == CoreCatalog.mednafenPsxHw.coreId {
                            host.status = "Beetle HW: first Vulkan frame via SET_HW_RENDER"
                        }
                    }
                    // Reads a handful of words out of the lock-free ring. This is where "the
                    // graph is up but nothing is playing" becomes visible, which on a sideloaded
                    // build is the difference between a diagnosis and a guess.
                    host.refreshAudioReadout()
                    // The one notification for everything above, throttled. See
                    // `publishTelemetryIfDue` for why the values themselves no longer publish.
                    host.publishTelemetryIfDue()
                    // A game's rumble, played on the phone and on any controller with motors.
                    // After the tick, so this frame's requests are the ones read. Takes no engine
                    // lock; see `ContinuumEngine.rumbleState`.
                    RumblePlayer.shared.poll(engine: host.engine,
                                             active: host.running && !host.paused)
                    // Starts or stops the microphone and camera when the core's wish changes.
                    // Atomic reads in Rust, no engine lock, so it is cheap enough for every frame.
                    host.peripherals.poll()
                    // Pictures from the Game Boy Printer, once a second.
                    host.collectPrintsIfDue()
                    // CoreMotion on and off as the core asks, and host actions from remapped
                    // buttons (show keyboard). See InputExtras.swift.
                    host.inputFramePoll()
                    // Sends what this tick's lockstep step produced. Cheap and early-out when
                    // online play is off.
                    host.netplay.afterTick()
                },
                // A game the player paused stays paused when they come back to the app.
                stayPaused: { host.paused },
                drivesFrames: host.activeEntry != nil
            )
            .frame(width: max(1, area.width), height: max(1, area.height))
            .position(x: area.midX, y: area.midY)
            // A bundled player (Flash, J2ME) draws its picture in its own web view, in the same
            // rect the canvas would use.
            if let player = host.webPlayer {
                WebPlayerSurface(session: player)
                    .frame(width: max(1, area.width), height: max(1, area.height))
                    .position(x: area.midX, y: area.midY)
            }
        }
        .ignoresSafeArea()
    }
}

/// Bridges `MetalCanvas` into SwiftUI, and wires the app lifecycle to it.
struct MetalCanvasView: UIViewRepresentable {
    let engine: ContinuumEngine
    /// Read once per frame inside the display link, immediately before the engine step. See
    /// `MetalCanvas.gamepadSource` for why it has to be pulled per frame rather than pushed on a
    /// touch.
    let gamepadSource: () -> PadFrame
    /// Every attached physical controller, read in the same tick and pushed to the engine's OTHER
    /// input layer. See `MetalCanvas.controllerSource` for why the two must not share one.
    let controllerSource: () -> [ControllerFrame]
    /// The trackpad mouse, consumed once per tick. See `MetalCanvas.mouseSource`.
    let mouseSource: () -> MouseFrame?
    /// The device audio path, pumped from the display link. Owned by the host; see
    /// `MetalCanvas.audio` for why the push has to happen there and not on the audio thread.
    let audio: AudioOutput
    let onAttach: (Result<String, Error>) -> Void
    /// Returns true to skip this `engine.tick` so an N64 first-tick status crumb can paint.
    let onBeforeTick: () -> Bool
    let onAfterTick: () -> Void
    let onTelemetry: (TickTelemetry) -> Void
    /// True while the player has paused the game. See `MetalCanvas.stayPaused`.
    let stayPaused: () -> Bool
    /// False on the library. The frame loop is not run when nobody is looking at a game.
    let drivesFrames: Bool

    func makeUIView(context: Context) -> MetalCanvas {
        let canvas = MetalCanvas(engine: engine)
        canvas.onAttach = onAttach
        canvas.onBeforeTick = onBeforeTick
        canvas.onAfterTick = onAfterTick
        canvas.onTelemetry = onTelemetry
        canvas.stayPaused = stayPaused
        canvas.gamepadSource = gamepadSource
        canvas.controllerSource = controllerSource
        canvas.mouseSource = mouseSource
        canvas.audio = audio
        canvas.setDrivesFrames(drivesFrames)
        context.coordinator.observe(canvas)
        return canvas
    }

    func updateUIView(_ canvas: MetalCanvas, context: Context) {
        canvas.onTelemetry = onTelemetry
        canvas.stayPaused = stayPaused
        canvas.onBeforeTick = onBeforeTick
        canvas.onAfterTick = onAfterTick
        canvas.gamepadSource = gamepadSource
        canvas.controllerSource = controllerSource
        canvas.mouseSource = mouseSource
        canvas.audio = audio
        canvas.setDrivesFrames(drivesFrames)
    }

    static func dismantleUIView(_ canvas: MetalCanvas, coordinator: Coordinator) {
        canvas.stop()
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    /// Lifecycle notifications, forwarded in the order section 10 of the design document
    /// requires: checkpoint, then release graphics, never the other way round.
    final class Coordinator {
        private var canvas: MetalCanvas?
        private var observers: [NSObjectProtocol] = []

        func observe(_ canvas: MetalCanvas) {
            self.canvas = canvas
            let centre = NotificationCenter.default
            observers = [
                centre.addObserver(forName: UIApplication.willResignActiveNotification,
                                   object: nil, queue: .main) { [weak canvas] _ in
                    canvas?.willResignActive()
                },
                centre.addObserver(forName: UIApplication.didEnterBackgroundNotification,
                                   object: nil, queue: .main) { [weak canvas] _ in
                    canvas?.didEnterBackground()
                },
                centre.addObserver(forName: UIApplication.willEnterForegroundNotification,
                                   object: nil, queue: .main) { [weak canvas] _ in
                    canvas?.willEnterForeground()
                },
                centre.addObserver(forName: UIApplication.didBecomeActiveNotification,
                                   object: nil, queue: .main) { [weak canvas] _ in
                    canvas?.didBecomeActive()
                },
            ]
        }

        deinit {
            for observer in observers { NotificationCenter.default.removeObserver(observer) }
        }
    }
}
