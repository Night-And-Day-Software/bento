use cranelift_object::ObjectProduct;
use gimli::{
    DW_AT_high_pc, DW_AT_low_pc, DW_AT_name, DW_AT_stmt_list, DW_TAG_subprogram, Encoding, Format,
    RunTimeEndian, write::*,
};
use object::{RelocationEncoding, RelocationFlags, RelocationKind, SectionKind};

pub(super) struct Local {
    pub name: String,
    pub ty: String,
    pub offset: u32,
}

pub(super) struct Function<T> {
    pub locals: Vec<Local>,
    pub id: cranelift_module::FuncId,
    pub name: String,
    pub size: u64,
    pub rows: Vec<(u32, T)>,
}

#[derive(Clone)]
struct Section(EndianVec<RunTimeEndian>, Vec<Relocation>);
impl RelocateWriter for Section {
    type Writer = EndianVec<RunTimeEndian>;
    fn writer(&self) -> &Self::Writer {
        &self.0
    }
    fn writer_mut(&mut self) -> &mut Self::Writer {
        &mut self.0
    }
    fn relocate(&mut self, r: Relocation) {
        self.1.push(r)
    }
}

pub(super) fn write<'a, T>(
    product: &mut ObjectProduct,
    path: &std::path::Path,
    functions: Vec<Function<T>>,
    locate: impl Fn(T) -> (&'a std::path::Path, &'a str, usize),
) -> anyhow::Result<()> {
    let encoding = Encoding {
        format: Format::Dwarf32,
        version: 4,
        address_size: 8,
    };
    let mut dwarf = DwarfUnit::new(encoding);
    let unit = &mut dwarf.unit;
    let path = path.to_string_lossy().as_bytes().to_vec();
    unit.line_program = LineProgram::new(
        encoding,
        Default::default(),
        LineString::String(b".".to_vec()),
        LineString::String(path.clone()),
        None,
    );
    let root = unit.root();
    unit.get_mut(root)
        .set(DW_AT_name, AttributeValue::String(path));
    unit.get_mut(root)
        .set(DW_AT_stmt_list, AttributeValue::LineProgramRef);
    let mut symbols = vec![];
    let mut files = std::collections::HashMap::new();
    let mut types = std::collections::HashMap::new();
    for f in functions {
        let address = Address::Symbol {
            symbol: symbols.len(),
            addend: 0,
        };
        symbols.push(product.function_symbol(f.id));
        let id = unit.add(root, DW_TAG_subprogram);
        let entry = unit.get_mut(id);
        entry.set(DW_AT_name, AttributeValue::String(f.name.into_bytes()));
        entry.set(DW_AT_low_pc, AttributeValue::Address(address));
        entry.set(DW_AT_high_pc, AttributeValue::Udata(f.size));
        // Cranelift gives explicit slot offsets relative to the post-prologue RSP.
        if cfg!(target_arch = "x86_64") {
            let mut seen = std::collections::HashSet::new();
            for local in f.locals {
                if local.name.is_empty()
                    || !local.name.chars().all(|c| c == '_' || c.is_alphanumeric())
                    || !seen.insert(local.name.clone())
                {
                    continue;
                }
                let (encoding, size) = match local.ty.as_str() {
                    "int" | "isize" => (gimli::DW_ATE_signed, 8),
                    "i8" => (gimli::DW_ATE_signed, 1),
                    "i16" => (gimli::DW_ATE_signed, 2),
                    "i32" => (gimli::DW_ATE_signed, 4),
                    "u64" | "usize" => (gimli::DW_ATE_unsigned, 8),
                    "u8" => (gimli::DW_ATE_unsigned, 1),
                    "u16" => (gimli::DW_ATE_unsigned, 2),
                    "u32" | "char" => (gimli::DW_ATE_unsigned, 4),
                    "boolean" => (gimli::DW_ATE_boolean, 1),
                    "number" | "f64" => (gimli::DW_ATE_float, 8),
                    "f32" => (gimli::DW_ATE_float, 4),
                    _ => continue,
                };
                let ty = *types.entry(local.ty.clone()).or_insert_with(|| {
                    let ty = unit.add(root, gimli::DW_TAG_base_type);
                    let base = unit.get_mut(ty);
                    base.set(DW_AT_name, AttributeValue::String(local.ty.into_bytes()));
                    base.set(gimli::DW_AT_encoding, AttributeValue::Encoding(encoding));
                    base.set(gimli::DW_AT_byte_size, AttributeValue::Udata(size));
                    ty
                });
                let var = unit.add(id, gimli::DW_TAG_variable);
                let var = unit.get_mut(var);
                var.set(DW_AT_name, AttributeValue::String(local.name.into_bytes()));
                var.set(gimli::DW_AT_type, AttributeValue::UnitRef(ty));
                let mut location = Expression::new();
                location.op_breg(gimli::Register(7), local.offset.into());
                var.set(gimli::DW_AT_location, AttributeValue::Exprloc(location));
            }
        }
        let lines = &mut unit.line_program;
        lines.begin_sequence(Some(address));
        let mut prev = None;
        for (offset, span) in f.rows {
            let (file, text, start) = locate(span);
            let (id, breaks) = files.entry(file).or_insert_with(|| {
                let id = lines.add_file(
                    LineString::String(file.to_string_lossy().as_bytes().to_vec()),
                    lines.default_directory(),
                    None,
                );
                (
                    id,
                    text.match_indices('\n').map(|(i, _)| i).collect::<Vec<_>>(),
                )
            });
            let line = breaks.partition_point(|&i| i < start) as u64 + 1;
            if prev == Some((*id, line)) {
                continue;
            }
            prev = Some((*id, line));
            let row = lines.row();
            row.file = *id;
            row.line = line;
            row.address_offset = offset.into();
            lines.generate_row();
        }
        lines.end_sequence(f.size);
    }
    let obj = &mut product.object;
    let endian = if cfg!(target_endian = "little") {
        RunTimeEndian::Little
    } else {
        RunTimeEndian::Big
    };
    let mut sections = Sections::new(Section(EndianVec::new(endian), vec![]));
    dwarf.write(&mut sections)?;
    let mut ids = std::collections::HashMap::new();
    sections.for_each(|kind, s| -> anyhow::Result<()> {
        if !s.0.slice().is_empty() {
            let id = obj.add_section(
                obj.segment_name(object::write::StandardSegment::Debug)
                    .to_vec(),
                kind.name().as_bytes().to_vec(),
                SectionKind::Debug,
            );
            obj.append_section_data(id, s.0.slice(), 1);
            ids.insert(kind, id);
        }
        Ok(())
    })?;
    sections.for_each(|kind, s| -> anyhow::Result<()> {
        for r in &s.1 {
            let (symbol, relocation) = match r.target {
                RelocationTarget::Symbol(i) => (symbols[i], RelocationKind::Absolute),
                RelocationTarget::Section(k) => {
                    // DWARF section offsets must exclude the PE image base.
                    let relocation = if obj.format() == object::BinaryFormat::Coff {
                        RelocationKind::SectionOffset
                    } else {
                        RelocationKind::Absolute
                    };
                    (obj.section_symbol(ids[&k]), relocation)
                }
            };
            obj.add_relocation(
                ids[&kind],
                object::write::Relocation {
                    offset: r.offset as u64,
                    symbol,
                    addend: r.addend,
                    flags: RelocationFlags::Generic {
                        kind: relocation,
                        encoding: RelocationEncoding::Generic,
                        size: r.size * 8,
                    },
                },
            )?;
        }
        Ok(())
    })
}
