//! The PlayStation recompiler against the interpreter: random instruction streams (arithmetic,
//! shifts, multiply and divide, loads and stores of every width including the unaligned pairs,
//! forward branches with their delay slots) run on both, and the registers, HI, LO and the RAM
//! they touched must agree.

use retro_cores::psx::Psx;
use retro_cores::Core;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (self.0 >> 33) as u32 }
    fn below(&mut self, n: u32) -> u32 { self.next() % n }
}

fn reg(r: &mut Rng) -> u32 { 2 + r.below(30) }   // r1 is the data base
fn rtype(op: u32, rs: u32, rt: u32, rd: u32, sa: u32) -> u32 { rs << 21 | rt << 16 | rd << 11 | sa << 6 | op }
fn itype(op: u32, rs: u32, rt: u32, imm: u32) -> u32 { op << 26 | rs << 21 | rt << 16 | (imm & 0xFFFF) }

/// A random program; `program` is at 0x80010000, the data area at 0x80100000 (r1 points at it).
fn program(seed: u64, n: usize) -> Vec<u32> {
    let mut r = Rng(seed);
    let mut code: Vec<u32> = vec![itype(0x0F, 0, 1, 0x8010)];   // lui r1, 0x8010
    for _ in 0..8 { let d = reg(&mut r); code.push(itype(0x0F, 0, d, r.next() & 0xFFFF)); code.push(itype(0x0D, d, d, r.next() & 0xFFFF)); }   // lui + ori: random values
    let mut i = 0;
    let mut after_branch = false;
    while i < n {
        let (rs, rt, rd) = (reg(&mut r), reg(&mut r), reg(&mut r));
        let pick = r.below(14);
        // a branch never sits in a delay slot (undefined on the real chip)
        let pick = if after_branch && pick >= 12 { 0 } else { pick };
        after_branch = pick >= 12 && i + 4 < n;
        match pick {
            0..=3 => { let ops = [0x21, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2A, 0x2B, 0x04, 0x06, 0x07, 0x20, 0x22]; let op = ops[r.below(ops.len() as u32) as usize]; code.push(rtype(op, rs, rt, rd, 0)); }
            4 | 5 => { let ops = [0x09, 0x0C, 0x0D, 0x0E, 0x0A, 0x0B, 0x08]; let op = ops[r.below(ops.len() as u32) as usize]; code.push(itype(op, rs, rt, r.next() & 0xFFFF)); }
            6 => { let op = [0x00, 0x02, 0x03][r.below(3) as usize]; code.push(rtype(op, 0, rt, rd, r.below(32))); }
            7 => { let op = [0x18, 0x19, 0x1A, 0x1B][r.below(4) as usize]; code.push(rtype(op, rs, rt, 0, 0)); code.push(rtype(if r.below(2) == 0 { 0x10 } else { 0x12 }, 0, 0, rd, 0)); i += 1; }
            8 | 9 => { let op = [0x28, 0x29, 0x2B, 0x2A, 0x2E][r.below(5) as usize]; let align = match op { 0x29 => 2, 0x2B => 4, _ => 1 }; let off = (r.below(0x3F0) / align) * align; code.push(itype(op, 1, rt, off)); }
            10 | 11 => { let op = [0x20, 0x24, 0x21, 0x25, 0x23, 0x22, 0x26][r.below(7) as usize]; let align = match op { 0x21 | 0x25 => 2, 0x23 => 4, _ => 1 }; let off = (r.below(0x3F0) / align) * align; code.push(itype(op, 1, rt, off)); }
            12 if i + 4 < n => { let d = r.below(3) + 1; let op = [0x04, 0x05, 0x06, 0x07][r.below(4) as usize]; code.push(itype(op, rs, if op >= 6 { 0 } else { rt }, d)); }
            13 if i + 4 < n => { let d = r.below(3) + 1; let kind = [0, 1, 0x10, 0x11][r.below(4) as usize]; code.push(itype(0x01, rs, kind, d)); }
            _ => { code.push(rtype(0x21, rs, rt, rd, 0)); }
        }
        i += 1;
    }
    let here = 0x8001_0000 + code.len() as u32 * 4;
    code.push(0x0800_0000 | ((here >> 2) & 0x3FF_FFFF));
    code.push(0);
    code
}

fn exe(code: &[u32]) -> Vec<u8> {
    let mut exe = vec![0u8; 0x800];
    exe[..8].copy_from_slice(b"PS-X EXE");
    exe[0x10..0x14].copy_from_slice(&0x8001_0000u32.to_le_bytes());
    exe[0x18..0x1C].copy_from_slice(&0x8001_0000u32.to_le_bytes());
    exe[0x1C..0x20].copy_from_slice(&((code.len() * 4) as u32).to_le_bytes());
    exe[0x30..0x34].copy_from_slice(&0x801F_FF00u32.to_le_bytes());
    for w in code { exe.extend_from_slice(&w.to_le_bytes()); }
    exe
}

#[test]
fn recompiler_matches_interpreter() {
    let mut mismatches = Vec::new();
    for seed in 1..=200u64 {
        let code = program(seed, 48);
        let bytes = exe(&code);
        let mut a = Psx::new_exe(bytes.clone()).expect("exe");
        let mut b = Psx::new_exe(bytes).expect("exe");
        b.disable_jit();
        a.run_frame(); b.run_frame();
        let (mut ra, mut rb) = (a.debug_cpu(), b.debug_cpu());
        let (ma, mb) = (a.debug_ram(0x100000, 0x400), b.debug_ram(0x100000, 0x400));
        ra.3 = 0; rb.3 = 0;   // the program counter depends on cycle counting, not on correctness
        if ra != rb || ma != mb {
            let diff: Vec<String> = (0..32).filter(|&i| ra.0[i] != rb.0[i]).map(|i| format!("r{i}: jit {:08X} interp {:08X}", ra.0[i], rb.0[i])).collect();
            mismatches.push(format!("seed {seed}: pc jit {:08X} interp {:08X}; hi {:08X}/{:08X} lo {:08X}/{:08X}; regs {:?}; ram {}", ra.3, rb.3, ra.1, rb.1, ra.2, rb.2, diff, if ma == mb { "same" } else { "differ" }));
        }
    }
    assert!(mismatches.is_empty(), "{} of 200 programs differ:\n{}", mismatches.len(), mismatches.join("\n"));
}

/// States of both machines after running the program cut after `k` instructions.
fn states_after(code: &[u32], k: usize) -> (([u32; 32], u32, u32, u32), Vec<u8>, ([u32; 32], u32, u32, u32), Vec<u8>) {
    let mut cut: Vec<u32> = code[..k].to_vec();
    let here = 0x8001_0000 + cut.len() as u32 * 4;
    cut.push(0x0800_0000 | ((here >> 2) & 0x3FF_FFFF)); cut.push(0);
    let bytes = exe(&cut);
    let mut a = Psx::new_exe(bytes.clone()).unwrap(); let mut b = Psx::new_exe(bytes).unwrap(); b.disable_jit();
    a.run_frame(); b.run_frame();
    let (mut ra, mut rb) = (a.debug_cpu(), b.debug_cpu()); ra.3 = 0; rb.3 = 0;
    (ra, a.debug_ram(0x100000, 0x400), rb, b.debug_ram(0x100000, 0x400))
}

/// Shrinks failing programs to the first instruction after which the two disagree.
#[test]
fn recompiler_divergence_report() {
    let mut reports = Vec::new();
    for seed in 1..=200u64 {
        if reports.len() >= 8 { break; }
        let code = program(seed, 48);
        let body = code.len() - 2;
        let (ra, ma, rb, mb) = states_after(&code, body);
        if ra == rb && ma == mb { continue; }
        // the smallest cut that still differs
        let (mut lo, mut hi) = (0usize, body);
        while lo < hi { let mid = (lo + hi) / 2; let (ra, ma, rb, mb) = states_after(&code, mid); if ra != rb || ma != mb { hi = mid; } else { lo = mid + 1; } }
        let k = lo;
        let (ra, ma, rb, mb) = states_after(&code, k);
        let (pa, _, pb, _) = states_after(&code, k - 1);
        let diff: Vec<String> = (0..32).filter(|&i| ra.0[i] != rb.0[i]).map(|i| format!("r{i}: jit {:08X} interp {:08X} (before {:08X})", ra.0[i], rb.0[i], pb.0[i])).collect();
        let w = code[k - 1];
        let (op, rs, rt, rd, sa, fn_) = (w >> 26, (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, (w >> 6) & 31, w & 0x3F);
        let prev = if k >= 2 { code[k - 2] } else { 0 };
        let context: Vec<String> = (k.saturating_sub(5)..k).map(|i| format!("{:08X}", code[i])).collect();
        let ram_diff: Vec<String> = (0..0x400).filter(|&i| ma[i] != mb[i]).take(8).map(|i| format!("+{i:03X}: jit {:02X} interp {:02X}", ma[i], mb[i])).collect();
        reports.push(format!("seed {seed} at instruction {k} (previous five {}): word {w:08X} (op {op:02X} rs {rs} rt {rt} rd {rd} sa {sa} fn {fn_:02X}; previous {prev:08X}); rs before = {:08X}, rt before = {:08X}; hi {:08X}/{:08X} lo {:08X}/{:08X}; {}; ram {}",
            context.join(" "), pb.0[rs as usize], pb.0[rt as usize], ra.1, rb.1, ra.2, rb.2, diff.join(", "), if ma == mb { "same".to_string() } else { ram_diff.join(" ") }));
        let _ = pa;
    }
    assert!(reports.is_empty(), "{}", reports.join("\n"));
}
