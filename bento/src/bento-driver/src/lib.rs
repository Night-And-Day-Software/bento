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

pub fn check_file(
    path: &Path,
    source: String,
    sources: &mut Sources,
    check_only: bool,
) -> Result<bento_mir::Program, bento_ast::Error> {
    let program = sources.load(path, source)?;
    bento_mir::check(bento_hir::resolve_module(
        &program,
        !check_only || !sources.has_exports,
    )?)
}
