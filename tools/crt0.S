.syntax unified
.thumb
.text
.globl _start
.type _start, %function
_start:
    mov r0, sp
    movs r1, #0
    adr r2, .Lmain
    ldr r2, [r2]
    add r2, pc
    adr r3, .Lstructors
    bl __libc_init
.Lloop:
    b .Lloop

.align 2
.Lmain:
    .word main - (. + 4)
.Lstructors:
    .word 0
    .word 0
    .word 0
