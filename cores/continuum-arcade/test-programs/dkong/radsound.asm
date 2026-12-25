; Radar Scope board test: the sound (GPL-3.0-only, cArcade's own), the main CPU's side; the 8035
; runs dksnd.a48. A DAC tone, then the board's analogue sounds from latch 6H: bit 0 with bit 6
; (which lets its oscillator and the noise's divider run) and without, bits 1 and 2 with it, bit
; 7, and all of them over a tone.

    DEFINE OUTNAME "radsound.bin"
    include "hw.inc"
    include "start.inc"
    include "sound.inc"

C   equ 0x0F                ; the board inverts the command's low four bits

script:
    STEP 6, S_SEG, 1
    STEP 6, S_CMD, 1 ^ C
    STEP 40, S_SEG, 2
    STEP 40, S_CMD, 0 ^ C
    STEP 60, S_SEG, 3
    STEP 60, S_6H, 0x80 + 6
    STEP 60, S_6H, 0x80 + 0
    STEP 90, S_SEG, 4
    STEP 90, S_6H, 0
    STEP 130, S_SEG, 5
    STEP 130, S_6H, 6
    STEP 130, S_6H, 0x80 + 0
    STEP 150, S_SEG, 6
    STEP 150, S_6H, 0
    STEP 180, S_SEG, 7
    STEP 180, S_6H, 0x80 + 6
    STEP 180, S_6H, 0x80 + 1
    STEP 210, S_SEG, 8
    STEP 210, S_6H, 1
    STEP 250, S_SEG, 9
    STEP 250, S_6H, 0x80 + 2
    STEP 280, S_SEG, 10
    STEP 280, S_6H, 2
    STEP 330, S_SEG, 11
    STEP 330, S_6H, 6
    STEP 330, S_6H, 0x80 + 7
    STEP 420, S_SEG, 12
    STEP 420, S_6H, 7
    STEP 450, S_SEG, 13
    STEP 450, S_CMD, 1 ^ C
    STEP 450, S_6H, 0x80 + 6
    STEP 450, S_6H, 0x80 + 7
    STEP 455, S_6H, 0x80 + 0
    STEP 460, S_6H, 0x80 + 1
    STEP 465, S_6H, 0x80 + 2
    STEP 480, S_6H, 0
    STEP 490, S_6H, 1
    STEP 500, S_6H, 2
    STEP 520, S_SEG, 14
    STEP 520, S_CMD, 0 ^ C
    STEP 520, S_6H, 7
    STEP 520, S_6H, 6
    DB S_END

    include "end.inc"
