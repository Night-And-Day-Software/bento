/* Linux x86-64 process entry for Parcel executables without C imports.
 * The kernel supplies argc and argv on the stack. Test dispatch uses
 * both arguments. Ordinary main functions ignore the extra registers. */
.text
.globl _start
.type _start, @function
_start:
    xor %ebp, %ebp
    mov (%rsp), %edi
    lea 8(%rsp), %rsi
    and $-16, %rsp
    call main
    mov %eax, %edi
    mov $231, %eax  /* exit_group */
    syscall
    ud2
.size _start, .-_start
.section .note.GNU-stack,"",@progbits

/* Private implementations for freestanding images only. No foreign code
 * is linked on this path. The SysV ABI guarantees a clear direction flag. */
.text
.globl memcpy
.type memcpy, @function
memcpy:
    mov %rdi, %rax
    mov %rdx, %rcx
    rep movsb
    ret
.size memcpy, .-memcpy

.globl memset
.type memset, @function
memset:
    mov %rdi, %r8
    mov %esi, %eax
    mov %rdx, %rcx
    rep stosb
    mov %r8, %rax
    ret
.size memset, .-memset

.globl strlen
.type strlen, @function
strlen:
    xor %eax, %eax
1:  cmpb $0, (%rdi,%rax)
    je 2f
    inc %rax
    jmp 1b
2:  ret
.size strlen, .-strlen

.globl strcmp
.type strcmp, @function
strcmp:
1:  movzbl (%rdi), %eax
    movzbl (%rsi), %edx
    sub %edx, %eax
    jne 2f
    inc %rdi
    inc %rsi
    test %edx, %edx
    jne 1b
2:  ret
.size strcmp, .-strcmp

.globl abort
.type abort, @function
abort:
    ud2
.size abort, .-abort

/* FPREM truncates the quotient. Repeat partial reductions while C2 is set. */
.macro remainder name, suffix, move
.globl \name
.type \name, @function
\name:
    \move %xmm1, -8(%rsp)
    fld\suffix -8(%rsp)
    \move %xmm0, -8(%rsp)
    fld\suffix -8(%rsp)
1:  fprem
    fnstsw %ax
    test $0x400, %ax
    jnz 1b
    fstp\suffix -8(%rsp)
    fstp %st(0)
    \move -8(%rsp), %xmm0
    ret
.size \name, .-\name
.endm
remainder fmod, l, movsd
remainder fmodf, s, movss

/* The test dispatcher passes one nonnegative decimal suite index. */
.globl atoi
.type atoi, @function
atoi:
    xor %eax, %eax
1:  movzbl (%rdi), %edx
    sub $48, %edx
    cmp $9, %edx
    ja 2f
    imul $10, %eax
    add %edx, %eax
    inc %rdi
    jmp 1b
2:  ret
.size atoi, .-atoi
