; Banks 0 and 1. Both routines are at the start of the switched window.
.segment "BANK0"
show0:  lda #$11
        sta result0
        rts

.segment "BANK1"
show1:  lda message
        sta result1
        rts

; A second segment in bank 1, on the next page.
.segment "TEXT1"
message: .byte $22
