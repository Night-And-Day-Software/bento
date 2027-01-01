//! Map MIR block numbers to function-local Cranelift locations. Only the
//! ordinal enters the cache key, so moving source lines can reuse native code.
use super::*;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct Locations {
    files: Vec<(PathBuf, String)>,
    current: Option<(usize, String)>,
    blocks: HashMap<u32, usize>,
    offsets: Vec<usize>,
    locals: Vec<debug::Local>,
    functions: Vec<debug::Function<(usize, usize)>>,
}

/// # Safety
/// Path and source must be readable UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_debug_file(h: i64, path: *const c_char, source: *const c_char) -> i64 {
    invoke(|s| {
        let d = &mut s.unit(h)?.locations;
        d.files
            .push((unsafe { text(path) }?.into(), unsafe { text(source) }?));
        Ok(0)
    })
}

/// # Safety
/// Path and name must be readable UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_debug_function(
    h: i64,
    path: *const c_char,
    name: *const c_char,
) -> i64 {
    invoke(|s| {
        let d = &mut s.unit(h)?.locations;
        let path = PathBuf::from(unsafe { text(path) }?);
        let name = unsafe { text(name) }?;
        let file = d
            .files
            .iter()
            .position(|(p, _)| p == &path)
            .ok_or_else(|| anyhow!("missing debug source {}", path.display()))?;
        let short = name
            .split_once('$')
            .filter(|(prefix, _)| {
                prefix
                    .strip_prefix('M')
                    .is_some_and(|n| n.parse::<usize>().is_ok())
            })
            .map_or(name.as_str(), |(_, n)| n);
        d.current = Some((
            file,
            if short.is_empty() {
                "<closure>".into()
            } else {
                short.into()
            },
        ));
        Ok(0)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_debug_block(h: i64, block: i64, start: i64) -> i64 {
    invoke(|s| {
        s.unit(h)?
            .locations
            .blocks
            .insert(block.try_into()?, start.try_into()?);
        Ok(0)
    })
}

/// # Safety
/// Name and type must be readable UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_debug_local(
    h: i64,
    name: *const c_char,
    ty: *const c_char,
    offset: i64,
) -> i64 {
    invoke(|s| {
        s.unit(h)?.locations.locals.push(debug::Local {
            name: unsafe { text(name) }?,
            ty: unsafe { text(ty) }?,
            offset: offset.try_into()?,
        });
        Ok(0)
    })
}

impl Locations {
    pub(super) fn annotate(&mut self, func: &mut ir::Function) {
        if self.current.is_none() {
            return;
        }
        let mut loc = ir::SourceLoc::default();
        for block in func.stencil.layout.blocks() {
            // Synthetic blocks inherit the enclosing operation.
            if let Some(&start) = self.blocks.get(&block.as_u32()) {
                loc = ir::SourceLoc::new(self.offsets.len() as u32);
                self.offsets.push(start);
            }
            for inst in func.stencil.layout.block_insts(block) {
                func.stencil.srclocs[inst] =
                    ir::RelSourceLoc::from_base_offset(ir::SourceLoc::new(0), loc);
            }
        }
        func.params.ensure_base_srcloc(ir::SourceLoc::new(0));
    }

    pub(super) fn record(&mut self, id: FuncId, ctx: &cranelift_codegen::Context) -> Result<()> {
        let Some((file, name)) = self.current.take() else {
            return Ok(());
        };
        let buf = &ctx.compiled_code().unwrap().buffer;
        let mut rows = vec![];
        for r in buf.get_srclocs_sorted() {
            if r.loc.is_default() {
                continue;
            }
            let offset = self
                .offsets
                .get(r.loc.bits() as usize)
                .ok_or_else(|| anyhow!("invalid debug location"))?;
            rows.push((r.start, (file, *offset)));
        }
        let mut locals = std::mem::take(&mut self.locals);
        // Parcel packs all source bindings into explicit stack slot zero.
        for local in &mut locals {
            local.offset +=
                ctx.compiled_code().unwrap().sized_stackslot_offsets[ir::StackSlot::from_u32(0)];
        }
        self.functions.push(debug::Function {
            locals,
            id,
            name,
            size: buf.data().len() as u64,
            rows,
        });
        self.blocks.clear();
        self.offsets.clear();
        Ok(())
    }

    pub(super) fn write(self, product: &mut cranelift_object::ObjectProduct) -> Result<()> {
        let Some((entry, _)) = self.files.first() else {
            return Ok(());
        };
        debug::write(product, entry, self.functions, |(i, start)| {
            let (path, text) = &self.files[i];
            (path, text, start)
        })
    }
}
