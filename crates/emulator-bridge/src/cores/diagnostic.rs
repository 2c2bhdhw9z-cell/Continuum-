//! Built-in stand-in core. **Contains no emulation.**
//!
//! It produces a synthetic video pattern, optional test audio, reacts to input, and
//! implements save-state, so the engine's session, input, memory and save-state paths
//! can be exercised with no real core. The tests attach it through
//! [`crate::bridge::EmulatorBridge::attach_core_module`]; the app never loads it.
//!
//! It was written, before any real core existed, to prove on real hardware that:
//!
//! - the GPU upload/draw path presents a correctly oriented, correctly scaled
//!   frame (the pattern is asymmetric on purpose — a flipped blit is obvious);
//! - input reaches the core within the same tick that produced the frame (the
//!   D-pad moves the reticle);
//! - the audio ring drains to the device without clicks or drift.
//!
//! Real libretro cores (`native_core`) took its place in the app without anything else
//! in the engine changing, because both are just `EmulatorCore` implementations.

use super::{ContentHint, CoreDescriptor, EmulatorCore};
use crate::audio::{AudioSink, CHANNELS};
use crate::error::BridgeError;
use crate::frame::{FrameView, PixelFormat};
use crate::input::{Button, InputSnapshot};

const BYTES_PER_PIXEL: usize = 4;
const TONE_HZ: f64 = 440.0;
const TONE_AMPLITUDE: f32 = 0.06;

pub struct DiagnosticCore {
    descriptor: CoreDescriptor,
    framebuffer: Vec<u8>,
    width: u32,
    height: u32,
    frame_count: u64,
    /// Reticle position, moved by the D-pad to prove input latency is one frame.
    reticle: (f32, f32),
    content_label: Option<String>,
    // --- audio ---
    tone_enabled: bool,
    tone_phase: f64,
    /// Fractional carry so `samples_per_frame` averages out to the exact rate
    /// instead of drifting by a few samples a second.
    sample_debt: f64,
    audio_scratch: Vec<f32>,
    // --- memory, so RAM search, pokes, battery saves and achievements are testable ---
    /// A pretend work RAM with a fixed, documented layout. See [`DiagnosticCore::SYSTEM_RAM_LAYOUT`].
    system_ram: Vec<u8>,
    /// A pretend battery save. Byte 0 counts presses of A, so a test can tell a restored save
    /// from a fresh one.
    save_ram: Vec<u8>,
    /// Whether A was held last frame, so the save RAM counter moves on a press and not per frame.
    a_was_held: bool,
    /// A pretend cartridge clock (`RETRO_MEMORY_RTC`, 24 bytes like cBoy's), only when the loaded
    /// content starts with `rtc`, so the clock file next to a battery save is testable while
    /// every other test still sees a core with no clock.
    rtc: Vec<u8>,
    /// A pretend Sega CD save cartridge (`MEMORY_SEGACD_RAM_CART`, 8 KB), only when the loaded
    /// content starts with `cart`, the same way.
    ram_cart: Vec<u8>,
    /// A pretend GameCube slot-B card (`MEMORY_GAMECUBE_CARD_B`, 512 KB), only when the loaded
    /// content starts with `gc-card-b`, for the engine's second-card sidecar tests.
    gamecube_card_b: Vec<u8>,
    /// A pretend save as it would be after switching off (`MEMORY_MINI_POWER_OFF_SAVE`), only when
    /// the loaded content starts with `power-off`.
    power_off_save: Vec<u8>,
}

impl DiagnosticCore {
    /// Bytes of pretend system RAM.
    pub const SYSTEM_RAM_BYTES: usize = 2048;
    /// Bytes of pretend battery save.
    pub const SAVE_RAM_BYTES: usize = 8192;
    /// What lives where in the pretend system RAM. Written every `run_frame`:
    ///
    /// - `0x00..0x08`: the frame counter, u64 little endian
    /// - `0x10`: "health", starts at 100 and drops by one every frame, saturating at 0. The thing a
    ///   RAM search finds by "decreased" and a poke pins.
    /// - `0x20..0x22`: the reticle's x position in thousandths, u16 little endian
    /// - everything else: zero, and never touched, which is what "unchanged" filters keep
    pub const SYSTEM_RAM_LAYOUT: &'static str = "frame u64 @0x00, health u8 @0x10, x u16 @0x20";
    pub const HEALTH_OFFSET: usize = 0x10;
    pub const RETICLE_X_OFFSET: usize = 0x20;

    pub fn new(descriptor: CoreDescriptor) -> Self {
        let width = descriptor.geometry.base_width.max(1);
        let height = descriptor.geometry.base_height.max(1);
        let sample_rate = descriptor.audio_sample_rate.max(8_000) as f64;
        let fps = if descriptor.target_fps > 1.0 {
            descriptor.target_fps
        } else {
            60.0
        };
        // One frame of audio plus slack, allocated once.
        let audio_capacity = ((sample_rate / fps).ceil() as usize + 8) * CHANNELS;

        Self {
            descriptor,
            framebuffer: vec![0; width as usize * height as usize * BYTES_PER_PIXEL],
            width,
            height,
            frame_count: 0,
            reticle: (0.5, 0.5),
            content_label: None,
            tone_enabled: false,
            tone_phase: 0.0,
            sample_debt: 0.0,
            audio_scratch: Vec::with_capacity(audio_capacity),
            system_ram: Self::fresh_system_ram(),
            save_ram: vec![0; Self::SAVE_RAM_BYTES],
            a_was_held: false,
            rtc: Vec::new(),
            ram_cart: Vec::new(),
            gamecube_card_b: Vec::new(),
            power_off_save: Vec::new(),
        }
    }

    fn fresh_system_ram() -> Vec<u8> {
        let mut ram = vec![0; Self::SYSTEM_RAM_BYTES];
        ram[Self::HEALTH_OFFSET] = 100;
        ram
    }

    /// Writes this frame's values into the pretend RAM. See [`Self::SYSTEM_RAM_LAYOUT`].
    fn update_ram(&mut self, input: &InputSnapshot) {
        self.system_ram[0..8].copy_from_slice(&self.frame_count.to_le_bytes());
        let health = self.system_ram[Self::HEALTH_OFFSET];
        self.system_ram[Self::HEALTH_OFFSET] = health.saturating_sub(1);
        let x = (self.reticle.0.clamp(0.0, 1.0) * 1000.0).round() as u16;
        self.system_ram[Self::RETICLE_X_OFFSET..Self::RETICLE_X_OFFSET + 2]
            .copy_from_slice(&x.to_le_bytes());
        let a = input.button(0, Button::A);
        if a && !self.a_was_held {
            self.save_ram[0] = self.save_ram[0].wrapping_add(1);
        }
        self.a_was_held = a;
    }

    /// Enables a quiet reference tone. Off by default — an emulator that beeps at
    /// you on launch is a bug report waiting to happen.
    pub fn set_tone_enabled(&mut self, enabled: bool) {
        self.tone_enabled = enabled;
    }

    fn samples_this_frame(&mut self) -> usize {
        let rate = self.descriptor.audio_sample_rate.max(8_000) as f64;
        let fps = if self.descriptor.target_fps > 1.0 {
            self.descriptor.target_fps
        } else {
            60.0
        };
        let exact = rate / fps + self.sample_debt;
        let whole = exact.floor();
        self.sample_debt = exact - whole;
        whole as usize
    }

    fn render_pattern(&mut self, input: &InputSnapshot) {
        let w = self.width as usize;
        let h = self.height as usize;
        let t = self.frame_count as f32;

        // Slow diagonal sweep so a frozen frame is visually distinct from a
        // running one at a glance.
        let sweep = (t * 0.01).sin() * 0.5 + 0.5;
        let pressed_a = input.button(0, Button::A);

        for y in 0..h {
            let v = y as f32 / h as f32;
            for x in 0..w {
                let u = x as f32 / w as f32;

                // 16x16 checkerboard: makes non-integer scaling and filtering
                // artifacts immediately visible.
                let checker = ((x / 16) + (y / 16)) % 2 == 0;
                let base = if checker { 0.12 } else { 0.06 };

                let mut r = base + u * 0.55 * sweep;
                let mut g = base + v * 0.35;
                let mut b = base + (1.0 - u) * 0.65 * (1.0 - sweep);

                // Corner marker in the top-left only: an upside-down or mirrored
                // blit cannot hide.
                if x < w / 12 && y < h / 12 {
                    r = 0.95;
                    g = 0.25;
                    b = 0.35;
                }

                // Input reticle.
                let rx = self.reticle.0 * w as f32;
                let ry = self.reticle.1 * h as f32;
                let dx = (x as f32 - rx).abs();
                let dy = (y as f32 - ry).abs();
                if (dx < 12.0 && dy < 1.5) || (dy < 12.0 && dx < 1.5) {
                    r = if pressed_a { 1.0 } else { 0.55 };
                    g = 1.0;
                    b = if pressed_a { 0.4 } else { 0.95 };
                }

                let i = (y * w + x) * BYTES_PER_PIXEL;
                self.framebuffer[i] = (r.clamp(0.0, 1.0) * 255.0) as u8;
                self.framebuffer[i + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
                self.framebuffer[i + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
                self.framebuffer[i + 3] = 255;
            }
        }
    }
}

impl EmulatorCore for DiagnosticCore {
    fn descriptor(&self) -> &CoreDescriptor {
        &self.descriptor
    }

    fn load_content(&mut self, content: &[u8], hint: &ContentHint) -> Result<(), BridgeError> {
        if content.is_empty() {
            return Err(BridgeError::InvalidContent {
                core_id: self.descriptor.id.clone(),
                reason: "content is empty".into(),
            });
        }
        // The hint is irrelevant to a pattern generator, but recorded so the HUD can
        // show what was "loaded".
        self.content_label = Some(format!(
            "{}.{} ({} bytes)",
            hint.name,
            hint.extension,
            content.len()
        ));
        self.frame_count = 0;
        self.rtc = if content.starts_with(b"rtc") { vec![0; 24] } else { Vec::new() };
        self.ram_cart = if content.starts_with(b"cart") { vec![0; 8192] } else { Vec::new() };
        let gamecube_cards = content.starts_with(b"gc-card-b");
        if gamecube_cards {
            self.save_ram.resize(2 * 1024 * 1024, 0);
        } else if self.save_ram.len() != Self::SAVE_RAM_BYTES {
            self.save_ram.resize(Self::SAVE_RAM_BYTES, 0);
        }
        self.gamecube_card_b = if gamecube_cards { vec![0; 512 * 1024] } else { Vec::new() };
        self.power_off_save = if content.starts_with(b"power-off") { vec![0x5A; 8192] } else { Vec::new() };
        // Paint an initial frame so the framebuffer is meaningful the moment content
        // is loaded, rather than a black flash until the first `run_frame`. Real
        // cores behave the same way — `retro_load_game` leaves the framebuffer in a
        // defined state.
        let idle = crate::input::InputState::default().snapshot();
        self.render_pattern(&idle);
        Ok(())
    }

    fn run_frame(&mut self, input: &InputSnapshot) -> Result<(), BridgeError> {
        let speed = 0.006;
        if input.button(0, Button::Left) {
            self.reticle.0 = (self.reticle.0 - speed).max(0.0);
        }
        if input.button(0, Button::Right) {
            self.reticle.0 = (self.reticle.0 + speed).min(1.0);
        }
        if input.button(0, Button::Up) {
            self.reticle.1 = (self.reticle.1 - speed).max(0.0);
        }
        if input.button(0, Button::Down) {
            self.reticle.1 = (self.reticle.1 + speed).min(1.0);
        }

        self.render_pattern(input);
        self.frame_count += 1;
        self.update_ram(input);
        Ok(())
    }

    fn video(&self) -> Option<FrameView<'_>> {
        Some(FrameView {
            data: &self.framebuffer,
            width: self.width,
            height: self.height,
            stride_bytes: self.width as usize * BYTES_PER_PIXEL,
            format: PixelFormat::Rgba8888,
        })
    }

    fn drain_audio(&mut self, sink: &mut dyn AudioSink) {
        let frames = self.samples_this_frame();
        if frames == 0 {
            return;
        }
        let rate = self.descriptor.audio_sample_rate.max(8_000) as f64;
        let step = TONE_HZ * core::f64::consts::TAU / rate;

        self.audio_scratch.clear();
        for _ in 0..frames {
            let s = if self.tone_enabled {
                (self.tone_phase.sin() as f32) * TONE_AMPLITUDE
            } else {
                0.0
            };
            self.audio_scratch.push(s);
            self.audio_scratch.push(s);
            self.tone_phase += step;
            if self.tone_phase > core::f64::consts::TAU {
                self.tone_phase -= core::f64::consts::TAU;
            }
        }
        sink.submit_f32(&self.audio_scratch);
    }

    fn reset(&mut self) -> Result<(), BridgeError> {
        self.frame_count = 0;
        self.reticle = (0.5, 0.5);
        self.tone_phase = 0.0;
        self.sample_debt = 0.0;
        // Work RAM is wiped by a reset on real hardware; battery RAM is not, which is the point
        // of a battery.
        self.system_ram = Self::fresh_system_ram();
        self.a_was_held = false;
        Ok(())
    }

    /// 24 bytes: frame counter + reticle. Small, but enough to make the save-state
    /// UI a real feature rather than a disabled button.
    fn state_size(&self) -> usize {
        24
    }

    fn save_state(&self, dst: &mut [u8]) -> Result<usize, BridgeError> {
        if dst.len() < self.state_size() {
            return Err(BridgeError::SaveState(format!(
                "buffer of {} bytes is too small for {} bytes of state",
                dst.len(),
                self.state_size()
            )));
        }
        dst[0..8].copy_from_slice(&self.frame_count.to_le_bytes());
        dst[8..12].copy_from_slice(&self.reticle.0.to_le_bytes());
        dst[12..16].copy_from_slice(&self.reticle.1.to_le_bytes());
        dst[16..24].copy_from_slice(&self.tone_phase.to_le_bytes());
        Ok(self.state_size())
    }

    fn load_state(&mut self, src: &[u8]) -> Result<(), BridgeError> {
        if src.len() < self.state_size() {
            return Err(BridgeError::SaveState(format!(
                "state is {} bytes, expected {}",
                src.len(),
                self.state_size()
            )));
        }
        self.frame_count = u64::from_le_bytes(src[0..8].try_into().unwrap());
        self.reticle.0 = f32::from_le_bytes(src[8..12].try_into().unwrap());
        self.reticle.1 = f32::from_le_bytes(src[12..16].try_into().unwrap());
        self.tone_phase = f64::from_le_bytes(src[16..24].try_into().unwrap());
        Ok(())
    }

    fn memory_region(&self, id: u32) -> Option<&[u8]> {
        match id {
            crate::memory::MEMORY_SYSTEM_RAM => Some(&self.system_ram),
            crate::memory::MEMORY_SAVE_RAM => Some(&self.save_ram),
            crate::memory::MEMORY_RTC if !self.rtc.is_empty() => Some(&self.rtc),
            crate::memory::MEMORY_SEGACD_RAM_CART if !self.ram_cart.is_empty() => Some(&self.ram_cart),
            crate::memory::MEMORY_GAMECUBE_CARD_B if !self.gamecube_card_b.is_empty() => Some(&self.gamecube_card_b),
            crate::memory::MEMORY_MINI_POWER_OFF_SAVE if !self.power_off_save.is_empty() => Some(&self.power_off_save),
            _ => None,
        }
    }

    fn memory_region_mut(&mut self, id: u32) -> Option<&mut [u8]> {
        match id {
            crate::memory::MEMORY_SYSTEM_RAM => Some(&mut self.system_ram),
            crate::memory::MEMORY_SAVE_RAM => Some(&mut self.save_ram),
            crate::memory::MEMORY_RTC if !self.rtc.is_empty() => Some(&mut self.rtc),
            crate::memory::MEMORY_SEGACD_RAM_CART if !self.ram_cart.is_empty() => Some(&mut self.ram_cart),
            crate::memory::MEMORY_GAMECUBE_CARD_B if !self.gamecube_card_b.is_empty() => Some(&mut self.gamecube_card_b),
            _ => None,
        }
    }

    fn frame_count(&self) -> u64 {
        self.frame_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::RingAudioSink;
    use crate::cores::CoreDescriptor;
    use crate::frame::FrameGeometry;
    use crate::input::InputState;

    fn descriptor() -> CoreDescriptor {
        CoreDescriptor {
            id: "diagnostic".into(),
            display_name: "Diagnostic".into(),
            systems: vec!["test".into()],
            geometry: FrameGeometry::new(256, 240, 4.0 / 3.0),
            target_fps: 60.0,
            audio_sample_rate: 48_000,
            pixel_format: PixelFormat::Rgba8888,
            module_url: String::new(),
            priority: 0,
        }
    }

    #[test]
    fn produces_a_valid_frame() {
        let mut core = DiagnosticCore::new(descriptor());
        let input = InputState::default().snapshot();
        core.run_frame(&input).unwrap();
        let view = core.video().unwrap();
        view.validate().unwrap();
        assert_eq!(view.width, 256);
        assert_eq!(core.frame_count(), 1);
    }

    #[test]
    fn input_moves_the_reticle() {
        let mut core = DiagnosticCore::new(descriptor());
        let mut state = InputState::default();
        let before = core.reticle.0;
        state.set_button(0, Button::Right, true);
        core.run_frame(&state.snapshot()).unwrap();
        assert!(core.reticle.0 > before);
    }

    #[test]
    fn audio_rate_averages_out_over_a_second() {
        let mut core = DiagnosticCore::new(descriptor());
        let mut sink = RingAudioSink::new(48_000, 48_000, 60.0, 8);
        let mut total = 0usize;
        let mut drain = vec![0.0; 4096];
        for _ in 0..60 {
            core.drain_audio(&mut sink);
            total += sink.drain(&mut drain);
        }
        // 48000 frames * 2 channels in one emulated second.
        assert_eq!(total, 96_000);
    }

    #[test]
    fn state_round_trips() {
        let mut core = DiagnosticCore::new(descriptor());
        let input = InputState::default().snapshot();
        for _ in 0..10 {
            core.run_frame(&input).unwrap();
        }
        let mut state = vec![0u8; core.state_size()];
        core.save_state(&mut state).unwrap();
        core.reset().unwrap();
        assert_eq!(core.frame_count(), 0);
        core.load_state(&state).unwrap();
        assert_eq!(core.frame_count(), 10);
    }

    #[test]
    fn exposes_system_and_save_ram_and_nothing_else() {
        use crate::memory::*;
        let mut core = DiagnosticCore::new(descriptor());
        let input = InputState::default().snapshot();
        core.run_frame(&input).unwrap();
        let ram = core.memory_region(MEMORY_SYSTEM_RAM).unwrap();
        assert_eq!(ram.len(), DiagnosticCore::SYSTEM_RAM_BYTES);
        assert_eq!(u64::from_le_bytes(ram[0..8].try_into().unwrap()), 1);
        assert_eq!(ram[DiagnosticCore::HEALTH_OFFSET], 99);
        assert_eq!(
            core.memory_region(MEMORY_SAVE_RAM).unwrap().len(),
            DiagnosticCore::SAVE_RAM_BYTES
        );
        assert!(core.memory_region(MEMORY_VIDEO_RAM).is_none());
        assert!(core.memory_region(MEMORY_RTC).is_none());
        // Writable, and the write is what the next read sees.
        core.memory_region_mut(MEMORY_SYSTEM_RAM).unwrap()[5] = 0xAB;
        assert_eq!(core.memory_region(MEMORY_SYSTEM_RAM).unwrap()[5], 0xAB);
    }

    #[test]
    fn save_ram_counts_presses_and_survives_reset() {
        use crate::memory::MEMORY_SAVE_RAM;
        let mut core = DiagnosticCore::new(descriptor());
        let mut state = InputState::default();
        state.set_button(0, Button::A, true);
        core.run_frame(&state.snapshot()).unwrap();
        core.run_frame(&state.snapshot()).unwrap(); // held, not a second press
        state.set_button(0, Button::A, false);
        core.run_frame(&state.snapshot()).unwrap();
        state.set_button(0, Button::A, true);
        core.run_frame(&state.snapshot()).unwrap();
        assert_eq!(core.memory_region(MEMORY_SAVE_RAM).unwrap()[0], 2);
        core.reset().unwrap();
        assert_eq!(core.memory_region(MEMORY_SAVE_RAM).unwrap()[0], 2);
    }

    #[test]
    fn rejects_empty_content() {
        let mut core = DiagnosticCore::new(descriptor());
        assert!(core
            .load_content(&[], &ContentHint::from_filename("empty.nes"))
            .is_err());
    }
}
