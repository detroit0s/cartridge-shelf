//! Save states: every piece of a core's state written out as plain little-endian bytes, and read
//! back in place. Each core lists its fields once with [`snap_struct!`]; fixed data (the ROM, the
//! BIOS, lookup tables, diagnostics) is simply left out of the list.
//!
//! A state starts with a header: `CSS1`, the core's tag (`GB`, `NES`, `GBA`, `NDS`) and the core's
//! own format version, then the fields in order. Loading checks the header and refuses a state that
//! ends early or leaves bytes over, so an older or foreign state never half-loads.

use crate::prelude::*;

pub struct Reader<'a> { d: &'a [u8], pos: usize }

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8]) -> Reader<'a> { Reader { d, pos: 0 } }
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8], ()> {
        let s = self.d.get(self.pos..self.pos + n).ok_or(())?;
        self.pos += n;
        Ok(s)
    }
    pub fn done(&self) -> bool { self.pos == self.d.len() }
}

pub trait Snap {
    fn save(&self, out: &mut Vec<u8>);
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()>;
}

macro_rules! snap_num {
    ($($t:ty),*) => { $(
        impl Snap for $t {
            fn save(&self, out: &mut Vec<u8>) { out.extend_from_slice(&self.to_le_bytes()); }
            fn load(&mut self, inp: &mut Reader) -> Result<(), ()> {
                let b = inp.bytes(core::mem::size_of::<$t>())?;
                *self = <$t>::from_le_bytes(b.try_into().map_err(|_| ())?);
                Ok(())
            }
        }
    )* };
}
snap_num!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

impl Snap for bool {
    fn save(&self, out: &mut Vec<u8>) { out.push(*self as u8); }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> { *self = inp.bytes(1)?[0] != 0; Ok(()) }
}
impl Snap for usize {
    fn save(&self, out: &mut Vec<u8>) { (*self as u64).save(out); }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> { let mut v = 0u64; v.load(inp)?; *self = v as usize; Ok(()) }
}
impl<T: Snap, const N: usize> Snap for [T; N] {
    fn save(&self, out: &mut Vec<u8>) { for x in self { x.save(out); } }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> { for x in self { x.load(inp)?; } Ok(()) }
}
/// A vector keeps its length: saved as the count and then the items, loaded by replacing the contents.
impl<T: Snap + Default> Snap for Vec<T> {
    fn save(&self, out: &mut Vec<u8>) { (self.len() as u32).save(out); for x in self { x.save(out); } }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> {
        let mut n = 0u32; n.load(inp)?;
        if n as usize > 64 << 20 { return Err(()); }
        self.clear();
        for _ in 0..n { let mut x = T::default(); x.load(inp)?; self.push(x); }
        Ok(())
    }
}
impl<T: Snap + Default> Snap for VecDeque<T> {
    fn save(&self, out: &mut Vec<u8>) { (self.len() as u32).save(out); for x in self { x.save(out); } }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> {
        let mut n = 0u32; n.load(inp)?;
        if n as usize > 64 << 20 { return Err(()); }
        self.clear();
        for _ in 0..n { let mut x = T::default(); x.load(inp)?; self.push_back(x); }
        Ok(())
    }
}
impl<T: Snap + Default> Snap for Option<T> {
    fn save(&self, out: &mut Vec<u8>) { match self { Some(x) => { out.push(1); x.save(out); } None => out.push(0) } }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> {
        if inp.bytes(1)?[0] == 0 { *self = None; } else { let mut x = T::default(); x.load(inp)?; *self = Some(x); }
        Ok(())
    }
}
impl<T: Snap> Snap for Box<T> {
    fn save(&self, out: &mut Vec<u8>) { (**self).save(out); }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> { (**self).load(inp) }
}
impl<A: Snap, B: Snap, C: Snap> Snap for (A, B, C) {
    fn save(&self, out: &mut Vec<u8>) { self.0.save(out); self.1.save(out); self.2.save(out); }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> { self.0.load(inp)?; self.1.load(inp)?; self.2.load(inp) }
}
impl<A: Snap, B: Snap, C: Snap, D: Snap> Snap for (A, B, C, D) {
    fn save(&self, out: &mut Vec<u8>) { self.0.save(out); self.1.save(out); self.2.save(out); self.3.save(out); }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> { self.0.load(inp)?; self.1.load(inp)?; self.2.load(inp)?; self.3.load(inp) }
}
impl<A: Snap, B: Snap> Snap for (A, B) {
    fn save(&self, out: &mut Vec<u8>) { self.0.save(out); self.1.save(out); }
    fn load(&mut self, inp: &mut Reader) -> Result<(), ()> { self.0.load(inp)?; self.1.load(inp) }
}

/// Implements [`Snap`] for a struct from the list of fields that are state.
#[macro_export]
macro_rules! snap_struct {
    ($t:ty { $($f:ident),* $(,)? }) => {
        impl $crate::state::Snap for $t {
            fn save(&self, out: &mut $crate::prelude::Vec<u8>) { $( $crate::state::Snap::save(&self.$f, out); )* }
            fn load(&mut self, inp: &mut $crate::state::Reader) -> Result<(), ()> { $( $crate::state::Snap::load(&mut self.$f, inp)?; )* Ok(()) }
        }
    };
}
/// Saves or loads a list of fields inside a hand-written impl: `snap_fields!(save self, out: a, b)`.
#[macro_export]
macro_rules! snap_fields {
    (save $s:ident, $out:ident : $($f:ident),* $(,)?) => { $( $crate::state::Snap::save(&$s.$f, $out); )* };
    (load $s:ident, $inp:ident : $($f:ident),* $(,)?) => { $( $crate::state::Snap::load(&mut $s.$f, $inp)?; )* };
}
/// Implements [`Snap`] for a plain enum (no data) as one byte.
#[macro_export]
macro_rules! snap_enum {
    ($t:ty { $($v:ident),* $(,)? }) => {
        impl $crate::state::Snap for $t {
            fn save(&self, out: &mut $crate::prelude::Vec<u8>) {
                let all = [$(<$t>::$v),*];
                out.push(all.iter().position(|x| x == self).unwrap_or(0) as u8);
            }
            fn load(&mut self, inp: &mut $crate::state::Reader) -> Result<(), ()> {
                let all = [$(<$t>::$v),*];
                *self = *all.get(inp.bytes(1)?[0] as usize).ok_or(())?;
                Ok(())
            }
        }
    };
}

pub const MAGIC: &[u8; 4] = b"CSS1";

/// The whole state of a core: header + fields.
pub fn save_all<T: Snap>(tag: &str, version: u16, core: &T) -> Vec<u8> {
    let mut v = Vec::with_capacity(256 << 10);
    v.extend_from_slice(MAGIC);
    v.push(tag.len() as u8);
    v.extend_from_slice(tag.as_bytes());
    version.save(&mut v);
    core.save(&mut v);
    v
}

/// Loads a state made by [`save_all`] with the same tag and version. On an error the core is left
/// partly changed: callers keep their own copy (a fresh `save_all`) to roll back to.
pub fn load_all<T: Snap>(tag: &str, version: u16, core: &mut T, data: &[u8]) -> Result<(), ()> {
    let mut r = Reader::new(data);
    if r.bytes(4)? != MAGIC { return Err(()); }
    let n = r.bytes(1)?[0] as usize;
    if r.bytes(n)? != tag.as_bytes() { return Err(()); }
    let mut v = 0u16; v.load(&mut r)?;
    if v != version { return Err(()); }
    core.load(&mut r)?;
    if !r.done() { return Err(()); }
    Ok(())
}
