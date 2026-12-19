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
.section .text,"xr"
.p2align 4
sum8.300:
	pushq	%rbp
	movq	%rsp, %rbp
	subq	$48, %rsp
	jmp	.L0_1
.L0_2:
	movq	48(%rbp), %r11
	movq	%r11, -8(%rbp)
	movq	56(%rbp), %r11
	movq	%r11, -16(%rbp)
	movq	64(%rbp), %r11
	movq	%r11, -24(%rbp)
	movq	72(%rbp), %r11
	movq	%r11, -32(%rbp)
	movsd	80(%rbp), %xmm5
	movsd	%xmm5, -40(%rbp)
.L0_0:
	addq	%rdx, %rcx
	addq	%r8, %rcx
	addq	%r9, %rcx
	movq	-8(%rbp), %rax
	addq	%rax, %rcx
	movq	-16(%rbp), %rax
	addq	%rax, %rcx
	movq	-24(%rbp), %rax
	addq	%rax, %rcx
	movq	-32(%rbp), %rax
	addq	%rax, %rcx
	movabsq	$4611686018427387904, %r11
	movq	%r11, %xmm0
	movsd	-40(%rbp), %xmm1
	mulsd	%xmm0, %xmm1
	movq	%rcx, %rax
	movaps	%xmm1, %xmm0
	leaq	(%rbp), %rsp
	popq	%rbp
	ret
.L0_1:
	jmp	.L0_2
jaic_main:
	pushq	%rbp
	movq	%rsp, %rbp
	subq	$20096, %rsp
	jmp	.L0_4
.L0_5:
.L0_3:
	movabsq	$4608308318706860032, %r11
	movq	%r11, %xmm0
	movl	$47, %r11d
	movq	%r11, 32(%rsp)
	movl	$58, %r11d
	movq	%r11, 40(%rsp)
	movl	$69, %r11d
	movq	%r11, 48(%rsp)
	movl	$80, %r11d
	movq	%r11, 56(%rsp)
	movaps	%xmm0, %xmm5
	movsd	%xmm5, 64(%rsp)
	movl	$3, %ecx
	movl	$14, %edx
	movl	$25, %r8d
	movl	$36, %r9d
	movsd	%xmm0, -20008(%rbp)
	call	sum8.300
	movq	%rax, -4000(%rbp)
	movl	$7, %r11d
	cqto
	idivq	%r11
.L0_6:
	movabsq	$4611686018427387904, %r11
	movq	%r11, %xmm1
	ucomisd	%xmm1, %xmm0
	seta	%cl
	movzbl	%cl, %ecx
	movzbl	%cl, %edx
	addq	%rdx, %rax
	leaq	(%rbp), %rsp
	popq	%rbp
	ret
.L0_4:
	movq	-4096(%rbp), %r11
	movq	-8192(%rbp), %r11
	movq	-12288(%rbp), %r11
	movq	-16384(%rbp), %r11
	movq	-20096(%rbp), %r11
	jmp	.L0_5
