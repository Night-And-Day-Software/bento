//! Thread-local object modules. The caller supplies complete Cranelift IR.
#[path = "../../../../bootstrap/codegen/cache.rs"]
mod cache;
#[path = "../../../../bootstrap/codegen/debug.rs"]
mod debug;
mod incremental;
mod locations;
#[path = "../../../../bootstrap/codegen/output.rs"]
mod output;
use anyhow::{Result, anyhow, ensure};
use cranelift_codegen::{
    ir,
    settings::{self, Configurable},
};
use cranelift_module::{DataDescription, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, CString, c_char},
    io::Write,
};

/// Convert unsigned literal magnitudes at the target precision, as in the seed.
/// Negative results are reserved for errors. Unary minus is lowered separately.
///
/// # Safety
/// The caller supplies a live, NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_float_bits(input: *const c_char, single: i32) -> i64 {
    invoke(|_| {
        let literal = unsafe { text(input)? };
        let bits = if single != 0 {
            let x = literal.parse::<f32>()?;
            ensure!(
                x.is_finite() && !x.is_sign_negative(),
                "out-of-range decimal"
            );
            i64::from(x.to_bits())
        } else {
            let x = literal.parse::<f64>()?;
            ensure!(
                x.is_finite() && !x.is_sign_negative(),
                "out-of-range decimal"
            );
            x.to_bits() as i64
        };
        Ok(bits)
    })
}

struct Unit {
    module: ObjectModule,
    prototypes: HashMap<String, ir::Signature>,
    functions: Vec<(FuncId, bool)>,
    data: usize,
    locations: locations::Locations,
}
#[derive(Default)]
struct State {
    units: HashMap<i64, Unit>,
    next: i64,
    error: CString,
    build: Option<incremental::Build>,
}
thread_local! {static STATE:RefCell<State>=RefCell::new(State::default());}

fn invoke(f: impl FnOnce(&mut State) -> Result<i64>) -> i64 {
    STATE.with_borrow_mut(|state| {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(state)))
            .unwrap_or_else(|_| Err(anyhow!("backend rejected malformed IR")));
        match result {
            Ok(value) => value,
            Err(err) => {
                state.error = CString::new(format!("{err:#}").replace('\0', "?")).unwrap();
                -1
            }
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn kc_error() -> *const c_char {
    STATE.with_borrow(|s| s.error.as_ptr())
}

fn target(optimize: i32) -> Result<cranelift_codegen::isa::OwnedTargetIsa> {
    let mut flags = settings::builder();
    flags.set("is_pic", "true")?;
    if optimize != 0 {
        flags.set("opt_level", "speed")?;
    }
    let isa = cranelift_native::builder_with_options(!cfg!(feature = "portable"))
        .map_err(|e| anyhow!(e))?
        .finish(settings::Flags::new(flags))?;
    Ok(isa)
}

/// # Safety
/// Output must be a NUL-terminated UTF-8 path.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_cache_start(output: *const c_char, optimize: i32, verbose: i32) -> i64 {
    invoke(|s| {
        s.build = None;
        let output = unsafe { text(output) }?;
        s.build = incremental::Build::new(output.into(), optimize, verbose != 0);
        Ok(i64::from(s.build.is_some()))
    })
}

/// # Safety
/// The caller supplies len readable bytes, including any embedded NULs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_cache_input(data: *const u8, len: usize) -> i64 {
    invoke(|s| {
        ensure!(
            !data.is_null() && len <= isize::MAX as usize,
            "invalid input"
        );
        if let Some(b) = &mut s.build {
            b.input(unsafe { std::slice::from_raw_parts(data, len) });
        }
        Ok(0)
    })
}

/// # Safety
/// Key is NUL-terminated UTF-8 and data points to len readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_cache_watch(key: *const c_char, data: *const u8, len: usize) -> i64 {
    invoke(|s| {
        if let Some(b) = &mut s.build {
            ensure!(
                !data.is_null() && len <= isize::MAX as usize,
                "invalid observation"
            );
            b.watch(&unsafe { text(key) }?, unsafe {
                std::slice::from_raw_parts(data, len)
            });
        }
        Ok(0)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_cache_fresh() -> i64 {
    invoke(|s| {
        Ok(i64::from(
            s.build.as_ref().is_some_and(incremental::Build::fresh),
        ))
    })
}

/// # Safety
/// Binary must be a NUL-terminated UTF-8 path to the linked temporary file.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_cache_save(binary: *const c_char) -> i64 {
    invoke(|s| {
        if let Some(b) = s.build.take() {
            b.save(std::path::Path::new(&unsafe { text(binary) }?));
        }
        Ok(0)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kc_new(optimize: i32) -> i64 {
    invoke(|s| {
        let isa = target(optimize)?;
        let module = ObjectModule::new(ObjectBuilder::new(isa, "parcel", default_libcall_names())?);
        s.next += 1;
        s.units.insert(
            s.next,
            Unit {
                module,
                prototypes: HashMap::new(),
                functions: vec![],
                data: 0,
                locations: Default::default(),
            },
        );
        Ok(s.next)
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn kc_free(handle: i64) -> i64 {
    invoke(|s| {
        ensure!(s.units.remove(&handle).is_some(), "invalid handle");
        Ok(0)
    })
}
unsafe fn text(p: *const c_char) -> Result<String> {
    ensure!(!p.is_null(), "null string");
    Ok(unsafe { CStr::from_ptr(p) }.to_str()?.to_owned())
}
impl Unit {
    // Generated operands are space-prefixed fnN or gvN. Number each kind
    // by first use so unrelated module edits leave the cache template alone.
    // Only external names carry module IDs, rebound on every cache hit.
    fn native_source(&self, src: &str) -> Result<String> {
        use std::fmt::Write;
        let (header, body) = src.split_once('{').ok_or_else(|| anyhow!("missing body"))?;
        let mut decls = format!("{header}{{\n");
        let mut code = String::with_capacity(body.len());
        let mut funcs = HashMap::new();
        let mut globals = HashMap::new();
        let mut start = 0;
        for (pos, _) in body.match_indices(' ') {
            let operand = &body[pos + 1..];
            let (prefix, ids) = if operand.starts_with("fn") {
                ("fn", &mut funcs)
            } else if operand.starts_with("gv") {
                ("gv", &mut globals)
            } else {
                continue;
            };
            let digits = operand[2..].bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                continue; // e.g. fneg
            }
            let id = operand[2..2 + digits].parse::<usize>()?;
            let next = ids.len();
            let local = *ids.entry(id).or_insert(next);
            if local == next {
                if prefix == "fn" {
                    let &(target, _) = self
                        .functions
                        .get(id)
                        .ok_or_else(|| anyhow!("unknown function fn{id}"))?;
                    let sig = &self
                        .module
                        .declarations()
                        .get_function_decl(target)
                        .signature;
                    writeln!(
                        decls,
                        " sig{local} = {sig}\n fn{local} = u0:{id} sig{local}"
                    )?;
                } else {
                    ensure!(id < self.data, "unknown data gv{id}");
                    writeln!(decls, " gv{local} = symbol u1:{id}")?;
                }
            }
            code.push_str(&body[start..pos + 3]);
            write!(code, "{local}")?;
            start = pos + 3 + digits;
        }
        decls.push_str(&code);
        decls.push_str(&body[start..]);
        Ok(decls)
    }

    fn parse(&self, src: &str) -> Result<ir::Function> {
        let opts = cranelift_reader::ParseOptions {
            default_calling_convention: self.module.isa().default_call_conv(),
            ..Default::default()
        };
        let mut file = cranelift_reader::parse_test(src, opts).map_err(|e| anyhow!("{e}"))?;
        ensure!(file.functions.len() == 1, "expected one CLIF function");
        Ok(file.functions.pop().unwrap().0)
    }
}
impl State {
    fn unit(&mut self, h: i64) -> Result<&mut Unit> {
        self.units
            .get_mut(&h)
            .ok_or_else(|| anyhow!("invalid handle"))
    }
}
/// # Safety
/// Both strings must be readable NUL-terminated UTF-8 for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_declare(
    h: i64,
    name: *const c_char,
    sig: *const c_char,
    import: i32,
) -> i64 {
    invoke(|s| {
        let u = s.unit(h)?;
        let name = unsafe { text(name) }?;
        let sig = unsafe { text(sig) }?;
        if !u.prototypes.contains_key(&sig) {
            let proto = u.parse(&format!("function %prototype{sig} {{\n}}"))?;
            u.prototypes.insert(sig.clone(), proto.signature.clone());
        }
        // Separate Parcel modules can import the same C function. Keep a
        // single function ID so subsequent CLIF references stay aligned.
        if let Some(existing) = u.module.get_name(&name) {
            if import == 1
                && let cranelift_module::FuncOrDataId::Func(id) = existing
            {
                let declaration = u.module.declarations().get_function_decl(id);
                ensure!(
                    declaration.linkage == Linkage::Import
                        && declaration.signature == u.prototypes[&sig],
                    "conflicting declaration for {name}"
                );
                return Ok(i64::from(id.as_u32()));
            }
            anyhow::bail!("duplicate symbol {name}");
        }
        let id = if import == 2 {
            ensure!(
                name == "parcel_write_all" && sig == "(i32, i64, i64) -> i64",
                "invalid output primitive"
            );
            output::writer(&mut u.module, &u.prototypes[&sig])?
        } else {
            let linkage = if import != 0 {
                Linkage::Import
            } else {
                Linkage::Export
            };
            u.module
                .declare_function(&name, linkage, &u.prototypes[&sig])?
        };
        u.functions.push((id, import != 0));
        Ok(i64::from(id.as_u32()))
    })
}
/// # Safety
/// The source must be a readable NUL-terminated CLIF string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_define(h: i64, index: i64, src: *const c_char) -> i64 {
    unsafe { define(h, index, src, false, false) }
}
/// # Safety
/// The source must be a readable NUL-terminated generated body with module IDs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_define_native(h: i64, index: i64, src: *const c_char) -> i64 {
    unsafe { define(h, index, src, true, false) }
}

/// # Safety
/// The source must be a readable NUL-terminated generated body with module IDs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_inspect(h: i64, index: i64, src: *const c_char) -> i64 {
    unsafe { define(h, index, src, true, true) }
}

unsafe fn define(h: i64, index: i64, src: *const c_char, native: bool, inspect: bool) -> i64 {
    invoke(|s| {
        let build = &mut s.build;
        let u = s
            .units
            .get_mut(&h)
            .ok_or_else(|| anyhow!("invalid handle"))?;
        let &(id, done) = u
            .functions
            .get(usize::try_from(index)?)
            .ok_or_else(|| anyhow!("unknown function"))?;
        ensure!(!done, "already defined or imported");
        let mut ctx = u.module.make_context();
        ensure!(!src.is_null(), "null string");
        let source = unsafe { CStr::from_ptr(src) }.to_str()?;
        ctx.func = if native {
            u.parse(&u.native_source(source)?)?
        } else {
            u.parse(source)?
        };
        ensure!(
            ctx.func.signature == u.module.declarations().get_function_decl(id).signature,
            "signature mismatch"
        );
        for (_, name) in ctx.func.params.user_named_funcs().iter() {
            let i = name.index as usize;
            ensure!(
                match name.namespace {
                    0 => i < u.functions.len(),
                    1 => i < u.data,
                    _ => false,
                },
                "unknown relocation target"
            );
        }
        u.locations.annotate(&mut ctx.func);
        cranelift_codegen::verify_function(&ctx.func, u.module.isa())
            .map_err(|e| anyhow!("{e}"))?;
        if inspect {
            use std::io::Write;
            writeln!(std::io::stdout().lock(), "{}", ctx.func.display())?;
            u.functions[index as usize].1 = true;
            return Ok(0);
        }
        if let Some(build) = build {
            let cache = &mut build.functions;
            let (_, hit) = ctx
                .compile_with_cache(u.module.isa(), cache, &mut Default::default())
                .map_err(|e| anyhow!("{e:?}"))?;
            if hit {
                cache.reused += 1;
            } else {
                cache.compiled += 1;
            }
            let buf = &ctx.compiled_code().unwrap().buffer;
            let relocs = buf
                .relocs()
                .iter()
                .map(|r| cranelift_module::ModuleReloc::from_mach_reloc(r, &ctx.func, id))
                .collect::<Vec<_>>();
            u.module
                .define_function_bytes(id, buf.alignment as u64, buf.data(), &relocs)?;
        } else {
            u.module.define_function(id, &mut ctx)?;
        }
        u.locations.record(id, &ctx)?;
        u.functions[index as usize].1 = true;
        Ok(0)
    })
}
/// # Safety
/// Name must be a C string and bytes must point to len readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_data(h: i64, name: *const c_char, bytes: *const u8, len: usize) -> i64 {
    invoke(|s| {
        let u = s.unit(h)?;
        let name = unsafe { text(name) }?;
        ensure!(
            !bytes.is_null() && len <= isize::MAX as usize,
            "invalid data"
        );
        ensure!(u.module.get_name(&name).is_none(), "duplicate symbol");
        let mut data = DataDescription::new();
        data.define(unsafe { std::slice::from_raw_parts(bytes, len) }.into());
        let id = u.module.declare_data(&name, Linkage::Local, false, false)?;
        u.module.define_data(id, &data)?;
        u.data += 1;
        Ok(i64::from(id.as_u32()))
    })
}
/// # Safety
/// Path must be a readable NUL-terminated UTF-8 string. Consumes handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kc_emit(h: i64, path: *const c_char) -> i64 {
    invoke(|s| {
        let u = s
            .units
            .remove(&h)
            .ok_or_else(|| anyhow!("invalid handle"))?;
        ensure!(
            u.functions.iter().all(|(_, done)| *done),
            "missing definition"
        );
        let path = unsafe { text(path) }?;
        let mut product = u.module.finish();
        u.locations.write(&mut product)?;
        let bytes = product.emit()?;
        let mut out = std::fs::File::create_new(&path)?;
        if let Err(e) = out.write_all(&bytes) {
            drop(out);
            let _ = std::fs::remove_file(path);
            return Err(e.into());
        }
        Ok(0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_rounding_and_range() {
        unsafe {
            // Just above the f32 midpoint, even though f64 rounds it to the midpoint.
            let text = c"1.00000005960464477539062501".as_ptr();
            assert_eq!(kc_float_bits(text, 1), 0x3f800001);
            assert_eq!(kc_float_bits(c"5e-324".as_ptr(), 0), 1);
            assert_eq!(kc_float_bits(c"3.5e38".as_ptr(), 1), -1);
            assert_eq!(kc_float_bits(c"1e309".as_ptr(), 0), -1);
        }
    }

    #[test]
    fn native_cache_rebinds_function_and_data_relocations() {
        use cranelift_module::{ModuleReloc, ModuleRelocTarget};
        let dir = tempfile::tempdir().unwrap();
        let mut cache = cache::Cache::new(dir.path().to_owned());
        for shift in [0, 11] {
            let h = kc_new(0);
            unsafe {
                for i in 0..=shift {
                    let name = CString::new(format!("f{i}")).unwrap();
                    assert_eq!(kc_declare(h, name.as_ptr(), c"(i64)".as_ptr(), 1), i);
                    let data = CString::new(format!("d{i}")).unwrap();
                    assert_eq!(kc_data(h, data.as_ptr(), b"x".as_ptr(), 1), i);
                }
            }
            STATE.with_borrow_mut(|state| {
                let unit = state.unit(h).unwrap();
                assert_eq!(unit.prototypes.len(), 1);
                let src = unit
                    .native_source(&format!(
                        "function %caller() -> i64 {{
                     block0:
                       v0 = global_value.i64 gv{shift}
                       call fn{shift}(v0)
                       v1 = func_addr.i64 fn{shift}
                       return v1
                     }}"
                    ))
                    .unwrap();
                assert_eq!(src.matches(" = u0:").count(), 1);
                assert!(src.contains("call fn0(v0)"));
                assert!(src.contains("func_addr.i64 fn0"));
                assert!(
                    unit.native_source("function %bad() { call fn99() }")
                        .is_err()
                );
                assert!(
                    unit.native_source("function %bad() { v0 = global_value.i64 gv99 }")
                        .is_err()
                );
                let mut ctx = unit.module.make_context();
                ctx.func = unit.parse(&src).unwrap();
                let (_, hit) = ctx
                    .compile_with_cache(unit.module.isa(), &mut cache, &mut Default::default())
                    .unwrap();
                assert_eq!(hit, shift != 0);
                let targets: Vec<_> = ctx
                    .compiled_code()
                    .unwrap()
                    .buffer
                    .relocs()
                    .iter()
                    .map(|r| ModuleReloc::from_mach_reloc(r, &ctx.func, FuncId::from_u32(100)).name)
                    .collect();
                for namespace in [0, 1] {
                    assert!(targets.iter().any(|target| matches!(target,
                        ModuleRelocTarget::User { namespace: ns, index }
                            if *ns == namespace && *index == shift as u32
                    )));
                }
            });
            assert_eq!(kc_free(h), 0);
        }
    }

    #[test]
    fn repeated_imports_share_only_matching_prototypes() {
        let h = kc_new(0);
        unsafe {
            let name = c"malloc".as_ptr();
            let sig = c"(i64) -> i64".as_ptr();
            assert_eq!(kc_declare(h, name, sig, 1), 0);
            assert_eq!(kc_declare(h, name, sig, 1), 0);
            assert!(kc_declare(h, name, c"()".as_ptr(), 1) < 0);
            assert!(kc_declare(h, name, sig, 0) < 0);
            assert_eq!(kc_declare(h, c"next".as_ptr(), sig, 0), 1);
            assert!(kc_declare(h, c"next".as_ptr(), sig, 1) < 0);
        }
        kc_free(h);
    }

    #[test]
    fn malformed_ir_and_reused_handles() {
        let h = kc_new(0);
        assert!(h > 0);
        unsafe {
            assert_eq!(kc_declare(h, c"f".as_ptr(), c"() -> i32".as_ptr(), 0), 0);
            assert_eq!(kc_define(h, 0, c"bad".as_ptr()), -1);
            assert!(!CStr::from_ptr(kc_error()).is_empty());
            assert_eq!(
                kc_define(h, 0, c"function %f() { block0: return }".as_ptr()),
                -1
            );
            assert_eq!(
                kc_define(
                    h,
                    0,
                    c"function %f() -> i32 { block0: v0 = iconst.i32 4 return v0 }".as_ptr()
                ),
                0
            );
        }
        assert_eq!(kc_free(h), 0);
        assert_eq!(kc_free(h), -1);
    }

    #[test]
    fn failed_emission_consumes_module() {
        let h = kc_new(1);
        unsafe {
            assert_eq!(kc_declare(h, c"missing".as_ptr(), c"()".as_ptr(), 0), 0);
            assert_eq!(kc_emit(h, std::ptr::null()), -1);
            assert_eq!(CStr::from_ptr(kc_error()).to_bytes(), b"missing definition");
        }
        assert_eq!(kc_free(h), -1);
    }
}
