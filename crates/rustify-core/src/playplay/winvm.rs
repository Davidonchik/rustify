// SPDX-FileCopyrightText: 2026-2027 Davidonchik
// SPDX-License-Identifier: LicenseRef-Rustify-1.0
// See Schedule A.1 in docs/licensing-v1/LICENSE.md.
//! Self-contained execution of the selected Windows Spotify PlayPlay routines.
//!
//! The snapshot in `data/win_playplay.bin` is lifted from the locally installed
//! Spotify 1.3.14.3042 client; it contains the derive/init/seek/reseed
//! functions and the static data pages they read. No SpotiRip code or data is
//! used.

use flate2::read::ZlibDecoder;
use std::io::{BufReader, Read};
use std::sync::{Arc, Mutex, OnceLock};

const IB: u64 = 0x180000000;
const IMAGE_LEN: usize = 0x2a00000;
const STACK_BASE: u64 = 0x70000000;
const STACK_SIZE: usize = 0x400000;
const TEB_BASE: u64 = 0x7ff00000;
const DATA_BASE: u64 = 0x10000000;
const DATA_SIZE: usize = 0x400000;
const HEAP_BASE: u64 = 0x40000000;
const HEAP_SIZE: usize = 0x1000000;
const ARENA_CIPHER: u64 = 0x20000000;
const ARENA_DERIVE: u64 = 0x50000000;
const ARENA_SIZE: usize = 0x20000;
const TLS_ARRAY: u64 = 0x7ff01000;
const TLS_BLOCK: u64 = 0x7ff02000;
const STUB_BASE: u64 = 0x60000000;
const RETURN_SENTINEL: u64 = 0x6fff0000;
const ENV_BASE: u64 = 0x7ff10000;
const ENV_SIZE: usize = 0x4000;
const PEB_VA: u64 = ENV_BASE;
const LDR_VA: u64 = ENV_BASE + 0x1000;
const ENTRY_VA: u64 = ENV_BASE + 0x2000;
const MODULE_VA: u64 = ENV_BASE + 0x3000;

const PAGE_SIZE: usize = 4096;
const REGION_BASES: [u64; 8] = [IB, STACK_BASE, DATA_BASE, HEAP_BASE, ARENA_CIPHER, ARENA_DERIVE, TEB_BASE, ENV_BASE];
const REGION_SIZES: [usize; 8] = [IMAGE_LEN, STACK_SIZE, DATA_SIZE, HEAP_SIZE, ARENA_SIZE, ARENA_SIZE, 0x10000, ENV_SIZE];
const REGION_PAGE_BASE: [usize; 8] = [0, 10752, 11776, 12800, 16896, 16928, 16960, 16976];
const TOTAL_VM_PAGES: usize = 16980;

fn classify_page(addr: u64) -> Option<(u8, usize)> {
    for tag in 0..8usize {
        let base = REGION_BASES[tag];
        let size = REGION_SIZES[tag] as u64;
        if addr >= base && addr < base + size {
            return Some((tag as u8, (addr - base) as usize));
        }
    }
    None
}

fn decode_page_id(id: u32) -> (u8, usize) {
    let id = id as usize;
    if id >= 16976 { return (7, (id - 16976) * PAGE_SIZE); }
    if id >= 16960 { return (6, (id - 16960) * PAGE_SIZE); }
    if id >= 16928 { return (5, (id - 16928) * PAGE_SIZE); }
    if id >= 16896 { return (4, (id - 16896) * PAGE_SIZE); }
    if id >= 12800 { return (3, (id - 12800) * PAGE_SIZE); }
    if id >= 11776 { return (2, (id - 11776) * PAGE_SIZE); }
    if id >= 10752 { return (1, (id - 10752) * PAGE_SIZE); }
    (0, id * PAGE_SIZE)
}

const OP_TRAP: u8 = 0;
const OP_NOP: u8 = 1;
const OP_MOV: u8 = 2;
const OP_MOVZX: u8 = 3;
const OP_MOVSX: u8 = 4;
const OP_LEA: u8 = 5;
const OP_XCHG: u8 = 6;
const OP_PUSH: u8 = 7;
const OP_POP: u8 = 8;
const OP_PUSHFQ: u8 = 9;
const OP_POPFQ: u8 = 10;
const OP_ADD: u8 = 11;
const OP_ADC: u8 = 12;
const OP_SUB: u8 = 13;
const OP_SBB: u8 = 14;
const OP_INC: u8 = 15;
const OP_DEC: u8 = 16;
const OP_NEG: u8 = 17;
const OP_NOT: u8 = 18;
const OP_IMUL2: u8 = 19;
const OP_IMUL3: u8 = 20;
const OP_IMUL1: u8 = 21;
const OP_MUL1: u8 = 22;
const OP_DIV1: u8 = 23;
const OP_IDIV1: u8 = 24;
const OP_AND: u8 = 25;
const OP_OR: u8 = 26;
const OP_XOR: u8 = 27;
const OP_TEST: u8 = 28;
const OP_CMP: u8 = 29;
const OP_SHL: u8 = 30;
const OP_SHR: u8 = 31;
const OP_SAR: u8 = 32;
const OP_ROL: u8 = 33;
const OP_ROR: u8 = 34;
const OP_BT: u8 = 35;
const OP_BTS: u8 = 36;
const OP_BTR: u8 = 37;
const OP_BTC: u8 = 38;
const OP_XADD: u8 = 39;
const OP_CMPXCHG: u8 = 40;
const OP_JMP: u8 = 41;
const OP_CALL: u8 = 42;
const OP_RET: u8 = 43;
const OP_JCC: u8 = 44;
const OP_CMOV: u8 = 45;
const OP_SETCC: u8 = 46;
const OP_CDQE: u8 = 47;
const OP_CDQ: u8 = 48;
const OP_CQO: u8 = 49;
const OP_MOVDQU: u8 = 50;
const OP_MOVQ: u8 = 51;
const OP_MOVD: u8 = 52;
const OP_MOVSS: u8 = 53;
const OP_MOVSD: u8 = 54;
const OP_XORPS: u8 = 55;
const OP_PSRLDQ: u8 = 56;
const OP_ADDSS: u8 = 57;
const OP_SUBSS: u8 = 58;
const OP_MULSS: u8 = 59;
const OP_DIVSS: u8 = 60;
const OP_MINSS: u8 = 61;
const OP_MAXSS: u8 = 62;
const OP_COMISS: u8 = 63;
const OP_CVTSI2SS: u8 = 64;
const OP_CVTDQ2PS: u8 = 65;
const OP_CVTTSS2SI: u8 = 66;
const OP_STC: u8 = 67;
const OP_CLC: u8 = 68;
const OP_CMC: u8 = 69;
const OP_CLD: u8 = 70;
const OP_STD: u8 = 71;
const OP_SAHF: u8 = 72;
const OP_LAHF: u8 = 73;
const OP_REP_MOVSB: u8 = 74;
const OP_REP_MOVSQ: u8 = 75;
const OP_REP_STOSB: u8 = 76;
const OP_REP_STOSD: u8 = 77;
const OP_REP_STOSQ: u8 = 78;
const OP_REP_SCASB: u8 = 79;
const OP_REP_SCASQ: u8 = 80;
const OP_RDTSC: u8 = 81;
const OP_UD2: u8 = 82;

const K_OTHER: u16 = 0;
const K_MEMCPY: u16 = 1;
const K_MEMSET: u16 = 2;
const K_MEMCMP: u16 = 3;
const K_STRLEN: u16 = 4;
const K_STRCMP: u16 = 5;
const K_COOKIE: u16 = 6;
const K_CHKSTK: u16 = 7;
const K_LOCK: u16 = 8;
const K_UNLOCK: u16 = 9;
const K_WAKE: u16 = 10;
const K_SLEEP: u16 = 11;
const K_MALLOC_WRAP: u16 = 12;
const K_FREE: u16 = 13;
const K_THROW: u16 = 14;
const K_RNG: u16 = 15;
const K_ABORT: u16 = 16;
const K_HEAPALLOC: u16 = 17;
const K_HEAPFREE: u16 = 18;
const K_GETPROCESSHEAP: u16 = 19;
const K_ENTER_CS: u16 = 20;
const K_LEAVE_CS: u16 = 21;
const K_TRYENTER_CS: u16 = 22;
const K_TLSGET: u16 = 23;
const K_TLSSET: u16 = 24;
const K_GETTID: u16 = 25;
const K_QPC: u16 = 26;
const K_QPF: u16 = 27;
const K_TICKCOUNT: u16 = 28;
const K_FILETIME: u16 = 29;
const K_INTERLOCKED_PUSH: u16 = 30;
const K_INTERLOCKED_FLUSH: u16 = 31;

const FL_CF: u64 = 1 << 0;
const FL_PF: u64 = 1 << 2;
const FL_AF: u64 = 1 << 4;
const FL_ZF: u64 = 1 << 6;
const FL_SF: u64 = 1 << 7;
const FL_DF: u64 = 1 << 10;
const FL_OF: u64 = 1 << 11;

#[derive(Clone, Copy, Default)]
struct Opnd {
    kind: u8,
    width: u8,
    reg: u8,
    idx: u8,
    scale: u8,
    seg: u8,
    disp: i64,
}

#[derive(Clone, Copy)]
struct Insn {
    rva: u32,
    op: u8,
    width: u8,
    cond: u8,
    target: i32,
    next: i32,
    ops: [Opnd; 3],
}

struct Snapshot {
    insns: Vec<Insn>,
    page_rvas: Vec<u32>,
    page_data: Vec<u8>,
    stubs: Vec<u16>,
    ext_rvas: Vec<(u32, u32)>,
    imports: Vec<(u32, u32)>,
}

fn r_u32(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(b[p..p + 4].try_into().unwrap())
}
fn r_i32(b: &[u8], p: usize) -> i32 {
    i32::from_le_bytes(b[p..p + 4].try_into().unwrap())
}
fn r_u16(b: &[u8], p: usize) -> u16 {
    u16::from_le_bytes(b[p..p + 2].try_into().unwrap())
}
fn r_i64(b: &[u8], p: usize) -> i64 {
    i64::from_le_bytes(b[p..p + 8].try_into().unwrap())
}

const MAX_SNAPSHOT_INSNS: usize = 1_000_000;
const MAX_SNAPSHOT_PAGES: usize = 16_384;
const MAX_SNAPSHOT_STUBS: usize = 1_000_000;
const MAX_SNAPSHOT_TABLE: usize = 1_000_000;

fn load_snapshot() -> Result<Arc<Snapshot>, String> {
    let z: &[u8] = include_bytes!("data/win_playplay.bin");
    let mut r = BufReader::with_capacity(64 * 1024, ZlibDecoder::new(z));
    let mut hdr = [0u8; 20];
    r.read_exact(&mut hdr).map_err(|e| format!("snapshot inflate: {e}"))?;
    if &hdr[0..4] != b"PPX1" {
        return Err("invalid snapshot".into());
    }
    let icount = r_u32(&hdr, 4) as usize;
    let pcount = r_u32(&hdr, 8) as usize;
    let scount = r_u32(&hdr, 12) as usize;
    let icount_imports = r_u32(&hdr, 16) as usize;
    if icount > MAX_SNAPSHOT_INSNS
        || pcount > MAX_SNAPSHOT_PAGES
        || scount > MAX_SNAPSHOT_STUBS
        || icount_imports > MAX_SNAPSHOT_TABLE
    {
        return Err("snapshot header out of range".into());
    }
    let mut insns = Vec::with_capacity(icount);
    let mut insn_hdr = [0u8; 16];
    let mut ops_raw = [0u8; 48];
    for _ in 0..icount {
        r.read_exact(&mut insn_hdr).map_err(|e| format!("snapshot inflate: {e}"))?;
        r.read_exact(&mut ops_raw).map_err(|e| format!("snapshot inflate: {e}"))?;
        let rva = r_u32(&insn_hdr, 0);
        let op = insn_hdr[4];
        let width = insn_hdr[5];
        let cond = insn_hdr[6];
        let target = r_i32(&insn_hdr, 8);
        let next = r_i32(&insn_hdr, 12);
        let mut ops = [Opnd::default(); 3];
        for (i, o) in ops.iter_mut().enumerate() {
            let p = i * 16;
            o.kind = ops_raw[p];
            o.width = ops_raw[p + 1];
            o.reg = ops_raw[p + 2];
            o.idx = ops_raw[p + 3];
            o.scale = ops_raw[p + 4];
            o.seg = ops_raw[p + 5];
            o.disp = r_i64(&ops_raw, p + 8);
            let reg_ok = o.reg <= 19 || o.reg >= 0xFD;
            let idx_ok = o.idx <= 15 || o.idx == 0xFF;
            if !reg_ok || !idx_ok {
                return Err(format!("snapshot operand register out of range at rva {rva:#x}"));
            }
        }
        insns.push(Insn { rva, op, width, cond, target, next, ops });
    }
    if !insns.windows(2).all(|pair| pair[0].rva < pair[1].rva) {
        return Err("snapshot instructions are not sorted".into());
    }
    let mut page_rvas = Vec::with_capacity(pcount);
    let mut b4 = [0u8; 4];
    for _ in 0..pcount {
        r.read_exact(&mut b4).map_err(|e| format!("snapshot inflate: {e}"))?;
        page_rvas.push(r_u32(&b4, 0));
    }
    let page_bytes = pcount.checked_mul(0x1000).ok_or_else(|| "snapshot too large".to_string())?;
    let mut page_data = vec![0u8; page_bytes];
    r.read_exact(&mut page_data).map_err(|e| format!("snapshot inflate: {e}"))?;
    let mut stubs = Vec::with_capacity(scount);
    let mut b2 = [0u8; 2];
    for _ in 0..scount {
        r.read_exact(&mut b2).map_err(|e| format!("snapshot inflate: {e}"))?;
        stubs.push(r_u16(&b2, 0));
    }
    r.read_exact(&mut b4).map_err(|e| format!("snapshot inflate: {e}"))?;
    let ext_count = r_u32(&b4, 0) as usize;
    if ext_count > MAX_SNAPSHOT_TABLE {
        return Err("snapshot extension table out of range".into());
    }
    let mut ext_rvas = Vec::with_capacity(ext_count);
    let mut b8 = [0u8; 8];
    for _ in 0..ext_count {
        r.read_exact(&mut b8).map_err(|e| format!("snapshot inflate: {e}"))?;
        let (rva, slot) = (r_u32(&b8, 0), r_u32(&b8, 4));
        if slot as usize >= stubs.len() {
            return Err("snapshot stub index out of range".into());
        }
        ext_rvas.push((rva, slot));
    }
    r.read_exact(&mut b4).map_err(|e| format!("snapshot inflate: {e}"))?;
    let import_count = r_u32(&b4, 0) as usize;
    if import_count != icount_imports || import_count > MAX_SNAPSHOT_TABLE {
        return Err("import count mismatch".into());
    }
    let mut imports = Vec::with_capacity(import_count);
    for _ in 0..import_count {
        r.read_exact(&mut b8).map_err(|e| format!("snapshot inflate: {e}"))?;
        imports.push((r_u32(&b8, 0), r_u32(&b8, 4)));
    }
    Ok(Arc::new(Snapshot {
        insns,
        page_rvas,
        page_data,
        stubs,
        ext_rvas,
        imports,
    }))
}

fn snapshot() -> Result<Arc<Snapshot>, String> {
    static SNAP: OnceLock<Result<Arc<Snapshot>, String>> = OnceLock::new();
    SNAP.get_or_init(load_snapshot).clone()
}

pub(crate) fn preload() {
    static WARMED: OnceLock<()> = OnceLock::new();
    if WARMED.set(()).is_ok() {
        std::thread::spawn(|| {
            let _ = snapshot();
        });
    }
}

#[derive(Clone)]
struct De174 {
    frame: u64,
    callsite: u32,
    snap: [u64; 16],
}

struct WinVm {
    snap: Arc<Snapshot>,
    gpr: [u64; 16],
    xmm: [[u64; 2]; 16],
    rflags: u64,
    gs_base: u64,
    image: Vec<u8>,
    stack: Vec<u8>,
    data: Vec<u8>,
    heap: Vec<u8>,
    arena_cipher: Vec<u8>,
    arena_derive: Vec<u8>,
    teb: Vec<u8>,
    env: Vec<u8>,
    heap_ptr: u64,
    de174: Option<De174>,
    rdt: u64,
    capture_addr: u64,
    capture_obj: u64,
    capture_field2: u64,
    captured: Option<[u8; 28]>,
    cur_rva: u32,
    track_dirty: bool,
    dirty_bits: Vec<u64>,
    saved_bits: Vec<u64>,
    dirty_list: Vec<u32>,
    pristine: std::collections::HashMap<u32, Box<[u8; PAGE_SIZE]>>,
}

#[derive(Clone, Copy)]
enum Target {
    Index(usize),
    Stub(u16),
}

impl WinVm {
    fn new() -> Result<Self, String> {
        let snap = snapshot()?;
        let mut vm = Self {
            snap,
            gpr: [0; 16],
            xmm: [[0; 2]; 16],
            rflags: 0x202,
            gs_base: TEB_BASE,
            image: vec![0u8; IMAGE_LEN],
            stack: vec![0u8; STACK_SIZE],
            data: vec![0u8; DATA_SIZE],
            heap: vec![0u8; HEAP_SIZE],
            arena_cipher: vec![0u8; ARENA_SIZE],
            arena_derive: vec![0u8; ARENA_SIZE],
            teb: vec![0u8; 0x10000],
            env: vec![0u8; ENV_SIZE],
            heap_ptr: HEAP_BASE,
            de174: None,
            rdt: 0,
            capture_addr: 0,
            capture_obj: 0,
            capture_field2: 0,
            captured: None,
            cur_rva: 0,
            track_dirty: false,
            dirty_bits: vec![0u64; TOTAL_VM_PAGES.div_ceil(64)],
            saved_bits: vec![0u64; TOTAL_VM_PAGES.div_ceil(64)],
            dirty_list: Vec::new(),
            pristine: std::collections::HashMap::new(),
        };
        for (i, &rva) in vm.snap.page_rvas.iter().enumerate() {
            let p = rva as usize;
            if p + 0x1000 <= IMAGE_LEN {
                let src = &vm.snap.page_data[i * 0x1000..(i + 1) * 0x1000];
                vm.image[p..p + 0x1000].copy_from_slice(src);
            }
        }
        // IAT stubs
        let imports = vm.snap.imports.clone();
        for &(iat, slot) in &imports {
            let va = STUB_BASE + slot as u64 * 4;
            vm.write_image(IB + iat as u64, va);
        }
        // TLS / globals set up by the static initializers of the client
        vm.write_image_u32(IB + 0x28351b8, 1);
        vm.write_image(IB + 0x281b960, ARENA_CIPHER);
        vm.write_image_u32(IB + 0x28353a4, 0);
        vm.write_image(IB + 0x280c1d0, ARENA_DERIVE);
        vm.write_image_u32(IB + 0x280c1cc, 0);
        vm.write_image(IB + 0x280c128, IB + 0x18ade48);
        vm.write_image_u32(IB + 0x280c130, 0x7cb1cfb5);
        vm.write_bytes(TEB_BASE + 0x08, (STACK_BASE + STACK_SIZE as u64).to_le_bytes().as_slice())?;
        vm.write_bytes(TEB_BASE + 0x10, STACK_BASE.to_le_bytes().as_slice())?;
        vm.write_bytes(TEB_BASE + 0x30, TEB_BASE.to_le_bytes().as_slice())?;
        vm.write_bytes(TEB_BASE + 0x40, 0x1234u64.to_le_bytes().as_slice())?;
        vm.write_bytes(TEB_BASE + 0x48, 0x5678u64.to_le_bytes().as_slice())?;
        vm.write_bytes(TEB_BASE + 0x58, TLS_ARRAY.to_le_bytes().as_slice())?;
        vm.write_bytes(TEB_BASE + 0x60, PEB_VA.to_le_bytes().as_slice())?;
        vm.write_bytes(TLS_ARRAY + 8, TLS_BLOCK.to_le_bytes().as_slice())?;
        // Minimal Windows loader structures read by the virtualized PlayPlay code.
        vm.write_bytes(PEB_VA + 0x18, LDR_VA.to_le_bytes().as_slice())?;
        vm.write_bytes(PEB_VA + 0x30, 0x12345000u64.to_le_bytes().as_slice())?;
        vm.write_bytes(PEB_VA + 0xb8, 0x10u32.to_le_bytes().as_slice())?;
        vm.write_bytes(LDR_VA + 0x10, ENTRY_VA.to_le_bytes().as_slice())?;
        vm.write_bytes(ENTRY_VA + 0x30, MODULE_VA.to_le_bytes().as_slice())?;
        vm.write_bytes(ENTRY_VA + 0x58, 0x14u16.to_le_bytes().as_slice())?;
        vm.write_bytes(ENTRY_VA + 0x60, (ENTRY_VA + 0x100).to_le_bytes().as_slice())?;
        vm.write_bytes(MODULE_VA, b"MZ")?;
        vm.write_bytes(MODULE_VA + 0x3c, 0x100u64.to_le_bytes().as_slice())?;
        vm.write_bytes(MODULE_VA + 0x100, b"PE\0\0")?;
        vm.write_bytes(MODULE_VA + 0x104, 0x8664u16.to_le_bytes().as_slice())?;
        vm.write_bytes(MODULE_VA + 0x106, 6u16.to_le_bytes().as_slice())?;
        vm.write_bytes(MODULE_VA + 0x114, 0xf0u16.to_le_bytes().as_slice())?;
        vm.write_bytes(MODULE_VA + 0x118, 0x020bu16.to_le_bytes().as_slice())?;
        vm.write_bytes(MODULE_VA + 0x15c, 3u16.to_le_bytes().as_slice())?;
        vm.write_bytes(MODULE_VA + 0x22c, 0x60000020u32.to_le_bytes().as_slice())?;
        // arena templates
        let c_tmpl = vm.read_image_slice(IB + 0x19ed110, 0x400).to_vec();
        vm.arena_cipher[0x400..0x800].copy_from_slice(&c_tmpl);
        let d1 = vm.read_image_slice(IB + 0x18be250, 0x100).to_vec();
        vm.arena_derive[0x400..0x500].copy_from_slice(&d1);
        let d2 = vm.read_image_slice(IB + 0x18be350, 0x74).to_vec();
        vm.arena_derive[0x500..0x574].copy_from_slice(&d2);
        Ok(vm)
    }

    fn read_image_slice(&self, va: u64, n: usize) -> &[u8] {
        let off = (va - IB) as usize;
        &self.image[off..off + n]
    }

    fn snapshot_page(&self, tag: u8, off: usize) -> [u8; PAGE_SIZE] {
        match tag {
            0 => self.image[off..off + PAGE_SIZE].try_into().unwrap(),
            1 => self.stack[off..off + PAGE_SIZE].try_into().unwrap(),
            2 => self.data[off..off + PAGE_SIZE].try_into().unwrap(),
            3 => self.heap[off..off + PAGE_SIZE].try_into().unwrap(),
            4 => self.arena_cipher[off..off + PAGE_SIZE].try_into().unwrap(),
            5 => self.arena_derive[off..off + PAGE_SIZE].try_into().unwrap(),
            6 => self.teb[off..off + PAGE_SIZE].try_into().unwrap(),
            _ => self.env[off..off + PAGE_SIZE].try_into().unwrap(),
        }
    }

    fn enable_reuse(&mut self) {
        self.track_dirty = true;
    }

    fn reset_reuse(&mut self) {
        let dirty = std::mem::take(&mut self.dirty_list);
        for &id in &dirty {
            let (tag, off) = decode_page_id(id);
            let page = &self.pristine[&id];
            match tag {
                0 => self.image[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
                1 => self.stack[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
                2 => self.data[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
                3 => self.heap[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
                4 => self.arena_cipher[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
                5 => self.arena_derive[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
                6 => self.teb[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
                _ => self.env[off..off + PAGE_SIZE].copy_from_slice(&page[..]),
            }
            let wi = (id / 64) as usize;
            let bit = 1u64 << (id % 64);
            self.dirty_bits[wi] &= !bit;
        }
        self.gpr = [0; 16];
        self.xmm = [[0; 2]; 16];
        self.rflags = 0x202;
        self.gs_base = TEB_BASE;
        self.heap_ptr = HEAP_BASE;
        self.de174 = None;
        self.rdt = 0;
        self.capture_addr = 0;
        self.capture_obj = 0;
        self.capture_field2 = 0;
        self.captured = None;
        self.cur_rva = 0;
    }


    fn write_image(&mut self, va: u64, value: u64) {
        let off = (va - IB) as usize;
        self.image[off..off + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn write_image_u32(&mut self, va: u64, value: u32) {
        let off = (va - IB) as usize;
        self.image[off..off + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn slice_offset(va: u64, n: usize, base: u64, size: usize) -> Option<usize> {
        let off = va.checked_sub(base)?;
        if off <= size as u64 && n as u64 <= size as u64 - off {
            Some(off as usize)
        } else {
            None
        }
    }

    fn region(&self, va: u64, n: usize) -> Option<&[u8]> {
        if let Some(o) = Self::slice_offset(va, n, IB, IMAGE_LEN) {
            return Some(&self.image[o..o + n]);
        }
        if let Some(o) = Self::slice_offset(va, n, STACK_BASE, STACK_SIZE) {
            return Some(&self.stack[o..o + n]);
        }
        if let Some(o) = Self::slice_offset(va, n, DATA_BASE, DATA_SIZE) {
            return Some(&self.data[o..o + n]);
        }
        if let Some(o) = Self::slice_offset(va, n, HEAP_BASE, HEAP_SIZE) {
            return Some(&self.heap[o..o + n]);
        }
        if let Some(o) = Self::slice_offset(va, n, ARENA_CIPHER, ARENA_SIZE) {
            return Some(&self.arena_cipher[o..o + n]);
        }
        if let Some(o) = Self::slice_offset(va, n, ARENA_DERIVE, ARENA_SIZE) {
            return Some(&self.arena_derive[o..o + n]);
        }
        if let Some(o) = Self::slice_offset(va, n, TEB_BASE, 0x10000) {
            return Some(&self.teb[o..o + n]);
        }
        if let Some(o) = Self::slice_offset(va, n, ENV_BASE, ENV_SIZE) {
            return Some(&self.env[o..o + n]);
        }
        None
    }

    #[inline]
    fn read_bytes(&self, va: u64, dst: &mut [u8]) -> Result<(), String> {
        if dst.is_empty() {
            return Ok(());
        }
        let n = dst.len();
        macro_rules! direct_read {
            ($buf:expr, $base:expr, $len:expr) => {{
                let base = $base;
                let len = $len;
                if va >= base && n as u64 <= len as u64 && va - base <= len as u64 - n as u64 {
                    let o = (va - base) as usize;
                    dst.copy_from_slice(&$buf[o..o + n]);
                    return Ok(());
                }
            }};
        }
        direct_read!(self.stack, STACK_BASE, STACK_SIZE);
        direct_read!(self.data, DATA_BASE, DATA_SIZE);
        direct_read!(self.image, IB, IMAGE_LEN);
        direct_read!(self.arena_cipher, ARENA_CIPHER, ARENA_SIZE);
        direct_read!(self.arena_derive, ARENA_DERIVE, ARENA_SIZE);
        direct_read!(self.heap, HEAP_BASE, HEAP_SIZE);
        direct_read!(self.teb, TEB_BASE, 0x10000u64);
        direct_read!(self.env, ENV_BASE, ENV_SIZE);
        let mut done = 0usize;
        while done < dst.len() {
            let addr = va + done as u64;
            let remain = dst.len() - done;
            let sl = self.region(addr, remain).ok_or_else(|| {
                format!("read unmapped {addr:#x} len {remain} at {:#x}", self.cur_rva)
            })?;
            dst[done..done + sl.len()].copy_from_slice(sl);
            done += sl.len();
        }
        Ok(())
    }

    #[inline]
    fn mark_dirty(&mut self, va: u64, len: usize) {
        if !self.track_dirty {
            return;
        }
        let mut p = va & !(PAGE_SIZE as u64 - 1);
        let end = va.saturating_add(len as u64);
        while p < end {
            if let Some((tag, off)) = classify_page(p) {
                let id = REGION_PAGE_BASE[tag as usize] as u32 + (off / PAGE_SIZE) as u32;
                let wi = (id / 64) as usize;
                let bit = 1u64 << (id % 64);
                if (self.dirty_bits[wi] & bit) == 0 {
                    self.dirty_bits[wi] |= bit;
                    self.dirty_list.push(id);
                    if (self.saved_bits[wi] & bit) == 0 {
                        let page = self.snapshot_page(tag, off);
                        self.saved_bits[wi] |= bit;
                        self.pristine.insert(id, Box::new(page));
                    }
                }
            }
            match p.checked_add(PAGE_SIZE as u64) { Some(n) => p = n, None => break }
        }
    }

    #[inline]
    fn write_bytes(&mut self, va: u64, src: &[u8]) -> Result<(), String> {
        if src.is_empty() {
            return Ok(());
        }
        self.mark_dirty(va, src.len());
        let n = src.len();
        macro_rules! direct_write {
            ($buf:expr, $base:expr, $len:expr) => {{
                let base = $base;
                let len = $len;
                if va >= base && n as u64 <= len as u64 && va - base <= len as u64 - n as u64 {
                    let o = (va - base) as usize;
                    $buf[o..o + n].copy_from_slice(src);
                    return Ok(());
                }
            }};
        }
        direct_write!(self.stack, STACK_BASE, STACK_SIZE);
        direct_write!(self.data, DATA_BASE, DATA_SIZE);
        direct_write!(self.image, IB, IMAGE_LEN);
        direct_write!(self.arena_cipher, ARENA_CIPHER, ARENA_SIZE);
        direct_write!(self.arena_derive, ARENA_DERIVE, ARENA_SIZE);
        direct_write!(self.heap, HEAP_BASE, HEAP_SIZE);
        direct_write!(self.teb, TEB_BASE, 0x10000u64);
        direct_write!(self.env, ENV_BASE, ENV_SIZE);
        let mut done = 0usize;
        while done < src.len() {
            let addr = va + done as u64;
            let remain = src.len() - done;
            let take = self.write_slow_part(addr, remain, &src[done..])?;
            done += take;
        }
        Ok(())
    }

    #[inline(never)]
    fn write_slow_part(&mut self, addr: u64, remain: usize, src: &[u8]) -> Result<usize, String> {
        let (region, take) = if addr >= IB && addr < IB + IMAGE_LEN as u64 {
            let o = (addr - IB) as usize;
            let take = remain.min(IMAGE_LEN - o);
            (&mut self.image[o..o + take], take)
        } else if addr >= STACK_BASE && addr < STACK_BASE + STACK_SIZE as u64 {
            let max = (STACK_BASE + STACK_SIZE as u64 - addr) as usize;
            let take = remain.min(max);
            let o = (addr - STACK_BASE) as usize;
            (&mut self.stack[o..o + take], take)
        } else if addr >= DATA_BASE && addr < DATA_BASE + DATA_SIZE as u64 {
            let max = (DATA_BASE + DATA_SIZE as u64 - addr) as usize;
            let take = remain.min(max);
            let o = (addr - DATA_BASE) as usize;
            (&mut self.data[o..o + take], take)
        } else if addr >= HEAP_BASE && addr < HEAP_BASE + HEAP_SIZE as u64 {
            let max = (HEAP_BASE + HEAP_SIZE as u64 - addr) as usize;
            let take = remain.min(max);
            let o = (addr - HEAP_BASE) as usize;
            (&mut self.heap[o..o + take], take)
        } else if addr >= ARENA_CIPHER && addr < ARENA_CIPHER + ARENA_SIZE as u64 {
            let max = (ARENA_CIPHER + ARENA_SIZE as u64 - addr) as usize;
            let take = remain.min(max);
            let o = (addr - ARENA_CIPHER) as usize;
            (&mut self.arena_cipher[o..o + take], take)
        } else if addr >= ARENA_DERIVE && addr < ARENA_DERIVE + ARENA_SIZE as u64 {
            let max = (ARENA_DERIVE + ARENA_SIZE as u64 - addr) as usize;
            let take = remain.min(max);
            let o = (addr - ARENA_DERIVE) as usize;
            (&mut self.arena_derive[o..o + take], take)
        } else if (TEB_BASE..TEB_BASE + 0x10000).contains(&addr) {
            let max = (TEB_BASE + 0x10000 - addr) as usize;
            let take = remain.min(max);
            let o = (addr - TEB_BASE) as usize;
            (&mut self.teb[o..o + take], take)
        } else if addr >= ENV_BASE && addr < ENV_BASE + ENV_SIZE as u64 {
            let max = (ENV_BASE + ENV_SIZE as u64 - addr) as usize;
            let take = remain.min(max);
            let o = (addr - ENV_BASE) as usize;
            (&mut self.env[o..o + take], take)
        } else {
            return Err(format!("write unmapped {addr:#x} len {remain} at {:#x} rsp={:#x}", self.cur_rva, self.gpr[4]));
        };
        region.copy_from_slice(&src[..take]);
        Ok(take)
    }

    #[inline(always)]
    fn read_u(&self, va: u64, size: u8) -> Result<u64, String> {
        let n = size as usize;
        let mut b = [0u8; 8];
        macro_rules! direct_read_u {
            ($buf:expr, $base:expr, $len:expr) => {{
                let base = $base;
                let len = $len;
                if va >= base && n as u64 <= len as u64 && va - base <= len as u64 - n as u64 {
                    let o = (va - base) as usize;
                    b[..n].copy_from_slice(&$buf[o..o + n]);
                    return Ok(u64::from_le_bytes(b) & mask64(n));
                }
            }};
        }
        direct_read_u!(self.stack, STACK_BASE, STACK_SIZE);
        direct_read_u!(self.data, DATA_BASE, DATA_SIZE);
        direct_read_u!(self.image, IB, IMAGE_LEN);
        direct_read_u!(self.arena_cipher, ARENA_CIPHER, ARENA_SIZE);
        direct_read_u!(self.arena_derive, ARENA_DERIVE, ARENA_SIZE);
        direct_read_u!(self.heap, HEAP_BASE, HEAP_SIZE);
        direct_read_u!(self.teb, TEB_BASE, 0x10000u64);
        direct_read_u!(self.env, ENV_BASE, ENV_SIZE);
        self.read_bytes(va, &mut b[..n])?;
        Ok(u64::from_le_bytes(b) & mask64(n))
    }

    #[inline(always)]
    fn write_u(&mut self, va: u64, val: u64, size: u8) -> Result<(), String> {
        let b = val.to_le_bytes();
        let n = size as usize;
        if self.track_dirty {
            self.mark_dirty(va, n);
        }
        macro_rules! direct_write_u {
            ($buf:expr, $base:expr, $len:expr) => {{
                let base = $base;
                let len = $len;
                if va >= base && n as u64 <= len as u64 && va - base <= len as u64 - n as u64 {
                    let o = (va - base) as usize;
                    $buf[o..o + n].copy_from_slice(&b[..n]);
                    return Ok(());
                }
            }};
        }
        direct_write_u!(self.stack, STACK_BASE, STACK_SIZE);
        direct_write_u!(self.data, DATA_BASE, DATA_SIZE);
        direct_write_u!(self.image, IB, IMAGE_LEN);
        direct_write_u!(self.arena_cipher, ARENA_CIPHER, ARENA_SIZE);
        direct_write_u!(self.arena_derive, ARENA_DERIVE, ARENA_SIZE);
        direct_write_u!(self.heap, HEAP_BASE, HEAP_SIZE);
        direct_write_u!(self.teb, TEB_BASE, 0x10000u64);
        direct_write_u!(self.env, ENV_BASE, ENV_SIZE);
        self.write_bytes(va, &b[..n])
    }

    fn push(&mut self, val: u64) -> Result<(), String> {
        let sp = self.gpr[4].wrapping_sub(8);
        self.gpr[4] = sp;
        self.write_u(sp, val, 8)
    }

    fn pop(&mut self) -> Result<u64, String> {
        let sp = self.gpr[4];
        let v = self.read_u(sp, 8)?;
        self.gpr[4] = sp.wrapping_add(8);
        Ok(v)
    }

    fn reg_read(&self, o: &Opnd) -> u64 {
        if o.reg >= 16 {
            let base = self.gpr[(o.reg - 16) as usize];
            return (base >> 8) & 0xff;
        }
        let v = self.gpr[o.reg as usize];
        match o.width {
            1 => v & 0xff,
            2 => v & 0xffff,
            4 => v & 0xffff_ffff,
            _ => v,
        }
    }

    fn reg_write(&mut self, o: &Opnd, val: u64) {
        if o.reg >= 16 {
            let i = (o.reg - 16) as usize;
            let v = (self.gpr[i] & !0xff00) | ((val & 0xff) << 8);
            self.gpr[i] = v;
            return;
        }
        let i = o.reg as usize;
        match o.width {
            1 => {
                self.gpr[i] = (self.gpr[i] & !0xff) | (val & 0xff);
            }
            2 => {
                self.gpr[i] = (self.gpr[i] & !0xffff) | (val & 0xffff);
            }
            4 => {
                self.gpr[i] = val & 0xffff_ffff;
            }
            _ => self.gpr[i] = val,
        }
    }

    fn xmm_read(&self, o: &Opnd) -> [u64; 2] {
        self.xmm[o.reg as usize]
    }

    fn xmm_operand(&self, o: &Opnd, insn: &Insn) -> Result<[u64; 2], String> {
        if o.kind == 2 {
            Ok(self.xmm_read(o))
        } else {
            let a = self.ea(o, insn)?;
            let mut b = [0u8; 16];
            self.read_bytes(a, &mut b)?;
            Ok([
                u64::from_le_bytes(b[0..8].try_into().unwrap()),
                u64::from_le_bytes(b[8..16].try_into().unwrap()),
            ])
        }
    }

    fn xmm_write(&mut self, o: &Opnd, v: [u64; 2]) {
        self.xmm[o.reg as usize] = v;
    }

    fn ea(&self, o: &Opnd, insn: &Insn) -> Result<u64, String> {
        let mut addr = match o.reg {
            0xFD..=0xFF => 0u64,
            b => self.gpr[b as usize],
        };
        if o.idx != 0xFF {
            addr = addr.wrapping_add(self.gpr[o.idx as usize].wrapping_mul(o.scale.max(1) as u64));
        }
        let seg = if o.seg == 1 { self.gs_base } else { 0 };
        let _ = insn;
        Ok(addr.wrapping_add(o.disp as u64).wrapping_add(seg))
    }

    fn read_op(&self, o: &Opnd, insn: &Insn) -> Result<u64, String> {
        match o.kind {
            1 => Ok(self.reg_read(o)),
            2 => {
                let v = self.xmm[o.reg as usize];
                Ok(v[0])
            }
            3 => {
                let addr = self.ea(o, insn)?;
                self.read_u(addr, o.width)
            }
            4 => Ok(o.disp as u64),
            _ => Err("read none operand".into()),
        }
    }

    fn write_op(&mut self, o: &Opnd, insn: &Insn, val: u64) -> Result<(), String> {
        match o.kind {
            1 => {
                self.reg_write(o, val);
                Ok(())
            }
            2 => {
                // scalar write into low lane preserving high lane
                self.xmm[o.reg as usize][0] = val;
                Ok(())
            }
            3 => {
                let addr = self.ea(o, insn)?;
                self.write_u(addr, val, o.width)
            }
            _ => Err("write none operand".into()),
        }
    }

    fn set_flags(&mut self, mask: u64, val: u64) {
        self.rflags = (self.rflags & !mask) | (val & mask);
    }

    fn szp_flags(&mut self, v: u64, width: u8) {
        let m = mask64(width as usize);
        let v = v & m;
        self.set_flags(FL_ZF | FL_SF | FL_PF | FL_AF, (if v == 0 { FL_ZF } else { 0 }) | (if (v & signbit(width)) != 0 { FL_SF } else { 0 }) | (if parity(v as u8) { FL_PF } else { 0 }));
    }

    fn flags_add(&mut self, a: u64, b: u64, cin: u64, width: u8, keep_cf: bool) {
        let bits = width as u32 * 8;
        let m = mask64(width as usize);
        let aa = a & m;
        let bb = b & m;
        let sum = (aa as u128) + (bb as u128) + (cin as u128);
        let r = (sum as u64) & m;
        let cf = if sum > m as u128 { FL_CF } else { 0 };
        let of = if ((aa ^ r) & (bb ^ r) & signbit(width)) != 0 { FL_OF } else { 0 };
        let af = if ((aa ^ bb ^ r) & 0x10) != 0 { FL_AF } else { 0 };
        let pf = if parity(r as u8) { FL_PF } else { 0 };
        let mut fl = (if cf != 0 && !keep_cf { FL_CF } else { 0 })
            | (if r == 0 { FL_ZF } else { 0 })
            | (if (r & signbit(width)) != 0 { FL_SF } else { 0 })
            | pf | af | of;
        if keep_cf {
            fl |= self.rflags & FL_CF;
        }
        let mask = FL_CF | FL_PF | FL_AF | FL_ZF | FL_SF | FL_OF;
        self.set_flags(mask, fl);
        let _ = bits;
    }

    fn flags_sub(&mut self, a: u64, b: u64, bin: u64, width: u8, keep_cf: bool) {
        let m = mask64(width as usize);
        let aa = a & m;
        let bb = b & m;
        let r = aa.wrapping_sub(bb).wrapping_sub(bin) & m;
        let cf = if (aa as u128) < (bb as u128) + (bin as u128) { FL_CF } else { 0 };
        let of = if ((aa ^ bb) & (aa ^ r) & signbit(width)) != 0 { FL_OF } else { 0 };
        let af = if ((aa ^ bb ^ r) & 0x10) != 0 { FL_AF } else { 0 };
        let pf = if parity(r as u8) { FL_PF } else { 0 };
        let mut fl = (if cf != 0 && !keep_cf { FL_CF } else { 0 })
            | (if r == 0 { FL_ZF } else { 0 })
            | (if (r & signbit(width)) != 0 { FL_SF } else { 0 })
            | pf | af | of;
        if keep_cf {
            fl |= self.rflags & FL_CF;
        }
        let mask = FL_CF | FL_PF | FL_AF | FL_ZF | FL_SF | FL_OF;
        self.set_flags(mask, fl);
    }

    fn flags_logic(&mut self, r: u64, width: u8) {
        let mask = FL_CF | FL_PF | FL_AF | FL_ZF | FL_SF | FL_OF;
        self.set_flags(mask, 0);
        self.szp_flags(r, width);
    }

    fn cond_true(&self, cc: u8) -> bool {
        let f = self.rflags;
        let cf = f & FL_CF != 0;
        let pf = f & FL_PF != 0;
        let zf = f & FL_ZF != 0;
        let sf = f & FL_SF != 0;
        let of = f & FL_OF != 0;
        match cc {
            0 => of,
            1 => !of,
            2 => cf,
            3 => !cf,
            4 => zf,
            5 => !zf,
            6 => cf || zf,
            7 => !cf && !zf,
            8 => sf,
            9 => !sf,
            10 => pf,
            11 => !pf,
            12 => sf != of,
            13 => sf == of,
            14 => zf || sf != of,
            15 => !zf && sf == of,
            _ => false,
        }
    }

    fn lookup_index(&self, rva: u32) -> Option<usize> {
        self.snap.insns.binary_search_by_key(&rva, |x| x.rva).ok()
    }

    fn lookup_ext(&self, rva: u32) -> Option<u16> {
        self.snap
            .ext_rvas
            .binary_search_by_key(&rva, |x| x.0)
            .ok()
            .map(|i| self.snap.stubs[self.snap.ext_rvas[i].1 as usize])
    }

    fn resolve_target(&self, va: u64) -> Result<Target, String> {
        if va >= STUB_BASE && va < STUB_BASE + self.snap.stubs.len() as u64 * 4 && (va - STUB_BASE).is_multiple_of(4) {
            let idx = ((va - STUB_BASE) / 4) as usize;
            return Ok(Target::Stub(self.snap.stubs[idx]));
        }
        if va >= IB && va < IB + IMAGE_LEN as u64 {
            let rva = (va - IB) as u32;
            if let Some(i) = self.lookup_index(rva) {
                return Ok(Target::Index(i));
            }
            if let Some(k) = self.lookup_ext(rva) {
                return Ok(Target::Stub(k));
            }
            // direct RVA in ext table can also point to a stub even if not in stubs range? covered above
            return Err(format!("unlifted target rva {rva:#x}"));
        }
        Err(format!("target outside image {va:#x} at {:#x}", self.cur_rva))
    }

    fn catch_target(callsite: u32, k: u32) -> Option<(u32, u32)> {
        let (cont, disp): (u32, &[u32]) = if matches!(callsite, 0x4de68a | 0x4debb5 | 0x4debe9 | 0x4dec37 | 0x4dec87 | 0x4decd0) {
            (0x4decdb, &[0x148, 0x158, 0x168, 0x178, 0x188, 0x198])
        } else if matches!(callsite, 0x4de702 | 0x4dea9c | 0x4dead8 | 0x4deb0c | 0x4deb43) {
            (0x4deb4b, &[0xf8, 0x108, 0x118, 0x128, 0x138])
        } else if matches!(callsite, 0x4de986 | 0x4de9e0) {
            (0x4dea3c, &[0xe8, 0xd8])
        } else if matches!(callsite, 0x4ded59 | 0x4ded9c | 0x4dedd3 | 0x4dee23 | 0x4dee7c | 0x4deebc) {
            (0x4deee6, &[0x1a8, 0x1f8, 0x1b8, 0x1c8, 0x1d8, 0x1e8])
        } else {
            return None;
        };
        disp.get(k as usize).map(|&d| (cont, d))
    }

    fn catch_call_sites(rva: u32) -> bool {
        matches!(
            rva,
            0x4de68a | 0x4de702 | 0x4de747 | 0x4de7a5 | 0x4de7f3 | 0x4de83a | 0x4de884 | 0x4de8cb |
            0x4de91a | 0x4de986 | 0x4de9e0 | 0x4dea9c | 0x4dead8 | 0x4deb0c | 0x4deb43 | 0x4debb5 |
            0x4debe9 | 0x4dec37 | 0x4dec87 | 0x4decd0 | 0x4ded59 | 0x4ded9c | 0x4dedd3 | 0x4dee23 |
            0x4dee7c | 0x4deebc
        )
    }

    fn handle_throw(&mut self) -> Result<usize, String> {
        let ti = self.gpr[2].wrapping_sub(IB) as u32;
        let k = match ti {
            0x1e0d2f0 => 0u32,
            0x1e0d3a0 => 1,
            0x1e0d3f8 => 2,
            0x1e0d4a8 => 3,
            0x1e0d348 => 4,
            0x1e0d450 => 5,
            _ => return Err(format!("unknown ThrowInfo {ti:#x}")),
        };
        let obj_va = self.gpr[1];
        let mut obj = [0u8; 16];
        self.read_bytes(obj_va, &mut obj)?;
        let d = self.de174.clone().ok_or("throw outside 4de174")?;
        let (cont, disp) = Self::catch_target(d.callsite, k)
            .ok_or_else(|| format!("no catch for callsite {:#x} k={k}", d.callsite))?;
        self.write_bytes(d.frame + disp as u64, &obj)?;
        let v0 = u32::from_le_bytes(obj[0..4].try_into().unwrap());
        let v1 = u32::from_le_bytes(obj[4..8].try_into().unwrap());
        let v2 = u32::from_le_bytes(obj[8..12].try_into().unwrap());
        let v3 = u32::from_le_bytes(obj[12..16].try_into().unwrap());
        self.write_u(d.frame + 0x34, v0 as u64, 4)?;
        self.write_u(d.frame + 0x38, v1 as u64, 4)?;
        self.write_u(d.frame + 0x3c, v2 as u64, 4)?;
        self.write_u(d.frame + 0x30, v3 as u64, 4)?;
        self.write_u(d.frame + 0x40, (k + 1) as u64, 4)?;
        let snap = d.snap;
        for &i in &[0usize, 3, 1, 2, 6, 7, 12, 13, 14, 15, 5] {
            self.gpr[i] = snap[i];
        }
        self.gpr[4] = d.frame;
        self.de174 = Some(d);
        self.lookup_index(cont).ok_or_else(|| format!("missing catch target {cont:#x}"))
    }

    fn invoke_stub(&mut self, kind: u16) -> Result<bool, String> {
        // returns false when execution should stop (not expected)
        match kind {
            K_OTHER => {
                // Unknown stub: return 0; caller can detect if it misbehaves.
                self.gpr[0] = 0;
            }
            K_COOKIE | K_CHKSTK | K_UNLOCK | K_WAKE | K_SLEEP | K_ENTER_CS | K_LEAVE_CS => {}
            K_LOCK => self.gpr[0] = 0,
            K_MEMCPY => {
                let dst = self.gpr[1];
                let src = self.gpr[2];
                let n = bounded_len(self.gpr[8])?;
                let mut buf = vec![0u8; n];
                self.read_bytes(src, &mut buf)?;
                self.write_bytes(dst, &buf)?;
                self.gpr[0] = dst;
                self.gpr[10] = IB;
            }
            K_MEMSET => {
                let dst = self.gpr[1];
                let val = (self.gpr[2] & 0xff) as u8;
                let n = bounded_len(self.gpr[8])?;
                let buf = vec![val; n];
                self.write_bytes(dst, &buf)?;
                self.gpr[0] = dst;
                self.gpr[10] = IB;
            }
            K_MEMCMP => {
                let a = self.gpr[1];
                let b = self.gpr[2];
                let n = bounded_len(self.gpr[8])?;
                let mut ba = vec![0u8; n];
                let mut bb = vec![0u8; n];
                self.read_bytes(a, &mut ba)?;
                self.read_bytes(b, &mut bb)?;
                let mut r = 0i64;
                for i in 0..n {
                    if ba[i] != bb[i] {
                        r = ba[i] as i64 - bb[i] as i64;
                        break;
                    }
                }
                self.gpr[0] = r as u64;
            }
            K_STRLEN => {
                let p = self.gpr[1];
                let mut len = 0u64;
                loop {
                    let mut b = [0u8; 1];
                    self.read_bytes(p + len, &mut b)?;
                    if b[0] == 0 {
                        break;
                    }
                    len += 1;
                }
                self.gpr[0] = len;
            }
            K_STRCMP => {
                let a = self.gpr[1];
                let b = self.gpr[2];
                let mut i = 0u64;
                loop {
                    let mut x = [0u8; 1];
                    let mut y = [0u8; 1];
                    self.read_bytes(a + i, &mut x)?;
                    self.read_bytes(b + i, &mut y)?;
                    if x[0] != y[0] || x[0] == 0 {
                        self.gpr[0] = (x[0] as i64 - y[0] as i64) as u64;
                        break;
                    }
                    i += 1;
                }
            }
            K_MALLOC_WRAP | K_HEAPALLOC => {
                let size = if kind == K_HEAPALLOC { self.gpr[8] } else { self.gpr[1] };
                let align = 16u64;
                let p = self.heap_ptr.checked_add(align - 1).ok_or("heap overflow")? & !(align - 1);
                let next = p
                    .checked_add(size)
                    .and_then(|end| end.checked_add(16))
                    .ok_or("heap overflow")?;
                if next > HEAP_BASE + HEAP_SIZE as u64 {
                    return Err("heap exhausted".into());
                }
                self.heap_ptr = next;
                if kind == K_HEAPALLOC && (self.gpr[2] & 8) != 0 {
                    let n = bounded_len(size)?;
                    let buf = vec![0u8; n];
                    self.write_bytes(p, &buf)?;
                }
                self.gpr[0] = p;
            }
            K_FREE | K_HEAPFREE => self.gpr[0] = 1,
            K_GETPROCESSHEAP => self.gpr[0] = 0x11110000,
            K_TLSGET => self.gpr[0] = 0,
            K_TLSSET => self.gpr[0] = 1,
            K_GETTID => self.gpr[0] = 1,
            K_QPC => {
                self.rdt += 1;
                let p = self.gpr[1];
                self.write_u(p, self.rdt, 8)?;
                self.gpr[0] = 1;
            }
            K_QPF => {
                let p = self.gpr[1];
                self.write_u(p, 10_000_000, 8)?;
                self.gpr[0] = 1;
            }
            K_TICKCOUNT => {
                self.rdt += 1;
                self.gpr[0] = self.rdt;
            }
            K_FILETIME => {
                let p = self.gpr[1];
                self.write_u(p, 0x01dc000000000000u64, 8)?;
                self.gpr[0] = 0;
            }
            K_INTERLOCKED_PUSH | K_INTERLOCKED_FLUSH => self.gpr[0] = 0,
            K_TRYENTER_CS => self.gpr[0] = 1,
            K_RNG => {
                // The record carries a random salt; zero fill is deterministic,
                // reproduces the known live vectors, and init_state decodes it.
                let dst = self.gpr[1];
                let len = bounded_len(self.gpr[2])?;
                let buf = vec![0u8; len];
                self.write_bytes(dst, &buf)?;
                self.gpr[0] = 0;
            }
            K_ABORT => return Err("abort stub called".into()),
            K_THROW => {
                // handled by caller before invoking
                return Err("throw not intercepted".into());
            }
            _ => self.gpr[0] = 0,
        }
        Ok(true)
    }

    fn alu(&mut self, op: u8, insn: &Insn, a: u64, b: u64, write_dest: bool, dest: &Opnd) -> Result<u64, String> {
        let w = insn.width.max(1);
        let m = mask64(w as usize);
        let r = match op {
            OP_ADD => {
                self.flags_add(a, b, 0, w, false);
                a.wrapping_add(b) & m
            }
            OP_ADC => {
                let c = if self.rflags & FL_CF != 0 { 1 } else { 0 };
                self.flags_add(a, b, c, w, false);
                a.wrapping_add(b).wrapping_add(c) & m
            }
            OP_SUB | OP_CMP => {
                self.flags_sub(a, b, 0, w, false);
                a.wrapping_sub(b) & m
            }
            OP_SBB => {
                let c = if self.rflags & FL_CF != 0 { 1 } else { 0 };
                self.flags_sub(a, b, c, w, false);
                a.wrapping_sub(b).wrapping_sub(c) & m
            }
            OP_AND | OP_TEST => {
                let r = (a & b) & m;
                self.flags_logic(r, w);
                r
            }
            OP_OR => {
                let r = (a | b) & m;
                self.flags_logic(r, w);
                r
            }
            OP_XOR => {
                let r = (a ^ b) & m;
                self.flags_logic(r, w);
                r
            }
            OP_INC => {
                self.flags_add(a, 1, 0, w, true);
                a.wrapping_add(1) & m
            }
            OP_DEC => {
                self.flags_sub(a, 1, 0, w, true);
                a.wrapping_sub(1) & m
            }
            OP_NEG => {
                let r = (0u64.wrapping_sub(a)) & m;
                self.flags_sub(0, a, 0, w, false);
                r
            }
            OP_NOT => (!a) & m,
            _ => return Err(format!("bad alu {op}")),
        };
        if write_dest && !matches!(op, OP_CMP | OP_TEST) {
            self.write_op(dest, insn, r)?;
        }
        Ok(r)
    }

    fn shift_rotate(&mut self, op: u8, a: u64, count: u64, w: u8) -> u64 {
        let bits = w as u32 * 8;
        let m = mask64(w as usize);
        let aa = a & m;
        let mask = if bits == 64 { 0x3f } else { 0x1f };
        let c = (count & mask) as u32;
        if c == 0 {
            return aa;
        }
        match op {
            OP_SHL => {
                let out = if c >= bits { 0 } else { (aa << c) & m };
                let carry = if c <= bits { (aa >> (bits - c)) & 1 } else { 0 };
                self.set_flags(FL_CF, if carry != 0 { FL_CF } else { 0 });
                let of = ((out >> (bits - 1)) & 1) ^ (carry & 1);
                self.set_flags(FL_OF, if of != 0 { FL_OF } else { 0 });
                self.szp_flags(out, w);
                out
            }
            OP_SHR => {
                let out = if c >= bits { 0 } else { aa >> c };
                let carry = if c <= bits { (aa >> (c - 1)) & 1 } else { 0 };
                self.set_flags(FL_CF, if carry != 0 { FL_CF } else { 0 });
                let of = if c == 1 { (aa >> (bits - 1)) & 1 } else { 0 };
                self.set_flags(FL_OF, if of != 0 { FL_OF } else { 0 });
                self.szp_flags(out, w);
                out
            }
            OP_SAR => {
                let sa = sign_extend(a, w);
                let out = if c >= bits { if sa < 0 { m } else { 0 } } else { ((sa >> c) as u64) & m };
                let carry = if c <= bits { ((sa >> (c - 1)) & 1) as u64 } else { if sa < 0 { 1 } else { 0 } };
                self.set_flags(FL_CF, if carry != 0 { FL_CF } else { 0 });
                self.set_flags(FL_OF, 0);
                self.szp_flags(out, w);
                out
            }
            OP_ROL => {
                let k = c % bits;
                let out = if k == 0 { aa } else { ((aa << k) | (aa >> (bits - k))) & m };
                let carry = out & 1;
                self.set_flags(FL_CF, if carry != 0 { FL_CF } else { 0 });
                let of = ((out >> (bits - 1)) & 1) ^ carry;
                self.set_flags(FL_OF, if of != 0 { FL_OF } else { 0 });
                out
            }
            OP_ROR => {
                let k = c % bits;
                let out = if k == 0 { aa } else { ((aa >> k) | (aa << (bits - k))) & m };
                let carry = (out >> (bits - 1)) & 1;
                self.set_flags(FL_CF, if carry != 0 { FL_CF } else { 0 });
                let msb = (out >> (bits - 1)) & 1;
                let msb2 = (out >> (bits - 2)) & 1;
                self.set_flags(FL_OF, if msb != msb2 { FL_OF } else { 0 });
                out
            }
            _ => aa,
        }
    }

    fn run_from(&mut self, start_idx: usize) -> Result<u64, String> {
        let snap = std::sync::Arc::clone(&self.snap);
        let mut idx = start_idx;
        let mut steps: u64 = 0;
        loop {
            if self.gpr[4] == RETURN_SENTINEL {
                return Ok(self.gpr[0]);
            }
            steps += 1;
            if steps > 500_000_000 {
                return Err("instruction limit".into());
            }
            let ins = &snap.insns[idx];
            self.cur_rva = ins.rva;
            if ins.rva >= 0x4de174 && ins.rva < 0x4def07 {
                if ins.rva == 0x4de174 {
                    self.de174 = Some(De174 {
                        frame: self.gpr[4].wrapping_sub(0x2b8),
                        callsite: 0,
                        snap: self.gpr,
                    });
                }
                if Self::catch_call_sites(ins.rva) {
                    if let Some(d) = self.de174.as_mut() {
                        d.callsite = ins.rva;
                        d.snap = self.gpr;
                    }
                }
            }
            let mut next_idx: Option<usize> = None;
            match ins.op {
                OP_TRAP | OP_UD2 => {
                    return Err(format!("trap at {:#x}", ins.rva));
                }
                OP_NOP => {}
                OP_MOV => {
                    let v = self.read_op(&ins.ops[1], ins)?;
                    self.write_op(&ins.ops[0], ins, v)?;
                }
                OP_MOVZX => {
                    let v = self.read_op(&ins.ops[1], ins)? & mask64(ins.ops[1].width as usize);
                    self.write_op(&ins.ops[0], ins, v)?;
                }
                OP_MOVSX => {
                    let v = sign_extend(self.read_op(&ins.ops[1], ins)?, ins.ops[1].width) as u64;
                    self.write_op(&ins.ops[0], ins, v)?;
                }
                OP_LEA => {
                    let o = &ins.ops[1];
                    if o.kind != 3 {
                        return Err("lea non-mem".into());
                    }
                    let a = self.ea(o, ins)?;
                    self.write_op(&ins.ops[0], ins, a)?;
                }
                OP_XCHG => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    let b = self.read_op(&ins.ops[1], ins)?;
                    self.write_op(&ins.ops[0], ins, b)?;
                    self.write_op(&ins.ops[1], ins, a)?;
                }
                OP_PUSH => {
                    let v = self.read_op(&ins.ops[0], ins)?;
                    let w = if ins.ops[0].kind == 4 { 8u8 } else { ins.ops[0].width.max(1) };
                    if w < 8 {
                        let sp = self.gpr[4].wrapping_sub(w as u64);
                        self.gpr[4] = sp;
                        self.write_u(sp, v, w)?;
                    } else {
                        self.push(v)?;
                    }
                }
                OP_POP => {
                    let w = ins.ops[0].width.max(1);
                    let v;
                    if w < 8 {
                        let sp = self.gpr[4];
                        v = self.read_u(sp, w)?;
                        self.gpr[4] = sp.wrapping_add(w as u64);
                    } else {
                        v = self.pop()?;
                    }
                    self.write_op(&ins.ops[0], ins, v)?;
                }
                OP_PUSHFQ => self.push(self.rflags | 0x202)?,
                OP_POPFQ => self.rflags = self.pop()?,
                OP_ADD | OP_ADC | OP_SUB | OP_SBB | OP_AND | OP_OR | OP_XOR | OP_CMP | OP_TEST => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    let b = self.read_op(&ins.ops[1], ins)?;
                    self.alu(ins.op, ins, a, b, true, &ins.ops[0])?;
                }
                OP_INC | OP_DEC | OP_NEG | OP_NOT => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    self.alu(ins.op, ins, a, 0, true, &ins.ops[0])?;
                }
                OP_IMUL2 => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    let b = self.read_op(&ins.ops[1], ins)?;
                    let r = a.wrapping_mul(b);
                    self.write_op(&ins.ops[0], ins, r)?;
                    // flags: CF/OF iff sign extension overflow
                    let w = ins.width.max(1);
                    let m = mask64(w as usize);
                    let rr = r & m;
                    let full = (sign_extend(a, w) as i128).wrapping_mul(sign_extend(b, w) as i128);
                    let over = full != sign_extend(rr, w) as i128;
                    self.set_flags(FL_CF | FL_OF, if over { FL_CF | FL_OF } else { 0 });
                    self.szp_flags(rr, w);
                }
                OP_IMUL3 => {
                    let b = self.read_op(&ins.ops[1], ins)?;
                    let c = self.read_op(&ins.ops[2], ins)?;
                    let r = b.wrapping_mul(c);
                    self.write_op(&ins.ops[0], ins, r)?;
                    let w = ins.width.max(1);
                    let m = mask64(w as usize);
                    let rr = r & m;
                    let full = (sign_extend(b, w) as i128).wrapping_mul(sign_extend(c, w) as i128);
                    let over = full != sign_extend(rr, w) as i128;
                    self.set_flags(FL_CF | FL_OF, if over { FL_CF | FL_OF } else { 0 });
                    self.szp_flags(rr, w);
                }
                OP_IMUL1 | OP_MUL1 => {
                    let w = ins.width.max(1) as u32;
                    let signed = ins.op == OP_IMUL1;
                    let a = self.gpr[0] & mask64(w as usize);
                    let b = self.read_op(&ins.ops[0], ins)? & mask64(w as usize);
                    let (lo, hi, over) = if signed {
                        match w {
                            1 => {
                                let p = (a as u8 as i8 as i16) * (b as u8 as i8 as i16);
                                let u = p as u16 as u64;
                                (u & 0xff, (u >> 8) & 0xff, p != (p as i8 as i16))
                            }
                            2 => {
                                let p = (a as u16 as i16 as i32) * (b as u16 as i16 as i32);
                                let u = p as u32 as u64;
                                (u & 0xffff, (u >> 16) & 0xffff, p != (p as i16 as i32))
                            }
                            4 => {
                                let p = (a as u32 as i32 as i64) * (b as u32 as i32 as i64);
                                let u = p as u64;
                                (u & 0xffff_ffff, u >> 32, p != (u as u32 as i32 as i64))
                            }
                            _ => {
                                let p = (a as i64 as i128) * (b as i64 as i128);
                                let u = p as u128;
                                (u as u64, (u >> 64) as u64, p != (u as u64 as i64 as i128))
                            }
                        }
                    } else {
                        match w {
                            1 => {
                                let p = (a as u8 as u16) * (b as u8 as u16);
                                (p as u64 & 0xff, (p >> 8) as u64, p > 0xff)
                            }
                            2 => {
                                let p = (a as u16 as u32) * (b as u16 as u32);
                                (p as u64 & 0xffff, (p >> 16) as u64, p > 0xffff)
                            }
                            4 => {
                                let p = (a as u32 as u64) * (b as u32 as u64);
                                (p & 0xffff_ffff, p >> 32, p > u32::MAX as u64)
                            }
                            _ => {
                                let p = (a as u128) * (b as u128);
                                (p as u64, (p >> 64) as u64, p > u64::MAX as u128)
                            }
                        }
                    };
                    match w {
                        1 => {
                            self.gpr[0] = (self.gpr[0] & !0xffff)
                                | ((lo & 0xff) | ((hi & 0xff) << 8));
                        }
                        2 => {
                            self.gpr[0] = (self.gpr[0] & !0xffff) | (lo & 0xffff);
                            self.gpr[2] = (self.gpr[2] & !0xffff) | (hi & 0xffff);
                        }
                        4 => {
                            self.gpr[0] = lo & 0xffff_ffff;
                            self.gpr[2] = hi & 0xffff_ffff;
                        }
                        _ => {
                            self.gpr[0] = lo;
                            self.gpr[2] = hi;
                        }
                    }
                    self.set_flags(FL_CF | FL_OF, if over { FL_CF | FL_OF } else { 0 });
                    self.szp_flags(lo, w as u8);
                }
                OP_DIV1 | OP_IDIV1 => {
                    let w = ins.width.max(1);
                    let b = self.read_op(&ins.ops[0], ins)? & mask64(w as usize);
                    if b == 0 {
                        return Err("divide by zero".into());
                    }
                    let overflow = || Err("divide overflow".to_string());
                    match (ins.op == OP_DIV1, w) {
                        (true, 1) => {
                            let num = (self.gpr[0] & 0xffff) as u32;
                            let den = b as u8 as u32;
                            let (q, r) = (num / den, num % den);
                            if q > 0xff {
                                return overflow();
                            }
                            self.gpr[0] = (self.gpr[0] & !0xffff) | (q as u64) | ((r as u64) << 8);
                        }
                        (true, 2) => {
                            let num = (((self.gpr[2] & 0xffff) << 16) | (self.gpr[0] & 0xffff)) as u32;
                            let den = b as u16 as u32;
                            let (q, r) = (num / den, num % den);
                            if q > 0xffff {
                                return overflow();
                            }
                            self.gpr[0] = (self.gpr[0] & !0xffff) | q as u64;
                            self.gpr[2] = (self.gpr[2] & !0xffff) | r as u64;
                        }
                        (true, 4) => {
                            let num = ((self.gpr[2] & 0xffff_ffff) << 32)
                                | (self.gpr[0] & 0xffff_ffff);
                            let den = b as u32 as u64;
                            let (q, r) = (num / den, num % den);
                            if q > u32::MAX as u64 {
                                return overflow();
                            }
                            self.gpr[0] = q;
                            self.gpr[2] = r;
                        }
                        (true, _) => {
                            let num = ((self.gpr[2] as u128) << 64) | self.gpr[0] as u128;
                            let den = b as u128;
                            let (q, r) = (num / den, num % den);
                            if q > u64::MAX as u128 {
                                return overflow();
                            }
                            self.gpr[0] = q as u64;
                            self.gpr[2] = r as u64;
                        }
                        (false, 1) => {
                            let num = (self.gpr[0] & 0xffff) as i16 as i32;
                            let den = b as u8 as i8 as i32;
                            let (q, r) = (num / den, num % den);
                            if q < i8::MIN as i32 || q > i8::MAX as i32 {
                                return overflow();
                            }
                            self.gpr[0] = (self.gpr[0] & !0xffff)
                                | ((q as u8 as u64) | ((r as u8 as u64) << 8));
                        }
                        (false, 2) => {
                            let num = (((((self.gpr[2] & 0xffff) << 16) | (self.gpr[0] & 0xffff)) as u32)
                                as i32) as i64;
                            let den = (b as u16 as i16) as i64;
                            let (q, r) = (num / den, num % den);
                            if q < i16::MIN as i64 || q > i16::MAX as i64 {
                                return overflow();
                            }
                            self.gpr[0] = (self.gpr[0] & !0xffff) | (q as u16 as u64);
                            self.gpr[2] = (self.gpr[2] & !0xffff) | (r as u16 as u64);
                        }
                        (false, 4) => {
                            let num = ((((self.gpr[2] & 0xffff_ffff) << 32)
                                | (self.gpr[0] & 0xffff_ffff)) as i64)
                                as i128;
                            let den = (b as u32 as i32) as i128;
                            let (q, r) = (num / den, num % den);
                            if q < i32::MIN as i128 || q > i32::MAX as i128 {
                                return overflow();
                            }
                            self.gpr[0] = q as u32 as u64;
                            self.gpr[2] = r as u32 as u64;
                        }
                        (false, _) => {
                            let num = (((self.gpr[2] as u128) << 64) | self.gpr[0] as u128)
                                as i128;
                            let den = b as i64 as i128;
                            if num == i128::MIN && den == -1 {
                                return overflow();
                            }
                            let (q, r) = (num / den, num % den);
                            if q < i64::MIN as i128 || q > i64::MAX as i128 {
                                return overflow();
                            }
                            self.gpr[0] = q as u64;
                            self.gpr[2] = r as u64;
                        }
                    }
                }
                OP_SHL | OP_SHR | OP_SAR | OP_ROL | OP_ROR => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    let c = self.read_op(&ins.ops[1], ins)?;
                    let r = self.shift_rotate(ins.op, a, c, ins.width.max(1));
                    self.write_op(&ins.ops[0], ins, r)?;
                }
                OP_BT | OP_BTS | OP_BTR | OP_BTC => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    let bit = self.read_op(&ins.ops[1], ins)?;
                    let w = ins.width.max(1);
                    let bits = w as u32 * 8;
                    let bitpos = if ins.ops[1].kind == 4 {
                        (bit as i64).rem_euclid(bits as i64) as u32
                    } else {
                        (bit as u32) % bits
                    };
                    let v = (a >> bitpos) & 1;
                    self.set_flags(FL_CF, if v != 0 { FL_CF } else { 0 });
                    if ins.op != OP_BT {
                        let mut r = a;
                        if ins.op == OP_BTS {
                            r |= 1u64 << bitpos;
                        } else if ins.op == OP_BTR {
                            r &= !(1u64 << bitpos);
                        } else {
                            r ^= 1u64 << bitpos;
                        }
                        self.write_op(&ins.ops[0], ins, r)?;
                    }
                }
                OP_XADD => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    let b = self.read_op(&ins.ops[1], ins)?;
                    let r = a.wrapping_add(b) & mask64(ins.width as usize);
                    self.write_op(&ins.ops[0], ins, r)?;
                    self.write_op(&ins.ops[1], ins, a)?;
                    self.flags_add(a, b, 0, ins.width.max(1), false);
                }
                OP_CMPXCHG => {
                    let a = self.read_op(&ins.ops[0], ins)?;
                    let b = self.read_op(&ins.ops[1], ins)?;
                    let w = ins.width.max(1);
                    let acc = self.gpr[0] & mask64(w as usize);
                    self.flags_sub(acc, a, 0, w, false);
                    if acc == (a & mask64(w as usize)) {
                        self.write_op(&ins.ops[0], ins, b)?;
                    } else {
                        self.gpr[0] = match w {
                            4 => a & 0xffff_ffff,
                            8 => a,
                            _ => {
                                (self.gpr[0] & !mask64(w as usize)) | (a & mask64(w as usize))
                            }
                        };
                    }
                }
                OP_JMP => {
                    if ins.ops[0].kind == 0 {
                        if ins.target >= 0 {
                            next_idx = Some(ins.target as usize);
                        } else {
                            let slot = (-ins.target - 1) as usize;
                            let kind = self.snap.stubs[slot];
                            if kind == K_THROW {
                                let t = self.handle_throw()?;
                                next_idx = Some(t);
                            } else {
                                self.invoke_stub(kind)?;
                                let ret = self.pop()?;
                                next_idx = Some(self.resolve_target(ret)?.index()?);
                            }
                        }
                    } else {
                        let va = self.read_op(&ins.ops[0], ins)?;
                        match self.resolve_target(va)? {
                            Target::Index(i) => next_idx = Some(i),
                            Target::Stub(k) => {
                                self.invoke_stub(k)?;
                                let ret = self.pop()?;
                                next_idx = Some(self.resolve_target(ret)?.index()?);
                            }
                        }
                    }
                }
                OP_CALL => {
                    if ins.ops[0].kind == 0 {
                        if ins.target >= 0 {
                            let ret_va = IB + self.snap.insns[ins.next.max(0) as usize].rva as u64;
                            self.push(ret_va)?;
                            next_idx = Some(ins.target as usize);
                        } else {
                            let slot = (-ins.target - 1) as usize;
                            let kind = self.snap.stubs[slot];
                            if kind == K_THROW {
                                let t = self.handle_throw()?;
                                next_idx = Some(t);
                            } else {
                                self.invoke_stub(kind)?;
                                next_idx = Some(ins.next.max(0) as usize);
                            }
                        }
                    } else {
                        let va = self.read_op(&ins.ops[0], ins)?;
                        if self.capture_addr != 0 && va == self.capture_addr {
                            if self.gpr[1] != self.capture_obj
                                || self.gpr[8] != self.capture_field2
                            {
                                return Err(format!(
                                    "unexpected derive callback args rcx={:#x} r8={:#x}",
                                    self.gpr[1], self.gpr[8]
                                ));
                            }
                            let rec_ptr = self.gpr[2];
                            let mut rec = [0u8; 28];
                            self.read_bytes(rec_ptr, &mut rec)?;
                            self.captured = Some(rec);
                            return Ok(0);
                        }
                        match self.resolve_target(va)? {
                            Target::Index(i) => {
                                let ret_va = IB + self.snap.insns[ins.next.max(0) as usize].rva as u64;
                                self.push(ret_va)?;
                                next_idx = Some(i);
                            }
                            Target::Stub(k) => {
                                if k == K_THROW {
                                    let t = self.handle_throw()?;
                                    next_idx = Some(t);
                                } else {
                                    self.invoke_stub(k)?;
                                    next_idx = Some(ins.next.max(0) as usize);
                                }
                            }
                        }
                    }
                }
                OP_RET => {
                    let v = self.pop()?;
                    if ins.ops[0].kind == 4 {
                        self.gpr[4] = self.gpr[4].wrapping_add(ins.ops[0].disp as u64);
                    }
                    if v == RETURN_SENTINEL {
                        return Ok(self.gpr[0]);
                    }
                    if v < IB || v >= IB + IMAGE_LEN as u64 {
                        return Err(format!("ret outside image {v:#x} at {:#x}", ins.rva));
                    }
                    let rva = (v - IB) as u32;
                    let ni = self.lookup_index(rva).ok_or_else(|| format!("ret to unlifted {rva:#x}"))?;
                    if ins.rva >= 0x4de174 && ins.rva < 0x4def07 {
                        self.de174 = None;
                    }
                    next_idx = Some(ni);
                }
                OP_JCC => {
                    if ins.ops[0].kind == 0 {
                        if self.cond_true(ins.cond) {
                            next_idx = Some(ins.target as usize);
                        }
                    } else {
                        let va = self.read_op(&ins.ops[0], ins)?;
                        if self.cond_true(ins.cond) {
                            match self.resolve_target(va)? {
                                Target::Index(i) => next_idx = Some(i),
                                Target::Stub(_) => return Err("jcc external".into()),
                            }
                        }
                    }
                }
                OP_CMOV => {
                    let v = self.read_op(&ins.ops[1], ins)?;
                    if self.cond_true(ins.cond) {
                        self.write_op(&ins.ops[0], ins, v)?;
                    }
                }
                OP_SETCC => {
                    let v = if self.cond_true(ins.cond) { 1 } else { 0 };
                    self.write_op(&ins.ops[0], ins, v)?;
                }
                OP_CDQE => {
                    self.gpr[0] = (self.gpr[0] as u32 as i32 as i64) as u64;
                }
                OP_CDQ => {
                    let s = (self.gpr[0] as u32 as i32) >> 31;
                    self.gpr[2] = (s as u32) as u64;
                }
                OP_CQO => {
                    let s = (self.gpr[0] as i64) >> 63;
                    self.gpr[2] = s as u64;
                }
                OP_MOVDQU => {
                    let src = &ins.ops[1];
                    let dst = &ins.ops[0];
                    if src.kind == 2 && dst.kind == 2 {
                        let v = self.xmm_read(src);
                        self.xmm_write(dst, v);
                    } else if src.kind == 3 {
                        let a = self.ea(src, ins)?;
                        let mut b = [0u8; 16];
                        self.read_bytes(a, &mut b)?;
                        self.xmm_write(dst, [u64::from_le_bytes(b[0..8].try_into().unwrap()), u64::from_le_bytes(b[8..16].try_into().unwrap())]);
                    } else if dst.kind == 3 {
                        let a = self.ea(dst, ins)?;
                        let v = self.xmm_read(src);
                        let mut b = [0u8; 16];
                        b[0..8].copy_from_slice(&v[0].to_le_bytes());
                        b[8..16].copy_from_slice(&v[1].to_le_bytes());
                        self.write_bytes(a, &b)?;
                    } else {
                        let v = self.read_op(src, ins)?;
                        self.write_op(dst, ins, v)?;
                    }
                }
                OP_MOVQ => {
                    let s = &ins.ops[1];
                    let d = &ins.ops[0];
                    if s.kind == 2 && d.kind == 2 {
                        let v = [self.xmm_read(s)[0], 0];
                        self.xmm_write(d, v);
                    } else if s.kind == 2 && d.kind != 2 {
                        let v = self.xmm_read(s)[0];
                        self.write_op(d, ins, v)?;
                    } else if d.kind == 2 {
                        let v = self.read_op(s, ins)?;
                        self.xmm_write(d, [v, 0]);
                    } else {
                        let v = self.read_op(s, ins)?;
                        self.write_op(d, ins, v)?;
                    }
                }
                OP_MOVD => {
                    let s = &ins.ops[1];
                    let d = &ins.ops[0];
                    if d.kind == 2 {
                        let v = self.read_op(s, ins)? & 0xffff_ffff;
                        self.xmm_write(d, [v, 0]);
                    } else {
                        let v = self.xmm_read(s)[0] & 0xffff_ffff;
                        self.write_op(d, ins, v)?;
                    }
                }
                OP_MOVSS => {
                    let s = &ins.ops[1];
                    let d = &ins.ops[0];
                    if d.kind == 2 {
                        if s.kind == 2 {
                            let src = self.xmm_read(s)[0] & 0xffff_ffff;
                            let old = self.xmm_read(d);
                            self.xmm_write(
                                d,
                                [(old[0] & 0xffff_ffff_0000_0000) | src, old[1]],
                            );
                        } else {
                            let low = self.read_op(s, ins)? & 0xffff_ffff;
                            self.xmm_write(d, [low, 0]);
                        }
                    } else {
                        let low = self.xmm_read(s)[0] & 0xffff_ffff;
                        self.write_op(d, ins, low)?;
                    }
                }
                OP_MOVSD => {
                    let s = &ins.ops[1];
                    let d = &ins.ops[0];
                    if d.kind == 2 {
                        let low = if s.kind == 2 { self.xmm_read(s)[0] } else { self.read_op(s, ins)? };
                        let old = self.xmm_read(d);
                        if s.kind == 2 {
                            self.xmm_write(d, [low, old[1]]);
                        } else {
                            self.xmm_write(d, [low, 0]);
                        }
                    } else {
                        let low = self.xmm_read(s)[0];
                        self.write_op(d, ins, low)?;
                    }
                }
                OP_XORPS => {
                    if ins.ops[0].kind != 2 {
                        return Err("xorps destination is not an xmm register".into());
                    }
                    let a = self.xmm_read(&ins.ops[0]);
                    let b = self.xmm_operand(&ins.ops[1], ins)?;
                    self.xmm_write(&ins.ops[0], [a[0] ^ b[0], a[1] ^ b[1]]);
                }
                OP_PSRLDQ => {
                    let v = self.xmm_read(&ins.ops[0]);
                    let mut b = [0u8; 16];
                    b[0..8].copy_from_slice(&v[0].to_le_bytes());
                    b[8..16].copy_from_slice(&v[1].to_le_bytes());
                    let sh = ins.ops[1].disp as usize;
                    let mut o = [0u8; 16];
                    if sh < 16 {
                        o[..16 - sh].copy_from_slice(&b[sh..]);
                    }
                    self.xmm_write(&ins.ops[0], [u64::from_le_bytes(o[0..8].try_into().unwrap()), u64::from_le_bytes(o[8..16].try_into().unwrap())]);
                }
                OP_ADDSS | OP_SUBSS | OP_MULSS | OP_DIVSS | OP_MINSS | OP_MAXSS => {
                    let a = f32::from_bits(self.xmm_read(&ins.ops[0])[0] as u32);
                    let b = if ins.ops[1].kind == 2 { f32::from_bits(self.xmm_read(&ins.ops[1])[0] as u32) } else { f32::from_bits(self.read_op(&ins.ops[1], ins)? as u32) };
                    let r = match ins.op {
                        OP_ADDSS => a + b,
                        OP_SUBSS => a - b,
                        OP_MULSS => a * b,
                        OP_DIVSS => a / b,
                        OP_MINSS => if a < b { a } else { b },
                        OP_MAXSS => if a > b { a } else { b },
                        _ => a,
                    };
                    let old = self.xmm_read(&ins.ops[0]);
                    self.xmm_write(&ins.ops[0], [(old[0] & !0xffff_ffff) | r.to_bits() as u64, old[1]]);
                }
                OP_COMISS => {
                    let a = f32::from_bits(self.xmm_read(&ins.ops[0])[0] as u32);
                    let b = if ins.ops[1].kind == 2 { f32::from_bits(self.xmm_read(&ins.ops[1])[0] as u32) } else { f32::from_bits(self.read_op(&ins.ops[1], ins)? as u32) };
                    self.set_flags(FL_CF | FL_PF | FL_ZF | FL_OF | FL_SF | FL_AF, 0);
                    if a.is_nan() || b.is_nan() {
                        self.set_flags(FL_CF | FL_PF | FL_ZF, FL_CF | FL_PF | FL_ZF);
                    } else if a > b {
                    } else if a < b {
                        self.set_flags(FL_CF, FL_CF);
                    } else {
                        self.set_flags(FL_ZF, FL_ZF);
                    }
                }
                OP_CVTSI2SS => {
                    let v = self.read_op(&ins.ops[1], ins)?;
                    let w = ins.ops[1].width.max(1);
                    let f = if ins.ops[1].kind == 2 { 0.0 } else if w <= 4 { sign_extend(v, 4) as f32 } else { v as i64 as f32 };
                    let old = self.xmm_read(&ins.ops[0]);
                    self.xmm_write(&ins.ops[0], [(old[0] & !0xffff_ffff) | f.to_bits() as u64, old[1]]);
                }
                OP_CVTDQ2PS => {
                    let src = if ins.ops[1].kind == 2 { self.xmm_read(&ins.ops[1]) } else { let a = self.ea(&ins.ops[1], ins)?; let mut b = [0u8; 16]; self.read_bytes(a, &mut b)?; [u64::from_le_bytes(b[0..8].try_into().unwrap()), u64::from_le_bytes(b[8..16].try_into().unwrap())] };
                    let mut out = [0u8; 16];
                    for i in 0..4 {
                        let word = if i < 2 { (src[0] >> (i * 32)) as u32 } else { (src[1] >> ((i - 2) * 32)) as u32 };
                        let f = (word as i32) as f32;
                        out[i * 4..i * 4 + 4].copy_from_slice(&f.to_bits().to_le_bytes());
                    }
                    self.xmm_write(&ins.ops[0], [u64::from_le_bytes(out[0..8].try_into().unwrap()), u64::from_le_bytes(out[8..16].try_into().unwrap())]);
                }
                OP_CVTTSS2SI => {
                    let f = if ins.ops[1].kind == 2 {
                        f32::from_bits(self.xmm_read(&ins.ops[1])[0] as u32)
                    } else {
                        f32::from_bits(self.read_op(&ins.ops[1], ins)? as u32)
                    };
                    let t = f.trunc();
                    let w = ins.ops[0].width.max(1);
                    let v = if !t.is_finite() {
                        if w <= 4 { 0x8000_0000 } else { 0x8000_0000_0000_0000 }
                    } else if w <= 4 {
                        if t < i32::MIN as f32 || t >= 2147483648.0 {
                            0x8000_0000
                        } else {
                            (t as i32 as u32) as u64
                        }
                    } else if t < i64::MIN as f32 || t >= i64::MAX as f32 {
                        0x8000_0000_0000_0000
                    } else {
                        t as i64 as u64
                    };
                    self.write_op(&ins.ops[0], ins, v)?;
                }
                OP_STC => self.set_flags(FL_CF, FL_CF),
                OP_CLC => self.set_flags(FL_CF, 0),
                OP_CMC => self.set_flags(FL_CF, if self.rflags & FL_CF != 0 { 0 } else { FL_CF }),
                OP_CLD => self.set_flags(FL_DF, 0),
                OP_STD => self.set_flags(FL_DF, FL_DF),
                OP_SAHF => {
                    let ah = (self.gpr[0] >> 8) as u8;
                    let f = ((ah as u64) & 0xd5) | 0x2;
                    self.rflags = (self.rflags & !0xd5) | f;
                }
                OP_LAHF => {
                    let f = (self.rflags as u8 & 0xd5) | 0x2;
                    self.gpr[0] = (self.gpr[0] & !0xff00) | ((f as u64) << 8);
                }
                OP_REP_MOVSB | OP_REP_MOVSQ | OP_REP_STOSB | OP_REP_STOSD | OP_REP_STOSQ | OP_REP_SCASB | OP_REP_SCASQ => {
                    let step = if self.rflags & FL_DF != 0 { -1i64 } else { 1 };
                    let w = ins.width.max(1) as usize;
                    let mut count = self.gpr[1];
                    while count > 0 {
                        match ins.op {
                            OP_REP_STOSB | OP_REP_STOSD | OP_REP_STOSQ => {
                                let v = self.gpr[0] & mask64(w);
                                self.write_u(self.gpr[7], v, w as u8)?;
                                self.gpr[7] = self.gpr[7].wrapping_add((step * w as i64) as u64);
                            }
                            OP_REP_MOVSB | OP_REP_MOVSQ => {
                                let v = self.read_u(self.gpr[6], w as u8)?;
                                self.write_u(self.gpr[7], v, w as u8)?;
                                self.gpr[6] = self.gpr[6].wrapping_add((step * w as i64) as u64);
                                self.gpr[7] = self.gpr[7].wrapping_add((step * w as i64) as u64);
                            }
                            OP_REP_SCASB | OP_REP_SCASQ => {
                                let a = self.gpr[0] & mask64(w);
                                let b = self.read_u(self.gpr[7], w as u8)?;
                                self.flags_sub(a, b, 0, w as u8, false);
                                self.gpr[7] = self.gpr[7].wrapping_add((step * w as i64) as u64);
                                count -= 1;
                                self.gpr[1] = count;
                                if !self.cond_true(4) {
                                    break;
                                }
                                continue;
                            }
                            _ => {}
                        }
                        count -= 1;
                        self.gpr[1] = count;
                    }
                }
                OP_RDTSC => {
                    self.rdt += 1;
                    self.gpr[0] = self.rdt & 0xffff_ffff;
                    self.gpr[2] = self.rdt >> 32;
                }
                _ => return Err(format!("unhandled op {} at {:#x}", ins.op, ins.rva)),
            }
            idx = if let Some(ni) = next_idx {
                ni
            } else {
                if ins.next < 0 {
                    return Err(format!("fell off code at {:#x}", ins.rva));
                }
                ins.next as usize
            };
        }
    }

    fn invoke(&mut self, rva: u32, args: &[u64]) -> Result<u64, String> {
        self.gpr = [0; 16];
        self.xmm = [[0; 2]; 16];
        self.rflags = 0x202;
        let top = (STACK_BASE + STACK_SIZE as u64 - 0x1000) & !0xf;
        let rsp = top - 0x28;
        self.gpr[4] = rsp;
        self.write_u(rsp, RETURN_SENTINEL, 8)?;
        let arg_regs = [1usize, 2, 8, 9];
        for (i, &a) in args.iter().enumerate() {
            if i < 4 {
                self.gpr[arg_regs[i]] = a;
            }
        }
        let idx = self.lookup_index(rva).ok_or_else(|| format!("missing entry {rva:#x}"))?;
        self.run_from(idx)
    }
}

impl Target {
    fn index(self) -> Result<usize, String> {
        match self {
            Target::Index(i) => Ok(i),
            Target::Stub(_) => Err("expected code target".into()),
        }
    }
}

const MAX_STUB_TRANSFER: u64 = 64 * 1024 * 1024;

fn bounded_len(n: u64) -> Result<usize, String> {
    if n > MAX_STUB_TRANSFER {
        return Err("stub allocation too large".into());
    }
    Ok(n as usize)
}

fn parity(v: u8) -> bool {
    (v.count_ones() & 1) == 0
}

fn mask64(width: usize) -> u64 {
    match width {
        1 => 0xff,
        2 => 0xffff,
        4 => 0xffff_ffff,
        _ => u64::MAX,
    }
}

fn signbit(width: u8) -> u64 {
    1u64 << (width as u32 * 8 - 1)
}

fn sign_extend(v: u64, width: u8) -> i64 {
    match width {
        1 => v as u8 as i8 as i64,
        2 => v as u16 as i16 as i64,
        4 => v as u32 as i32 as i64,
        _ => v as i64,
    }
}

impl WinVm {
    fn reuse_derive(&mut self, field1: &[u8; 16], field2: &[u8; 4]) -> Result<[u8; 28], String> {
        let fake = DATA_BASE + 0x10000;
        let f1 = DATA_BASE + 0x18000;
        let f2 = DATA_BASE + 0x18040;
        let mut obj = vec![0u8; 0x200];
        let cb_va: u64 = 0xdeadbeef;
        obj[0x28..0x30].copy_from_slice(&cb_va.to_le_bytes());
        self.write_bytes(fake, &obj)?;
        self.write_bytes(f1, field1)?;
        self.write_bytes(f2, field2)?;
        self.capture_addr = cb_va;
        self.capture_obj = fake + 0x10;
        self.capture_field2 = f2;
        self.invoke(0x4e1f4c, &[fake, f1, f2, 0])?;
        self.captured
            .ok_or_else(|| "derive callback was not invoked".to_string())
    }

    fn reuse_init(&mut self, record: &[u8; 28]) -> Result<[u8; 0x2e8], String> {
        let state_va = DATA_BASE + 0x10000;
        let rec_va = DATA_BASE + 0x10300;
        let out4_va = DATA_BASE + 0x10400;
        self.write_bytes(state_va, &[0u8; 0x2e8])?;
        self.write_bytes(rec_va, record)?;
        self.write_bytes(out4_va, &[0u8; 4])?;
        self.invoke(0xe6bc10, &[state_va, rec_va, out4_va])?;
        let mut st = [0u8; 0x2e8];
        self.read_bytes(state_va, &mut st)?;
        Ok(st)
    }

    fn reuse_seek(&mut self, state: &mut [u8; 0x2e8], block: u64) -> Result<(), String> {
        if block > u32::MAX as u64 {
            return Err("PlayPlay block index is out of range".into());
        }
        let state_va = DATA_BASE + 0x10000;
        self.write_bytes(state_va, state)?;
        self.invoke(0xe6bd44, &[state_va, block])?;
        self.read_bytes(state_va, state)?;
        Ok(())
    }

    fn reuse_reseed(&mut self, state: &mut [u8; 0x2e8]) -> Result<(), String> {
        let state_va = DATA_BASE + 0x10000;
        self.write_bytes(state_va, state)?;
        self.invoke(0xe6baf4, &[state_va, state_va])?;
        self.read_bytes(state_va, state)?;
        Ok(())
    }
}

fn with_vm<T>(f: impl FnOnce(&mut WinVm) -> Result<T, String>) -> Result<T, String> {
    static VM_POOL: Mutex<Option<WinVm>> = Mutex::new(None);
    let mut slot = VM_POOL.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        let mut vm = WinVm::new()?;
        vm.enable_reuse();
        *slot = Some(vm);
    }
    let vm = slot.as_mut().unwrap();
    // Also restores state if a previous call unwound mid-operation.
    vm.reset_reuse();
    let result = f(vm);
    vm.reset_reuse();
    result
}

pub(crate) fn derive_record(field1: &[u8; 16], field2: &[u8; 4]) -> Result<[u8; 28], String> {
    with_vm(|vm| vm.reuse_derive(field1, field2))
}

pub(crate) fn init_state(record: &[u8; 28]) -> Result<[u8; 0x2e8], String> {
    with_vm(|vm| vm.reuse_init(record))
}

pub(crate) fn seek_state(state: &mut [u8; 0x2e8], block: u64) -> Result<(), String> {
    with_vm(|vm| vm.reuse_seek(state, block))
}

pub(crate) fn reseed_state(state: &mut [u8; 0x2e8]) -> Result<(), String> {
    with_vm(|vm| vm.reuse_reseed(state))
}


