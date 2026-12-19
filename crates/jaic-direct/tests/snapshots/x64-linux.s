.globl jaic_main
.globl memcpy
.globl memmove
.globl memset
.globl memcmp
.globl abort
.globl write
.globl sin
.globl sinf
.globl cos
.globl cosf
.globl floor
.globl floorf
.globl ceil
.globl ceilf
.globl round
.globl roundf
.globl trunc
.globl truncf
.globl nearbyint
.globl nearbyintf
.globl fma
.globl fmaf
.globl __divti3
.globl __udivti3
.globl __modti3
.globl __umodti3
.globl __fixdfti
.globl __fixunsdfti
.globl __floattidf
.globl __floatuntidf
.globl __floattisf
.globl __floatuntisf
.section .text,"ax",@progbits
.p2align 4
.type sum8.300,@function
sum8.300:
.size sum8.300, 1
	pushq	%rbp
	movq	%rsp, %rbp
	subq	$16, %rsp
	movq	16(%rbp), %r11
	movq	%r11, -8(%rbp)
	movq	24(%rbp), %r11
	movq	%r11, -16(%rbp)
.L0_0:
	addq	%rsi, %rdi
	addq	%rdx, %rdi
	addq	%rcx, %rdi
	addq	%r8, %rdi
	addq	%r9, %rdi
	movq	-8(%rbp), %rax
	addq	%rax, %rdi
	movq	-16(%rbp), %rax
	addq	%rax, %rdi
	movabsq	$4611686018427387904, %r11
	movq	%r11, %xmm1
	mulsd	%xmm1, %xmm0
	movq	%rdi, %rax
	movq	%rbp, %rsp
	popq	%rbp
	ret
.type jaic_main,@function
jaic_main:
.size jaic_main, 1
	pushq	%rbp
	movq	%rsp, %rbp
	subq	$20016, %rsp
.L0_1:
	movabsq	$4608308318706860032, %r11
	movq	%r11, %xmm0
	movl	$69, %r11d
	movq	%r11, (%rsp)
	movl	$80, %r11d
	movq	%r11, 8(%rsp)
	movl	$3, %edi
	movl	$14, %esi
	movl	$25, %edx
	movl	$36, %ecx
	movl	$47, %r8d
	movl	$58, %r9d
	call	sum8.300@PLT
	movq	%rax, -4000(%rbp)
	movl	$7, %r11d
	cqto
	idivq	%r11
.L0_2:
	movabsq	$4611686018427387904, %r11
	movq	%r11, %xmm1
	ucomisd	%xmm1, %xmm0
	seta	%cl
	movzbl	%cl, %ecx
	movzbl	%cl, %edx
	addq	%rdx, %rax
	movq	%rbp, %rsp
	popq	%rbp
	ret
.section .note.GNU-stack,"",@progbits
