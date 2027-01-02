//! Compiler pipeline shared by command-line and library callers.
use std::path::Path;
pub fn check(source: &str) -> Result<crate::mir::Program, crate::ast::Error> {
    let ast = crate::parser::parse(source)?;
    crate::mir::check(crate::hir::resolve(&ast)?)
}
pub fn build(program: &crate::mir::Program, output: &Path) -> anyhow::Result<()> {
    crate::linker::link_program(
        program,
        crate::codegen::object(program)?,
        output,
        &Default::default(),
    )
}

pub use crate::hir::modules::Sources;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Check,
    Build,
    Test,
}

pub fn check_file(
    path: &Path,
    source: String,
    sources: &mut Sources,
    mode: Mode,
) -> Result<crate::mir::Program, crate::ast::Error> {
    let program = match mode {
        Mode::Build => sources.load(path, source)?,
        Mode::Check | Mode::Test => sources.load_with_tests(path, source)?,
    };
    let functions = crate::hir::resolve_module(
        &program,
        mode == Mode::Build || (mode == Mode::Check && !sources.has_exports && !sources.has_tests),
    )?;
    crate::mir::check(functions)
}
pub fn build_optimized(program: &crate::mir::Program, output: &Path) -> anyhow::Result<()> {
    crate::linker::link_program(
        program,
        crate::codegen::object_with_options(program, true)?,
        output,
        &Default::default(),
    )
}
