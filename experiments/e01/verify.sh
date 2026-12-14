#!/bin/sh
set -eu
name=$1
cc -std=c11 -Wall -Wextra -Werror -fPIC -c report.c -o report.o
cc -pie -Wl,-z,text,-z,noexecstack "$name.o" report.o -o "$name"
file "$name.o" "$name"
readelf -h -rW "$name.o" > "$name.object.txt"
readelf -h -l -d -VW "$name" > "$name.elf.txt"
objdump -dr "$name.o" > "$name.asm"
printf 'Hello, World!\n42\n' > expected
"./$name" > "$name.out" 2> "$name.err"
cmp expected "$name.out"
test ! -s "$name.err"
grep -q 'Type:.*REL' "$name.object.txt"
grep -q 'Type:.*DYN' "$name.elf.txt"
grep -q 'FLAGS_1.*PIE' "$name.elf.txt"
grep -q 'e01_report' "$name.object.txt"
sha256sum "$name.o" report.o "$name" "$name.out"
