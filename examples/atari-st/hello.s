; Hello from an Atari ST program that TOS loads and relocates.
;
;   asm198x --dialect vasm --tos hello.s -o hello.tos
;
; Runs on any 68000 ST, under any version of TOS. It prints a line for each
; pointer in a table, waits for a key, and goes back to the desktop. The table
; is in one segment and the text it points to in another, so each entry has to
; be fixed up when the program loads.

	section text

start:	lea	lines,a3		; an address in another segment
.next:	move.l	(a3)+,d0
	beq.s	.done
	move.l	d0,-(sp)
	move.w	#9,-(sp)		; Cconws: print a string
	trap	#1
	addq.l	#6,sp
	addq.w	#1,printed
	bra.s	.next

.done:	move.w	#1,-(sp)		; Cconin: wait for a key
	trap	#1
	addq.l	#2,sp
	clr.w	-(sp)			; Pterm0: back to the desktop
	trap	#1

	section data

lines:	dc.l	hello,where,0
hello:	dc.b	'Hello from Asm198x!',13,10,0
where:	dc.b	'TOS found this line by itself.',13,10,0

	section bss

printed: ds.w	1
