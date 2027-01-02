; NASM x86-64 Linux. Intentionally limited to low-level Fibonacci and prime.
default rel
global main
extern strtol
extern strcmp
extern printf
extern clock_gettime
section .rodata
fib: db 'fib',0
prime: db 'prime',0
startup: db 'startup',0
format: db '%ld %ld',10,0
section .bss
clock_a: resq 2
clock_b: resq 2
section .text
main:
 push rbp
 mov rbp,rsp
 push rbx
 push r12
 push r13
 push r14
 push r15
 sub rsp,8
 mov r12,rsi
 mov rdi,[rsi+16]
 xor esi,esi
 mov edx,10
 call strtol
 mov r13,rax
 mov rdi,[r12+8]
 lea rsi,[startup]
 call strcmp
 test eax,eax
 jz .startup
 mov edi,1
 lea rsi,[clock_a]
 call clock_gettime
 mov rdi,[r12+8]
 lea rsi,[fib]
 call strcmp
 test eax,eax
 jz .fib
 mov rdi,[r12+8]
 lea rsi,[prime]
 call strcmp
 test eax,eax
 jz .prime
 mov r14,-1
 jmp .done
.startup:
 mov r14,42
 xor r15,r15
 jmp .print
.fib:
 xor r14,r14
 mov rbx,1
 xor r12,r12
.fibloop:
 cmp r12,r13
 jge .done
 lea rax,[r14+rbx]
 xor edx,edx
 mov rcx,1000000007
 div rcx
 mov r14,rbx
 mov rbx,rdx
 inc r12
 jmp .fibloop
.prime:
 xor r14,r14
 mov r12,2
.primeloop:
 cmp r12,r13
 jg .done
 mov rbx,2
.divloop:
 mov rax,rbx
 imul rax,rbx
 cmp rax,r12
 jg .isprime
 mov rax,r12
 cqo
 idiv rbx
 test rdx,rdx
 jz .nextprime
 inc rbx
 jmp .divloop
.isprime:
 inc r14
.nextprime:
 inc r12
 jmp .primeloop
.done:
 mov edi,1
 lea rsi,[clock_b]
 call clock_gettime
 mov rax,[clock_b]
 sub rax,[clock_a]
 imul rax,1000000
 mov r15,rax
 mov rax,[clock_b+8]
 sub rax,[clock_a+8]
 cqo
 mov rcx,1000
 idiv rcx
 add r15,rax
.print:
 lea rdi,[format]
 mov rsi,r14
 mov rdx,r15
 xor eax,eax
 call printf
 add rsp,8
 pop r15
 pop r14
 pop r13
 pop r12
 pop rbx
 pop rbp
 xor eax,eax
 ret
