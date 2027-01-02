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
