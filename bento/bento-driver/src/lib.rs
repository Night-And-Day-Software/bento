//! Compiler pipeline shared by command-line and library callers.
use std::path::Path;
pub fn check(source: &str) -> Result<bento_mir::Program, bento_ast::Error> {
    let ast = bento_parser::parse(source)?;
    bento_mir::check(bento_hir::resolve(&ast)?)
}
pub fn build(program: &bento_mir::Program, output: &Path) -> anyhow::Result<()> {
    bento_linker::link(bento_codegen::object(program)?, output)
}
