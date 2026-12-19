.globl _jaic_main
.globl _memcpy
.globl _memmove
.globl _memset
.globl _memcmp
.globl _abort
.globl _write
.globl _sin
.globl _sinf
.globl _cos
.globl _cosf
.globl _floor
.globl _floorf
.globl _ceil
.globl _ceilf
.globl _round
.globl _roundf
.globl _trunc
.globl _truncf
.globl _nearbyint
.globl _nearbyintf
.globl _fma
.globl _fmaf
.globl ___divti3
.globl ___udivti3
.globl ___modti3
.globl ___umodti3
.globl ___fixdfti
.globl ___fixunsdfti
.globl ___floattidf
.globl ___floatuntidf
.globl ___floattisf
.globl ___floatuntisf
.section __TEXT,__text,regular,pure_instructions
.p2align 4
_sum8.300:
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
_jaic_main:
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
	call	_sum8.300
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
