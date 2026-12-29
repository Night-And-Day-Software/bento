//! Compiler pipeline shared by command-line and library callers.
use std::path::Path;
pub fn check(source: &str) -> Result<bento_mir::Program, bento_ast::Error> {
    let ast = bento_parser::parse(source)?;
    bento_mir::check(bento_hir::resolve(&ast)?)
}
pub fn build(program: &bento_mir::Program, output: &Path) -> anyhow::Result<()> {
    bento_linker::link(bento_codegen::object(program)?, output)
}

pub use bento_hir::modules::Sources;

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
) -> Result<bento_mir::Program, bento_ast::Error> {
    let program = match mode {
        Mode::Build => sources.load(path, source)?,
        Mode::Check | Mode::Test => sources.load_with_tests(path, source)?,
    };
    let functions = bento_hir::resolve_module(
        &program,
        mode == Mode::Build || (mode == Mode::Check && !sources.has_exports && !sources.has_tests),
    )?;
    bento_mir::check(functions)
}
pub fn build_optimized(program: &bento_mir::Program, output: &Path) -> anyhow::Result<()> {
    bento_linker::link(bento_codegen::object_with_options(program, true)?, output)
}
