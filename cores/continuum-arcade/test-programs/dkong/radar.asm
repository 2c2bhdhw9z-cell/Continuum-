; Radar Scope board test: what the board shows behind the tiles (GPL-3.0-only, cArcade's own).
; Mostly blank tiles, so the glow, the grid and the stars show through, with some tiles and a
; column of moving sprites over them. The grid is switched on, off and on again, its colour
; changes every 16 frames and again in the middle of each frame, and the screen is flipped for a
; while. Latch 6H bit 2 stays off: the noise it mixes in is random in MAME.

    DEFINE OUTNAME "radar.bin"
    include "hw.inc"
    include "start.inc"

GRIDCOL equ 0x7C80
GRIDON  equ 0x7D81

init:
    ld hl, VRAM
    ld bc, 0x400
    xor a
    call fill
    ld hl, SPRRAM
    ld bc, 0x400
    xor a
    call fill
    ld hl, SPRLIST
    ld bc, 0x180
    xor a
    call fill
    ld hl, VRAM + 14 * 32 + 4
    ld b, 24
    ld a, 0x40
.t: ld (hl), a
    inc a
    inc hl
    djnz .t
    ld ix, SPRLIST
    ld b, 8
    ld c, 40
.s: ld (ix + 0), c
    ld a, c
    add a, 0x23
    ld (ix + 1), a
    ld (ix + 2), b
    ld (ix + 3), c
    ld a, c
    add a, 21
    ld c, a
    ld de, 4
    add ix, de
    djnz .s
    ld a, 1
    ld (DMAON), a
    jp run

frame:
    ex de, hl               ; DE = the frame count
    ld hl, steps
.n: ld a, (hl)
    cp 0xFF
    jr z, .colour
    ld c, a
    inc hl
    ld b, (hl)              ; BC = the step's frame
    inc hl
    ld a, c
    cp e
    jr nz, .skip
    ld a, b
    cp d
    jr nz, .skip
    push de
    ld e, (hl)
    inc hl
    ld d, (hl)
    inc hl
    ld a, (hl)
    inc hl
    ld (de), a
    pop de
    jr .n
.skip:
    inc hl
    inc hl
    inc hl
    jr .n
.colour:
    ld a, e
    rrca
    rrca
    rrca
    rrca
    ld (GRIDCOL), a
    ; The sprites move.
    ld ix, SPRLIST
    ld b, 8
.m: inc (ix + 0)
    dec (ix + 3)
    ld de, 4
    add ix, de
    djnz .m
    ret

; Partway down the picture the grid's colour changes.
idle:
    ld bc, 904
    call delay
    ld a, (FRAMES)
    ld (GRIDCOL), a
    ret

    MACRO AT frame, address, value
    DW frame
    DW address
    DB value
    ENDM

steps:
    AT 20, GRIDON, 1
    AT 120, FLIP, 1
    AT 150, FLIP, 0
    AT 200, GRIDON, 0
    AT 240, GRIDON, 1
    DB 0xFF

    include "end.inc"
