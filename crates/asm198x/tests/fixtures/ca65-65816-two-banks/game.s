; Code in bank 0 that calls, jumps to and reads from bank 1.
.p816
.smart

.segment "ZEROPAGE"
ptr:    .res 3

.segment "WRAM": far
result: .res 2
buffer: .res 16

.segment "CODE"
.a8
.i16
reset:
        clc
        xce
        rep #$10
        sep #$20
        ldx #.loword(stack_top)
        txs
        jsl add_bytes           ; a call into bank 1
        ldx #0
copy:
        lda f:table,x           ; a long read, by a label in a far segment
        sta f:buffer,x
        inx
        cpx #4
        bne copy
        lda #<table             ; its three bytes, one at a time
        sta ptr
        lda #>table
        sta ptr+1
        lda #^table
        sta ptr+2
        lda [ptr]
        lda #.bankbyte(add_bytes)
        pha
        plb
        lda a:.loword(table),x  ; its low word, with the bank in the register
        ldx #.loword(add_bytes)
        ldx #.hiword(table)
        pea .loword(table)
        per copy
        brl onward
onward:
        jml far_away
back:
        stp
pointers:
        .faraddr add_bytes, table, reset, far_away+1
        .addr add_bytes, reset  ; `.addr` keeps the low word on the 65816
        .word .loword(far_away)
        .dword table
        .dbyt near_data
        .byte <table, >table, ^table, ^reset
        .word .bank(near_data), .bank(reset)
        .lobytes table, far_away
        .hibytes table, far_away
        .bankbytes table, far_away
stack_top = $7E1FFF

; A segment of two-byte addresses, in bank 1. Its code reaches its own labels
; without their bank.
.segment "CODE1"
.a8
.i16
add_bytes:
        phb
        phk
        plb
        lda near_data
        clc
        adc near_data+1
        ldx #.loword(near_data)
        adc near_data,y
        sta f:result
        jsr local
        jsr (vectors,x)
        plb
        rtl
local:
        rts
far_away:
        mvn #^table, #^buffer
        jmp here
here:
        jml back
vectors:
        .addr local, here
near_data:
        .byte $01, $02

.segment "DATA1": far
table:  .byte $10, $20, $30, $40
        .faraddr table, here

.segment "VECTORS"
        .res 24
        .addr reset
        .word 0
