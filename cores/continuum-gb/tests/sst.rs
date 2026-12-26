//! SingleStepTests' ARM7TDMI set: one instruction at a time, 50,000 of each kind, every
//! register, flag and memory access compared. The tests put code and data at any address of the
//! full 32 bits, so the processor runs on a list instead of the machine's bus, which takes the
//! `bus_script` feature: `cargo test --release --features bus_script --test sst`.

#[cfg(not(feature = "bus_script"))]
#[test]
#[ignore = "needs --features bus_script: scripts/test-all.sh runs it"]
fn arm7tdmi_single_steps() {}

#[cfg(feature = "bus_script")]
mod common;
#[cfg(feature = "bus_script")]
mod steps {
    use continuum_gb::gba::bus::BusScript;
    use continuum_gb::gba::cpu::Cpu;
    use continuum_gb::gba::Gba;
    use std::path::PathBuf;

    /// Kinds with failing tests, and how many of the 50,000 pass at least. What fails is what the
    /// ARM manual calls unpredictable (r15 where it may not be, or as a base written back; a user
    /// bank block transfer with write-back), where the set follows the emulator it was made with:
    /// for TST and TEQ with r15 as the destination, and for the undefined Thumb condition, our
    /// answer is the one the console test programs check.
    const FLOOR: &[(&str, usize)] = &[
        ("arm_data_proc_immediate", 49022),
        ("arm_data_proc_immediate_shift", 49012),
        ("arm_data_proc_register_shift", 48957),
        ("arm_ldm_stm", 49434),
        ("arm_ldr_str_immediate_offset", 48810),
        ("arm_ldr_str_register_offset", 48834),
        ("arm_ldrh_strh", 48844),
        ("arm_ldrsb_ldrsh", 48886),
        ("arm_mrs", 48420),
        ("arm_msr_reg", 47614),
        ("arm_mul_mla", 46335),
        ("arm_mull_mlal", 45597),
        ("arm_swp", 46947),
        ("thumb_ldm_stm", 49950),
        ("thumb_push_pop", 49928),
        ("thumb_undefined_bcc", 0),
    ];

    struct Reader<'a>(&'a [u8], usize);

    impl Reader<'_> {
        fn u32(&mut self) -> u32 {
            let v = u32::from_le_bytes(self.0[self.1..self.1 + 4].try_into().unwrap());
            self.1 += 4;
            v
        }

        fn many(&mut self, n: usize) -> Vec<u32> {
            (0..n).map(|_| self.u32()).collect()
        }
    }

    /// Runs one file: how many pass, of how many, and what the first few failures were.
    fn run(data: &[u8]) -> (usize, usize, Vec<String>) {
        let mut gba = Gba::new(vec![0; 0x200]);
        gba.bus.real_bios = true; // a call is an exception, not our own BIOS
        let mut r = Reader(data, 4);
        let count = r.u32() as usize;
        let (mut passed, mut shown) = (0, Vec::new());
        for n in 0..count {
            let end = r.1 + r.u32() as usize;
            r.many(2);
            let (before, pipe) = (r.many(37), r.many(2));
            r.many(3);
            let (after, pipe_after) = (r.many(37), r.many(2));
            r.many(3);
            let mut script = BusScript::default();
            let mut writes = Vec::new();
            for _ in 0..r.u32() {
                let t = r.many(6);
                match t[0] {
                    0 => {}
                    1 => script.reads.push_back((t[1], t[2], t[3])),
                    _ => writes.push((t[1], t[2] & !(t[1] - 1), t[3])),
                }
            }
            r.many(2);
            (script.opcode, script.base) = (r.u32(), r.u32());
            r.1 = end;
            gba.cpu = Cpu::from_list(&before, [pipe[0], pipe[1]]);
            gba.bus.script = Some(script);
            gba.bus.irq_committed = false;
            let mut cpu = gba.cpu.clone();
            cpu.step(&mut gba.bus);
            let s = gba.bus.script.take().unwrap();
            let wrote: Vec<_> = s.wrote.iter().map(|w| (w.0, w.1 & !(w.0 - 1), w.2)).collect();
            // Where an ARM jump to an unaligned address leaves the low bits of r15 is not looked at.
            let low = if cpu.thumb() { !0 } else { !3 };
            let (mut list, mut after) = (cpu.list(), after);
            list[15] &= low;
            after[15] &= low;
            let same_pipe = (0..2).all(|i| cpu.pipe.op[i] & low == pipe_after[i] & low);
            if list == after && same_pipe && wrote == writes && s.wrong.is_empty() && s.reads.is_empty() {
                passed += 1;
            } else if shown.len() < 4 {
                let regs: Vec<String> = (0..37)
                    .filter(|i| list[*i] != after[*i])
                    .map(|i| format!("[{i}] {:08X} not {:08X} (was {:08X})", list[i], after[i], before[i]))
                    .collect();
                shown.push(format!(
                    "#{n} op {:08X}: {regs:?} wrote {wrote:X?} not {writes:X?}; wrong reads {:X?}, left {:X?}",
                    pipe[0], s.wrong, s.reads
                ));
            }
        }
        (passed, count, shown)
    }

    #[test]
    fn arm7tdmi_single_steps() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("test-roms/sst/v1");
        let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
            Ok(d) => d.map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "bin")).collect(),
            Err(_) => {
                super::common::skipped(format_args!("{} not found", dir.display()));
                return;
            }
        };
        files.sort();
        assert!(!files.is_empty());
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
        let mut results: Vec<_> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        let mut done = Vec::new();
                        while let Some(p) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                            let name = p.file_name().unwrap().to_string_lossy().replace(".json.bin", "");
                            done.push((name, run(&std::fs::read(p).unwrap())));
                        }
                        done
                    })
                })
                .collect();
            runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
        });
        results.sort();
        let mut low = Vec::new();
        for (name, (passed, count, shown)) in &results {
            println!("SST {name}: {passed}/{count}");
            for s in shown {
                println!("    {s}");
            }
            let floor = FLOOR.iter().find(|f| f.0 == name).map_or(*count, |f| f.1);
            if *passed < floor {
                low.push(name);
            }
        }
        assert!(low.is_empty(), "fewer pass than before: {low:?}");
    }
}
