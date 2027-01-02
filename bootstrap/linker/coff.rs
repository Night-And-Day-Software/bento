//! Lay out a Cranelift object inside an existing executable. All addresses
//! except the contents of pointer slots are image-relative.
use anyhow::{Context, Result, bail, ensure};
use object::{
    Architecture, BinaryFormat, Object, ObjectSection, ObjectSymbol, RelocationKind as K,
    RelocationTarget, SectionKind,
};
use std::collections::HashMap;

type Image = (Vec<u8>, Vec<u8>, u32, Vec<u32>);

fn end(base: u32, len: usize) -> Result<u32> {
    base.checked_add(len.try_into()?)
        .context("image exceeds 4 GiB")
}

fn align(addr: u32, alignment: u32) -> Result<u32> {
    addr.checked_next_multiple_of(alignment.max(1))
        .context("section alignment overflow")
}

/// Returns RX bytes, RW bytes, entry RVA and the positions of all absolute
/// pointers for the loader to adjust when the executable is rebased.
pub(super) fn relocate(
    object: &[u8],
    exports: &HashMap<String, u32>,
    start: u32,
    image_base: u64,
    data_start: Option<u32>,
) -> Result<Image> {
    let file = object::File::parse(object)?;
    let arm = file.architecture() == Architecture::Aarch64;
    ensure!(
        file.kind() == object::ObjectKind::Relocatable
            && file.is_little_endian()
            && (arm || file.architecture() == Architecture::X86_64),
        "unsupported native object"
    );
    let macho = file.format() == BinaryFormat::MachO;
    let mut layout = HashMap::new();
    let mut code = Vec::new();
    let mut data = Vec::new();
    let mut rw = 0;
    for writable in [false, true] {
        let (base, bytes) = if writable {
            rw = match data_start {
                Some(rva) => rva,
                None => align(end(start, code.len())?, 4096)?,
            };
            (rw, &mut data)
        } else {
            (start, &mut code)
        };
        for section in file.sections() {
            let is_data = match section.kind() {
                SectionKind::Text => false,
                SectionKind::Data | SectionKind::UninitializedData | SectionKind::Common => true,
                // Startup code needs writable access to pointer slots.
                SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => {
                    section.relocations().next().is_some()
                }
                _ => continue,
            };
            if is_data != writable {
                continue;
            }
            let rva = align(end(base, bytes.len())?, section.align().try_into()?)?;
            let size = usize::try_from(section.size())?;
            let limit = (end(rva, size)? - base) as usize;
            bytes.try_reserve(limit - bytes.len())?;
            bytes.resize(limit, 0);
            if !section.kind().is_bss() {
                let raw = section.data()?;
                ensure!(raw.len() == size, "invalid section length");
                bytes[(rva - base) as usize..].copy_from_slice(raw);
            }
            layout.insert(section.index(), (rva, writable));
        }
    }
    let symbol_rva = |index| -> Result<u32> {
        let symbol = file.symbol_by_index(index)?;
        if symbol.is_undefined() {
            let name = symbol.name()?;
            let plain = if macho {
                name.strip_prefix('_').unwrap_or(name)
            } else {
                name
            };
            return exports
                .get(name)
                .or_else(|| exports.get(plain))
                .copied()
                .with_context(|| format!("undefined runtime symbol {name}"));
        }
        let index = symbol.section_index().context("expected section symbol")?;
        let section = file.section_by_index(index)?;
        let offset = symbol
            .address()
            .checked_sub(section.address())
            .context("invalid symbol address")?;
        ensure!(offset <= section.size(), "symbol outside section");
        end(
            layout
                .get(&index)
                .context("symbol in unsupported section")?
                .0,
            offset.try_into()?,
        )
    };
    let entry = file
        .symbol_by_name(if macho { "_main" } else { "main" })
        .context("missing main symbol")?;
    let main = symbol_rva(entry.index())?;
    ensure!(
        main >= start && main < end(start, code.len())?,
        "main outside code"
    );
    let mut fixups = Vec::new();
    let mut got = HashMap::new();
    for section in file.sections() {
        let Some(&(rva, writable)) = layout.get(&section.index()) else {
            continue;
        };
        for (offset, reloc) in section.relocations() {
            let mut target = match reloc.target() {
                RelocationTarget::Symbol(index) => symbol_rva(index)?,
                RelocationTarget::Section(index) => {
                    layout
                        .get(&index)
                        .context("unsupported relocation section")?
                        .0
                }
                _ => bail!("unsupported relocation target"),
            };
            if reloc.kind() == K::GotRelative || (arm && super::arm64::needs_got(reloc.flags())) {
                let slot = got.entry(target);
                target = match slot {
                    std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        let addr = align(end(rw, data.len())?, 8)?;
                        data.resize((addr - rw) as usize, 0);
                        data.extend_from_slice(
                            &image_base
                                .checked_add(u64::from(target))
                                .context("pointer overflow")?
                                .to_le_bytes(),
                        );
                        fixups.push(addr);
                        *e.insert(addr)
                    }
                };
            }
            let pc = end(rva, offset.try_into()?)?;
            let width = if reloc.size() == 64 { 8 } else { 4 };
            ensure!(
                offset + width <= section.size(),
                "relocation outside section"
            );
            let (bytes, base) = if writable {
                (&mut data, rw)
            } else {
                (&mut code, start)
            };
            let pos = (pc - base) as usize;
            let place = &mut bytes[pos..pos + width as usize];
            let addend = reloc.addend();
            match (reloc.kind(), reloc.size()) {
                (K::Absolute, 64) => {
                    let implicit = if reloc.has_implicit_addend() {
                        i64::from_le_bytes(place.try_into()?)
                    } else {
                        0
                    };
                    let pointer = i128::from(image_base)
                        + i128::from(target)
                        + i128::from(addend)
                        + i128::from(implicit);
                    place.copy_from_slice(&u64::try_from(pointer)?.to_le_bytes());
                    fixups.push(pc);
                }
                (K::Relative | K::PltRelative | K::GotRelative | K::ImageOffset, 32) => {
                    let implicit = if reloc.has_implicit_addend() {
                        i32::from_le_bytes(place.try_into()?)
                    } else {
                        0
                    };
                    let origin = if reloc.kind() == K::ImageOffset {
                        0
                    } else {
                        pc
                    };
                    let value = i128::from(target) + i128::from(addend) + i128::from(implicit)
                        - i128::from(origin);
                    place.copy_from_slice(
                        &i32::try_from(value)
                            .context("relocation out of range")?
                            .to_le_bytes(),
                    );
                }
                _ if arm => super::arm64::apply(place, reloc.flags(), pc, target, addend)?,
                _ => bail!("unsupported relocation {:?}", reloc.flags()),
            }
        }
    }
    ensure!(
        data.is_empty() || rw >= end(start, code.len())? || end(rw, data.len())? <= start,
        "overlapping code and data"
    );
    fixups.sort_unstable();
    Ok((code, data, main, fixups))
}

#[cfg(test)]
mod tests {
    use super::*;
    use object::write::{Object, Relocation, StandardSection, Symbol, SymbolSection};
    use object::{
        Endianness, RelocationEncoding, RelocationFlags, SymbolFlags, SymbolKind, SymbolScope,
    };

    fn symbol(name: &str, section: SymbolSection) -> Symbol {
        Symbol {
            name: name.as_bytes().to_vec(),
            value: 0,
            size: 0,
            kind: SymbolKind::Text,
            scope: SymbolScope::Linkage,
            weak: false,
            section,
            flags: SymbolFlags::None,
        }
    }

    #[test]
    fn arm64_call_and_page_pair_share_one_got_slot() -> Result<()> {
        use object::{elf, macho};
        for format in [BinaryFormat::Elf, BinaryFormat::MachO] {
            let mut object = Object::new(format, Architecture::Aarch64, Endianness::Little);
            let text = object.section_id(StandardSection::Text);
            for op in [0x94000000u32, 0x90000000, 0xf9400000] {
                object.append_section_data(text, &op.to_le_bytes(), 4);
            }
            object.add_symbol(symbol("main", SymbolSection::Section(text)));
            let import = object.add_symbol(symbol("runtime", SymbolSection::Undefined));
            for (offset, elf_type, macho_type) in [
                (0, elf::R_AARCH64_CALL26, macho::ARM64_RELOC_BRANCH26),
                (
                    4,
                    elf::R_AARCH64_ADR_GOT_PAGE,
                    macho::ARM64_RELOC_GOT_LOAD_PAGE21,
                ),
                (
                    8,
                    elf::R_AARCH64_LD64_GOT_LO12_NC,
                    macho::ARM64_RELOC_GOT_LOAD_PAGEOFF12,
                ),
            ] {
                let flags = if format == BinaryFormat::Elf {
                    RelocationFlags::Elf { r_type: elf_type }
                } else {
                    RelocationFlags::MachO {
                        r_type: macho_type,
                        r_pcrel: offset != 8,
                        r_length: 2,
                    }
                };
                object.add_relocation(
                    text,
                    Relocation {
                        offset,
                        flags,
                        addend: 0,
                        symbol: import,
                    },
                )?;
            }
            let exports = HashMap::from([("runtime".to_owned(), 0x1000)]);
            let (code, data, _, fixups) =
                relocate(&object.write()?, &exports, 0x2000, 0, Some(0x5018))?;
            // bl -4096; adrp x0, +3 pages; ldr x0, [x0, #24]
            assert_eq!(&code[..4], &0x97fffc00u32.to_le_bytes());
            assert_eq!(&code[4..8], &0xf0000000u32.to_le_bytes());
            assert_eq!(&code[8..], &0xf9400c00u32.to_le_bytes());
            assert_eq!(data, 0x1000u64.to_le_bytes());
            assert_eq!(fixups, [0x5018]);
        }
        Ok(())
    }

    #[test]
    fn x64_templates_resolve_imports_local_pointers_and_got_slots() -> Result<()> {
        for format in [BinaryFormat::Coff, BinaryFormat::Elf, BinaryFormat::MachO] {
            let mut object = Object::new(format, Architecture::X86_64, Endianness::Little);
            let text = object.section_id(StandardSection::Text);
            let data = object.section_id(StandardSection::Data);
            let bss = object.section_id(StandardSection::UninitializedData);
            object.append_section_data(text, &[0; 8], 8);
            object.append_section_data(data, &[0; 8], 8);
            object.append_section_bss(bss, 8, 8);
            let main = object.add_symbol(symbol("main", SymbolSection::Section(text)));
            let import = object.add_symbol(symbol("runtime", SymbolSection::Undefined));
            for (section, offset, symbol, kind, size, addend) in [
                (text, 0, import, K::Relative, 32, -4),
                (text, 4, import, K::GotRelative, 32, -4),
                (data, 0, main, K::Absolute, 64, 3),
            ] {
                object.add_relocation(
                    section,
                    Relocation {
                        offset,
                        symbol,
                        addend,
                        flags: RelocationFlags::Generic {
                            kind,
                            encoding: RelocationEncoding::Generic,
                            size,
                        },
                    },
                )?;
            }
            let raw = object.write()?;
            let exports = HashMap::from([("runtime".to_owned(), 0x1000)]);
            let fixed = (format != BinaryFormat::Coff).then_some(0x5000);
            let rw = fixed.unwrap_or(0x3000);
            let base = 0x140000000;
            let (code, data, main, fixups) = relocate(&raw, &exports, 0x2000, base, fixed)?;
            assert_eq!(main, 0x2000);
            assert_eq!(&code[..4], &(-0x1004i32).to_le_bytes());
            assert_eq!(&data[..8], &(base + 0x2003).to_le_bytes());
            assert_eq!(&data[8..16], &[0; 8]);
            let slot = u32::from_le_bytes(code[4..8].try_into()?) + 0x2008;
            let bytes = &data[(slot - rw) as usize..];
            assert_eq!(&bytes[..8], &(base + 0x1000).to_le_bytes());
            assert_eq!(fixups, [rw, slot]);
            assert!(relocate(&raw, &HashMap::new(), 0x2000, base, fixed).is_err());
        }
        Ok(())
    }
}
