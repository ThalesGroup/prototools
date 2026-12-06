// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `fdp_scan::elf` (spec 0543 S7, test plan 9 and 10), on ELF files built
//! here, field by field from the ELF specification's layout.

use std::io::Cursor;

use fdp_scan::elf::{Elf, Segment, Unmapped};

#[derive(Clone, Copy)]
struct Shape {
    wide: bool,
    big: bool,
}

const SHAPES: [Shape; 4] = [
    Shape {
        wide: true,
        big: false,
    },
    Shape {
        wide: true,
        big: true,
    },
    Shape {
        wide: false,
        big: false,
    },
    Shape {
        wide: false,
        big: true,
    },
];

struct Out {
    shape: Shape,
    bytes: Vec<u8>,
}

impl Out {
    fn new(shape: Shape) -> Self {
        Out {
            shape,
            bytes: Vec::new(),
        }
    }
    fn n(&mut self, v: u64, width: usize) {
        let all = if self.shape.big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        };
        if self.shape.big {
            self.bytes.extend_from_slice(&all[8 - width..]);
        } else {
            self.bytes.extend_from_slice(&all[..width]);
        }
    }
    fn h(&mut self, v: u64) {
        self.n(v, 2);
    }
    fn w(&mut self, v: u64) {
        self.n(v, 4);
    }
    /// An address or offset.
    fn a(&mut self, v: u64) {
        self.n(v, if self.shape.wide { 8 } else { 4 });
    }
}

/// `(vaddr, offset, file_size, mem_size)`
type Load = (u64, u64, u64, u64);
/// `(name, type, addr, offset, size)`
type Sect = (&'static str, u32, u64, u64, u64);

const DATA_AT: u64 = 0x1000;
const DATA_LEN: u64 = 0x200;

/// Two `PT_LOAD` segments with different deltas, a `PT_NOTE` to skip, a
/// `.bss` past the second one's file bytes:
/// - text: file 0x1000..0x1100 at 0x401000;
/// - data: file 0x1100..0x1200 at 0x603100, 0x80 more bytes in memory.
fn sample(shape: Shape) -> Vec<u8> {
    let loads: [Load; 2] = [
        (0x40_1000, 0x1000, 0x100, 0x100),
        (0x60_3100, 0x1100, 0x100, 0x180),
    ];
    let sections: [Sect; 4] = [
        (".text", 1, 0x40_1000, 0x1000, 0x100),
        (".data", 1, 0x60_3100, 0x1100, 0x100),
        (".bss", 8, 0x60_3200, 0x1200, 0x80),
        (".shstrtab", 3, 0, 0, 0),
    ];
    build(shape, &loads, &sections)
}

fn build(shape: Shape, loads: &[Load], sections: &[Sect]) -> Vec<u8> {
    let (ehsize, phentsize, shentsize) = if shape.wide {
        (64, 56, 64)
    } else {
        (52, 32, 40)
    };
    let phnum = loads.len() as u64 + 1;
    let phoff = ehsize;
    // Names, then the section table, after the data.
    let mut names = vec![0u8];
    let mut name_at = Vec::new();
    for (name, ..) in sections {
        name_at.push(names.len() as u64);
        names.extend_from_slice(name.as_bytes());
        names.push(0);
    }
    let names_at = DATA_AT + DATA_LEN;
    let shoff = names_at + names.len() as u64;
    let shnum = sections.len() as u64 + 1;

    let mut o = Out::new(shape);
    o.bytes.extend_from_slice(b"\x7fELF");
    o.bytes.push(if shape.wide { 2 } else { 1 });
    o.bytes.push(if shape.big { 2 } else { 1 });
    o.bytes.push(1);
    o.bytes.resize(16, 0);
    o.h(2); // ET_EXEC
    o.h(62);
    o.w(1);
    o.a(0x40_1000);
    o.a(phoff);
    o.a(shoff);
    o.w(0);
    o.h(ehsize);
    o.h(phentsize);
    o.h(phnum);
    o.h(shentsize);
    o.h(shnum);
    o.h(shnum - 1); // the names are the last section
    assert_eq!(o.bytes.len() as u64, ehsize);

    let ph = |o: &mut Out, kind: u64, (vaddr, offset, file_size, mem_size): Load| {
        o.w(kind);
        if shape.wide {
            o.w(5);
            o.a(offset);
            o.a(vaddr);
            o.a(vaddr);
            o.a(file_size);
            o.a(mem_size);
            o.a(0x1000);
        } else {
            o.a(offset);
            o.a(vaddr);
            o.a(vaddr);
            o.a(file_size);
            o.a(mem_size);
            o.w(5);
            o.a(0x1000);
        }
    };
    ph(&mut o, 4, (0, 0, 0, 0)); // PT_NOTE
    for &load in loads {
        ph(&mut o, 1, load);
    }

    o.bytes.resize(DATA_AT as usize, 0);
    o.bytes.extend((0..DATA_LEN).map(|i| i as u8));
    o.bytes.extend_from_slice(&names);
    assert_eq!(o.bytes.len() as u64, shoff);

    let sh = |o: &mut Out, name: u64, kind: u64, addr: u64, offset: u64, size: u64| {
        o.w(name);
        o.w(kind);
        o.a(0);
        o.a(addr);
        o.a(offset);
        o.a(size);
        o.w(0);
        o.w(0);
        o.a(1);
        o.a(0);
    };
    sh(&mut o, 0, 0, 0, 0, 0);
    for (i, &(_, kind, addr, offset, size)) in sections.iter().enumerate() {
        let (offset, size) = if kind == 3 {
            (names_at, names.len() as u64)
        } else {
            (offset, size)
        };
        sh(&mut o, name_at[i], u64::from(kind), addr, offset, size);
    }
    o.bytes
}

fn both(bytes: &[u8]) -> Elf {
    let parsed = Elf::parse(bytes).expect("parses").expect("an ELF");
    let read = Elf::read(&mut Cursor::new(bytes))
        .expect("reads")
        .expect("an ELF");
    assert_eq!(parsed, read, "parse and read agree");
    parsed
}

#[test]
fn elf_file_range() {
    for shape in SHAPES {
        let elf = both(&sample(shape));
        assert_eq!(elf.segments().len(), 2, "PT_NOTE skipped");

        // Each segment's own delta.
        assert_eq!(elf.file_range(0x40_1010, 0x10), Ok(0x1010..0x1020));
        assert_eq!(elf.file_range(0x60_3180, 0x80), Ok(0x1180..0x1200));

        let data = Segment {
            vaddr: 0x60_3100,
            offset: 0x1100,
            file_size: 0x100,
            mem_size: 0x180,
        };
        assert_eq!(
            elf.file_range(0x60_3200, 4),
            Err(Unmapped::NotInFile {
                vaddr: 0x60_3200,
                segment: data
            }),
            ".bss"
        );
        assert_eq!(
            elf.file_range(0x50_0000, 4),
            Err(Unmapped::NoSegment { vaddr: 0x50_0000 }),
            "a gap between segments"
        );
        assert_eq!(
            elf.file_range(0x60_31f0, 0x20),
            Err(Unmapped::PastSegmentEnd {
                vaddr: 0x60_31f0,
                len: 0x20,
                segment: data
            }),
            "across the segment's end"
        );
    }
}

#[test]
fn elf_place() {
    for shape in SHAPES {
        let elf = both(&sample(shape));
        let place = elf.place(0x1110..0x1120);
        assert_eq!(place.section, Some(".data"));
        assert_eq!(place.vaddr, Some(0x60_3110));
        assert_eq!(
            elf.file_range(0x60_3110, 0x10),
            Ok(0x1110..0x1120),
            "and back"
        );

        let headers = elf.place(0..4);
        assert_eq!((headers.section, headers.vaddr), (None, None));
    }
}

#[test]
fn elf_not_an_elf_and_malformed() {
    assert_eq!(Elf::parse(b"not an executable at all"), Ok(None));
    assert_eq!(Elf::parse(b"\x7fEL"), Ok(None), "too short to be one");
    assert!(Elf::read(&mut Cursor::new(b"PK\x03\x04 and more bytes"))
        .unwrap()
        .is_none());

    for shape in SHAPES {
        let bytes = sample(shape);
        // Cut inside the section table.
        let cut = &bytes[..bytes.len() - 10];
        let err = Elf::parse(cut).expect_err("truncated");
        assert_eq!(err.table, "section header table", "{err}");
        let Err(fdp_scan::elf::ReadError::Malformed(read_err)) = Elf::read(&mut Cursor::new(cut))
        else {
            panic!("read: malformed");
        };
        assert_eq!(read_err, err);
    }

    let mut bad = sample(SHAPES[0]);
    bad[4] = 7;
    assert_eq!(
        Elf::parse(&bad).expect_err("bad class").table,
        "file header"
    );
}
