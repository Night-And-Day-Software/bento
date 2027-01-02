//! Private output primitive shared by the Rust seed and Parcel's CLIF bridge.
use anyhow::Result;
use cranelift_codegen::ir::Signature;
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

pub fn writer(module: &mut ObjectModule, sig: &Signature) -> Result<FuncId> {
    let target = module.isa().triple();
    if target.architecture.to_string() != "x86_64" || target.operating_system.to_string() != "linux"
    {
        return Ok(module.declare_function("write", Linkage::Import, sig)?);
    }
    // Linux write(fd, bytes, count) already takes the incoming registers
    // (edi, rsi, rdx). Cranelift has no syscall instruction. Retry EINTR
    // and short writes, stopping on zero progress or a permanent error.
    #[rustfmt::skip]
    const WRITE: &[u8] = &[
        0x49, 0x89, 0xd0,             // mov r8, rdx
        0xb8, 0x01, 0x00, 0x00, 0x00, // retry: mov eax, SYS_write
        0x0f, 0x05,                   // syscall
        0x48, 0x83, 0xf8, 0xfc,       // cmp rax, -EINTR
        0x74, 0xf3,                   // je retry
        0x48, 0x85, 0xc0,             // test rax, rax
        0x7e, 0x0b,                   // jle done
        0x48, 0x01, 0xc6,             // add rsi, rax
        0x48, 0x29, 0xc2,             // sub rdx, rax
        0x75, 0xe6,                   // jne retry
        0x4c, 0x89, 0xc0,             // mov rax, r8
        0xc3,                         // done: ret
    ];
    let id = module.declare_function("parcel_write_all", Linkage::Local, sig)?;
    module.define_function_bytes(id, 1, WRITE, &[])?;
    Ok(id)
}
