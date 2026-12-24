; Calls a routine in three switched banks of a UxROM cartridge, and shows a
; green screen if each one ran and red if any did not. The results stay in
; zero page, and `done` holds the number of the fixed bank at the end.

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
PPUADDR   = $2006
PPUDATA   = $2007
GREEN     = $2A
RED       = $16

.segment "HEADER"
        .byte "NES", $1A, 8, 0, $20, 0
        .res 8, 0

.segment "ZEROPAGE"
result0: .res 1
result1: .res 1
result5: .res 1
done:    .res 1

.include "low.inc"
.include "high.inc"

.segment "CODE"
; UxROM has bus conflicts, so a bank number is written over itself.
banks:  .byte 0, 1, 2, 3, 4, 5, 6, 7

reset:  sei
        cld
        ldx #$FF
        txs
        inx
        stx PPUCTRL
        stx PPUMASK
        stx result0
        stx result1
        stx result5
        stx done

        ldy #<.bank(show0)
        jsr switch
        jsr show0
        ldy #<.bank(show1)
        jsr switch
        jsr show1
        ldy #<.bank(show5)
        jsr switch
        jsr show5

        ldx #RED
        lda result0
        cmp #$11
        bne colour
        lda result1
        cmp #$22
        bne colour
        lda result5
        cmp #$55
        bne colour
        ldx #GREEN

; The PPU ignores writes to its address until it has warmed up.
colour: bit PPUSTATUS
warm1:  bit PPUSTATUS
        bpl warm1
warm2:  bit PPUSTATUS
        bpl warm2
        lda #$3F
        sta PPUADDR
        lda #$00
        sta PPUADDR
        stx PPUDATA
        sta PPUADDR
        sta PPUADDR
        lda #<.bank(reset)
        sta done
forever: jmp forever

switch: lda banks,y
        sta banks,y
        rts

nmi:    rti

.segment "VECTORS"
        .addr nmi, reset, nmi
