// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! An ELF reader for one translation (spec 0543 S7): an executable's virtual
//! addresses to file offsets, and back. It knows nothing of descriptors;
//! scanning is unchanged (bytes in, ranges out), and no origin gains an
//! ELF layer (0543 N8).
//!
//! Parsed by hand on the ELF specification's layout: the file header, the
//! program header table (its `PT_LOAD` segments), the section header table
//! and its string table. ELF32 and ELF64, little and big endian.

use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;

const PT_LOAD: u32 = 1;
const SHT_NULL: u32 = 0;
const SHT_NOBITS: u32 = 8;
/// `e_shstrndx`'s escape: the index is in section 0's `sh_link`.
const SHN_XINDEX: u32 = 0xffff;
/// `e_phnum`'s escape: the count is in section 0's `sh_info`.
const PN_XNUM: u64 = 0xffff;

/// A loadable segment (`PT_LOAD`): where its bytes are in the file, and
/// where they are loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub vaddr: u64,
    pub offset: u64,
    /// The bytes in the file (`p_filesz`).
    pub file_size: u64,
    /// The bytes in memory (`p_memsz`); past `file_size`, zeros (`.bss`).
    pub mem_size: u64,
}

/// A section that has bytes in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub addr: u64,
    pub offset: u64,
    pub size: u64,
}

/// An executable's segments and sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elf {
    segments: Vec<Segment>,
    sections: Vec<Section>,
}

/// A file starting as an ELF whose tables can't be read: which table, and
/// why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed {
    pub table: &'static str,
    pub why: String,
}

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed ELF {}: {}", self.table, self.why)
    }
}

impl std::error::Error for Malformed {}

/// [`Elf::read`]'s failure: the file, or its contents.
#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    Malformed(Malformed),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Io(e) => write!(f, "{e}"),
            ReadError::Malformed(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<Malformed> for ReadError {
    fn from(m: Malformed) -> Self {
        ReadError::Malformed(m)
    }
}

/// Why an address range can't be mapped to the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unmapped {
    /// No `PT_LOAD` segment holds the address.
    NoSegment { vaddr: u64 },
    /// The address is in a segment, past the bytes the file holds (`.bss`).
    NotInFile { vaddr: u64, segment: Segment },
    /// The range starts in the segment's file bytes and runs past them.
    PastSegmentEnd {
        vaddr: u64,
        len: u64,
        segment: Segment,
    },
}

impl fmt::Display for Unmapped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unmapped::NoSegment { vaddr } => {
                write!(f, "no loadable segment holds address {vaddr:#x}")
            }
            Unmapped::NotInFile { vaddr, segment } => write!(
                f,
                "address {vaddr:#x} is past the file bytes of the segment at {:#x} \
                 ({:#x} bytes in the file, {:#x} in memory): zeros, not in the file",
                segment.vaddr, segment.file_size, segment.mem_size
            ),
            Unmapped::PastSegmentEnd {
                vaddr,
                len,
                segment,
            } => write!(
                f,
                "{len:#x} bytes at {vaddr:#x} run past the file bytes of the segment at \
                 {:#x}, which end at {:#x}",
                segment.vaddr,
                segment.vaddr + segment.file_size
            ),
        }
    }
}

impl std::error::Error for Unmapped {}

/// Where a file range is, for display (0543 N9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place<'a> {
    /// The section holding the range's start, if any.
    pub section: Option<&'a str>,
    /// The address the range's start is loaded at, if a segment loads it.
    pub vaddr: Option<u64>,
}

impl Elf {
    /// Parses `data`. `Ok(None)`: not an ELF.
    pub fn parse(data: &[u8]) -> Result<Option<Elf>, Malformed> {
        let mut source = |table: &'static str, at: u64, len: u64| -> Result<Vec<u8>, ReadError> {
            let end = at.checked_add(len).filter(|&e| e <= data.len() as u64);
            match end {
                Some(end) => Ok(data[at as usize..end as usize].to_vec()),
                None => Err(truncated(table, at, len, data.len() as u64).into()),
            }
        };
        match parse_with(data.len() as u64, &mut source) {
            Ok(elf) => Ok(elf),
            Err(ReadError::Malformed(m)) => Err(m),
            Err(ReadError::Io(e)) => unreachable!("a slice has no I/O: {e}"),
        }
    }

    /// Reads the headers and tables of `file` only, so a large executable is
    /// not read whole. `Ok(None)`: not an ELF.
    pub fn read(file: &mut (impl Read + Seek)) -> Result<Option<Elf>, ReadError> {
        let size = file.seek(SeekFrom::End(0)).map_err(ReadError::Io)?;
        let mut source = |table: &'static str, at: u64, len: u64| -> Result<Vec<u8>, ReadError> {
            if at.checked_add(len).is_none_or(|end| end > size) {
                return Err(truncated(table, at, len, size).into());
            }
            file.seek(SeekFrom::Start(at)).map_err(ReadError::Io)?;
            let mut buf = vec![0; len as usize];
            file.read_exact(&mut buf).map_err(ReadError::Io)?;
            Ok(buf)
        };
        parse_with(size, &mut source)
    }

    /// The loadable segments, in the program header table's order.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// The sections with bytes in the file, in the section table's order.
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// The loadable segment holding `vaddr` in memory, the first one if
    /// several do.
    pub fn segment_at(&self, vaddr: u64) -> Option<&Segment> {
        self.segments
            .iter()
            .find(|s| vaddr >= s.vaddr && vaddr - s.vaddr < s.mem_size)
    }

    /// The file range holding the `len` bytes loaded at `vaddr`:
    /// `offset = vaddr − p_vaddr + p_offset` in the segment holding `vaddr`.
    pub fn file_range(&self, vaddr: u64, len: u64) -> Result<Range<u64>, Unmapped> {
        let segment = *self
            .segment_at(vaddr)
            .ok_or(Unmapped::NoSegment { vaddr })?;
        let into = vaddr - segment.vaddr;
        if into >= segment.file_size {
            return Err(Unmapped::NotInFile { vaddr, segment });
        }
        if len > segment.file_size - into {
            return Err(Unmapped::PastSegmentEnd {
                vaddr,
                len,
                segment,
            });
        }
        let start = segment.offset + into;
        Ok(start..start + len)
    }

    /// The section and address of a file range's start.
    pub fn place(&self, range: Range<u64>) -> Place<'_> {
        let at = range.start;
        let vaddr = self
            .segments
            .iter()
            .find(|s| at >= s.offset && at - s.offset < s.file_size)
            .map(|s| at - s.offset + s.vaddr);
        let section = self
            .sections
            .iter()
            .find(|s| at >= s.offset && at - s.offset < s.size)
            .map(|s| s.name.as_str());
        Place { section, vaddr }
    }
}

fn truncated(table: &'static str, at: u64, len: u64, size: u64) -> Malformed {
    Malformed {
        table,
        why: format!("{len} bytes at offset {at} run past the end of the file ({size} bytes)"),
    }
}

/// Reads fields of one class and byte order.
#[derive(Clone, Copy)]
struct Layout {
    wide: bool,
    big: bool,
}

impl Layout {
    fn u16(self, b: &[u8], at: usize) -> u64 {
        let v = [b[at], b[at + 1]];
        u64::from(if self.big {
            u16::from_be_bytes(v)
        } else {
            u16::from_le_bytes(v)
        })
    }

    fn u32(self, b: &[u8], at: usize) -> u64 {
        let v = b[at..at + 4].try_into().expect("4 bytes");
        u64::from(if self.big {
            u32::from_be_bytes(v)
        } else {
            u32::from_le_bytes(v)
        })
    }

    fn u64(self, b: &[u8], at: usize) -> u64 {
        let v = b[at..at + 8].try_into().expect("8 bytes");
        if self.big {
            u64::from_be_bytes(v)
        } else {
            u64::from_le_bytes(v)
        }
    }

    fn header_size(self) -> u64 {
        if self.wide {
            64
        } else {
            52
        }
    }

    fn phent_min(self) -> u64 {
        if self.wide {
            56
        } else {
            32
        }
    }

    fn shent_min(self) -> u64 {
        if self.wide {
            64
        } else {
            40
        }
    }
}

/// One program header's fields.
fn program_header(l: Layout, b: &[u8]) -> (u32, Segment) {
    let kind = l.u32(b, 0) as u32;
    let segment = if l.wide {
        Segment {
            offset: l.u64(b, 8),
            vaddr: l.u64(b, 16),
            file_size: l.u64(b, 32),
            mem_size: l.u64(b, 40),
        }
    } else {
        Segment {
            offset: l.u32(b, 4),
            vaddr: l.u32(b, 8),
            file_size: l.u32(b, 16),
            mem_size: l.u32(b, 20),
        }
    };
    (kind, segment)
}

/// One section header's fields: name index, type, address, offset, size,
/// link, info.
struct RawSection {
    name: u64,
    kind: u32,
    addr: u64,
    offset: u64,
    size: u64,
    link: u64,
    info: u64,
}

fn section_header(l: Layout, b: &[u8]) -> RawSection {
    if l.wide {
        RawSection {
            name: l.u32(b, 0),
            kind: l.u32(b, 4) as u32,
            addr: l.u64(b, 16),
            offset: l.u64(b, 24),
            size: l.u64(b, 32),
            link: l.u32(b, 40),
            info: l.u32(b, 44),
        }
    } else {
        RawSection {
            name: l.u32(b, 0),
            kind: l.u32(b, 4) as u32,
            addr: l.u32(b, 12),
            offset: l.u32(b, 16),
            size: l.u32(b, 20),
            link: l.u32(b, 24),
            info: l.u32(b, 28),
        }
    }
}

type Source<'s> = dyn FnMut(&'static str, u64, u64) -> Result<Vec<u8>, ReadError> + 's;

fn parse_with(size: u64, fetch: &mut Source<'_>) -> Result<Option<Elf>, ReadError> {
    if size < 16 {
        return Ok(None);
    }
    let ident = fetch("identification", 0, 16)?;
    if ident[..4] != *b"\x7fELF" {
        return Ok(None);
    }
    let wide = match ident[4] {
        1 => false,
        2 => true,
        c => {
            return Err(Malformed {
                table: "file header",
                why: format!("unknown class {c}"),
            }
            .into())
        }
    };
    let big = match ident[5] {
        1 => false,
        2 => true,
        d => {
            return Err(Malformed {
                table: "file header",
                why: format!("unknown byte order {d}"),
            }
            .into())
        }
    };
    let l = Layout { wide, big };
    let h = fetch("file header", 0, l.header_size())?;
    let (phoff, shoff, fields) = if wide {
        (l.u64(&h, 32), l.u64(&h, 40), 54)
    } else {
        (l.u32(&h, 28), l.u32(&h, 32), 42)
    };
    let phentsize = l.u16(&h, fields);
    let mut phnum = l.u16(&h, fields + 2);
    let shentsize = l.u16(&h, fields + 4);
    let mut shnum = l.u16(&h, fields + 6);
    let mut shstrndx = l.u16(&h, fields + 8);

    // Section 0 holds the counts that don't fit the file header.
    if shoff != 0 {
        if shentsize < l.shent_min() {
            return Err(Malformed {
                table: "section header table",
                why: format!("entries of {shentsize} bytes, under {}", l.shent_min()),
            }
            .into());
        }
        let zero = section_header(l, &fetch("section header table", shoff, shentsize)?);
        if shnum == 0 {
            shnum = zero.size;
        }
        if shstrndx == u64::from(SHN_XINDEX) {
            shstrndx = zero.link;
        }
        if phnum == PN_XNUM {
            phnum = zero.info;
        }
    } else {
        shnum = 0;
    }

    let mut segments = Vec::new();
    if phnum > 0 {
        if phentsize < l.phent_min() {
            return Err(Malformed {
                table: "program header table",
                why: format!("entries of {phentsize} bytes, under {}", l.phent_min()),
            }
            .into());
        }
        let table = fetch(
            "program header table",
            phoff,
            table_len(phnum, phentsize, size, "program header table")?,
        )?;
        for entry in table.chunks_exact(phentsize as usize) {
            let (kind, segment) = program_header(l, entry);
            if kind == PT_LOAD {
                segments.push(segment);
            }
        }
    }

    let mut sections = Vec::new();
    if shnum > 0 {
        let table = fetch(
            "section header table",
            shoff,
            table_len(shnum, shentsize, size, "section header table")?,
        )?;
        let raw: Vec<RawSection> = table
            .chunks_exact(shentsize as usize)
            .map(|e| section_header(l, e))
            .collect();
        let names = match raw.get(shstrndx as usize) {
            Some(s) if shstrndx != 0 && s.kind != SHT_NOBITS => {
                fetch("section name table", s.offset, s.size)?
            }
            _ => Vec::new(),
        };
        for s in raw {
            if s.kind == SHT_NULL || s.kind == SHT_NOBITS || s.size == 0 {
                continue;
            }
            let name = names
                .get(s.name as usize..)
                .and_then(|rest| rest.split(|&b| b == 0).next())
                .map(|n| String::from_utf8_lossy(n).into_owned())
                .unwrap_or_default();
            sections.push(Section {
                name,
                addr: s.addr,
                offset: s.offset,
                size: s.size,
            });
        }
    }

    Ok(Some(Elf { segments, sections }))
}

/// A table's length, refused when it can't fit in the file.
fn table_len(count: u64, entry: u64, size: u64, table: &'static str) -> Result<u64, Malformed> {
    count
        .checked_mul(entry)
        .filter(|&n| n <= size)
        .ok_or_else(|| Malformed {
            table,
            why: format!("{count} entries of {entry} bytes don't fit in the file ({size} bytes)"),
        })
}
