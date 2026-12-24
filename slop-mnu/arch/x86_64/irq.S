.text
.global apic_timer_entry
#ifdef __ELF__
.type apic_timer_entry,@function
#endif
apic_timer_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_1
    swapgs
.Lirq_swap_in_1:
    /* An interrupt can preempt user code and return to it, and it can also
       preempt kernel code in the middle of an SSE computation. Save the SSE
       register file around the handler; context switches save their own
       copy, but they cannot recover what the handler has already clobbered. */
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    /* DIAG-MS93: record entry RSP if GS is live (zero before bringup). */
    mov $0xc0000101, %ecx
    rdmsr
    test %edx, %edx
    jne 1f
    test %eax, %eax
    je 2f
1:  movq %r15, %gs:88
2:
    /* The vector register save area and the pushed registers lie between
       the stack pointer and the frame of the processor, so the code
       segment is 384 bytes above the stack pointer: 256 bytes of vector
       registers, 120 bytes of general registers, then the program counter
       and the code segment. */
    mov 384(%r15), %rdi
    and $-16, %rsp
    call apic_timer_rust
    mov %r15, %rsp
    /* A2 stop trap: if the handler armed a stop for the interrupted user
       task, set TF so it traps into #DB immediately after IRET, where the
       stop runs on the task's own kernel stack (IST handlers cannot
       schedule). Frame: CS at 384(%r15), RFLAGS at 392(%r15).
       Skip entirely before GS is live (same guard as the entry path). */
    mov $0xc0000101, %ecx
    rdmsr
    test %edx, %edx
    jne 8f
    test %eax, %eax
    je 9f
8:  cmpb $0, %gs:96
    je 9f
    movq 384(%r15), %rax
    andq $3, %rax
    cmpq $3, %rax
    jne 9f
    movb $0, %gs:96
    orq $0x100, 392(%r15)
9:
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    /* The save area lies at the stack pointer the pops have left, because
       the vector registers were saved from that place. */
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_2
    swapgs
.Lirq_swap_out_2:
    iretq
#ifdef __ELF__
.size apic_timer_entry,.-apic_timer_entry
#endif

.text
.global apic_resched_entry
#ifdef __ELF__
.type apic_resched_entry,@function
#endif
apic_resched_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_3
    swapgs
.Lirq_swap_in_3:
    /* A reschedule IPI can preempt kernel code with live SSE state, so the
       register file is saved around the handler exactly like the timer. */
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    /* DIAG-MS93: record entry RSP if GS is live (zero before bringup). */
    mov $0xc0000101, %ecx
    rdmsr
    test %edx, %edx
    jne 1f
    test %eax, %eax
    je 3f
1:      movq %r15, %gs:88
3:
    mov 384(%r15), %rdi
    and $-16, %rsp
    call apic_resched_rust
    mov %r15, %rsp
    /* A2 stop trap: same as the timer entry (CS at 384, RFLAGS at 392),
       with the same before-GS-liveness guard. */
    mov $0xc0000101, %ecx
    rdmsr
    test %edx, %edx
    jne 8f
    test %eax, %eax
    je 9f
8:  cmpb $0, %gs:96
    je 9f
    movq 384(%r15), %rax
    andq $3, %rax
    cmpq $3, %rax
    jne 9f
    movb $0, %gs:96
    orq $0x100, 392(%r15)
9:
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_4
    swapgs
.Lirq_swap_out_4:
    iretq
#ifdef __ELF__
.size apic_resched_entry,.-apic_resched_entry
#endif

.text
.global irq_test_entry
#ifdef __ELF__
.type irq_test_entry,@function
#endif
irq_test_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_5
    swapgs
.Lirq_swap_in_5:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_test_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_6
    swapgs
.Lirq_swap_out_6:
    iretq
#ifdef __ELF__
.size irq_test_entry,.-irq_test_entry
#endif

.text
.global irq_test2_entry
#ifdef __ELF__
.type irq_test2_entry,@function
#endif
irq_test2_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_7
    swapgs
.Lirq_swap_in_7:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_test2_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_8
    swapgs
.Lirq_swap_out_8:
    iretq
#ifdef __ELF__
.size irq_test2_entry,.-irq_test2_entry
#endif

.text
.global irq_msi0_entry
#ifdef __ELF__
.type irq_msi0_entry,@function
#endif
irq_msi0_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_9
    swapgs
.Lirq_swap_in_9:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi0_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_10
    swapgs
.Lirq_swap_out_10:
    iretq
#ifdef __ELF__
.size irq_msi0_entry,.-irq_msi0_entry
#endif

.text
.global irq_msi1_entry
#ifdef __ELF__
.type irq_msi1_entry,@function
#endif
irq_msi1_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_11
    swapgs
.Lirq_swap_in_11:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi1_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_12
    swapgs
.Lirq_swap_out_12:
    iretq
#ifdef __ELF__
.size irq_msi1_entry,.-irq_msi1_entry
#endif

.text
.global irq_msi2_entry
#ifdef __ELF__
.type irq_msi2_entry,@function
#endif
irq_msi2_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_13
    swapgs
.Lirq_swap_in_13:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi2_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_14
    swapgs
.Lirq_swap_out_14:
    iretq
#ifdef __ELF__
.size irq_msi2_entry,.-irq_msi2_entry
#endif

.text
.global irq_msi3_entry
#ifdef __ELF__
.type irq_msi3_entry,@function
#endif
irq_msi3_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_15
    swapgs
.Lirq_swap_in_15:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi3_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_16
    swapgs
.Lirq_swap_out_16:
    iretq
#ifdef __ELF__
.size irq_msi3_entry,.-irq_msi3_entry
#endif

.text
.global irq_msi4_entry
#ifdef __ELF__
.type irq_msi4_entry,@function
#endif
irq_msi4_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_17
    swapgs
.Lirq_swap_in_17:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi4_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_18
    swapgs
.Lirq_swap_out_18:
    iretq
#ifdef __ELF__
.size irq_msi4_entry,.-irq_msi4_entry
#endif

.text
.global irq_msi5_entry
#ifdef __ELF__
.type irq_msi5_entry,@function
#endif
irq_msi5_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_19
    swapgs
.Lirq_swap_in_19:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi5_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_20
    swapgs
.Lirq_swap_out_20:
    iretq
#ifdef __ELF__
.size irq_msi5_entry,.-irq_msi5_entry
#endif

.text
.global irq_msi6_entry
#ifdef __ELF__
.type irq_msi6_entry,@function
#endif
irq_msi6_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_21
    swapgs
.Lirq_swap_in_21:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi6_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_22
    swapgs
.Lirq_swap_out_22:
    iretq
#ifdef __ELF__
.size irq_msi6_entry,.-irq_msi6_entry
#endif

.text
.global irq_msi7_entry
#ifdef __ELF__
.type irq_msi7_entry,@function
#endif
irq_msi7_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_23
    swapgs
.Lirq_swap_in_23:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_msi7_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_24
    swapgs
.Lirq_swap_out_24:
    iretq
#ifdef __ELF__
.size irq_msi7_entry,.-irq_msi7_entry
#endif
.global irq_intx_entry
#ifdef __ELF__
.type irq_intx_entry,@function
#endif
irq_intx_entry:
    cld
    testb $3, 8(%rsp)
    jz .Lirq_swap_in_25
    swapgs
.Lirq_swap_in_25:
    sub $256, %rsp
    movups %xmm0,0(%rsp)
    movups %xmm1,16(%rsp)
    movups %xmm2,32(%rsp)
    movups %xmm3,48(%rsp)
    movups %xmm4,64(%rsp)
    movups %xmm5,80(%rsp)
    movups %xmm6,96(%rsp)
    movups %xmm7,112(%rsp)
    movups %xmm8,128(%rsp)
    movups %xmm9,144(%rsp)
    movups %xmm10,160(%rsp)
    movups %xmm11,176(%rsp)
    movups %xmm12,192(%rsp)
    movups %xmm13,208(%rsp)
    movups %xmm14,224(%rsp)
    movups %xmm15,240(%rsp)
    push %rax
    push %rcx
    push %rdx
    push %rsi
    push %rdi
    push %r8
    push %r9
    push %r10
    push %r11
    push %rbx
    push %rbp
    push %r12
    push %r13
    push %r14
    push %r15
    mov %rsp, %r15
    and $-16, %rsp
    call irq_intx_rust
    mov %r15, %rsp
    pop %r15
    pop %r14
    pop %r13
    pop %r12
    pop %rbp
    pop %rbx
    pop %r11
    pop %r10
    pop %r9
    pop %r8
    pop %rdi
    pop %rsi
    pop %rdx
    pop %rcx
    pop %rax
    movups 0(%rsp),%xmm0
    movups 16(%rsp),%xmm1
    movups 32(%rsp),%xmm2
    movups 48(%rsp),%xmm3
    movups 64(%rsp),%xmm4
    movups 80(%rsp),%xmm5
    movups 96(%rsp),%xmm6
    movups 112(%rsp),%xmm7
    movups 128(%rsp),%xmm8
    movups 144(%rsp),%xmm9
    movups 160(%rsp),%xmm10
    movups 176(%rsp),%xmm11
    movups 192(%rsp),%xmm12
    movups 208(%rsp),%xmm13
    movups 224(%rsp),%xmm14
    movups 240(%rsp),%xmm15
    add $256, %rsp
    testb $3, 8(%rsp)
    jz .Lirq_swap_out_26
    swapgs
.Lirq_swap_out_26:
    iretq
#ifdef __ELF__
.size irq_intx_entry,.-irq_intx_entry
#endif
