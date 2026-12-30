
.worktrees/hb-ft-2x-raster-delta-guard/target/paired/release/sofel-diverse-char-research:	file format mach-o arm64

Disassembly of section __TEXT,__text:

00000001000abcc0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded>:
; _RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded():
1000abcc0:     	stp	d9, d8, [sp, #-0x70]!
1000abcc4:     	stp	x28, x27, [sp, #0x10]
1000abcc8:     	stp	x26, x25, [sp, #0x20]
1000abccc:     	stp	x24, x23, [sp, #0x30]
1000abcd0:     	stp	x22, x21, [sp, #0x40]
1000abcd4:     	stp	x20, x19, [sp, #0x50]
1000abcd8:     	stp	x29, x30, [sp, #0x60]
1000abcdc:     	add	x29, sp, #0x60
1000abce0:     	sub	sp, sp, #0x290
1000abce4:     	mov	x20, x0
1000abce8:     	ldp	w8, w9, [x1]
1000abcec:     	asr	w16, w8, #6
1000abcf0:     	ldp	w10, w11, [x1, #0x8]
1000abcf4:     	sxtw	x11, w11
1000abcf8:     	sbfx	x22, x9, #6, #26
1000abcfc:     	asr	w9, w10, #6
1000abd00:     	and	w10, w10, #0x3f
1000abd04:     	add	w10, w10, #0x3f
1000abd08:     	and	x12, x11, #0x3f
1000abd0c:     	add	x12, x12, #0x3f
1000abd10:     	lsr	x12, x12, #6
1000abd14:     	add	x19, x12, x11, asr #6
1000abd18:     	sub	w9, w9, w16
1000abd1c:     	add	w15, w9, w10, lsr #6
1000abd20:     	sub	x7, x19, x22
1000abd24:     	bic	w5, w15, w15, asr #31
1000abd28:     	bic	x6, x7, x7, asr #63
1000abd2c:     	ldrb	w17, [x1, #0x10]
1000abd30:     	str	xzr, [x4, #0x10]
1000abd34:     	cmp	w17, #0x0
1000abd38:     	mov	w9, #0x4                ; =4
1000abd3c:     	csinc	w10, w9, wzr, ne
1000abd40:     	ldr	x9, [x3, #0x1190]
1000abd44:     	str	x9, [sp, #0x190]
1000abd48:     	ldr	x9, [x3, #0x11a8]
1000abd4c:     	str	x9, [sp, #0x1b0]
1000abd50:     	ldr	x24, [x3, #0x11b0]
1000abd54:     	sbfx	x8, x8, #6, #26
1000abd58:     	neg	x8, x8, lsl #6
1000abd5c:     	cmp	x8, w8, sxtw
1000abd60:     	cset	w30, ne
1000abd64:     	str	x8, [sp, #0x1c8]
1000abd68:     	mov	x27, x8
1000abd6c:     	b.ne	0x1000aff50 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4290>
1000abd70:     	ldr	x9, [x3, #0x1178]
1000abd74:     	ldr	x8, [x3, #0x1180]
1000abd78:     	stp	x9, x8, [sp, #0x1a0]
1000abd7c:     	mov	w8, #-0x2000000         ; =-33554432
1000abd80:     	ldr	x9, [x3, #0x1198]
1000abd84:     	str	x9, [sp, #0x198]
1000abd88:     	sub	w9, w6, w19
1000abd8c:     	add	w8, w9, w8
1000abd90:     	lsl	w9, w9, #6
1000abd94:     	lsr	w3, w8, #26
1000abd98:     	cmp	x6, x19
1000abd9c:     	mov	w8, #-0x80000000        ; =-2147483648
1000abda0:     	cinv	w8, w8, ge
1000abda4:     	cmp	w3, #0x3e
1000abda8:     	str	w9, [sp, #0x1c4]
1000abdac:     	csel	w28, w9, w8, hi
1000abdb0:     	and	x21, x2, #0xffff
1000abdb4:     	add	x26, x5, w16, sxtw
1000abdb8:     	cmp	w15, #0x1
1000abdbc:     	str	x10, [sp, #0x1b8]
1000abdc0:     	b.lt	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abdc4:     	lsl	x8, x17, #1
1000abdc8:     	lsl	x9, x5, x8
1000abdcc:     	cmp	x9, #0x400
1000abdd0:     	b.hi	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abdd4:     	mov	w10, #-0x40000001       ; =-1073741825
1000abdd8:     	mov	w11, #0x7fffffff        ; =2147483647
1000abddc:     	add	w10, w27, w10
1000abde0:     	cmp	w10, w11
1000abde4:     	b.lo	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abde8:     	cmp	x7, #0x1
1000abdec:     	b.lt	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abdf0:     	add	w9, w9, #0x9
1000abdf4:     	and	x25, x9, #0xff8
1000abdf8:     	lsl	x8, x6, x8
1000abdfc:     	smaddl	x23, w25, w8, x25
1000abe00:     	cmp	x23, #0x40, lsl #12     ; =0x40000
1000abe04:     	b.hi	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abe08:     	ldrb	w8, [x4, #0x130]
1000abe0c:     	tbnz	w8, #0x0, 0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abe10:     	mov	w8, #-0x40000001        ; =-1073741825
1000abe14:     	add	w8, w28, w8
1000abe18:     	ldr	x9, [x4, #0x128]
1000abe1c:     	cmp	x9, #0x2, lsl #12       ; =0x2000
1000abe20:     	mov	w9, #0x7fffffff         ; =2147483647
1000abe24:     	ccmp	w8, w9, #0x0, hs
1000abe28:     	b.hs	0x1000abf40 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x280>
1000abe2c:     	cmp	x19, x22
1000abe30:     	csel	x8, x19, x22, lt
1000abe34:     	mov	w9, #0xffffff           ; =16777215
1000abe38:     	cmp	x19, x9
1000abe3c:     	b.gt	0x1000abff0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x330>
1000abe40:     	mov	x9, #-0x1000000         ; =-16777216
1000abe44:     	cmp	x8, x9
1000abe48:     	b.lt	0x1000abff0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x330>
1000abe4c:     	mov	w8, #0xffffff           ; =16777215
1000abe50:     	cmp	x26, x8
1000abe54:     	b.gt	0x1000abff0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x330>
1000abe58:     	mov	w8, #-0x1000000         ; =-16777216
1000abe5c:     	cmp	w16, w8
1000abe60:     	b.lt	0x1000abff0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x330>
1000abe64:     	orr	w8, w5, w6
1000abe68:     	lsr	w8, w8, #16
1000abe6c:     	cbnz	w8, 0x1000abff0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x330>
1000abe70:     	lsl	x8, x21, #4
1000abe74:     	cmp	x8, x5
1000abe78:     	b.lo	0x1000abff0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x330>
1000abe7c:     	cmp	x7, x8
1000abe80:     	b.gt	0x1000abff0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x330>
1000abe84:     	str	xzr, [x4, #0x100]
1000abe88:     	mul	x13, x6, x5
1000abe8c:     	str	x20, [sp, #0x178]
1000abe90:     	cbz	x13, 0x1000abfc8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x308>
1000abe94:     	ldr	x8, [x4, #0xf0]
1000abe98:     	cmp	x13, x8
1000abe9c:     	b.hi	0x1000b0130 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4470>
1000abea0:     	mov	x25, #0x0               ; =0
1000abea4:     	ldr	x26, [x4, #0xf8]
1000abea8:     	add	x8, x26, x25
1000abeac:     	subs	x22, x13, #0x1
1000abeb0:     	b.eq	0x1000abf24 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x264>
1000abeb4:     	add	x0, x26, x25
1000abeb8:     	mov	x1, x22
1000abebc:     	mov	x27, x4
1000abec0:     	mov	x20, x2
1000abec4:     	mov	x28, x16
1000abec8:     	stp	x24, x6, [sp, #0x180]
1000abecc:     	stp	x5, x19, [sp, #0x160]
1000abed0:     	mov	x23, x17
1000abed4:     	str	w30, [sp, #0x170]
1000abed8:     	mov	x24, x3
1000abedc:     	str	w15, [sp, #0x158]
1000abee0:     	mov	x19, x7
1000abee4:     	mov	x21, x13
1000abee8:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000abeec:     	mov	x13, x21
1000abef0:     	mov	x7, x19
1000abef4:     	ldr	w15, [sp, #0x158]
1000abef8:     	mov	x3, x24
1000abefc:     	ldr	w30, [sp, #0x170]
1000abf00:     	mov	x17, x23
1000abf04:     	ldp	x24, x6, [sp, #0x180]
1000abf08:     	ldp	x5, x19, [sp, #0x160]
1000abf0c:     	mov	x16, x28
1000abf10:     	mov	x2, x20
1000abf14:     	ldr	x20, [sp, #0x178]
1000abf18:     	mov	x4, x27
1000abf1c:     	add	x25, x25, x22
1000abf20:     	add	x8, x26, x25
1000abf24:     	strb	wzr, [x8]
1000abf28:     	add	x9, x25, #0x1
1000abf2c:     	mov	w8, #0x0                ; =0
1000abf30:     	str	x9, [x4, #0x100]
1000abf34:     	cmp	w15, #0x1
1000abf38:     	b.ge	0x1000abfdc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x31c>
1000abf3c:     	b	0x1000ac564 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x8a4>
1000abf40:     	cmp	x19, x22
1000abf44:     	csel	x8, x19, x22, lt
1000abf48:     	mov	w9, #0xffffff           ; =16777215
1000abf4c:     	cmp	x19, x9
1000abf50:     	b.gt	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abf54:     	mov	x9, #-0x1000000         ; =-16777216
1000abf58:     	cmp	x8, x9
1000abf5c:     	b.lt	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abf60:     	orr	w8, w5, w6
1000abf64:     	lsr	w8, w8, #16
1000abf68:     	cbnz	w8, 0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abf6c:     	mov	w8, #-0x1000000         ; =-16777216
1000abf70:     	cmp	w16, w8
1000abf74:     	b.lt	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abf78:     	mov	w8, #0xffffff           ; =16777215
1000abf7c:     	cmp	x26, x8
1000abf80:     	b.gt	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abf84:     	lsl	x8, x21, #4
1000abf88:     	cmp	x8, x5
1000abf8c:     	b.lo	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abf90:     	cmp	x7, x8
1000abf94:     	b.gt	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000abf98:     	tst	w17, #0xff
1000abf9c:     	cset	w8, ne
1000abfa0:     	eor	w9, w17, #0x1
1000abfa4:     	and	w11, w8, w9
1000abfa8:     	ldr	x13, [sp, #0x1a8]
1000abfac:     	cbz	x13, 0x1000aceec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x122c>
1000abfb0:     	lsl	w8, w5, #6
1000abfb4:     	lsl	w9, w6, #6
1000abfb8:     	cmp	x13, #0x4
1000abfbc:     	b.hs	0x1000acd5c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x109c>
1000abfc0:     	mov	x10, #0x0               ; =0
1000abfc4:     	b	0x1000aceac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x11ec>
1000abfc8:     	mov	x9, #0x0                ; =0
1000abfcc:     	mov	w8, #0x0                ; =0
1000abfd0:     	str	x9, [x4, #0x100]
1000abfd4:     	cmp	w15, #0x1
1000abfd8:     	b.lt	0x1000ac564 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x8a4>
1000abfdc:     	cmp	x7, #0x1
1000abfe0:     	b.lt	0x1000ac564 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x8a4>
1000abfe4:     	cbz	w17, 0x1000ac020 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x360>
1000abfe8:     	cmp	w15, #0x2, lsl #12      ; =0x2000
1000abfec:     	b.lt	0x1000ac028 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x368>
1000abff0:     	mov	w8, #0xff               ; =255
1000abff4:     	strb	w8, [x20, #0x8]
1000abff8:     	str	xzr, [x20]
1000abffc:     	add	sp, sp, #0x290
1000ac000:     	ldp	x29, x30, [sp, #0x60]
1000ac004:     	ldp	x20, x19, [sp, #0x50]
1000ac008:     	ldp	x22, x21, [sp, #0x40]
1000ac00c:     	ldp	x24, x23, [sp, #0x30]
1000ac010:     	ldp	x26, x25, [sp, #0x20]
1000ac014:     	ldp	x28, x27, [sp, #0x10]
1000ac018:     	ldp	d9, d8, [sp], #0x70
1000ac01c:     	ret
1000ac020:     	mov	w8, #0x1                ; =1
1000ac024:     	b	0x1000ac02c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x36c>
1000ac028:     	mov	w8, #0x4                ; =4
1000ac02c:     	umull	x1, w8, w5
1000ac030:     	smull	x22, w8, w6
1000ac034:     	add	x11, x1, #0x1
1000ac038:     	ldr	x8, [x4, #0x128]
1000ac03c:     	udiv	x25, x8, x11
1000ac040:     	cmp	x25, #0x1
1000ac044:     	csinc	x8, x25, xzr, hi
1000ac048:     	cmp	x25, #0x3
1000ac04c:     	cset	w9, hi
1000ac050:     	ands	w9, w17, w9
1000ac054:     	and	x10, x8, #0xfffffffffffffffc
1000ac058:     	csel	x28, x10, x8, ne
1000ac05c:     	stp	x24, x6, [sp, #0x180]
1000ac060:     	str	x1, [sp, #0x150]
1000ac064:     	cbz	w17, 0x1000ac114 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x454>
1000ac068:     	cmp	x25, #0x4
1000ac06c:     	b.hs	0x1000ac114 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x454>
1000ac070:     	str	xzr, [x4, #0x70]
1000ac074:     	cbz	x13, 0x1000ac1d4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x514>
1000ac078:     	ldr	x8, [x4, #0x60]
1000ac07c:     	cmp	x13, x8
1000ac080:     	b.hi	0x1000b0260 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x45a0>
1000ac084:     	mov	x24, #0x0               ; =0
1000ac088:     	ldr	x27, [x4, #0x68]
1000ac08c:     	add	x0, x27, x24, lsl #1
1000ac090:     	cmp	x13, #0x1
1000ac094:     	b.eq	0x1000ac108 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x448>
1000ac098:     	lsl	x8, x13, #1
1000ac09c:     	sub	x1, x8, #0x2
1000ac0a0:     	stp	x13, x4, [sp, #0x130]
1000ac0a4:     	mov	x21, x2
1000ac0a8:     	str	w16, [sp, #0x14c]
1000ac0ac:     	str	x19, [sp, #0x168]
1000ac0b0:     	mov	x19, x5
1000ac0b4:     	mov	x23, x17
1000ac0b8:     	str	w30, [sp, #0x170]
1000ac0bc:     	mov	x20, x3
1000ac0c0:     	str	w15, [sp, #0x158]
1000ac0c4:     	mov	x26, x11
1000ac0c8:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000ac0cc:     	mov	x11, x26
1000ac0d0:     	ldr	x1, [sp, #0x150]
1000ac0d4:     	ldr	w15, [sp, #0x158]
1000ac0d8:     	mov	x3, x20
1000ac0dc:     	ldr	w30, [sp, #0x170]
1000ac0e0:     	mov	x17, x23
1000ac0e4:     	mov	x5, x19
1000ac0e8:     	ldr	x19, [sp, #0x168]
1000ac0ec:     	ldr	w16, [sp, #0x14c]
1000ac0f0:     	mov	x2, x21
1000ac0f4:     	ldp	x8, x4, [sp, #0x130]
1000ac0f8:     	add	x8, x24, x8
1000ac0fc:     	add	x9, x27, x8, lsl #1
1000ac100:     	sub	x0, x9, #0x2
1000ac104:     	sub	x24, x8, #0x1
1000ac108:     	strh	wzr, [x0]
1000ac10c:     	add	x8, x24, #0x1
1000ac110:     	b	0x1000ac1d8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x518>
1000ac114:     	tbz	w9, #0x0, 0x1000ac1bc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4fc>
1000ac118:     	ldr	x23, [x4, #0x88]
1000ac11c:     	subs	x24, x5, x23
1000ac120:     	b.ls	0x1000ac1dc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x51c>
1000ac124:     	ldr	x8, [x4, #0x78]
1000ac128:     	sub	x8, x8, x23
1000ac12c:     	cmp	x24, x8
1000ac130:     	b.hi	0x1000b0364 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x46a4>
1000ac134:     	ldr	x27, [x4, #0x80]
1000ac138:     	add	x0, x27, x23, lsl #1
1000ac13c:     	cmp	x24, #0x2
1000ac140:     	b.lo	0x1000ac1ac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4ec>
1000ac144:     	lsl	x8, x24, #1
1000ac148:     	sub	x1, x8, #0x2
1000ac14c:     	stp	x11, x4, [sp, #0x130]
1000ac150:     	mov	x21, x2
1000ac154:     	str	w16, [sp, #0x14c]
1000ac158:     	str	x19, [sp, #0x168]
1000ac15c:     	mov	x19, x5
1000ac160:     	mov	x20, x17
1000ac164:     	str	w30, [sp, #0x170]
1000ac168:     	mov	x26, x3
1000ac16c:     	str	w15, [sp, #0x158]
1000ac170:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000ac174:     	ldp	x11, x4, [sp, #0x130]
1000ac178:     	ldr	x1, [sp, #0x150]
1000ac17c:     	ldr	w15, [sp, #0x158]
1000ac180:     	mov	x3, x26
1000ac184:     	ldr	w30, [sp, #0x170]
1000ac188:     	mov	x17, x20
1000ac18c:     	mov	x5, x19
1000ac190:     	ldr	x19, [sp, #0x168]
1000ac194:     	ldr	w16, [sp, #0x14c]
1000ac198:     	mov	x2, x21
1000ac19c:     	add	x8, x23, x24
1000ac1a0:     	add	x9, x27, x8, lsl #1
1000ac1a4:     	sub	x0, x9, #0x2
1000ac1a8:     	sub	x23, x8, #0x1
1000ac1ac:     	strh	wzr, [x0]
1000ac1b0:     	add	x8, x23, #0x1
1000ac1b4:     	str	x8, [x4, #0x88]
1000ac1b8:     	b	0x1000ac1dc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x51c>
1000ac1bc:     	cmp	x8, x22
1000ac1c0:     	b.lo	0x1000ac1e4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x524>
1000ac1c4:     	tbnz	w17, #0x0, 0x1000ac2ec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x62c>
1000ac1c8:     	cmp	x1, #0x100
1000ac1cc:     	b.lo	0x1000ac29c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x5dc>
1000ac1d0:     	b	0x1000ac2ec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x62c>
1000ac1d4:     	mov	x8, #0x0                ; =0
1000ac1d8:     	str	x8, [x4, #0x70]
1000ac1dc:     	cmp	x28, x22
1000ac1e0:     	b.hs	0x1000ac28c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x5cc>
1000ac1e4:     	mov	x25, x3
1000ac1e8:     	str	w30, [sp, #0x170]
1000ac1ec:     	str	x17, [sp, #0x140]
1000ac1f0:     	str	x5, [sp, #0x160]
1000ac1f4:     	str	w16, [sp, #0x14c]
1000ac1f8:     	mov	x24, x2
1000ac1fc:     	mov	x27, #0x0               ; =0
1000ac200:     	cmp	x28, #0x1
1000ac204:     	csinc	x28, x28, xzr, hi
1000ac208:     	str	xzr, [x4, #0xa0]
1000ac20c:     	str	xzr, [x4, #0xd0]
1000ac210:     	udiv	w8, w22, w28
1000ac214:     	msub	w9, w8, w28, w22
1000ac218:     	cmp	w9, #0x0
1000ac21c:     	cinc	x8, x8, ne
1000ac220:     	add	x23, x8, #0x2
1000ac224:     	ldr	x8, [x4, #0xc0]
1000ac228:     	cmp	x23, x8
1000ac22c:     	b.hi	0x1000b01bc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x44fc>
1000ac230:     	ldr	x21, [x4, #0xc8]
1000ac234:     	add	x0, x21, x27, lsl #3
1000ac238:     	lsl	x8, x23, #3
1000ac23c:     	sub	x1, x8, #0x8
1000ac240:     	mov	x20, x4
1000ac244:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000ac248:     	mov	x4, x20
1000ac24c:     	mov	x12, #0x0               ; =0
1000ac250:     	mov	x9, #0x0                ; =0
1000ac254:     	add	x8, x27, x23
1000ac258:     	add	x10, x21, x8, lsl #3
1000ac25c:     	stur	xzr, [x10, #-0x8]
1000ac260:     	str	x8, [x20, #0xd0]
1000ac264:     	mov	w8, #0x2                ; =2
1000ac268:     	mov	x2, x24
1000ac26c:     	ldp	x24, x6, [sp, #0x180]
1000ac270:     	ldr	w16, [sp, #0x14c]
1000ac274:     	ldr	x5, [sp, #0x160]
1000ac278:     	ldr	x17, [sp, #0x140]
1000ac27c:     	ldr	w30, [sp, #0x170]
1000ac280:     	mov	x3, x25
1000ac284:     	ldr	x1, [sp, #0x150]
1000ac288:     	b	0x1000ac564 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x8a4>
1000ac28c:     	cmp	x25, #0x4
1000ac290:     	b.lo	0x1000ac2ec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x62c>
1000ac294:     	cmp	w15, #0x101
1000ac298:     	b.ge	0x1000ac2ec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x62c>
1000ac29c:     	mov	x12, #0x0               ; =0
1000ac2a0:     	mul	x8, x11, x22
1000ac2a4:     	ldr	x23, [x4, #0x28]
1000ac2a8:     	subs	x24, x8, x23
1000ac2ac:     	b.hi	0x1000ac304 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x644>
1000ac2b0:     	mov	x8, #0x0                ; =0
1000ac2b4:     	str	xzr, [x4, #0x40]
1000ac2b8:     	ldr	x9, [x4, #0x30]
1000ac2bc:     	cmp	x22, x9
1000ac2c0:     	b.hi	0x1000ac3a8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x6e8>
1000ac2c4:     	ldr	x9, [x4, #0x38]
1000ac2c8:     	add	x14, x9, x8, lsl #4
1000ac2cc:     	adrp	x9, 0x100358000 <GCC_except_table1877+0x8>
1000ac2d0:     	cmp	x22, #0x2
1000ac2d4:     	b.lo	0x1000ac424 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x764>
1000ac2d8:     	cmp	x22, #0x9
1000ac2dc:     	b.hs	0x1000ac4d8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x818>
1000ac2e0:     	mov	w11, #0x1               ; =1
1000ac2e4:     	mov	x10, x14
1000ac2e8:     	b	0x1000ac520 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x860>
1000ac2ec:     	add	x8, x1, #0x40
1000ac2f0:     	lsr	x12, x8, #6
1000ac2f4:     	mul	x8, x11, x22
1000ac2f8:     	ldr	x23, [x4, #0x28]
1000ac2fc:     	subs	x24, x8, x23
1000ac300:     	b.ls	0x1000ac2b0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x5f0>
1000ac304:     	ldr	x8, [x4, #0x18]
1000ac308:     	sub	x8, x8, x23
1000ac30c:     	cmp	x24, x8
1000ac310:     	b.hi	0x1000b02e8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4628>
1000ac314:     	ldr	x27, [x4, #0x20]
1000ac318:     	add	x0, x27, x23, lsl #3
1000ac31c:     	cmp	x24, #0x2
1000ac320:     	b.lo	0x1000ac388 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x6c8>
1000ac324:     	lsl	x8, x24, #3
1000ac328:     	sub	x1, x8, #0x8
1000ac32c:     	mov	x20, x4
1000ac330:     	mov	x21, x2
1000ac334:     	mov	x28, x16
1000ac338:     	str	x19, [sp, #0x168]
1000ac33c:     	mov	x19, x5
1000ac340:     	mov	x26, x17
1000ac344:     	str	w30, [sp, #0x170]
1000ac348:     	mov	x25, x3
1000ac34c:     	str	x12, [sp, #0x158]
1000ac350:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000ac354:     	ldp	x1, x12, [sp, #0x150]
1000ac358:     	mov	x3, x25
1000ac35c:     	ldr	w30, [sp, #0x170]
1000ac360:     	mov	x17, x26
1000ac364:     	mov	x5, x19
1000ac368:     	ldr	x19, [sp, #0x168]
1000ac36c:     	mov	x16, x28
1000ac370:     	mov	x2, x21
1000ac374:     	mov	x4, x20
1000ac378:     	add	x8, x23, x24
1000ac37c:     	add	x9, x27, x8, lsl #3
1000ac380:     	sub	x0, x9, #0x8
1000ac384:     	sub	x23, x8, #0x1
1000ac388:     	str	xzr, [x0]
1000ac38c:     	add	x8, x23, #0x1
1000ac390:     	str	x8, [x4, #0x28]
1000ac394:     	mov	x8, #0x0                ; =0
1000ac398:     	str	xzr, [x4, #0x40]
1000ac39c:     	ldr	x9, [x4, #0x30]
1000ac3a0:     	cmp	x22, x9
1000ac3a4:     	b.ls	0x1000ac2c4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x604>
1000ac3a8:     	add	x0, x4, #0x30
1000ac3ac:     	mov	x1, #0x0                ; =0
1000ac3b0:     	mov	x23, x2
1000ac3b4:     	mov	x2, x22
1000ac3b8:     	str	w3, [sp, #0xd4]
1000ac3bc:     	mov	w3, #0x8                ; =8
1000ac3c0:     	mov	x24, x4
1000ac3c4:     	mov	w4, #0x10               ; =16
1000ac3c8:     	mov	x21, x16
1000ac3cc:     	mov	x26, x19
1000ac3d0:     	mov	x19, x5
1000ac3d4:     	mov	x27, x17
1000ac3d8:     	mov	x28, x30
1000ac3dc:     	mov	x25, x12
1000ac3e0:     	bl	0x1002d02e8 <__RINvNvMs5_NtCsknDr5v74dwp_5alloc7raw_vecINtB8_11RawVecInnerpE7reserve21do_reserve_and_handleNtNtBa_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000ac3e4:     	mov	x12, x25
1000ac3e8:     	ldr	x1, [sp, #0x150]
1000ac3ec:     	ldr	w3, [sp, #0xd4]
1000ac3f0:     	mov	x30, x28
1000ac3f4:     	mov	x17, x27
1000ac3f8:     	mov	x5, x19
1000ac3fc:     	mov	x19, x26
1000ac400:     	mov	x16, x21
1000ac404:     	mov	x2, x23
1000ac408:     	mov	x4, x24
1000ac40c:     	ldr	x8, [x24, #0x40]
1000ac410:     	ldr	x9, [x24, #0x38]
1000ac414:     	add	x14, x9, x8, lsl #4
1000ac418:     	adrp	x9, 0x100358000 <GCC_except_table1877+0x8>
1000ac41c:     	cmp	x22, #0x2
1000ac420:     	b.hs	0x1000ac2d8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x618>
1000ac424:     	ldr	q0, [x9, #0x8c0]
1000ac428:     	str	q0, [x14]
1000ac42c:     	add	x8, x8, #0x1
1000ac430:     	str	x8, [x4, #0x40]
1000ac434:     	cbz	x12, 0x1000ac550 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x890>
1000ac438:     	mov	x24, #0x0               ; =0
1000ac43c:     	str	xzr, [x4, #0x58]
1000ac440:     	smull	x23, w12, w22
1000ac444:     	ldr	x8, [x4, #0x48]
1000ac448:     	cmp	x23, x8
1000ac44c:     	b.hi	0x1000b01e4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4524>
1000ac450:     	ldr	x27, [x4, #0x50]
1000ac454:     	add	x0, x27, x24, lsl #3
1000ac458:     	cmp	x23, #0x2
1000ac45c:     	b.lo	0x1000ac4c4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x804>
1000ac460:     	lsl	x8, x23, #3
1000ac464:     	sub	x1, x8, #0x8
1000ac468:     	str	x4, [sp, #0x138]
1000ac46c:     	mov	x21, x2
1000ac470:     	mov	x28, x16
1000ac474:     	str	x19, [sp, #0x168]
1000ac478:     	mov	x19, x5
1000ac47c:     	mov	x26, x17
1000ac480:     	mov	x25, x30
1000ac484:     	mov	x20, x3
1000ac488:     	str	x12, [sp, #0x158]
1000ac48c:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000ac490:     	ldp	x1, x12, [sp, #0x150]
1000ac494:     	mov	x3, x20
1000ac498:     	mov	x30, x25
1000ac49c:     	mov	x17, x26
1000ac4a0:     	mov	x5, x19
1000ac4a4:     	ldr	x19, [sp, #0x168]
1000ac4a8:     	mov	x16, x28
1000ac4ac:     	mov	x2, x21
1000ac4b0:     	ldr	x4, [sp, #0x138]
1000ac4b4:     	add	x8, x24, x23
1000ac4b8:     	add	x9, x27, x8, lsl #3
1000ac4bc:     	sub	x0, x9, #0x8
1000ac4c0:     	sub	x24, x8, #0x1
1000ac4c4:     	mov	x28, #0x0               ; =0
1000ac4c8:     	str	xzr, [x0]
1000ac4cc:     	add	x8, x24, #0x1
1000ac4d0:     	str	x8, [x4, #0x58]
1000ac4d4:     	b	0x1000ac554 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x894>
1000ac4d8:     	mov	x0, x12
1000ac4dc:     	sub	x12, x22, #0x1
1000ac4e0:     	and	x13, x12, #0xfffffffffffffff8
1000ac4e4:     	add	x10, x14, x13, lsl #4
1000ac4e8:     	orr	x11, x13, #0x1
1000ac4ec:     	add	x14, x14, #0x40
1000ac4f0:     	ldr	q0, [x9, #0x8c0]
1000ac4f4:     	and	x15, x12, #0xfffffffffffffff8
1000ac4f8:     	stp	q0, q0, [x14, #-0x40]
1000ac4fc:     	stp	q0, q0, [x14, #-0x20]
1000ac500:     	stp	q0, q0, [x14]
1000ac504:     	stp	q0, q0, [x14, #0x20]
1000ac508:     	add	x14, x14, #0x80
1000ac50c:     	subs	x15, x15, #0x8
1000ac510:     	b.ne	0x1000ac4f8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x838>
1000ac514:     	cmp	x12, x13
1000ac518:     	mov	x12, x0
1000ac51c:     	b.eq	0x1000ac534 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x874>
1000ac520:     	sub	x11, x22, x11
1000ac524:     	ldr	q0, [x9, #0x8c0]
1000ac528:     	str	q0, [x10], #0x10
1000ac52c:     	subs	x11, x11, #0x1
1000ac530:     	b.ne	0x1000ac528 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x868>
1000ac534:     	add	x8, x22, x8
1000ac538:     	sub	x8, x8, #0x1
1000ac53c:     	ldr	q0, [x9, #0x8c0]
1000ac540:     	str	q0, [x10]
1000ac544:     	add	x8, x8, #0x1
1000ac548:     	str	x8, [x4, #0x40]
1000ac54c:     	cbnz	x12, 0x1000ac438 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x778>
1000ac550:     	mov	x28, #0x0               ; =0
1000ac554:     	mov	w8, #0x1                ; =1
1000ac558:     	mov	x9, x22
1000ac55c:     	add	x22, x1, #0x1
1000ac560:     	ldp	x24, x6, [sp, #0x180]
1000ac564:     	lsl	x10, x17, #56
1000ac568:     	bfi	x10, x2, #32, #16
1000ac56c:     	bfi	x10, x2, #16, #16
1000ac570:     	lsr	x11, x10, #56
1000ac574:     	strb	w11, [sp, #0x1d7]
1000ac578:     	lsr	x10, x10, #24
1000ac57c:     	add	x11, sp, #0xd4
1000ac580:     	stur	w10, [x11, #0xff]
1000ac584:     	strb	w8, [sp, #0x1d8]
1000ac588:     	strb	wzr, [sp, #0x1d9]
1000ac58c:     	str	w1, [sp, #0x1dc]
1000ac590:     	stp	x22, x9, [sp, #0x1e0]
1000ac594:     	stp	x12, x28, [sp, #0x1f0]
1000ac598:     	str	xzr, [sp, #0x200]
1000ac59c:     	str	x4, [sp, #0x208]
1000ac5a0:     	str	w16, [sp, #0x210]
1000ac5a4:     	str	w19, [sp, #0x214]
1000ac5a8:     	str	w5, [sp, #0x218]
1000ac5ac:     	str	w6, [sp, #0x21c]
1000ac5b0:     	mov	w8, #0x1                ; =1
1000ac5b4:     	strh	w8, [sp, #0x1d0]
1000ac5b8:     	strb	w2, [sp, #0x1d2]
1000ac5bc:     	tbnz	w30, #0x0, 0x1000aff58 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4298>
1000ac5c0:     	cmp	w3, #0x3e
1000ac5c4:     	b.ls	0x1000aff68 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x42a8>
1000ac5c8:     	ldp	x10, x9, [sp, #0x1a8]
1000ac5cc:     	cbz	x24, 0x1000aff80 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x42c0>
1000ac5d0:     	ldr	x8, [sp, #0x1a0]
1000ac5d4:     	add	x8, x8, #0x14
1000ac5d8:     	str	x8, [sp, #0x160]
1000ac5dc:     	mov	x19, #-0x1              ; =-1
1000ac5e0:     	mov	x11, #0x7fffffffffffffff ; =9223372036854775807
1000ac5e4:     	add	x8, x9, x24, lsl #3
1000ac5e8:     	str	x8, [sp, #0x170]
1000ac5ec:     	adds	x8, x19, #0x1
1000ac5f0:     	ldr	x19, [x9], #0x8
1000ac5f4:     	str	x9, [sp, #0x1b0]
1000ac5f8:     	csel	x8, x11, x8, vs
1000ac5fc:     	cmp	x19, x10
1000ac600:     	ccmp	x19, x8, #0x0, lo
1000ac604:     	b.lo	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac608:     	ldr	x9, [sp, #0x198]
1000ac60c:     	cmp	x19, x9
1000ac610:     	b.hs	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac614:     	sub	x9, x19, x8
1000ac618:     	add	x27, x9, #0x1
1000ac61c:     	ldr	x15, [sp, #0x1a0]
1000ac620:     	add	x10, x15, x8, lsl #3
1000ac624:     	ldr	x13, [sp, #0x190]
1000ac628:     	add	x26, x13, x8
1000ac62c:     	sub	x20, x27, #0x1
1000ac630:     	str	x10, [sp, #0x180]
1000ac634:     	ldp	w9, w10, [x10]
1000ac638:     	ldr	x14, [sp, #0x1c8]
1000ac63c:     	adds	w9, w9, w14
1000ac640:     	asr	w11, w9, #31
1000ac644:     	eor	w11, w11, #0x80000000
1000ac648:     	csel	w9, w11, w9, vs
1000ac64c:     	ldr	x12, [sp, #0x1b8]
1000ac650:     	smull	x11, w12, w9
1000ac654:     	cmp	x11, w11, sxtw
1000ac658:     	asr	w9, w9, #31
1000ac65c:     	eor	w9, w9, #0x7fffffff
1000ac660:     	csel	w21, w11, w9, eq
1000ac664:     	ldr	w16, [sp, #0x1c4]
1000ac668:     	adds	w9, w10, w16
1000ac66c:     	asr	w10, w9, #31
1000ac670:     	eor	w10, w10, #0x80000000
1000ac674:     	csel	w9, w10, w9, vs
1000ac678:     	smull	x10, w12, w9
1000ac67c:     	cmp	x10, w10, sxtw
1000ac680:     	asr	w9, w9, #31
1000ac684:     	eor	w9, w9, #0x7fffffff
1000ac688:     	csel	w28, w10, w9, eq
1000ac68c:     	add	x9, x15, x19, lsl #3
1000ac690:     	ldp	w10, w9, [x9]
1000ac694:     	adds	w10, w10, w14
1000ac698:     	asr	w11, w10, #31
1000ac69c:     	eor	w11, w11, #0x80000000
1000ac6a0:     	csel	w10, w11, w10, vs
1000ac6a4:     	smull	x11, w12, w10
1000ac6a8:     	cmp	x11, w11, sxtw
1000ac6ac:     	asr	w10, w10, #31
1000ac6b0:     	eor	w10, w10, #0x7fffffff
1000ac6b4:     	csel	w10, w11, w10, eq
1000ac6b8:     	adds	w9, w9, w16
1000ac6bc:     	asr	w11, w9, #31
1000ac6c0:     	eor	w11, w11, #0x80000000
1000ac6c4:     	csel	w9, w11, w9, vs
1000ac6c8:     	smull	x11, w12, w9
1000ac6cc:     	cmp	x11, w11, sxtw
1000ac6d0:     	asr	w9, w9, #31
1000ac6d4:     	eor	w9, w9, #0x7fffffff
1000ac6d8:     	csel	w11, w11, w9, eq
1000ac6dc:     	ldrb	w9, [x26]
1000ac6e0:     	and	w9, w9, #0x3
1000ac6e4:     	cmp	w9, #0x1
1000ac6e8:     	b.ne	0x1000ac704 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xa44>
1000ac6ec:     	mov	x9, #0x0                ; =0
1000ac6f0:     	ldrb	w10, [sp, #0x1d8]
1000ac6f4:     	cbnz	w10, 0x1000ac770 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xab0>
1000ac6f8:     	cmp	x9, x20
1000ac6fc:     	b.lt	0x1000ac7ac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xaec>
1000ac700:     	b	0x1000acc38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf78>
1000ac704:     	ldrb	w12, [x13, x19]
1000ac708:     	and	w12, w12, #0x3
1000ac70c:     	cmp	w12, #0x1
1000ac710:     	b.ne	0x1000ac730 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xa70>
1000ac714:     	sub	x20, x27, #0x2
1000ac718:     	mov	x9, #-0x1               ; =-1
1000ac71c:     	mov	x28, x11
1000ac720:     	mov	x21, x10
1000ac724:     	ldrb	w10, [sp, #0x1d8]
1000ac728:     	cbnz	w10, 0x1000ac770 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xab0>
1000ac72c:     	b	0x1000ac6f8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xa38>
1000ac730:     	cmp	w12, w9
1000ac734:     	b.ne	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac738:     	mov	x1, x21
1000ac73c:     	sxtw	x9, w11
1000ac740:     	add	x9, x9, w28, sxtw
1000ac744:     	add	x9, x9, x9, lsr #63
1000ac748:     	lsr	x28, x9, #1
1000ac74c:     	sxtw	x9, w10
1000ac750:     	add	x9, x9, w1, sxtw
1000ac754:     	add	x9, x9, x9, lsr #63
1000ac758:     	lsr	x10, x9, #1
1000ac75c:     	mov	x9, #-0x1               ; =-1
1000ac760:     	mov	x21, x10
1000ac764:     	sub	x20, x27, #0x1
1000ac768:     	ldrb	w10, [sp, #0x1d8]
1000ac76c:     	cbz	w10, 0x1000ac6f8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xa38>
1000ac770:     	cmp	w10, #0x1
1000ac774:     	b.ne	0x1000ac798 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xad8>
1000ac778:     	sbfiz	x10, x21, #2, #32
1000ac77c:     	sbfiz	x11, x28, #2, #32
1000ac780:     	stp	x10, x11, [sp, #0x1f8]
1000ac784:     	mov	w10, #0x1               ; =1
1000ac788:     	strb	w10, [sp, #0x1d9]
1000ac78c:     	cmp	x9, x20
1000ac790:     	b.lt	0x1000ac7ac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xaec>
1000ac794:     	b	0x1000acc38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf78>
1000ac798:     	sbfiz	x10, x21, #2, #32
1000ac79c:     	sbfiz	x11, x28, #2, #32
1000ac7a0:     	stp	x10, x11, [sp, #0x1e8]
1000ac7a4:     	cmp	x9, x20
1000ac7a8:     	b.ge	0x1000acc38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf78>
1000ac7ac:     	mov	w10, #0x1               ; =1
1000ac7b0:     	sub	x10, x10, x20
1000ac7b4:     	str	x10, [sp, #0x188]
1000ac7b8:     	ldr	x10, [sp, #0x160]
1000ac7bc:     	add	x8, x10, x8, lsl #3
1000ac7c0:     	str	x8, [sp, #0x168]
1000ac7c4:     	add	x25, x9, #0x1
1000ac7c8:     	cmp	x25, x27
1000ac7cc:     	b.hs	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac7d0:     	mov	x24, x20
1000ac7d4:     	ldrb	w8, [x26, x25]
1000ac7d8:     	ands	w8, w8, #0x3
1000ac7dc:     	b.eq	0x1000ac858 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xb98>
1000ac7e0:     	cmp	w8, #0x1
1000ac7e4:     	mov	x20, x24
1000ac7e8:     	b.ne	0x1000ac984 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xcc4>
1000ac7ec:     	ldr	x8, [sp, #0x180]
1000ac7f0:     	add	x8, x8, x25, lsl #3
1000ac7f4:     	ldp	w9, w8, [x8]
1000ac7f8:     	ldr	x10, [sp, #0x1c8]
1000ac7fc:     	adds	w9, w9, w10
1000ac800:     	asr	w10, w9, #31
1000ac804:     	eor	w10, w10, #0x80000000
1000ac808:     	csel	w9, w10, w9, vs
1000ac80c:     	ldr	x11, [sp, #0x1b8]
1000ac810:     	smull	x10, w11, w9
1000ac814:     	cmp	x10, w10, sxtw
1000ac818:     	asr	w9, w9, #31
1000ac81c:     	eor	w9, w9, #0x7fffffff
1000ac820:     	csel	w1, w10, w9, eq
1000ac824:     	ldr	w9, [sp, #0x1c4]
1000ac828:     	adds	w8, w8, w9
1000ac82c:     	asr	w9, w8, #31
1000ac830:     	eor	w9, w9, #0x80000000
1000ac834:     	csel	w8, w9, w8, vs
1000ac838:     	smull	x9, w11, w8
1000ac83c:     	cmp	x9, w9, sxtw
1000ac840:     	asr	w8, w8, #31
1000ac844:     	eor	w8, w8, #0x7fffffff
1000ac848:     	csel	w2, w9, w8, eq
1000ac84c:     	add	x0, sp, #0x1d0
1000ac850:     	bl	0x10009c980 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen7line_to>
1000ac854:     	b	0x1000acbb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xef4>
1000ac858:     	ldr	x8, [sp, #0x180]
1000ac85c:     	add	x8, x8, x25, lsl #3
1000ac860:     	ldp	w10, w8, [x8]
1000ac864:     	ldr	x11, [sp, #0x1c8]
1000ac868:     	adds	w10, w10, w11
1000ac86c:     	asr	w11, w10, #31
1000ac870:     	eor	w11, w11, #0x80000000
1000ac874:     	csel	w10, w11, w10, vs
1000ac878:     	ldr	x12, [sp, #0x1b8]
1000ac87c:     	smull	x11, w12, w10
1000ac880:     	cmp	x11, w11, sxtw
1000ac884:     	asr	w10, w10, #31
1000ac888:     	eor	w10, w10, #0x7fffffff
1000ac88c:     	csel	w1, w11, w10, eq
1000ac890:     	ldr	w10, [sp, #0x1c4]
1000ac894:     	adds	w8, w8, w10
1000ac898:     	asr	w10, w8, #31
1000ac89c:     	eor	w10, w10, #0x80000000
1000ac8a0:     	csel	w8, w10, w8, vs
1000ac8a4:     	smull	x10, w12, w8
1000ac8a8:     	cmp	x10, w10, sxtw
1000ac8ac:     	asr	w8, w8, #31
1000ac8b0:     	eor	w8, w8, #0x7fffffff
1000ac8b4:     	csel	w2, w10, w8, eq
1000ac8b8:     	cmp	x25, x24
1000ac8bc:     	b.ge	0x1000acc60 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfa0>
1000ac8c0:     	add	x25, x9, #0x2
1000ac8c4:     	ldr	x8, [sp, #0x168]
1000ac8c8:     	add	x20, x8, x9, lsl #3
1000ac8cc:     	cmp	x25, x27
1000ac8d0:     	b.hs	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac8d4:     	ldp	w8, w9, [x20, #-0x4]
1000ac8d8:     	ldr	x10, [sp, #0x1c8]
1000ac8dc:     	adds	w8, w8, w10
1000ac8e0:     	asr	w10, w8, #31
1000ac8e4:     	eor	w10, w10, #0x80000000
1000ac8e8:     	csel	w8, w10, w8, vs
1000ac8ec:     	ldr	x11, [sp, #0x1b8]
1000ac8f0:     	smull	x10, w11, w8
1000ac8f4:     	cmp	x10, w10, sxtw
1000ac8f8:     	asr	w8, w8, #31
1000ac8fc:     	eor	w8, w8, #0x7fffffff
1000ac900:     	csel	w22, w10, w8, eq
1000ac904:     	ldr	w8, [sp, #0x1c4]
1000ac908:     	adds	w8, w9, w8
1000ac90c:     	asr	w9, w8, #31
1000ac910:     	eor	w9, w9, #0x80000000
1000ac914:     	csel	w8, w9, w8, vs
1000ac918:     	smull	x9, w11, w8
1000ac91c:     	cmp	x9, w9, sxtw
1000ac920:     	asr	w8, w8, #31
1000ac924:     	eor	w8, w8, #0x7fffffff
1000ac928:     	csel	w23, w9, w8, eq
1000ac92c:     	ldrb	w8, [x26, x25]
1000ac930:     	ands	w8, w8, #0x3
1000ac934:     	b.ne	0x1000acb34 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xe74>
1000ac938:     	sxtw	x8, w23
1000ac93c:     	add	x8, x8, w2, sxtw
1000ac940:     	add	x8, x8, x8, lsr #63
1000ac944:     	lsr	x4, x8, #1
1000ac948:     	sxtw	x8, w22
1000ac94c:     	add	x8, x8, w1, sxtw
1000ac950:     	add	x8, x8, x8, lsr #63
1000ac954:     	lsr	x3, x8, #1
1000ac958:     	add	x0, sp, #0x1d0
1000ac95c:     	bl	0x10009cdc0 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen7quad_to>
1000ac960:     	add	x20, x20, #0x8
1000ac964:     	add	x25, x25, #0x1
1000ac968:     	ldr	x8, [sp, #0x188]
1000ac96c:     	add	x8, x8, x25
1000ac970:     	mov	x2, x23
1000ac974:     	mov	x1, x22
1000ac978:     	cmp	x8, #0x2
1000ac97c:     	b.ne	0x1000ac8cc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xc0c>
1000ac980:     	b	0x1000acc68 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfa8>
1000ac984:     	adds	x8, x9, #0x2
1000ac988:     	mov	x10, #0x7fffffffffffffff ; =9223372036854775807
1000ac98c:     	csel	x8, x10, x8, vs
1000ac990:     	cmp	x8, x20
1000ac994:     	b.gt	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac998:     	cmp	x8, x27
1000ac99c:     	b.hs	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac9a0:     	ldrb	w8, [x26, x8]
1000ac9a4:     	and	w8, w8, #0x3
1000ac9a8:     	cmp	w8, #0x2
1000ac9ac:     	b.ne	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac9b0:     	adds	x8, x9, #0x3
1000ac9b4:     	mov	x9, #0x7fffffffffffffff ; =9223372036854775807
1000ac9b8:     	csel	x25, x9, x8, vs
1000ac9bc:     	subs	x8, x25, #0x2
1000ac9c0:     	b.lt	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac9c4:     	cmp	x8, x27
1000ac9c8:     	b.hs	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000ac9cc:     	ldr	x9, [sp, #0x180]
1000ac9d0:     	add	x8, x9, x8, lsl #3
1000ac9d4:     	ldr	w9, [x8]
1000ac9d8:     	ldr	x10, [sp, #0x1c8]
1000ac9dc:     	adds	w9, w9, w10
1000ac9e0:     	asr	w10, w9, #31
1000ac9e4:     	eor	w10, w10, #0x80000000
1000ac9e8:     	csel	w9, w10, w9, vs
1000ac9ec:     	ldr	x10, [sp, #0x1b8]
1000ac9f0:     	smull	x1, w10, w9
1000ac9f4:     	cmp	x1, w1, sxtw
1000ac9f8:     	b.ne	0x1000acbc4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf04>
1000ac9fc:     	ldr	w8, [x8, #0x4]
1000aca00:     	ldr	w9, [sp, #0x1c4]
1000aca04:     	adds	w8, w8, w9
1000aca08:     	asr	w9, w8, #31
1000aca0c:     	eor	w9, w9, #0x80000000
1000aca10:     	csel	w8, w9, w8, vs
1000aca14:     	smull	x2, w10, w8
1000aca18:     	cmp	x2, w2, sxtw
1000aca1c:     	b.ne	0x1000acbd0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf10>
1000aca20:     	sub	x22, x25, #0x1
1000aca24:     	cmp	x22, x27
1000aca28:     	b.hs	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000aca2c:     	ldr	x8, [sp, #0x180]
1000aca30:     	add	x8, x8, x22, lsl #3
1000aca34:     	ldr	w9, [x8]
1000aca38:     	ldr	x10, [sp, #0x1c8]
1000aca3c:     	adds	w9, w9, w10
1000aca40:     	asr	w10, w9, #31
1000aca44:     	eor	w10, w10, #0x80000000
1000aca48:     	csel	w9, w10, w9, vs
1000aca4c:     	ldr	x10, [sp, #0x1b8]
1000aca50:     	smull	x3, w10, w9
1000aca54:     	cmp	x3, w3, sxtw
1000aca58:     	b.ne	0x1000acbe8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf28>
1000aca5c:     	ldr	w8, [x8, #0x4]
1000aca60:     	ldr	w9, [sp, #0x1c4]
1000aca64:     	adds	w8, w8, w9
1000aca68:     	asr	w9, w8, #31
1000aca6c:     	eor	w9, w9, #0x80000000
1000aca70:     	csel	w8, w9, w8, vs
1000aca74:     	smull	x4, w10, w8
1000aca78:     	cmp	x4, w4, sxtw
1000aca7c:     	mov	x9, x24
1000aca80:     	b.ne	0x1000acbf4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf34>
1000aca84:     	cmp	x25, x9
1000aca88:     	b.gt	0x1000acc84 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfc4>
1000aca8c:     	cmp	x25, x27
1000aca90:     	b.hs	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000aca94:     	ldrb	w8, [x26, x25]
1000aca98:     	and	w8, w8, #0x3
1000aca9c:     	cmp	w8, #0x1
1000acaa0:     	b.eq	0x1000acb54 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xe94>
1000acaa4:     	cmp	w8, #0x2
1000acaa8:     	b.ne	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000acaac:     	ldr	x8, [sp, #0x180]
1000acab0:     	add	x9, x8, x25, lsl #3
1000acab4:     	ldr	w8, [x9]
1000acab8:     	ldr	x10, [sp, #0x1c8]
1000acabc:     	adds	w8, w8, w10
1000acac0:     	asr	w10, w8, #31
1000acac4:     	eor	w10, w10, #0x80000000
1000acac8:     	csel	w10, w10, w8, vs
1000acacc:     	ldr	x11, [sp, #0x1b8]
1000acad0:     	smull	x8, w11, w10
1000acad4:     	cmp	x8, w8, sxtw
1000acad8:     	b.ne	0x1000acc20 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf60>
1000acadc:     	ldr	w9, [x9, #0x4]
1000acae0:     	ldr	w10, [sp, #0x1c4]
1000acae4:     	adds	w9, w9, w10
1000acae8:     	asr	w10, w9, #31
1000acaec:     	eor	w10, w10, #0x80000000
1000acaf0:     	csel	w10, w10, w9, vs
1000acaf4:     	smull	x9, w11, w10
1000acaf8:     	cmp	x9, w9, sxtw
1000acafc:     	b.ne	0x1000acc2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf6c>
1000acb00:     	sxtw	x9, w9
1000acb04:     	add	x9, x9, w4, sxtw
1000acb08:     	add	x9, x9, x9, lsr #63
1000acb0c:     	lsr	x6, x9, #1
1000acb10:     	sxtw	x8, w8
1000acb14:     	add	x8, x8, w3, sxtw
1000acb18:     	add	x8, x8, x8, lsr #63
1000acb1c:     	lsr	x5, x8, #1
1000acb20:     	add	x0, sp, #0x1d0
1000acb24:     	bl	0x10009d280 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen8cubic_to>
1000acb28:     	mov	x25, x22
1000acb2c:     	mov	x20, x24
1000acb30:     	b	0x1000acbb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xef4>
1000acb34:     	cmp	w8, #0x1
1000acb38:     	b.ne	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000acb3c:     	add	x0, sp, #0x1d0
1000acb40:     	mov	x3, x22
1000acb44:     	mov	x4, x23
1000acb48:     	bl	0x10009cdc0 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen7quad_to>
1000acb4c:     	mov	x20, x24
1000acb50:     	b	0x1000acbb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xef4>
1000acb54:     	ldr	x8, [sp, #0x180]
1000acb58:     	add	x8, x8, x25, lsl #3
1000acb5c:     	ldr	w9, [x8]
1000acb60:     	ldr	x10, [sp, #0x1c8]
1000acb64:     	adds	w9, w9, w10
1000acb68:     	asr	w10, w9, #31
1000acb6c:     	eor	w10, w10, #0x80000000
1000acb70:     	csel	w9, w10, w9, vs
1000acb74:     	ldr	x10, [sp, #0x1b8]
1000acb78:     	smull	x5, w10, w9
1000acb7c:     	cmp	x5, w5, sxtw
1000acb80:     	b.ne	0x1000acc08 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf48>
1000acb84:     	ldr	w8, [x8, #0x4]
1000acb88:     	ldr	w9, [sp, #0x1c4]
1000acb8c:     	adds	w8, w8, w9
1000acb90:     	asr	w9, w8, #31
1000acb94:     	eor	w9, w9, #0x80000000
1000acb98:     	csel	w8, w9, w8, vs
1000acb9c:     	smull	x6, w10, w8
1000acba0:     	cmp	x6, w6, sxtw
1000acba4:     	mov	x20, x24
1000acba8:     	b.ne	0x1000acc14 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf54>
1000acbac:     	add	x0, sp, #0x1d0
1000acbb0:     	bl	0x10009d280 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen8cubic_to>
1000acbb4:     	mov	x9, x25
1000acbb8:     	cmp	x25, x20
1000acbbc:     	b.lt	0x1000ac7c4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xb04>
1000acbc0:     	b	0x1000acc38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf78>
1000acbc4:     	asr	w9, w9, #31
1000acbc8:     	eor	w1, w9, #0x7fffffff
1000acbcc:     	b	0x1000ac9fc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xd3c>
1000acbd0:     	asr	w8, w8, #31
1000acbd4:     	eor	w2, w8, #0x7fffffff
1000acbd8:     	sub	x22, x25, #0x1
1000acbdc:     	cmp	x22, x27
1000acbe0:     	b.lo	0x1000aca2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xd6c>
1000acbe4:     	b	0x1000acc98 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfd8>
1000acbe8:     	asr	w9, w9, #31
1000acbec:     	eor	w3, w9, #0x7fffffff
1000acbf0:     	b	0x1000aca5c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xd9c>
1000acbf4:     	asr	w8, w8, #31
1000acbf8:     	eor	w4, w8, #0x7fffffff
1000acbfc:     	cmp	x25, x9
1000acc00:     	b.le	0x1000aca8c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xdcc>
1000acc04:     	b	0x1000acc84 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xfc4>
1000acc08:     	asr	w9, w9, #31
1000acc0c:     	eor	w5, w9, #0x7fffffff
1000acc10:     	b	0x1000acb84 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xec4>
1000acc14:     	asr	w8, w8, #31
1000acc18:     	eor	w6, w8, #0x7fffffff
1000acc1c:     	b	0x1000acbac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xeec>
1000acc20:     	asr	w8, w10, #31
1000acc24:     	eor	w8, w8, #0x7fffffff
1000acc28:     	b	0x1000acadc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xe1c>
1000acc2c:     	asr	w9, w10, #31
1000acc30:     	eor	w9, w9, #0x7fffffff
1000acc34:     	b	0x1000acb00 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xe40>
1000acc38:     	add	x0, sp, #0x1d0
1000acc3c:     	mov	x1, x21
1000acc40:     	mov	x2, x28
1000acc44:     	bl	0x10009c980 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen7line_to>
1000acc48:     	ldp	x10, x9, [sp, #0x1a8]
1000acc4c:     	ldr	x8, [sp, #0x170]
1000acc50:     	cmp	x9, x8
1000acc54:     	mov	x11, #0x7fffffffffffffff ; =9223372036854775807
1000acc58:     	b.ne	0x1000ac5ec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x92c>
1000acc5c:     	b	0x1000aff80 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x42c0>
1000acc60:     	mov	x22, x1
1000acc64:     	mov	x23, x2
1000acc68:     	add	x0, sp, #0x1d0
1000acc6c:     	mov	x1, x22
1000acc70:     	mov	x2, x23
1000acc74:     	mov	x3, x21
1000acc78:     	mov	x4, x28
1000acc7c:     	bl	0x10009cdc0 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen7quad_to>
1000acc80:     	b	0x1000acc48 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf88>
1000acc84:     	add	x0, sp, #0x1d0
1000acc88:     	mov	x5, x21
1000acc8c:     	mov	x6, x28
1000acc90:     	bl	0x10009d280 <__RNvXs8_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtCsjCocKCxVbcp_10sofel_geom3pen3Pen8cubic_to>
1000acc94:     	b	0x1000acc48 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xf88>
1000acc98:     	mov	w8, #0x2                ; =2
1000acc9c:     	ldr	x9, [sp, #0x178]
1000acca0:     	strb	w8, [x9, #0x8]
1000acca4:     	str	xzr, [x9]
1000acca8:     	ldr	x19, [sp, #0x208]
1000accac:     	ldrb	w8, [sp, #0x1d8]
1000accb0:     	cmp	x19, #0x0
1000accb4:     	ccmp	w8, #0x1, #0x0, ne
1000accb8:     	b.ne	0x1000abffc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x33c>
1000accbc:     	ldr	x20, [sp, #0x1e8]
1000accc0:     	cbz	x20, 0x1000abffc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x33c>
1000accc4:     	mov	x21, #0x0               ; =0
1000accc8:     	mov	x22, #0x0               ; =0
1000acccc:     	ldr	x23, [sp, #0x1e0]
1000accd0:     	mov	x24, #-0x1              ; =-1
1000accd4:     	b	0x1000acce8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1028>
1000accd8:     	add	x22, x22, #0x1
1000accdc:     	add	x21, x21, #0x10
1000acce0:     	cmp	x20, x22
1000acce4:     	b.eq	0x1000abffc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x33c>
1000acce8:     	ldr	x8, [x19, #0x40]
1000accec:     	cmp	x22, x8
1000accf0:     	b.hs	0x1000accd8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1018>
1000accf4:     	ldr	x8, [x19, #0x38]
1000accf8:     	add	x8, x8, x21
1000accfc:     	ldp	x9, x8, [x8]
1000acd00:     	cmp	x9, x8
1000acd04:     	b.hi	0x1000accd8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1018>
1000acd08:     	mul	x10, x22, x23
1000acd0c:     	umulh	x11, x22, x23
1000acd10:     	cmp	xzr, x11
1000acd14:     	cset	w11, ne
1000acd18:     	tst	w11, #0x1
1000acd1c:     	csel	x10, x24, x10, ne
1000acd20:     	ldr	x11, [x19, #0x28]
1000acd24:     	adds	x9, x10, x9
1000acd28:     	csinv	x9, x9, xzr, lo
1000acd2c:     	adds	x8, x10, x8
1000acd30:     	csinv	x8, x8, xzr, lo
1000acd34:     	cmp	x8, x11
1000acd38:     	ccmp	x8, x9, #0x0, lo
1000acd3c:     	b.lo	0x1000accd8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1018>
1000acd40:     	ldr	x10, [x19, #0x20]
1000acd44:     	sub	x8, x8, x9
1000acd48:     	lsl	x8, x8, #3
1000acd4c:     	add	x0, x10, x9, lsl #3
1000acd50:     	add	x1, x8, #0x8
1000acd54:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000acd58:     	b	0x1000accd8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1018>
1000acd5c:     	dup.4s	v0, w27
1000acd60:     	dup.4s	v1, w28
1000acd64:     	dup.4s	v2, w8
1000acd68:     	dup.4s	v3, w9
1000acd6c:     	cmp	x13, #0x10
1000acd70:     	b.hs	0x1000acd7c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x10bc>
1000acd74:     	mov	x10, #0x0               ; =0
1000acd78:     	b	0x1000ace44 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1184>
1000acd7c:     	and	x12, x13, #0xc
1000acd80:     	and	x10, x13, #0xfffffffffffffff0
1000acd84:     	movi.2d	v4, #0000000000000000
1000acd88:     	mov.b	v4[0], w11
1000acd8c:     	ldr	x11, [sp, #0x1a0]
1000acd90:     	and	x13, x13, #0xfffffffffffffff0
1000acd94:     	mov	x14, x11
1000acd98:     	ld2.4s	{ v5, v6 }, [x14], #32
1000acd9c:     	ld2.4s	{ v16, v17 }, [x14]
1000acda0:     	add	x14, x11, #0x40
1000acda4:     	ld2.4s	{ v18, v19 }, [x14]
1000acda8:     	add	x14, x11, #0x60
1000acdac:     	ld2.4s	{ v20, v21 }, [x14]
1000acdb0:     	add.4s	v7, v16, v0
1000acdb4:     	add.4s	v22, v5, v0
1000acdb8:     	add.4s	v23, v18, v0
1000acdbc:     	add.4s	v24, v20, v0
1000acdc0:     	add.4s	v16, v17, v1
1000acdc4:     	add.4s	v5, v6, v1
1000acdc8:     	add.4s	v6, v19, v1
1000acdcc:     	add.4s	v17, v21, v1
1000acdd0:     	cmhi.4s	v18, v24, v2
1000acdd4:     	cmhi.4s	v19, v23, v2
1000acdd8:     	uzp1.8h	v18, v19, v18
1000acddc:     	cmhi.4s	v19, v22, v2
1000acde0:     	cmhi.4s	v7, v7, v2
1000acde4:     	uzp1.8h	v7, v19, v7
1000acde8:     	uzp1.16b	v7, v7, v18
1000acdec:     	orr.16b	v4, v4, v7
1000acdf0:     	cmhi.4s	v7, v17, v3
1000acdf4:     	cmhi.4s	v6, v6, v3
1000acdf8:     	uzp1.8h	v6, v6, v7
1000acdfc:     	cmhi.4s	v5, v5, v3
1000ace00:     	cmhi.4s	v7, v16, v3
1000ace04:     	uzp1.8h	v5, v5, v7
1000ace08:     	uzp1.16b	v5, v5, v6
1000ace0c:     	orr.16b	v4, v4, v5
1000ace10:     	add	x11, x11, #0x80
1000ace14:     	subs	x13, x13, #0x10
1000ace18:     	b.ne	0x1000acd94 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x10d4>
1000ace1c:     	shl.16b	v4, v4, #0x7
1000ace20:     	cmlt.16b	v4, v4, #0
1000ace24:     	addp.2d	d4, v4
1000ace28:     	fmov	x11, d4
1000ace2c:     	cmp	x11, #0x0
1000ace30:     	cset	w11, ne
1000ace34:     	ldr	x13, [sp, #0x1a8]
1000ace38:     	cmp	x13, x10
1000ace3c:     	b.eq	0x1000aceec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x122c>
1000ace40:     	cbz	x12, 0x1000aceac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x11ec>
1000ace44:     	mov	x12, x10
1000ace48:     	ldp	x13, x10, [sp, #0x1a0]
1000ace4c:     	and	x10, x10, #0xfffffffffffffffc
1000ace50:     	movi.2d	v4, #0000000000000000
1000ace54:     	mov.h	v4[0], w11
1000ace58:     	sub	x11, x12, x10
1000ace5c:     	add	x12, x13, x12, lsl #3
1000ace60:     	ld2.4s	{ v5, v6 }, [x12], #32
1000ace64:     	add.4s	v7, v5, v0
1000ace68:     	add.4s	v5, v6, v1
1000ace6c:     	cmhi.4s	v6, v7, v2
1000ace70:     	xtn.4h	v6, v6
1000ace74:     	orr.8b	v4, v4, v6
1000ace78:     	cmhi.4s	v5, v5, v3
1000ace7c:     	xtn.4h	v5, v5
1000ace80:     	orr.8b	v4, v4, v5
1000ace84:     	adds	x11, x11, #0x4
1000ace88:     	b.ne	0x1000ace60 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x11a0>
1000ace8c:     	shl.4h	v0, v4, #0xf
1000ace90:     	cmlt.4h	v0, v0, #0
1000ace94:     	fmov	x11, d0
1000ace98:     	cmp	x11, #0x0
1000ace9c:     	cset	w11, ne
1000acea0:     	ldr	x12, [sp, #0x1a8]
1000acea4:     	cmp	x12, x10
1000acea8:     	b.eq	0x1000aceec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x122c>
1000aceac:     	ldp	x13, x12, [sp, #0x1a0]
1000aceb0:     	sub	x12, x12, x10
1000aceb4:     	add	x10, x13, x10, lsl #3
1000aceb8:     	add	x10, x10, #0x4
1000acebc:     	ldp	w13, w14, [x10, #-0x4]
1000acec0:     	add	w13, w13, w27
1000acec4:     	cmp	w13, w8
1000acec8:     	cset	w13, hi
1000acecc:     	orr	w11, w11, w13
1000aced0:     	add	w13, w14, w28
1000aced4:     	cmp	w13, w9
1000aced8:     	cset	w13, hi
1000acedc:     	orr	w11, w11, w13
1000acee0:     	add	x10, x10, #0x8
1000acee4:     	subs	x12, x12, #0x1
1000acee8:     	b.ne	0x1000acebc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x11fc>
1000aceec:     	tbnz	w11, #0x0, 0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000acef0:     	ldr	x0, [x4, #0x120]
1000acef4:     	str	w27, [sp, #0x12c]
1000acef8:     	str	w28, [sp, #0x130]
1000acefc:     	stp	x23, x25, [sp, #0x118]
1000acf00:     	str	x6, [sp, #0x188]
1000acf04:     	str	w15, [sp, #0x158]
1000acf08:     	stp	x26, x21, [sp, #0x100]
1000acf0c:     	cbnz	x0, 0x1000acf80 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x12c0>
1000acf10:     	str	w3, [sp, #0xd4]
1000acf14:     	mov	x28, x30
1000acf18:     	mov	x27, x17
1000acf1c:     	mov	x23, x5
1000acf20:     	mov	x21, x16
1000acf24:     	mov	x25, x2
1000acf28:     	mov	x26, x4
1000acf2c:     	sub	x0, x29, #0xd0
1000acf30:     	bl	0x100112c74 <__RINvXs_NtNtCsknDr5v74dwp_5alloc3vec14spec_from_elemlNtB5_12SpecFromElem9from_elemNtNtB9_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000acf34:     	sub	x0, x29, #0xd0
1000acf38:     	bl	0x100112d1c <__RNvMs_NtCsknDr5v74dwp_5alloc3vecINtB4_3VeclE16into_boxed_sliceCs1usXKMDjFOw_12sofel_raster>
1000acf3c:     	sub	x8, x1, #0x40, lsl #12  ; =0x40000
1000acf40:     	cmp	x8, #0x1
1000acf44:     	b.ne	0x1000afea8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x41e8>
1000acf48:     	mov	x4, x26
1000acf4c:     	str	x0, [x26, #0x120]
1000acf50:     	mov	x2, x25
1000acf54:     	mov	x16, x21
1000acf58:     	mov	x5, x23
1000acf5c:     	mov	x17, x27
1000acf60:     	mov	x30, x28
1000acf64:     	ldr	w3, [sp, #0xd4]
1000acf68:     	ldr	w15, [sp, #0x158]
1000acf6c:     	sub	x7, x19, x22
1000acf70:     	ldr	w27, [sp, #0x12c]
1000acf74:     	ldr	w28, [sp, #0x130]
1000acf78:     	ldp	x23, x25, [sp, #0x118]
1000acf7c:     	ldr	x6, [sp, #0x188]
1000acf80:     	mul	x9, x6, x5
1000acf84:     	ldr	x8, [x4, #0x100]
1000acf88:     	str	x9, [sp, #0xe0]
1000acf8c:     	add	x9, x25, x9
1000acf90:     	cmp	x8, x9
1000acf94:     	str	x20, [sp, #0x178]
1000acf98:     	b.hs	0x1000ad00c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x134c>
1000acf9c:     	add	x0, x4, #0xf0
1000acfa0:     	ldr	x8, [sp, #0xe0]
1000acfa4:     	add	x1, x25, x8
1000acfa8:     	mov	x25, x4
1000acfac:     	mov	x20, x2
1000acfb0:     	mov	x23, x16
1000acfb4:     	mov	x26, x5
1000acfb8:     	mov	x27, x17
1000acfbc:     	mov	x28, x30
1000acfc0:     	mov	x21, x3
1000acfc4:     	bl	0x10010ae74 <__RNvMs1_NtCsknDr5v74dwp_5alloc3vecINtB5_3VechE6resizeCs1usXKMDjFOw_12sofel_raster>
1000acfc8:     	ldr	x8, [sp, #0x118]
1000acfcc:     	sub	x7, x19, x22
1000acfd0:     	ldr	w15, [sp, #0x158]
1000acfd4:     	mov	x3, x21
1000acfd8:     	mov	x30, x28
1000acfdc:     	ldr	w28, [sp, #0x130]
1000acfe0:     	mov	x17, x27
1000acfe4:     	ldr	w27, [sp, #0x12c]
1000acfe8:     	mov	x5, x26
1000acfec:     	mov	x16, x23
1000acff0:     	mov	x23, x8
1000acff4:     	ldr	x6, [sp, #0x188]
1000acff8:     	mov	x2, x20
1000acffc:     	ldr	x20, [sp, #0x178]
1000ad000:     	mov	x4, x25
1000ad004:     	ldr	x25, [sp, #0x120]
1000ad008:     	ldr	x0, [x4, #0x120]
1000ad00c:     	stp	x0, x25, [x29, #-0xd0]
1000ad010:     	stur	xzr, [x29, #-0xc0]
1000ad014:     	cbz	x24, 0x1000afdf4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4134>
1000ad018:     	str	w16, [sp, #0x14c]
1000ad01c:     	mov	x9, #0x0                ; =0
1000ad020:     	ldr	x10, [sp, #0x1b0]
1000ad024:     	add	x11, x10, x24, lsl #3
1000ad028:     	fmov	s0, w27
1000ad02c:     	mov.s	v0[1], w28
1000ad030:     	str	q0, [sp, #0x70]
1000ad034:     	add.2s	v8, v0, v0
1000ad038:     	mov	w8, #0x2                ; =2
1000ad03c:     	nop
1000ad040:     	cmp	w17, #0x0
1000ad044:     	csel	w1, w8, wzr, ne
1000ad048:     	dup.2s	v9, w1
1000ad04c:     	ldr	x8, [sp, #0x1a0]
1000ad050:     	add	x8, x8, #0x14
1000ad054:     	stp	x8, x11, [sp, #0x60]
1000ad058:     	mov	w23, #0x200             ; =512
1000ad05c:     	mov	x8, x10
1000ad060:     	str	w1, [sp, #0xec]
1000ad064:     	str	x22, [sp, #0xd8]
1000ad068:     	str	x19, [sp, #0x168]
1000ad06c:     	ldr	x10, [x8], #0x8
1000ad070:     	str	x8, [sp, #0x98]
1000ad074:     	add	x12, x10, #0x1
1000ad078:     	cmp	x12, x9
1000ad07c:     	ldr	x8, [sp, #0x1a8]
1000ad080:     	ccmp	x10, x8, #0x2, hs
1000ad084:     	ldr	x8, [sp, #0x198]
1000ad088:     	add	x11, x10, #0x1
1000ad08c:     	str	x11, [sp, #0x90]
1000ad090:     	ccmp	x12, x8, #0x2, lo
1000ad094:     	b.hi	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000ad098:     	add	x8, x10, #0x1
1000ad09c:     	subs	x8, x8, x9
1000ad0a0:     	str	x8, [sp, #0xf0]
1000ad0a4:     	b.eq	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000ad0a8:     	lsl	x8, x9, #3
1000ad0ac:     	ldr	x13, [sp, #0x1a0]
1000ad0b0:     	add	x14, x13, x8
1000ad0b4:     	ldr	x12, [sp, #0x190]
1000ad0b8:     	add	x9, x12, x9
1000ad0bc:     	str	x9, [sp, #0xc8]
1000ad0c0:     	ldrb	w9, [x9]
1000ad0c4:     	and	w11, w9, #0x3
1000ad0c8:     	cmp	w11, #0x1
1000ad0cc:     	str	x5, [sp, #0x160]
1000ad0d0:     	str	x17, [sp, #0x140]
1000ad0d4:     	b.ne	0x1000ad0f0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1430>
1000ad0d8:     	ldr	d0, [x14]
1000ad0dc:     	ldr	q1, [sp, #0x70]
1000ad0e0:     	add.2s	v0, v0, v1
1000ad0e4:     	ushl.2s	v0, v0, v9
1000ad0e8:     	mov	w16, #0x1               ; =1
1000ad0ec:     	b	0x1000ad150 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1490>
1000ad0f0:     	add	x9, x10, #0x1
1000ad0f4:     	add	x9, x13, x9, lsl #3
1000ad0f8:     	ldrb	w10, [x12, x10]
1000ad0fc:     	and	w10, w10, #0x3
1000ad100:     	cmp	w10, #0x1
1000ad104:     	b.ne	0x1000ad12c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x146c>
1000ad108:     	mov	x16, #0x0               ; =0
1000ad10c:     	ldr	x10, [sp, #0xf0]
1000ad110:     	sub	x10, x10, #0x1
1000ad114:     	str	x10, [sp, #0xf0]
1000ad118:     	ldur	d0, [x9, #-0x8]
1000ad11c:     	ldr	q1, [sp, #0x70]
1000ad120:     	add.2s	v0, v0, v1
1000ad124:     	ushl.2s	v0, v0, v9
1000ad128:     	b	0x1000ad150 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1490>
1000ad12c:     	cmp	w10, w11
1000ad130:     	b.ne	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000ad134:     	mov	x16, #0x0               ; =0
1000ad138:     	ldr	d0, [x14]
1000ad13c:     	ldur	d1, [x9, #-0x8]
1000ad140:     	add.2s	v0, v0, v8
1000ad144:     	add.2s	v0, v0, v1
1000ad148:     	ushl.2s	v0, v0, v9
1000ad14c:     	sshr.2s	v0, v0, #0x1
1000ad150:     	shl.2s	v2, v0, #0x2
1000ad154:     	stur	d2, [x29, #-0xc0]
1000ad158:     	ldr	x9, [sp, #0xf0]
1000ad15c:     	cmp	x16, x9
1000ad160:     	b.hs	0x1000afdc4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4104>
1000ad164:     	ldr	x9, [sp, #0x60]
1000ad168:     	add	x8, x9, x8
1000ad16c:     	str	x8, [sp, #0x38]
1000ad170:     	str	q0, [sp, #0x20]
1000ad174:     	str	w3, [sp, #0xd4]
1000ad178:     	str	x14, [sp, #0x88]
1000ad17c:     	add	x10, x16, #0x1
1000ad180:     	add	x8, x14, x16, lsl #3
1000ad184:     	ldp	w9, w8, [x8]
1000ad188:     	add	w9, w9, w27
1000ad18c:     	lsl	w12, w9, w1
1000ad190:     	add	w8, w8, w28
1000ad194:     	lsl	w11, w8, w1
1000ad198:     	ldr	x8, [sp, #0xc8]
1000ad19c:     	ldrb	w8, [x8, x16]
1000ad1a0:     	and	w8, w8, #0x3
1000ad1a4:     	cmp	w8, #0x1
1000ad1a8:     	ldr	x5, [sp, #0x160]
1000ad1ac:     	ldr	x17, [sp, #0x140]
1000ad1b0:     	b.eq	0x1000adcdc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x201c>
1000ad1b4:     	ldr	w15, [sp, #0x158]
1000ad1b8:     	cbnz	w8, 0x1000ade00 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2140>
1000ad1bc:     	lsl	w16, w12, #2
1000ad1c0:     	neg	w13, w16
1000ad1c4:     	lsl	w0, w11, #2
1000ad1c8:     	neg	w14, w0
1000ad1cc:     	ldr	x8, [sp, #0xf0]
1000ad1d0:     	cmp	x10, x8
1000ad1d4:     	str	x24, [sp, #0x180]
1000ad1d8:     	str	w30, [sp, #0x170]
1000ad1dc:     	str	x7, [sp, #0xa0]
1000ad1e0:     	b.lo	0x1000ad250 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1590>
1000ad1e4:     	b	0x1000aee50 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3190>
1000ad1e8:     	and	w8, w11, #0xfc
1000ad1ec:     	add	w10, w8, w1, uxtb
1000ad1f0:     	ldur	x8, [x29, #-0xd0]
1000ad1f4:     	and	x9, x12, #0x3ffff
1000ad1f8:     	add	x8, x8, x9, lsl #2
1000ad1fc:     	mul	w9, w15, w10
1000ad200:     	sub	w10, w23, w10
1000ad204:     	ldr	w11, [x8]
1000ad208:     	madd	w10, w10, w15, w11
1000ad20c:     	str	w10, [x8]
1000ad210:     	ldr	w10, [x8, #0x4]
1000ad214:     	add	w9, w10, w9
1000ad218:     	str	w9, [x8, #0x4]
1000ad21c:     	ldr	w12, [sp, #0xb8]
1000ad220:     	lsl	w16, w12, #2
1000ad224:     	neg	w13, w16
1000ad228:     	ldr	w8, [sp, #0xb0]
1000ad22c:     	lsl	w0, w8, #2
1000ad230:     	neg	w14, w0
1000ad234:     	mov	x11, x8
1000ad238:     	ldp	x8, x10, [sp, #0xf0]
1000ad23c:     	cmp	x10, x8
1000ad240:     	ldr	w30, [sp, #0x170]
1000ad244:     	ldr	x7, [sp, #0xa0]
1000ad248:     	ldr	w1, [sp, #0xec]
1000ad24c:     	b.eq	0x1000aee50 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3190>
1000ad250:     	mov	x8, x10
1000ad254:     	ldr	x9, [sp, #0x88]
1000ad258:     	add	x9, x9, x10, lsl #3
1000ad25c:     	ldr	x10, [sp, #0xc8]
1000ad260:     	ldrb	w10, [x10, x8]
1000ad264:     	add	x8, x8, #0x1
1000ad268:     	str	x8, [sp, #0xf8]
1000ad26c:     	ldp	w8, w9, [x9]
1000ad270:     	add	w8, w8, w27
1000ad274:     	lsl	w6, w8, w1
1000ad278:     	add	w8, w9, w28
1000ad27c:     	lsl	w15, w8, w1
1000ad280:     	ands	w8, w10, #0x3
1000ad284:     	b.ne	0x1000adf40 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2280>
1000ad288:     	str	w6, [sp, #0xb8]
1000ad28c:     	add	w9, w6, w12
1000ad290:     	str	w15, [sp, #0xb0]
1000ad294:     	add	w8, w15, w11
1000ad298:     	lsl	w11, w9, #1
1000ad29c:     	and	w3, w11, #0xfffffffc
1000ad2a0:     	lsl	w10, w8, #1
1000ad2a4:     	and	w8, w10, #0xfffffffc
1000ad2a8:     	ldpsw	x1, x17, [x29, #-0xc0]
1000ad2ac:     	sub	w15, w16, w1
1000ad2b0:     	sub	w12, w0, w17
1000ad2b4:     	add	w13, w3, w13
1000ad2b8:     	subs	w16, w13, w15
1000ad2bc:     	add	w13, w8, w14
1000ad2c0:     	sub	w13, w13, w12
1000ad2c4:     	cneg	w14, w16, mi
1000ad2c8:     	cmp	w13, #0x0
1000ad2cc:     	cneg	w0, w13, mi
1000ad2d0:     	cmp	w14, w0
1000ad2d4:     	csel	w14, w14, w0, hi
1000ad2d8:     	cmp	w14, #0x41
1000ad2dc:     	b.hs	0x1000ad3d0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1710>
1000ad2e0:     	stp	w3, w8, [x29, #-0xc0]
1000ad2e4:     	subs	w15, w8, w17
1000ad2e8:     	b.eq	0x1000ad21c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x155c>
1000ad2ec:     	asr	w14, w1, #8
1000ad2f0:     	asr	w0, w17, #8
1000ad2f4:     	asr	w16, w11, #8
1000ad2f8:     	asr	w5, w10, #8
1000ad2fc:     	ldur	x13, [x29, #-0xc8]
1000ad300:     	madd	x12, x13, x0, x14
1000ad304:     	subs	w14, w14, w16
1000ad308:     	b.ne	0x1000ad314 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1654>
1000ad30c:     	cmp	w0, w5
1000ad310:     	b.eq	0x1000ad1e8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1528>
1000ad314:     	cmp	w3, w1
1000ad318:     	b.ne	0x1000ad95c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1c9c>
1000ad31c:     	lsl	w9, w9, #2
1000ad320:     	cmp	w8, w17
1000ad324:     	mov	w6, #0x100              ; =256
1000ad328:     	csel	w11, w6, wzr, gt
1000ad32c:     	sub	w16, w11, w17, uxtb
1000ad330:     	ldur	x14, [x29, #-0xd0]
1000ad334:     	and	x11, x12, #0x3ffff
1000ad338:     	add	x1, x14, x11, lsl #2
1000ad33c:     	and	w15, w9, #0x1f8
1000ad340:     	sub	w11, w23, w15
1000ad344:     	ldp	w9, w3, [x1]
1000ad348:     	madd	w9, w16, w11, w9
1000ad34c:     	madd	w16, w16, w15, w3
1000ad350:     	cneg	x13, x13, le
1000ad354:     	stp	w9, w16, [x1]
1000ad358:     	subs	w9, w0, w5
1000ad35c:     	cneg	w16, w9, mi
1000ad360:     	add	x9, x12, x13
1000ad364:     	cmp	w16, #0x2
1000ad368:     	b.lo	0x1000ad3a8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16e8>
1000ad36c:     	cmp	w8, w17
1000ad370:     	cneg	w12, w6, le
1000ad374:     	dup.2s	v0, w12
1000ad378:     	fmov	s1, w11
1000ad37c:     	mov.s	v1[1], w15
1000ad380:     	mul.2s	v0, v0, v1
1000ad384:     	sub	w12, w16, #0x1
1000ad388:     	and	x16, x9, #0x3ffff
1000ad38c:     	lsl	x16, x16, #2
1000ad390:     	ldr	d1, [x14, x16]
1000ad394:     	add.2s	v1, v1, v0
1000ad398:     	str	d1, [x14, x16]
1000ad39c:     	add	x9, x9, x13
1000ad3a0:     	subs	w12, w12, #0x1
1000ad3a4:     	b.ne	0x1000ad388 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c8>
1000ad3a8:     	and	w10, w10, #0xfc
1000ad3ac:     	orr	w12, w8, #0xffffff00
1000ad3b0:     	cmp	w8, w17
1000ad3b4:     	csel	w10, w10, w12, gt
1000ad3b8:     	and	x8, x9, #0x3ffff
1000ad3bc:     	add	x8, x14, x8, lsl #2
1000ad3c0:     	mul	w9, w10, w15
1000ad3c4:     	ldr	w12, [x8]
1000ad3c8:     	madd	w10, w10, w11, w12
1000ad3cc:     	b	0x1000ad20c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x154c>
1000ad3d0:     	mov	w10, #0x0               ; =0
1000ad3d4:     	mov	w8, #0xc0fd             ; =49405
1000ad3d8:     	movk	w8, #0xfc0f, lsl #16
1000ad3dc:     	umull	x8, w14, w8
1000ad3e0:     	lsr	x8, x8, #38
1000ad3e4:     	clz	w8, w8
1000ad3e8:     	mov	w14, #0x21              ; =33
1000ad3ec:     	sub	w9, w14, w8
1000ad3f0:     	lsr	w11, w9, #1
1000ad3f4:     	sxtw	x9, w16
1000ad3f8:     	mov	x16, x11
1000ad3fc:     	and	w8, w8, #0x3e
1000ad400:     	lsl	x9, x9, x8
1000ad404:     	sxtw	x11, w13
1000ad408:     	lsl	x8, x11, x8
1000ad40c:     	sub	w11, w14, w16
1000ad410:     	sxtw	x13, w15
1000ad414:     	lsl	x13, x13, x11
1000ad418:     	sxtw	x12, w12
1000ad41c:     	lsl	x11, x12, x11
1000ad420:     	add	x12, x13, x9
1000ad424:     	add	x13, x11, x8
1000ad428:     	lsl	x30, x9, #1
1000ad42c:     	lsl	x21, x8, #1
1000ad430:     	lsl	x15, x1, #32
1000ad434:     	lsl	x17, x17, #32
1000ad438:     	str	w16, [sp, #0xac]
1000ad43c:     	str	x30, [sp, #0xc0]
1000ad440:     	str	x21, [sp, #0x138]
1000ad444:     	b	0x1000ad490 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x17d0>
1000ad448:     	and	w8, w9, #0xff
1000ad44c:     	add	w11, w8, w1, uxtb
1000ad450:     	ldur	x8, [x29, #-0xd0]
1000ad454:     	and	x9, x3, #0x3ffff
1000ad458:     	add	x8, x8, x9, lsl #2
1000ad45c:     	mul	w9, w7, w11
1000ad460:     	sub	w11, w23, w11
1000ad464:     	ldr	w14, [x8]
1000ad468:     	madd	w11, w11, w7, w14
1000ad46c:     	str	w11, [x8]
1000ad470:     	ldr	w11, [x8, #0x4]
1000ad474:     	add	w9, w11, w9
1000ad478:     	str	w9, [x8, #0x4]
1000ad47c:     	add	w10, w10, #0x1
1000ad480:     	add	x12, x12, x30
1000ad484:     	add	x13, x13, x21
1000ad488:     	lsr	w8, w10, w16
1000ad48c:     	cbnz	w8, 0x1000ad21c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x155c>
1000ad490:     	add	x15, x12, x15
1000ad494:     	add	x17, x13, x17
1000ad498:     	lsr	x1, x15, #32
1000ad49c:     	ldp	w9, w8, [x29, #-0xc0]
1000ad4a0:     	lsr	x0, x17, #32
1000ad4a4:     	stp	w1, w0, [x29, #-0xc0]
1000ad4a8:     	subs	w7, w0, w8
1000ad4ac:     	b.eq	0x1000ad47c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x17bc>
1000ad4b0:     	asr	w14, w9, #8
1000ad4b4:     	asr	w11, w8, #8
1000ad4b8:     	asr	w6, w1, #8
1000ad4bc:     	asr	w26, w0, #8
1000ad4c0:     	ldur	x5, [x29, #-0xc8]
1000ad4c4:     	madd	x3, x5, x11, x14
1000ad4c8:     	subs	w14, w14, w6
1000ad4cc:     	b.ne	0x1000ad4d8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1818>
1000ad4d0:     	cmp	w11, w26
1000ad4d4:     	b.eq	0x1000ad448 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1788>
1000ad4d8:     	str	x17, [sp, #0x150]
1000ad4dc:     	cmp	w1, w9
1000ad4e0:     	mov	w17, #0x100             ; =256
1000ad4e4:     	b.ne	0x1000ad588 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x18c8>
1000ad4e8:     	mov	w21, #0x200             ; =512
1000ad4ec:     	mov	x23, x15
1000ad4f0:     	mov	x15, x20
1000ad4f4:     	cmp	w0, w8
1000ad4f8:     	csel	w9, w17, wzr, gt
1000ad4fc:     	sub	w14, w9, w8, uxtb
1000ad500:     	ldur	x6, [x29, #-0xd0]
1000ad504:     	and	x9, x3, #0x3ffff
1000ad508:     	add	x7, x6, x9, lsl #2
1000ad50c:     	ubfiz	w9, w1, #1, #8
1000ad510:     	sub	w1, w21, w9
1000ad514:     	ldp	w20, w21, [x7]
1000ad518:     	madd	w20, w14, w1, w20
1000ad51c:     	madd	w21, w14, w9, w21
1000ad520:     	cneg	x14, x5, le
1000ad524:     	stp	w20, w21, [x7]
1000ad528:     	subs	w11, w11, w26
1000ad52c:     	cneg	w5, w11, mi
1000ad530:     	add	x11, x3, x14
1000ad534:     	cmp	w5, #0x2
1000ad538:     	b.lo	0x1000ad668 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x19a8>
1000ad53c:     	cmp	w0, w8
1000ad540:     	cneg	w3, w17, le
1000ad544:     	dup.2s	v0, w3
1000ad548:     	fmov	s1, w1
1000ad54c:     	mov.s	v1[1], w9
1000ad550:     	mul.2s	v0, v0, v1
1000ad554:     	sub	w3, w5, #0x1
1000ad558:     	mov	x20, x15
1000ad55c:     	ldr	x21, [sp, #0x138]
1000ad560:     	ldr	x17, [sp, #0x150]
1000ad564:     	and	x5, x11, #0x3ffff
1000ad568:     	lsl	x5, x5, #2
1000ad56c:     	ldr	d1, [x6, x5]
1000ad570:     	add.2s	v1, v1, v0
1000ad574:     	str	d1, [x6, x5]
1000ad578:     	add	x11, x11, x14
1000ad57c:     	subs	w3, w3, #0x1
1000ad580:     	b.ne	0x1000ad564 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x18a4>
1000ad584:     	b	0x1000ad674 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x19b4>
1000ad588:     	sub	w25, w1, w9
1000ad58c:     	cmp	w14, #0x0
1000ad590:     	cneg	w14, w14, mi
1000ad594:     	subs	w11, w11, w26
1000ad598:     	cneg	w11, w11, mi
1000ad59c:     	add	w6, w11, w14
1000ad5a0:     	cmp	w25, #0x0
1000ad5a4:     	str	x15, [sp, #0x110]
1000ad5a8:     	b.le	0x1000ad6a8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x19e8>
1000ad5ac:     	and	w28, w9, #0xff
1000ad5b0:     	and	w30, w8, #0xff
1000ad5b4:     	ldur	x26, [x29, #-0xd0]
1000ad5b8:     	lsl	w8, w25, #8
1000ad5bc:     	cmp	w7, #0x0
1000ad5c0:     	b.le	0x1000ad794 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1ad4>
1000ad5c4:     	cbz	w6, 0x1000ad828 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1b68>
1000ad5c8:     	lsl	w9, w7, #8
1000ad5cc:     	madd	w14, w7, w28, w8
1000ad5d0:     	madd	w15, w30, w25, w9
1000ad5d4:     	sub	w14, w14, w15
1000ad5d8:     	mov	w11, #0x200             ; =512
1000ad5dc:     	mov	w22, #-0x1              ; =-1
1000ad5e0:     	sub	w15, w8, w14
1000ad5e4:     	add	w20, w14, w9
1000ad5e8:     	cmn	w14, #0x1
1000ad5ec:     	csel	w21, w25, w7, gt
1000ad5f0:     	udiv	w21, w22, w21
1000ad5f4:     	csel	w15, w15, w20, gt
1000ad5f8:     	umull	x15, w21, w15
1000ad5fc:     	lsr	x15, x15, #32
1000ad600:     	csel	w20, w17, w15, gt
1000ad604:     	csel	w21, w15, w17, gt
1000ad608:     	csinc	x23, x5, xzr, le
1000ad60c:     	csel	w24, wzr, w15, gt
1000ad610:     	sub	w21, w21, w30
1000ad614:     	and	x27, x3, #0x3ffff
1000ad618:     	add	x27, x26, x27, lsl #2
1000ad61c:     	add	w20, w20, w28
1000ad620:     	sub	w28, w11, w20
1000ad624:     	ldp	w30, w16, [x27]
1000ad628:     	madd	w28, w28, w21, w30
1000ad62c:     	neg	w17, w9
1000ad630:     	csel	w17, w17, w8, gt
1000ad634:     	madd	w16, w21, w20, w16
1000ad638:     	bic	w30, w15, w14, asr #31
1000ad63c:     	stp	w28, w16, [x27]
1000ad640:     	mov	x28, x24
1000ad644:     	add	x3, x3, x23
1000ad648:     	add	w14, w17, w14
1000ad64c:     	mov	w17, #0x100             ; =256
1000ad650:     	subs	w6, w6, #0x1
1000ad654:     	b.ne	0x1000ad5e0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1920>
1000ad658:     	ldur	x26, [x29, #-0xd0]
1000ad65c:     	mov	w23, #0x200             ; =512
1000ad660:     	ldr	w16, [sp, #0xac]
1000ad664:     	b	0x1000ad828 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1b68>
1000ad668:     	mov	x20, x15
1000ad66c:     	ldr	x21, [sp, #0x138]
1000ad670:     	ldr	x17, [sp, #0x150]
1000ad674:     	cmp	w0, w8
1000ad678:     	mov	w8, #-0x100             ; =-256
1000ad67c:     	csel	w14, wzr, w8, gt
1000ad680:     	bfxil	w14, w0, #0, #8
1000ad684:     	and	x8, x11, #0x3ffff
1000ad688:     	add	x8, x6, x8, lsl #2
1000ad68c:     	mul	w9, w14, w9
1000ad690:     	ldr	w11, [x8]
1000ad694:     	madd	w11, w14, w1, w11
1000ad698:     	str	w11, [x8]
1000ad69c:     	mov	x15, x23
1000ad6a0:     	mov	w23, #0x200             ; =512
1000ad6a4:     	b	0x1000ad470 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x17b0>
1000ad6a8:     	neg	w26, w25
1000ad6ac:     	cmp	w7, #0x0
1000ad6b0:     	b.le	0x1000ad870 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1bb0>
1000ad6b4:     	and	w23, w9, #0xff
1000ad6b8:     	and	w30, w8, #0xff
1000ad6bc:     	ldur	x8, [x29, #-0xd0]
1000ad6c0:     	cbz	w6, 0x1000ad764 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1aa4>
1000ad6c4:     	lsl	w9, w26, #8
1000ad6c8:     	sub	w11, w9, #0x1
1000ad6cc:     	madd	w15, w30, w25, w11
1000ad6d0:     	msub	w25, w7, w23, w15
1000ad6d4:     	mov	w16, #0x200             ; =512
1000ad6d8:     	mov	w22, #-0x1              ; =-1
1000ad6dc:     	sub	w11, w9, #0x1
1000ad6e0:     	sub	w15, w11, w25
1000ad6e4:     	cmn	w25, #0x1
1000ad6e8:     	csel	w20, w26, w7, gt
1000ad6ec:     	udiv	w20, w22, w20
1000ad6f0:     	csinv	w15, w15, w25, gt
1000ad6f4:     	umull	x15, w20, w15
1000ad6f8:     	lsr	x15, x15, #32
1000ad6fc:     	csel	w20, wzr, w15, gt
1000ad700:     	csel	w21, w15, w17, gt
1000ad704:     	csinv	x27, x5, xzr, le
1000ad708:     	csel	w28, w17, w15, gt
1000ad70c:     	sub	w21, w21, w30
1000ad710:     	and	x30, x3, #0x3ffff
1000ad714:     	add	x11, x8, x30, lsl #2
1000ad718:     	add	w20, w20, w23
1000ad71c:     	sub	w23, w16, w20
1000ad720:     	ldp	w30, w14, [x11]
1000ad724:     	madd	w23, w23, w21, w30
1000ad728:     	neg	w24, w7, lsl #8
1000ad72c:     	csel	w24, w24, w9, gt
1000ad730:     	madd	w14, w21, w20, w14
1000ad734:     	bic	w30, w15, w25, asr #31
1000ad738:     	stp	w23, w14, [x11]
1000ad73c:     	mov	x23, x28
1000ad740:     	add	x3, x3, x27
1000ad744:     	add	w25, w24, w25
1000ad748:     	subs	w6, w6, #0x1
1000ad74c:     	b.ne	0x1000ad6dc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1a1c>
1000ad750:     	ldur	x8, [x29, #-0xd0]
1000ad754:     	ldp	x20, x24, [sp, #0x178]
1000ad758:     	ldr	w27, [sp, #0x12c]
1000ad75c:     	ldr	w28, [sp, #0x130]
1000ad760:     	ldr	x21, [sp, #0x138]
1000ad764:     	and	w9, w0, #0xff
1000ad768:     	sub	w11, w9, w30
1000ad76c:     	add	w14, w23, w1, uxtb
1000ad770:     	and	x9, x3, #0x3ffff
1000ad774:     	add	x8, x8, x9, lsl #2
1000ad778:     	mul	w9, w14, w11
1000ad77c:     	mov	w23, #0x200             ; =512
1000ad780:     	sub	w14, w23, w14
1000ad784:     	ldr	w15, [x8]
1000ad788:     	madd	w11, w14, w11, w15
1000ad78c:     	str	w11, [x8]
1000ad790:     	b	0x1000ad940 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1c80>
1000ad794:     	cbz	w6, 0x1000ad828 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1b68>
1000ad798:     	neg	w9, w7
1000ad79c:     	lsl	w11, w9, #8
1000ad7a0:     	sub	w14, w17, w28
1000ad7a4:     	mul	w15, w30, w25
1000ad7a8:     	madd	w14, w14, w7, w15
1000ad7ac:     	mov	w22, #-0x1              ; =-1
1000ad7b0:     	cmn	w14, #0x1
1000ad7b4:     	csel	w15, w25, w9, gt
1000ad7b8:     	udiv	w15, w22, w15
1000ad7bc:     	csel	w7, wzr, w11, gt
1000ad7c0:     	add	w7, w7, w14
1000ad7c4:     	umull	x15, w15, w7
1000ad7c8:     	lsr	x15, x15, #32
1000ad7cc:     	csel	w7, w17, w15, gt
1000ad7d0:     	bic	w20, w15, w14, asr #31
1000ad7d4:     	sub	w20, w20, w30
1000ad7d8:     	and	x21, x3, #0x3ffff
1000ad7dc:     	add	x21, x26, x21, lsl #2
1000ad7e0:     	add	w7, w7, w28
1000ad7e4:     	mov	w23, #0x200             ; =512
1000ad7e8:     	sub	w23, w23, w7
1000ad7ec:     	ldp	w24, w27, [x21]
1000ad7f0:     	madd	w23, w23, w20, w24
1000ad7f4:     	madd	w7, w20, w7, w27
1000ad7f8:     	stp	w23, w7, [x21]
1000ad7fc:     	mov	w23, #0x200             ; =512
1000ad800:     	sub	x7, x3, x5
1000ad804:     	tst	w14, #0x80000000
1000ad808:     	csel	w30, w15, w17, eq
1000ad80c:     	csel	w28, wzr, w15, eq
1000ad810:     	csneg	w15, w8, w11, ne
1000ad814:     	csinc	x3, x7, x3, ne
1000ad818:     	add	w14, w15, w14
1000ad81c:     	subs	w6, w6, #0x1
1000ad820:     	b.ne	0x1000ad7b0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1af0>
1000ad824:     	ldur	x26, [x29, #-0xd0]
1000ad828:     	and	w8, w0, #0xff
1000ad82c:     	sub	w11, w8, w30
1000ad830:     	add	w14, w28, w1, uxtb
1000ad834:     	and	x8, x3, #0x3ffff
1000ad838:     	add	x8, x26, x8, lsl #2
1000ad83c:     	mul	w9, w14, w11
1000ad840:     	sub	w14, w23, w14
1000ad844:     	ldr	w15, [x8]
1000ad848:     	madd	w11, w14, w11, w15
1000ad84c:     	str	w11, [x8]
1000ad850:     	ldp	x20, x24, [sp, #0x178]
1000ad854:     	ldr	w27, [sp, #0x12c]
1000ad858:     	ldr	w28, [sp, #0x130]
1000ad85c:     	ldr	x25, [sp, #0x120]
1000ad860:     	ldr	x22, [sp, #0xd8]
1000ad864:     	ldr	x30, [sp, #0xc0]
1000ad868:     	ldr	x21, [sp, #0x138]
1000ad86c:     	b	0x1000ad950 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1c90>
1000ad870:     	and	w28, w9, #0xff
1000ad874:     	and	w30, w8, #0xff
1000ad878:     	ldur	x8, [x29, #-0xd0]
1000ad87c:     	cbz	w6, 0x1000ad914 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1c54>
1000ad880:     	mov	x16, x20
1000ad884:     	neg	w9, w7
1000ad888:     	mul	w11, w7, w28
1000ad88c:     	msub	w11, w30, w25, w11
1000ad890:     	mov	w22, #-0x1              ; =-1
1000ad894:     	cmp	w11, #0x0
1000ad898:     	cneg	w14, w11, mi
1000ad89c:     	cmn	w11, #0x1
1000ad8a0:     	csel	w20, w26, w9, gt
1000ad8a4:     	udiv	w20, w22, w20
1000ad8a8:     	umull	x14, w20, w14
1000ad8ac:     	lsr	x14, x14, #32
1000ad8b0:     	csel	w20, wzr, w14, gt
1000ad8b4:     	bic	w21, w14, w11, asr #31
1000ad8b8:     	sub	w21, w21, w30
1000ad8bc:     	and	x27, x3, #0x3ffff
1000ad8c0:     	add	x27, x8, x27, lsl #2
1000ad8c4:     	add	w20, w20, w28
1000ad8c8:     	sub	w28, w23, w20
1000ad8cc:     	ldp	w30, w15, [x27]
1000ad8d0:     	madd	w28, w28, w21, w30
1000ad8d4:     	madd	w15, w21, w20, w15
1000ad8d8:     	stp	w28, w15, [x27]
1000ad8dc:     	sub	x15, x3, #0x1
1000ad8e0:     	sub	x3, x3, x5
1000ad8e4:     	tst	w11, #0x80000000
1000ad8e8:     	csel	w30, w14, w17, eq
1000ad8ec:     	csel	w28, w17, w14, eq
1000ad8f0:     	csneg	w14, w7, w25, eq
1000ad8f4:     	csel	x3, x15, x3, eq
1000ad8f8:     	add	w11, w11, w14, lsl #8
1000ad8fc:     	subs	w6, w6, #0x1
1000ad900:     	b.ne	0x1000ad894 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1bd4>
1000ad904:     	ldur	x8, [x29, #-0xd0]
1000ad908:     	mov	x20, x16
1000ad90c:     	ldr	w27, [sp, #0x12c]
1000ad910:     	ldr	x21, [sp, #0x138]
1000ad914:     	and	w9, w0, #0xff
1000ad918:     	sub	w11, w9, w30
1000ad91c:     	add	w14, w28, w1, uxtb
1000ad920:     	and	x9, x3, #0x3ffff
1000ad924:     	add	x8, x8, x9, lsl #2
1000ad928:     	mul	w9, w14, w11
1000ad92c:     	sub	w14, w23, w14
1000ad930:     	ldr	w15, [x8]
1000ad934:     	madd	w11, w14, w11, w15
1000ad938:     	str	w11, [x8]
1000ad93c:     	ldr	w28, [sp, #0x130]
1000ad940:     	ldr	x25, [sp, #0x120]
1000ad944:     	ldr	x22, [sp, #0xd8]
1000ad948:     	ldr	w16, [sp, #0xac]
1000ad94c:     	ldr	x30, [sp, #0xc0]
1000ad950:     	ldr	x15, [sp, #0x110]
1000ad954:     	ldr	x17, [sp, #0x150]
1000ad958:     	b	0x1000ad470 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x17b0>
1000ad95c:     	sub	w16, w3, w1
1000ad960:     	cmp	w14, #0x0
1000ad964:     	cneg	w8, w14, mi
1000ad968:     	subs	w9, w0, w5
1000ad96c:     	cneg	w9, w9, mi
1000ad970:     	add	w14, w9, w8
1000ad974:     	cmp	w16, #0x0
1000ad978:     	b.le	0x1000ada6c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1dac>
1000ad97c:     	and	w0, w1, #0xff
1000ad980:     	and	w1, w17, #0xff
1000ad984:     	ldur	x17, [x29, #-0xd0]
1000ad988:     	lsl	w8, w16, #8
1000ad98c:     	cmp	w15, #0x0
1000ad990:     	b.le	0x1000adb1c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1e5c>
1000ad994:     	cbz	w14, 0x1000ada40 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1d80>
1000ad998:     	lsl	w9, w15, #8
1000ad99c:     	neg	w30, w9
1000ad9a0:     	madd	w5, w15, w0, w8
1000ad9a4:     	madd	w6, w1, w16, w9
1000ad9a8:     	sub	w5, w5, w6
1000ad9ac:     	mov	w23, #0x100             ; =256
1000ad9b0:     	mov	w3, #-0x1               ; =-1
1000ad9b4:     	sub	w6, w8, w5
1000ad9b8:     	add	w7, w5, w9
1000ad9bc:     	nop
1000ad9c0:     	cmn	w5, #0x1
1000ad9c4:     	csel	w20, w16, w15, gt
1000ad9c8:     	udiv	w20, w3, w20
1000ad9cc:     	csel	w6, w6, w7, gt
1000ad9d0:     	umull	x6, w20, w6
1000ad9d4:     	lsr	x6, x6, #32
1000ad9d8:     	csel	w7, w23, w6, gt
1000ad9dc:     	csel	w20, w6, w23, gt
1000ad9e0:     	csinc	x21, x13, xzr, le
1000ad9e4:     	csel	w25, wzr, w6, gt
1000ad9e8:     	sub	w1, w20, w1
1000ad9ec:     	and	x20, x12, #0x3ffff
1000ad9f0:     	add	x20, x17, x20, lsl #2
1000ad9f4:     	add	w0, w7, w0
1000ad9f8:     	mov	w7, #0x200              ; =512
1000ad9fc:     	sub	w7, w7, w0
1000ada00:     	ldp	w26, w27, [x20]
1000ada04:     	madd	w7, w7, w1, w26
1000ada08:     	csel	w26, w30, w8, gt
1000ada0c:     	madd	w0, w1, w0, w27
1000ada10:     	bic	w1, w6, w5, asr #31
1000ada14:     	stp	w7, w0, [x20]
1000ada18:     	mov	x0, x25
1000ada1c:     	add	x12, x12, x21
1000ada20:     	add	w5, w26, w5
1000ada24:     	subs	w14, w14, #0x1
1000ada28:     	b.ne	0x1000ad9b4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1cf4>
1000ada2c:     	ldur	x17, [x29, #-0xd0]
1000ada30:     	ldr	x20, [sp, #0x178]
1000ada34:     	ldr	w27, [sp, #0x12c]
1000ada38:     	ldr	x25, [sp, #0x120]
1000ada3c:     	mov	w23, #0x200             ; =512
1000ada40:     	and	w8, w10, #0xfc
1000ada44:     	sub	w10, w8, w1
1000ada48:     	and	w9, w11, #0xfc
1000ada4c:     	and	x8, x12, #0x3ffff
1000ada50:     	add	x8, x17, x8, lsl #2
1000ada54:     	add	w9, w0, w9
1000ada58:     	sub	w11, w23, w9
1000ada5c:     	mul	w9, w9, w10
1000ada60:     	ldr	w12, [x8]
1000ada64:     	madd	w10, w11, w10, w12
1000ada68:     	b	0x1000ad20c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x154c>
1000ada6c:     	neg	w0, w16
1000ada70:     	mov	x23, x20
1000ada74:     	and	w1, w1, #0xff
1000ada78:     	and	w17, w17, #0xff
1000ada7c:     	cmp	w15, #0x0
1000ada80:     	b.le	0x1000adbf8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1f38>
1000ada84:     	ldur	x8, [x29, #-0xd0]
1000ada88:     	cbz	w14, 0x1000adc8c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1fcc>
1000ada8c:     	lsl	w9, w0, #8
1000ada90:     	neg	w3, w15, lsl #8
1000ada94:     	sub	w5, w9, #0x1
1000ada98:     	madd	w16, w17, w16, w5
1000ada9c:     	msub	w16, w15, w1, w16
1000adaa0:     	mov	w30, #0x100             ; =256
1000adaa4:     	mov	w28, #0x200             ; =512
1000adaa8:     	mov	w22, #-0x1              ; =-1
1000adaac:     	sub	w6, w5, w16
1000adab0:     	cmn	w16, #0x1
1000adab4:     	csel	w7, w0, w15, gt
1000adab8:     	udiv	w7, w22, w7
1000adabc:     	csinv	w6, w6, w16, gt
1000adac0:     	umull	x6, w7, w6
1000adac4:     	lsr	x6, x6, #32
1000adac8:     	csel	w7, wzr, w6, gt
1000adacc:     	csel	w20, w6, w30, gt
1000adad0:     	csinv	x21, x13, xzr, le
1000adad4:     	csel	w25, w30, w6, gt
1000adad8:     	sub	w17, w20, w17
1000adadc:     	and	x20, x12, #0x3ffff
1000adae0:     	add	x20, x8, x20, lsl #2
1000adae4:     	add	w1, w7, w1
1000adae8:     	sub	w7, w28, w1
1000adaec:     	ldp	w26, w27, [x20]
1000adaf0:     	madd	w7, w7, w17, w26
1000adaf4:     	csel	w26, w3, w9, gt
1000adaf8:     	madd	w1, w17, w1, w27
1000adafc:     	bic	w17, w6, w16, asr #31
1000adb00:     	stp	w7, w1, [x20]
1000adb04:     	mov	x1, x25
1000adb08:     	add	x12, x12, x21
1000adb0c:     	add	w16, w26, w16
1000adb10:     	subs	w14, w14, #0x1
1000adb14:     	b.ne	0x1000adaac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1dec>
1000adb18:     	b	0x1000adc88 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1fc8>
1000adb1c:     	mov	x25, x24
1000adb20:     	mov	x23, x20
1000adb24:     	cbz	w14, 0x1000adbb8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1ef8>
1000adb28:     	neg	w9, w15
1000adb2c:     	lsl	w3, w9, #8
1000adb30:     	mov	w26, #0x100             ; =256
1000adb34:     	sub	w5, w26, w0
1000adb38:     	mul	w6, w1, w16
1000adb3c:     	madd	w15, w5, w15, w6
1000adb40:     	mov	w27, #0x200             ; =512
1000adb44:     	mov	w22, #-0x1              ; =-1
1000adb48:     	cmn	w15, #0x1
1000adb4c:     	csel	w5, w16, w9, gt
1000adb50:     	udiv	w5, w22, w5
1000adb54:     	csel	w6, wzr, w3, gt
1000adb58:     	add	w6, w6, w15
1000adb5c:     	umull	x5, w5, w6
1000adb60:     	lsr	x5, x5, #32
1000adb64:     	csel	w6, w26, w5, gt
1000adb68:     	bic	w7, w5, w15, asr #31
1000adb6c:     	sub	w1, w7, w1
1000adb70:     	and	x7, x12, #0x3ffff
1000adb74:     	add	x7, x17, x7, lsl #2
1000adb78:     	add	w0, w6, w0
1000adb7c:     	sub	w6, w27, w0
1000adb80:     	ldp	w20, w21, [x7]
1000adb84:     	madd	w6, w6, w1, w20
1000adb88:     	madd	w0, w1, w0, w21
1000adb8c:     	stp	w6, w0, [x7]
1000adb90:     	sub	x6, x12, x13
1000adb94:     	tst	w15, #0x80000000
1000adb98:     	csel	w1, w5, w26, eq
1000adb9c:     	csel	w0, wzr, w5, eq
1000adba0:     	csneg	w5, w8, w3, ne
1000adba4:     	csinc	x12, x6, x12, ne
1000adba8:     	add	w15, w5, w15
1000adbac:     	subs	w14, w14, #0x1
1000adbb0:     	b.ne	0x1000adb48 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1e88>
1000adbb4:     	ldur	x17, [x29, #-0xd0]
1000adbb8:     	and	w8, w10, #0xfc
1000adbbc:     	sub	w10, w8, w1
1000adbc0:     	and	w9, w11, #0xfc
1000adbc4:     	and	x8, x12, #0x3ffff
1000adbc8:     	add	x8, x17, x8, lsl #2
1000adbcc:     	add	w9, w0, w9
1000adbd0:     	mov	w11, #0x200             ; =512
1000adbd4:     	sub	w11, w11, w9
1000adbd8:     	mul	w9, w9, w10
1000adbdc:     	ldr	w12, [x8]
1000adbe0:     	madd	w10, w11, w10, w12
1000adbe4:     	str	w10, [x8]
1000adbe8:     	mov	x20, x23
1000adbec:     	mov	w23, #0x200             ; =512
1000adbf0:     	mov	x24, x25
1000adbf4:     	b	0x1000adcc8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2008>
1000adbf8:     	ldur	x8, [x29, #-0xd0]
1000adbfc:     	cbz	w14, 0x1000adc8c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1fcc>
1000adc00:     	neg	w9, w15
1000adc04:     	mul	w3, w15, w1
1000adc08:     	msub	w3, w17, w16, w3
1000adc0c:     	mov	w25, #0x100             ; =256
1000adc10:     	mov	w26, #0x200             ; =512
1000adc14:     	mov	w22, #-0x1              ; =-1
1000adc18:     	cmp	w3, #0x0
1000adc1c:     	cneg	w5, w3, mi
1000adc20:     	cmn	w3, #0x1
1000adc24:     	csel	w6, w0, w9, gt
1000adc28:     	udiv	w6, w22, w6
1000adc2c:     	umull	x5, w6, w5
1000adc30:     	lsr	x5, x5, #32
1000adc34:     	csel	w6, wzr, w5, gt
1000adc38:     	bic	w7, w5, w3, asr #31
1000adc3c:     	sub	w17, w7, w17
1000adc40:     	and	x7, x12, #0x3ffff
1000adc44:     	add	x7, x8, x7, lsl #2
1000adc48:     	add	w1, w6, w1
1000adc4c:     	sub	w6, w26, w1
1000adc50:     	ldp	w20, w21, [x7]
1000adc54:     	madd	w6, w6, w17, w20
1000adc58:     	madd	w17, w17, w1, w21
1000adc5c:     	stp	w6, w17, [x7]
1000adc60:     	sub	x6, x12, #0x1
1000adc64:     	sub	x12, x12, x13
1000adc68:     	tst	w3, #0x80000000
1000adc6c:     	csel	w17, w5, w25, eq
1000adc70:     	csel	w1, w25, w5, eq
1000adc74:     	csneg	w5, w15, w16, eq
1000adc78:     	csel	x12, x6, x12, eq
1000adc7c:     	add	w3, w3, w5, lsl #8
1000adc80:     	subs	w14, w14, #0x1
1000adc84:     	b.ne	0x1000adc18 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1f58>
1000adc88:     	ldur	x8, [x29, #-0xd0]
1000adc8c:     	and	w9, w10, #0xfc
1000adc90:     	sub	w10, w9, w17
1000adc94:     	and	w9, w11, #0xfc
1000adc98:     	and	x11, x12, #0x3ffff
1000adc9c:     	add	x8, x8, x11, lsl #2
1000adca0:     	add	w9, w1, w9
1000adca4:     	mov	w11, #0x200             ; =512
1000adca8:     	sub	w11, w11, w9
1000adcac:     	mul	w9, w9, w10
1000adcb0:     	ldr	w12, [x8]
1000adcb4:     	madd	w10, w11, w10, w12
1000adcb8:     	str	w10, [x8]
1000adcbc:     	mov	x20, x23
1000adcc0:     	mov	w23, #0x200             ; =512
1000adcc4:     	ldr	x24, [sp, #0x180]
1000adcc8:     	ldr	w27, [sp, #0x12c]
1000adccc:     	ldr	w28, [sp, #0x130]
1000adcd0:     	ldr	x25, [sp, #0x120]
1000adcd4:     	ldr	x22, [sp, #0xd8]
1000adcd8:     	b	0x1000ad210 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1550>
1000adcdc:     	str	x10, [sp, #0xf8]
1000adce0:     	lsl	w10, w12, #2
1000adce4:     	ldp	w16, w17, [x29, #-0xc0]
1000adce8:     	lsl	w8, w11, #2
1000adcec:     	stp	w10, w8, [x29, #-0xc0]
1000adcf0:     	subs	w13, w8, w17
1000adcf4:     	b.eq	0x1000aedbc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30fc>
1000adcf8:     	asr	w14, w16, #8
1000adcfc:     	asr	w15, w17, #8
1000add00:     	asr	w1, w10, #8
1000add04:     	asr	w0, w8, #8
1000add08:     	ldur	x11, [x29, #-0xc8]
1000add0c:     	madd	x9, x11, x15, x14
1000add10:     	subs	w1, w14, w1
1000add14:     	ccmp	w15, w0, #0x0, eq
1000add18:     	b.eq	0x1000ae074 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x23b4>
1000add1c:     	mov	x28, x24
1000add20:     	cmp	w10, w16
1000add24:     	b.ne	0x1000ae6c0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2a00>
1000add28:     	cmp	w8, w17
1000add2c:     	mov	w10, #0x100             ; =256
1000add30:     	csel	w10, w10, wzr, gt
1000add34:     	sub	w14, w10, w17, uxtb
1000add38:     	ldur	x13, [x29, #-0xd0]
1000add3c:     	and	x10, x9, #0x3ffff
1000add40:     	add	x16, x13, x10, lsl #2
1000add44:     	ubfiz	w10, w12, #3, #6
1000add48:     	sub	w12, w23, w10
1000add4c:     	ldp	w1, w3, [x16]
1000add50:     	madd	w1, w14, w12, w1
1000add54:     	madd	w14, w14, w10, w3
1000add58:     	cneg	x11, x11, le
1000add5c:     	stp	w1, w14, [x16]
1000add60:     	subs	w14, w15, w0
1000add64:     	cneg	w14, w14, mi
1000add68:     	add	x9, x9, x11
1000add6c:     	cmp	w14, #0x2
1000add70:     	b.lo	0x1000addb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x20f4>
1000add74:     	cmp	w8, w17
1000add78:     	mov	w15, #0x100             ; =256
1000add7c:     	cneg	w15, w15, le
1000add80:     	dup.2s	v0, w15
1000add84:     	fmov	s1, w12
1000add88:     	mov.s	v1[1], w10
1000add8c:     	mul.2s	v0, v0, v1
1000add90:     	sub	w14, w14, #0x1
1000add94:     	and	x15, x9, #0x3ffff
1000add98:     	lsl	x15, x15, #2
1000add9c:     	ldr	d1, [x13, x15]
1000adda0:     	add.2s	v1, v1, v0
1000adda4:     	str	d1, [x13, x15]
1000adda8:     	add	x9, x9, x11
1000addac:     	subs	w14, w14, #0x1
1000addb0:     	b.ne	0x1000add94 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x20d4>
1000addb4:     	and	w11, w8, #0xfc
1000addb8:     	orr	w14, w8, #0xffffff00
1000addbc:     	nop
1000addc0:     	cmp	w8, w17
1000addc4:     	csel	w8, w11, w14, gt
1000addc8:     	and	x9, x9, #0x3ffff
1000addcc:     	add	x9, x13, x9, lsl #2
1000addd0:     	ldp	w11, w13, [x9]
1000addd4:     	madd	w11, w8, w12, w11
1000addd8:     	madd	w8, w8, w10, w13
1000adddc:     	stp	w11, w8, [x9]
1000adde0:     	mov	x24, x28
1000adde4:     	ldr	w3, [sp, #0xd4]
1000adde8:     	ldr	w27, [sp, #0x12c]
1000addec:     	ldr	w28, [sp, #0x130]
1000addf0:     	ldr	x25, [sp, #0x120]
1000addf4:     	ldr	w1, [sp, #0xec]
1000addf8:     	mov	w23, #0x200             ; =512
1000addfc:     	b	0x1000aedb8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30f8>
1000ade00:     	ldr	x8, [sp, #0xf0]
1000ade04:     	cmp	x10, x8
1000ade08:     	b.hs	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000ade0c:     	ldr	x8, [sp, #0x38]
1000ade10:     	add	x26, x8, x16, lsl #3
1000ade14:     	str	x2, [sp, #0x58]
1000ade18:     	str	q2, [sp, #0x40]
1000ade1c:     	ldr	x8, [sp, #0xc8]
1000ade20:     	add	x8, x8, x16
1000ade24:     	ldrb	w8, [x8, #0x1]
1000ade28:     	and	w8, w8, #0x3
1000ade2c:     	cmp	w8, #0x2
1000ade30:     	b.ne	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000ade34:     	add	x10, x16, #0x2
1000ade38:     	ldp	w8, w13, [x26, #-0xc]
1000ade3c:     	add	w8, w8, w27
1000ade40:     	lsl	w9, w8, w1
1000ade44:     	add	w8, w13, w28
1000ade48:     	lsl	w8, w8, w1
1000ade4c:     	ldr	x13, [sp, #0xf0]
1000ade50:     	cmp	x10, x13
1000ade54:     	b.hs	0x1000aef00 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3240>
1000ade58:     	add	x14, x16, #0x3
1000ade5c:     	ldr	x10, [sp, #0xc8]
1000ade60:     	add	x10, x10, x16
1000ade64:     	ldur	w13, [x26, #-0x4]
1000ade68:     	add	w13, w13, w27
1000ade6c:     	lsl	w0, w13, w1
1000ade70:     	ldr	w13, [x26], #0x10
1000ade74:     	add	w13, w13, w28
1000ade78:     	lsl	w13, w13, w1
1000ade7c:     	ldrb	w10, [x10, #0x2]
1000ade80:     	and	w10, w10, #0x3
1000ade84:     	cmp	w10, #0x2
1000ade88:     	str	x14, [sp, #0xf8]
1000ade8c:     	b.ne	0x1000ae008 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2348>
1000ade90:     	lsl	w10, w12, #2
1000ade94:     	lsl	w12, w9, #2
1000ade98:     	add	w9, w0, w9
1000ade9c:     	str	x13, [sp, #0x138]
1000adea0:     	add	w13, w13, w8
1000adea4:     	lsl	w9, w9, #1
1000adea8:     	lsl	w13, w13, #1
1000adeac:     	and	w3, w9, #0xfffffffc
1000adeb0:     	and	w9, w13, #0xfffffffc
1000adeb4:     	orr	x1, x10, x11, lsl #34
1000adeb8:     	orr	x2, x12, x8, lsl #34
1000adebc:     	lsr	x9, x9, #2
1000adec0:     	bfi	x3, x9, #34, #30
1000adec4:     	str	w0, [sp, #0x110]
1000adec8:     	sub	x0, x29, #0xd0
1000adecc:     	mov	x28, x4
1000aded0:     	mov	x19, x5
1000aded4:     	mov	x23, x17
1000aded8:     	mov	x27, x30
1000adedc:     	mov	x21, x15
1000adee0:     	mov	x25, x7
1000adee4:     	str	x16, [sp, #0x150]
1000adee8:     	bl	0x100112e40 <__RNvMNtCs1usXKMDjFOw_12sofel_raster6directNtB2_6Canvas5cubic>
1000adeec:     	ldr	x16, [sp, #0x150]
1000adef0:     	ldr	q2, [sp, #0x40]
1000adef4:     	ldr	w1, [sp, #0xec]
1000adef8:     	mov	x7, x25
1000adefc:     	mov	x15, x21
1000adf00:     	ldr	w3, [sp, #0xd4]
1000adf04:     	mov	x30, x27
1000adf08:     	ldr	w27, [sp, #0x12c]
1000adf0c:     	mov	x17, x23
1000adf10:     	mov	x5, x19
1000adf14:     	ldr	x19, [sp, #0x168]
1000adf18:     	ldr	x2, [sp, #0x58]
1000adf1c:     	mov	x4, x28
1000adf20:     	ldr	w28, [sp, #0x130]
1000adf24:     	add	x16, x16, #0x2
1000adf28:     	ldr	x11, [sp, #0x138]
1000adf2c:     	ldr	w12, [sp, #0x110]
1000adf30:     	ldp	x8, x9, [sp, #0xf0]
1000adf34:     	cmp	x9, x8
1000adf38:     	b.lo	0x1000ade1c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x215c>
1000adf3c:     	b	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000adf40:     	mov	x9, x15
1000adf44:     	cmp	w8, #0x1
1000adf48:     	ldr	x5, [sp, #0x160]
1000adf4c:     	ldr	x17, [sp, #0x140]
1000adf50:     	ldr	w3, [sp, #0xd4]
1000adf54:     	ldr	w15, [sp, #0x158]
1000adf58:     	b.ne	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000adf5c:     	lsl	w10, w6, #2
1000adf60:     	lsl	w9, w9, #2
1000adf64:     	ldpsw	x17, x15, [x29, #-0xc0]
1000adf68:     	sub	w12, w16, w17
1000adf6c:     	sub	w11, w0, w15
1000adf70:     	add	w8, w10, w13
1000adf74:     	subs	w16, w8, w12
1000adf78:     	add	w8, w9, w14
1000adf7c:     	sub	w13, w8, w11
1000adf80:     	cneg	w8, w16, mi
1000adf84:     	cmp	w13, #0x0
1000adf88:     	cneg	w14, w13, mi
1000adf8c:     	cmp	w8, w14
1000adf90:     	csel	w14, w8, w14, hi
1000adf94:     	cmp	w14, #0x41
1000adf98:     	b.hs	0x1000ae0a4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x23e4>
1000adf9c:     	stp	w10, w9, [x29, #-0xc0]
1000adfa0:     	subs	w13, w9, w15
1000adfa4:     	b.eq	0x1000aedbc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30fc>
1000adfa8:     	mov	w25, #0x200             ; =512
1000adfac:     	mov	x23, x20
1000adfb0:     	asr	w8, w17, #8
1000adfb4:     	asr	w16, w15, #8
1000adfb8:     	asr	w14, w10, #8
1000adfbc:     	asr	w0, w9, #8
1000adfc0:     	ldur	x12, [x29, #-0xc8]
1000adfc4:     	madd	x11, x12, x16, x8
1000adfc8:     	subs	w8, w8, w14
1000adfcc:     	b.ne	0x1000ae844 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2b84>
1000adfd0:     	cmp	w16, w0
1000adfd4:     	b.ne	0x1000ae844 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2b84>
1000adfd8:     	and	w8, w10, #0xfc
1000adfdc:     	add	w8, w8, w17, uxtb
1000adfe0:     	ldur	x9, [x29, #-0xd0]
1000adfe4:     	and	x10, x11, #0x3ffff
1000adfe8:     	add	x9, x9, x10, lsl #2
1000adfec:     	mov	w10, #0x200             ; =512
1000adff0:     	sub	w10, w10, w8
1000adff4:     	ldp	w11, w12, [x9]
1000adff8:     	madd	w10, w10, w13, w11
1000adffc:     	madd	w8, w13, w8, w12
1000ae000:     	stp	w10, w8, [x9]
1000ae004:     	b	0x1000aed90 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30d0>
1000ae008:     	cmp	w10, #0x1
1000ae00c:     	b.ne	0x1000afe38 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4178>
1000ae010:     	lsl	w10, w12, #2
1000ae014:     	lsl	w9, w9, #2
1000ae018:     	lsl	w12, w0, #2
1000ae01c:     	orr	x1, x10, x11, lsl #34
1000ae020:     	orr	x8, x9, x8, lsl #34
1000ae024:     	mov	x23, x3
1000ae028:     	orr	x3, x12, x13, lsl #34
1000ae02c:     	sub	x0, x29, #0xd0
1000ae030:     	mov	x25, x2
1000ae034:     	mov	x2, x8
1000ae038:     	mov	x26, x4
1000ae03c:     	mov	x21, x30
1000ae040:     	mov	x27, x7
1000ae044:     	bl	0x100112e40 <__RNvMNtCs1usXKMDjFOw_12sofel_raster6directNtB2_6Canvas5cubic>
1000ae048:     	ldr	q2, [sp, #0x40]
1000ae04c:     	ldr	w1, [sp, #0xec]
1000ae050:     	mov	x7, x27
1000ae054:     	ldr	w27, [sp, #0x12c]
1000ae058:     	mov	x3, x23
1000ae05c:     	mov	w23, #0x200             ; =512
1000ae060:     	mov	x30, x21
1000ae064:     	mov	x2, x25
1000ae068:     	ldr	x25, [sp, #0x120]
1000ae06c:     	mov	x4, x26
1000ae070:     	b	0x1000aedbc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30fc>
1000ae074:     	and	w8, w10, #0xfc
1000ae078:     	add	w8, w8, w16, uxtb
1000ae07c:     	ldur	x10, [x29, #-0xd0]
1000ae080:     	and	x9, x9, #0x3ffff
1000ae084:     	add	x9, x10, x9, lsl #2
1000ae088:     	sub	w10, w23, w8
1000ae08c:     	ldp	w11, w12, [x9]
1000ae090:     	madd	w10, w10, w13, w11
1000ae094:     	madd	w8, w13, w8, w12
1000ae098:     	stp	w10, w8, [x9]
1000ae09c:     	ldr	w1, [sp, #0xec]
1000ae0a0:     	b	0x1000aedbc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30fc>
1000ae0a4:     	mov	w8, #0x0                ; =0
1000ae0a8:     	mov	w9, #0xc0fd             ; =49405
1000ae0ac:     	movk	w9, #0xfc0f, lsl #16
1000ae0b0:     	umull	x9, w14, w9
1000ae0b4:     	lsr	x9, x9, #38
1000ae0b8:     	clz	w9, w9
1000ae0bc:     	mov	w0, #0x21               ; =33
1000ae0c0:     	sub	w10, w0, w9
1000ae0c4:     	lsr	w5, w10, #1
1000ae0c8:     	sxtw	x10, w16
1000ae0cc:     	and	w9, w9, #0x3e
1000ae0d0:     	lsl	x14, x10, x9
1000ae0d4:     	sxtw	x10, w13
1000ae0d8:     	lsl	x9, x10, x9
1000ae0dc:     	sub	w10, w0, w5
1000ae0e0:     	sxtw	x12, w12
1000ae0e4:     	lsl	x12, x12, x10
1000ae0e8:     	sxtw	x11, w11
1000ae0ec:     	lsl	x11, x11, x10
1000ae0f0:     	add	x10, x12, x14
1000ae0f4:     	add	x11, x11, x9
1000ae0f8:     	lsl	x21, x14, #1
1000ae0fc:     	lsl	x13, x9, #1
1000ae100:     	lsl	x14, x17, #32
1000ae104:     	lsl	x6, x15, #32
1000ae108:     	mov	x15, x5
1000ae10c:     	str	w5, [sp, #0xac]
1000ae110:     	str	x21, [sp, #0xc0]
1000ae114:     	str	x13, [sp, #0x110]
1000ae118:     	b	0x1000ae178 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x24b8>
1000ae11c:     	and	w9, w9, #0xff
1000ae120:     	add	w12, w9, w17, uxtb
1000ae124:     	ldur	x9, [x29, #-0xd0]
1000ae128:     	and	x16, x0, #0x3ffff
1000ae12c:     	add	x16, x9, x16, lsl #2
1000ae130:     	mul	w9, w5, w12
1000ae134:     	sub	w12, w23, w12
1000ae138:     	ldr	w17, [x16]
1000ae13c:     	madd	w12, w12, w5, w17
1000ae140:     	str	w12, [x16]
1000ae144:     	ldr	w30, [sp, #0x170]
1000ae148:     	ldr	w3, [sp, #0xd4]
1000ae14c:     	ldr	x7, [sp, #0xa0]
1000ae150:     	ldr	w1, [sp, #0xec]
1000ae154:     	ldr	x6, [sp, #0x150]
1000ae158:     	ldr	w12, [x16, #0x4]
1000ae15c:     	add	w9, w12, w9
1000ae160:     	str	w9, [x16, #0x4]
1000ae164:     	add	w8, w8, #0x1
1000ae168:     	add	x10, x10, x21
1000ae16c:     	add	x11, x11, x13
1000ae170:     	lsr	w9, w8, w15
1000ae174:     	cbnz	w9, 0x1000aedbc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30fc>
1000ae178:     	add	x14, x10, x14
1000ae17c:     	add	x6, x11, x6
1000ae180:     	lsr	x17, x14, #32
1000ae184:     	ldp	w9, w26, [x29, #-0xc0]
1000ae188:     	lsr	x16, x6, #32
1000ae18c:     	stp	w17, w16, [x29, #-0xc0]
1000ae190:     	subs	w5, w16, w26
1000ae194:     	b.eq	0x1000ae164 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x24a4>
1000ae198:     	str	x6, [sp, #0x150]
1000ae19c:     	asr	w3, w9, #8
1000ae1a0:     	asr	w12, w26, #8
1000ae1a4:     	asr	w6, w17, #8
1000ae1a8:     	asr	w7, w16, #8
1000ae1ac:     	ldur	x1, [x29, #-0xc8]
1000ae1b0:     	madd	x0, x1, x12, x3
1000ae1b4:     	subs	w3, w3, w6
1000ae1b8:     	b.ne	0x1000ae1c4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2504>
1000ae1bc:     	cmp	w12, w7
1000ae1c0:     	b.eq	0x1000ae11c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x245c>
1000ae1c4:     	cmp	w17, w9
1000ae1c8:     	mov	x30, x17
1000ae1cc:     	mov	w17, #0x100             ; =256
1000ae1d0:     	b.ne	0x1000ae278 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x25b8>
1000ae1d4:     	mov	x13, x20
1000ae1d8:     	cmp	w16, w26
1000ae1dc:     	csel	w9, w17, wzr, gt
1000ae1e0:     	sub	w9, w9, w26, uxtb
1000ae1e4:     	ldur	x3, [x29, #-0xd0]
1000ae1e8:     	and	x5, x0, #0x3ffff
1000ae1ec:     	add	x6, x3, x5, lsl #2
1000ae1f0:     	ubfiz	w5, w30, #1, #8
1000ae1f4:     	mov	w30, #0x100             ; =256
1000ae1f8:     	sub	w17, w23, w5
1000ae1fc:     	ldp	w20, w21, [x6]
1000ae200:     	madd	w20, w9, w17, w20
1000ae204:     	madd	w9, w9, w5, w21
1000ae208:     	cneg	x1, x1, le
1000ae20c:     	stp	w20, w9, [x6]
1000ae210:     	subs	w9, w12, w7
1000ae214:     	cneg	w12, w9, mi
1000ae218:     	add	x9, x0, x1
1000ae21c:     	cmp	w12, #0x2
1000ae220:     	b.lo	0x1000ae374 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x26b4>
1000ae224:     	cmp	w16, w26
1000ae228:     	cneg	w0, w30, le
1000ae22c:     	dup.2s	v0, w0
1000ae230:     	fmov	s1, w17
1000ae234:     	mov.s	v1[1], w5
1000ae238:     	mul.2s	v0, v0, v1
1000ae23c:     	sub	w12, w12, #0x1
1000ae240:     	mov	x20, x13
1000ae244:     	ldr	w30, [sp, #0x170]
1000ae248:     	ldr	x7, [sp, #0xa0]
1000ae24c:     	ldr	x21, [sp, #0xc0]
1000ae250:     	ldr	x6, [sp, #0x150]
1000ae254:     	and	x0, x9, #0x3ffff
1000ae258:     	lsl	x0, x0, #2
1000ae25c:     	ldr	d1, [x3, x0]
1000ae260:     	add.2s	v1, v1, v0
1000ae264:     	str	d1, [x3, x0]
1000ae268:     	add	x9, x9, x1
1000ae26c:     	subs	w12, w12, #0x1
1000ae270:     	b.ne	0x1000ae254 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2594>
1000ae274:     	b	0x1000ae388 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x26c8>
1000ae278:     	stp	x30, x14, [sp, #0xb0]
1000ae27c:     	sub	w6, w30, w9
1000ae280:     	cmp	w3, #0x0
1000ae284:     	cneg	w3, w3, mi
1000ae288:     	subs	w12, w12, w7
1000ae28c:     	cneg	w12, w12, mi
1000ae290:     	add	w3, w12, w3
1000ae294:     	cmp	w6, #0x0
1000ae298:     	b.le	0x1000ae3c0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2700>
1000ae29c:     	and	w14, w9, #0xff
1000ae2a0:     	and	w26, w26, #0xff
1000ae2a4:     	ldur	x7, [x29, #-0xd0]
1000ae2a8:     	lsl	w28, w6, #8
1000ae2ac:     	cmp	w5, #0x0
1000ae2b0:     	b.le	0x1000ae4ac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x27ec>
1000ae2b4:     	cbz	w3, 0x1000ae570 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x28b0>
1000ae2b8:     	lsl	w30, w5, #8
1000ae2bc:     	madd	w12, w5, w14, w28
1000ae2c0:     	madd	w13, w26, w6, w30
1000ae2c4:     	sub	w12, w12, w13
1000ae2c8:     	mov	w23, #0x100             ; =256
1000ae2cc:     	sub	w13, w28, w12
1000ae2d0:     	add	w20, w12, w30
1000ae2d4:     	cmn	w12, #0x1
1000ae2d8:     	csel	w21, w6, w5, gt
1000ae2dc:     	mov	w9, #-0x1               ; =-1
1000ae2e0:     	udiv	w21, w9, w21
1000ae2e4:     	csel	w13, w13, w20, gt
1000ae2e8:     	umull	x13, w21, w13
1000ae2ec:     	lsr	x13, x13, #32
1000ae2f0:     	csel	w20, w23, w13, gt
1000ae2f4:     	csel	w21, w13, w23, gt
1000ae2f8:     	csinc	x27, x1, xzr, le
1000ae2fc:     	csel	w25, wzr, w13, gt
1000ae300:     	sub	w21, w21, w26
1000ae304:     	and	x26, x0, #0x3ffff
1000ae308:     	add	x15, x7, x26, lsl #2
1000ae30c:     	add	w14, w20, w14
1000ae310:     	mov	w9, #0x200              ; =512
1000ae314:     	sub	w20, w9, w14
1000ae318:     	ldp	w26, w9, [x15]
1000ae31c:     	madd	w20, w20, w21, w26
1000ae320:     	neg	w17, w30
1000ae324:     	csel	w17, w17, w28, gt
1000ae328:     	madd	w9, w21, w14, w9
1000ae32c:     	bic	w26, w13, w12, asr #31
1000ae330:     	stp	w20, w9, [x15]
1000ae334:     	mov	x14, x25
1000ae338:     	add	x0, x0, x27
1000ae33c:     	add	w12, w17, w12
1000ae340:     	subs	w3, w3, #0x1
1000ae344:     	b.ne	0x1000ae2cc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x260c>
1000ae348:     	ldur	x7, [x29, #-0xd0]
1000ae34c:     	ldr	x20, [sp, #0x178]
1000ae350:     	ldr	w3, [sp, #0xd4]
1000ae354:     	ldr	w27, [sp, #0x12c]
1000ae358:     	ldr	w28, [sp, #0x130]
1000ae35c:     	ldr	x25, [sp, #0x120]
1000ae360:     	ldr	w1, [sp, #0xec]
1000ae364:     	mov	w23, #0x200             ; =512
1000ae368:     	ldr	w15, [sp, #0xac]
1000ae36c:     	ldr	x21, [sp, #0xc0]
1000ae370:     	b	0x1000ae57c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x28bc>
1000ae374:     	mov	x20, x13
1000ae378:     	ldr	w30, [sp, #0x170]
1000ae37c:     	ldr	x7, [sp, #0xa0]
1000ae380:     	ldr	x21, [sp, #0xc0]
1000ae384:     	ldr	x6, [sp, #0x150]
1000ae388:     	cmp	w16, w26
1000ae38c:     	mov	w12, #-0x100            ; =-256
1000ae390:     	csel	w12, wzr, w12, gt
1000ae394:     	bfxil	w12, w16, #0, #8
1000ae398:     	and	x9, x9, #0x3ffff
1000ae39c:     	add	x16, x3, x9, lsl #2
1000ae3a0:     	mul	w9, w12, w5
1000ae3a4:     	ldr	w0, [x16]
1000ae3a8:     	madd	w12, w12, w17, w0
1000ae3ac:     	str	w12, [x16]
1000ae3b0:     	ldr	w3, [sp, #0xd4]
1000ae3b4:     	ldr	w1, [sp, #0xec]
1000ae3b8:     	ldr	x13, [sp, #0x110]
1000ae3bc:     	b	0x1000ae158 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2498>
1000ae3c0:     	neg	w7, w6
1000ae3c4:     	mov	x14, x20
1000ae3c8:     	cmp	w5, #0x0
1000ae3cc:     	b.le	0x1000ae5c0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2900>
1000ae3d0:     	str	x2, [sp, #0x58]
1000ae3d4:     	str	x4, [sp, #0x138]
1000ae3d8:     	and	w9, w9, #0xff
1000ae3dc:     	and	w26, w26, #0xff
1000ae3e0:     	ldur	x25, [x29, #-0xd0]
1000ae3e4:     	cbz	w3, 0x1000ae474 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x27b4>
1000ae3e8:     	lsl	w30, w7, #8
1000ae3ec:     	neg	w24, w5, lsl #8
1000ae3f0:     	sub	w12, w30, #0x1
1000ae3f4:     	sub	w15, w30, #0x1
1000ae3f8:     	madd	w13, w26, w6, w12
1000ae3fc:     	msub	w6, w5, w9, w13
1000ae400:     	mov	w22, #-0x1              ; =-1
1000ae404:     	sub	w13, w15, w6
1000ae408:     	cmn	w6, #0x1
1000ae40c:     	csel	w20, w7, w5, gt
1000ae410:     	udiv	w20, w22, w20
1000ae414:     	csinv	w13, w13, w6, gt
1000ae418:     	umull	x13, w20, w13
1000ae41c:     	lsr	x13, x13, #32
1000ae420:     	csel	w20, wzr, w13, gt
1000ae424:     	csel	w21, w13, w17, gt
1000ae428:     	csinv	x27, x1, xzr, le
1000ae42c:     	csel	w28, w17, w13, gt
1000ae430:     	sub	w21, w21, w26
1000ae434:     	and	x26, x0, #0x3ffff
1000ae438:     	add	x2, x25, x26, lsl #2
1000ae43c:     	add	w9, w20, w9
1000ae440:     	sub	w20, w23, w9
1000ae444:     	ldp	w26, w4, [x2]
1000ae448:     	madd	w20, w20, w21, w26
1000ae44c:     	csel	w12, w24, w30, gt
1000ae450:     	madd	w9, w21, w9, w4
1000ae454:     	bic	w26, w13, w6, asr #31
1000ae458:     	stp	w20, w9, [x2]
1000ae45c:     	mov	x9, x28
1000ae460:     	add	x0, x0, x27
1000ae464:     	add	w6, w12, w6
1000ae468:     	subs	w3, w3, #0x1
1000ae46c:     	b.ne	0x1000ae404 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2744>
1000ae470:     	ldur	x25, [x29, #-0xd0]
1000ae474:     	and	w12, w16, #0xff
1000ae478:     	sub	w12, w12, w26
1000ae47c:     	ldr	x13, [sp, #0xb0]
1000ae480:     	add	w13, w9, w13, uxtb
1000ae484:     	and	x9, x0, #0x3ffff
1000ae488:     	add	x16, x25, x9, lsl #2
1000ae48c:     	mul	w9, w13, w12
1000ae490:     	sub	w13, w23, w13
1000ae494:     	ldr	w17, [x16]
1000ae498:     	madd	w12, w13, w12, w17
1000ae49c:     	str	w12, [x16]
1000ae4a0:     	ldr	x4, [sp, #0x138]
1000ae4a4:     	ldr	x2, [sp, #0x58]
1000ae4a8:     	b	0x1000ae688 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x29c8>
1000ae4ac:     	mov	x15, x20
1000ae4b0:     	cbz	w3, 0x1000ae53c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x287c>
1000ae4b4:     	neg	w9, w5
1000ae4b8:     	lsl	w12, w9, #8
1000ae4bc:     	sub	w13, w17, w14
1000ae4c0:     	mul	w20, w26, w6
1000ae4c4:     	madd	w5, w13, w5, w20
1000ae4c8:     	mov	w22, #-0x1              ; =-1
1000ae4cc:     	cmn	w5, #0x1
1000ae4d0:     	csel	w13, w6, w9, gt
1000ae4d4:     	udiv	w13, w22, w13
1000ae4d8:     	csel	w20, wzr, w12, gt
1000ae4dc:     	add	w20, w20, w5
1000ae4e0:     	umull	x13, w13, w20
1000ae4e4:     	lsr	x13, x13, #32
1000ae4e8:     	csel	w20, w17, w13, gt
1000ae4ec:     	bic	w21, w13, w5, asr #31
1000ae4f0:     	sub	w21, w21, w26
1000ae4f4:     	and	x26, x0, #0x3ffff
1000ae4f8:     	add	x26, x7, x26, lsl #2
1000ae4fc:     	add	w20, w20, w14
1000ae500:     	sub	w25, w23, w20
1000ae504:     	ldp	w27, w30, [x26]
1000ae508:     	madd	w25, w25, w21, w27
1000ae50c:     	madd	w20, w21, w20, w30
1000ae510:     	stp	w25, w20, [x26]
1000ae514:     	sub	x20, x0, x1
1000ae518:     	tst	w5, #0x80000000
1000ae51c:     	csel	w26, w13, w17, eq
1000ae520:     	csel	w14, wzr, w13, eq
1000ae524:     	csneg	w13, w28, w12, ne
1000ae528:     	csinc	x0, x20, x0, ne
1000ae52c:     	add	w5, w13, w5
1000ae530:     	subs	w3, w3, #0x1
1000ae534:     	b.ne	0x1000ae4cc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x280c>
1000ae538:     	ldur	x7, [x29, #-0xd0]
1000ae53c:     	and	w9, w16, #0xff
1000ae540:     	sub	w12, w9, w26
1000ae544:     	ldr	x9, [sp, #0xb0]
1000ae548:     	add	w13, w14, w9, uxtb
1000ae54c:     	and	x9, x0, #0x3ffff
1000ae550:     	add	x16, x7, x9, lsl #2
1000ae554:     	mul	w9, w13, w12
1000ae558:     	sub	w13, w23, w13
1000ae55c:     	ldr	w17, [x16]
1000ae560:     	madd	w12, w13, w12, w17
1000ae564:     	str	w12, [x16]
1000ae568:     	mov	x20, x15
1000ae56c:     	b	0x1000ae68c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x29cc>
1000ae570:     	ldr	w3, [sp, #0xd4]
1000ae574:     	ldr	w28, [sp, #0x130]
1000ae578:     	ldr	w1, [sp, #0xec]
1000ae57c:     	ldr	x6, [sp, #0x150]
1000ae580:     	ldr	x13, [sp, #0xb0]
1000ae584:     	and	w9, w16, #0xff
1000ae588:     	sub	w12, w9, w26
1000ae58c:     	add	w13, w14, w13, uxtb
1000ae590:     	and	x9, x0, #0x3ffff
1000ae594:     	add	x16, x7, x9, lsl #2
1000ae598:     	mul	w9, w13, w12
1000ae59c:     	sub	w13, w23, w13
1000ae5a0:     	ldr	w14, [x16]
1000ae5a4:     	madd	w12, w13, w12, w14
1000ae5a8:     	str	w12, [x16]
1000ae5ac:     	ldr	w30, [sp, #0x170]
1000ae5b0:     	ldr	x7, [sp, #0xa0]
1000ae5b4:     	ldr	x13, [sp, #0x110]
1000ae5b8:     	ldr	x14, [sp, #0xb8]
1000ae5bc:     	b	0x1000ae158 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2498>
1000ae5c0:     	and	w28, w9, #0xff
1000ae5c4:     	and	w26, w26, #0xff
1000ae5c8:     	ldur	x25, [x29, #-0xd0]
1000ae5cc:     	cbz	w3, 0x1000ae658 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2998>
1000ae5d0:     	neg	w9, w5
1000ae5d4:     	mul	w12, w5, w28
1000ae5d8:     	msub	w12, w26, w6, w12
1000ae5dc:     	mov	w23, #0x200             ; =512
1000ae5e0:     	mov	w22, #-0x1              ; =-1
1000ae5e4:     	cmp	w12, #0x0
1000ae5e8:     	cneg	w20, w12, mi
1000ae5ec:     	cmn	w12, #0x1
1000ae5f0:     	csel	w21, w7, w9, gt
1000ae5f4:     	udiv	w21, w22, w21
1000ae5f8:     	umull	x20, w21, w20
1000ae5fc:     	lsr	x20, x20, #32
1000ae600:     	csel	w21, wzr, w20, gt
1000ae604:     	bic	w27, w20, w12, asr #31
1000ae608:     	sub	w26, w27, w26
1000ae60c:     	and	x27, x0, #0x3ffff
1000ae610:     	add	x27, x25, x27, lsl #2
1000ae614:     	add	w21, w21, w28
1000ae618:     	sub	w28, w23, w21
1000ae61c:     	ldp	w30, w13, [x27]
1000ae620:     	madd	w28, w28, w26, w30
1000ae624:     	madd	w13, w26, w21, w13
1000ae628:     	stp	w28, w13, [x27]
1000ae62c:     	sub	x13, x0, #0x1
1000ae630:     	sub	x0, x0, x1
1000ae634:     	tst	w12, #0x80000000
1000ae638:     	csel	w26, w20, w17, eq
1000ae63c:     	csel	w28, w17, w20, eq
1000ae640:     	csneg	w20, w5, w6, eq
1000ae644:     	csel	x0, x13, x0, eq
1000ae648:     	add	w12, w12, w20, lsl #8
1000ae64c:     	subs	w3, w3, #0x1
1000ae650:     	b.ne	0x1000ae5e4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2924>
1000ae654:     	ldur	x25, [x29, #-0xd0]
1000ae658:     	and	w9, w16, #0xff
1000ae65c:     	sub	w12, w9, w26
1000ae660:     	ldr	x9, [sp, #0xb0]
1000ae664:     	add	w13, w28, w9, uxtb
1000ae668:     	and	x9, x0, #0x3ffff
1000ae66c:     	add	x16, x25, x9, lsl #2
1000ae670:     	mul	w9, w13, w12
1000ae674:     	mov	w23, #0x200             ; =512
1000ae678:     	sub	w13, w23, w13
1000ae67c:     	ldr	w17, [x16]
1000ae680:     	madd	w12, w13, w12, w17
1000ae684:     	str	w12, [x16]
1000ae688:     	mov	x20, x14
1000ae68c:     	ldr	x24, [sp, #0x180]
1000ae690:     	ldr	w30, [sp, #0x170]
1000ae694:     	ldr	w3, [sp, #0xd4]
1000ae698:     	ldr	x7, [sp, #0xa0]
1000ae69c:     	ldr	w27, [sp, #0x12c]
1000ae6a0:     	ldr	w28, [sp, #0x130]
1000ae6a4:     	ldr	x25, [sp, #0x120]
1000ae6a8:     	ldr	w1, [sp, #0xec]
1000ae6ac:     	ldr	x22, [sp, #0xd8]
1000ae6b0:     	ldr	w15, [sp, #0xac]
1000ae6b4:     	ldp	x14, x21, [sp, #0xb8]
1000ae6b8:     	ldr	x13, [sp, #0x110]
1000ae6bc:     	b	0x1000ae154 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2494>
1000ae6c0:     	str	x7, [sp, #0xa0]
1000ae6c4:     	str	w30, [sp, #0x170]
1000ae6c8:     	sub	w14, w10, w16
1000ae6cc:     	cmp	w1, #0x0
1000ae6d0:     	cneg	w12, w1, mi
1000ae6d4:     	subs	w15, w15, w0
1000ae6d8:     	cneg	w15, w15, mi
1000ae6dc:     	add	w12, w15, w12
1000ae6e0:     	cmp	w14, #0x0
1000ae6e4:     	b.le	0x1000ae798 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2ad8>
1000ae6e8:     	and	w16, w16, #0xff
1000ae6ec:     	and	w17, w17, #0xff
1000ae6f0:     	ldur	x15, [x29, #-0xd0]
1000ae6f4:     	lsl	w0, w14, #8
1000ae6f8:     	cmp	w13, #0x0
1000ae6fc:     	b.le	0x1000ae918 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2c58>
1000ae700:     	cbz	w12, 0x1000ae9b0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2cf0>
1000ae704:     	lsl	w1, w13, #8
1000ae708:     	neg	w3, w1
1000ae70c:     	madd	w5, w13, w16, w0
1000ae710:     	madd	w6, w17, w14, w1
1000ae714:     	sub	w5, w5, w6
1000ae718:     	mov	w23, #0x100             ; =256
1000ae71c:     	mov	w24, #0x200             ; =512
1000ae720:     	mov	w22, #-0x1              ; =-1
1000ae724:     	sub	w6, w0, w5
1000ae728:     	add	w7, w5, w1
1000ae72c:     	cmn	w5, #0x1
1000ae730:     	csel	w20, w14, w13, gt
1000ae734:     	udiv	w20, w22, w20
1000ae738:     	csel	w6, w6, w7, gt
1000ae73c:     	umull	x6, w20, w6
1000ae740:     	lsr	x6, x6, #32
1000ae744:     	csel	w7, w23, w6, gt
1000ae748:     	csel	w20, w6, w23, gt
1000ae74c:     	csinc	x21, x11, xzr, le
1000ae750:     	csel	w25, wzr, w6, gt
1000ae754:     	sub	w17, w20, w17
1000ae758:     	and	x20, x9, #0x3ffff
1000ae75c:     	add	x20, x15, x20, lsl #2
1000ae760:     	add	w16, w7, w16
1000ae764:     	sub	w7, w24, w16
1000ae768:     	ldp	w26, w27, [x20]
1000ae76c:     	madd	w7, w7, w17, w26
1000ae770:     	csel	w26, w3, w0, gt
1000ae774:     	madd	w16, w17, w16, w27
1000ae778:     	bic	w17, w6, w5, asr #31
1000ae77c:     	stp	w7, w16, [x20]
1000ae780:     	mov	x16, x25
1000ae784:     	add	x9, x9, x21
1000ae788:     	add	w5, w26, w5
1000ae78c:     	subs	w12, w12, #0x1
1000ae790:     	b.ne	0x1000ae724 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2a64>
1000ae794:     	b	0x1000ae9ac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2cec>
1000ae798:     	neg	w15, w14
1000ae79c:     	and	w0, w16, #0xff
1000ae7a0:     	and	w17, w17, #0xff
1000ae7a4:     	cmp	w13, #0x0
1000ae7a8:     	b.le	0x1000aea9c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2ddc>
1000ae7ac:     	ldur	x16, [x29, #-0xd0]
1000ae7b0:     	cbz	w12, 0x1000aeb30 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2e70>
1000ae7b4:     	lsl	w1, w15, #8
1000ae7b8:     	neg	w3, w13, lsl #8
1000ae7bc:     	sub	w5, w1, #0x1
1000ae7c0:     	madd	w14, w17, w14, w5
1000ae7c4:     	msub	w14, w13, w0, w14
1000ae7c8:     	mov	w23, #0x100             ; =256
1000ae7cc:     	mov	w24, #0x200             ; =512
1000ae7d0:     	mov	w22, #-0x1              ; =-1
1000ae7d4:     	sub	w6, w5, w14
1000ae7d8:     	cmn	w14, #0x1
1000ae7dc:     	csel	w7, w15, w13, gt
1000ae7e0:     	udiv	w7, w22, w7
1000ae7e4:     	csinv	w6, w6, w14, gt
1000ae7e8:     	umull	x6, w7, w6
1000ae7ec:     	lsr	x6, x6, #32
1000ae7f0:     	csel	w7, wzr, w6, gt
1000ae7f4:     	csel	w20, w6, w23, gt
1000ae7f8:     	csinv	x21, x11, xzr, le
1000ae7fc:     	csel	w25, w23, w6, gt
1000ae800:     	sub	w17, w20, w17
1000ae804:     	and	x20, x9, #0x3ffff
1000ae808:     	add	x20, x16, x20, lsl #2
1000ae80c:     	add	w0, w7, w0
1000ae810:     	sub	w7, w24, w0
1000ae814:     	ldp	w26, w27, [x20]
1000ae818:     	madd	w7, w7, w17, w26
1000ae81c:     	csel	w26, w3, w1, gt
1000ae820:     	madd	w0, w17, w0, w27
1000ae824:     	bic	w17, w6, w14, asr #31
1000ae828:     	stp	w7, w0, [x20]
1000ae82c:     	mov	x0, x25
1000ae830:     	add	x9, x9, x21
1000ae834:     	add	w14, w26, w14
1000ae838:     	subs	w12, w12, #0x1
1000ae83c:     	b.ne	0x1000ae7d4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2b14>
1000ae840:     	b	0x1000aeb2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2e6c>
1000ae844:     	cmp	w10, w17
1000ae848:     	b.ne	0x1000ae9cc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2d0c>
1000ae84c:     	cmp	w9, w15
1000ae850:     	mov	w8, #0x100              ; =256
1000ae854:     	csel	w8, w8, wzr, gt
1000ae858:     	sub	w14, w8, w15, uxtb
1000ae85c:     	ldur	x13, [x29, #-0xd0]
1000ae860:     	and	x8, x11, #0x3ffff
1000ae864:     	add	x17, x13, x8, lsl #2
1000ae868:     	ubfiz	w8, w6, #3, #6
1000ae86c:     	sub	w10, w25, w8
1000ae870:     	ldp	w1, w3, [x17]
1000ae874:     	madd	w1, w14, w10, w1
1000ae878:     	madd	w14, w14, w8, w3
1000ae87c:     	cneg	x12, x12, le
1000ae880:     	stp	w1, w14, [x17]
1000ae884:     	subs	w14, w16, w0
1000ae888:     	cneg	w14, w14, mi
1000ae88c:     	add	x11, x11, x12
1000ae890:     	cmp	w14, #0x2
1000ae894:     	b.lo	0x1000ae8d8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2c18>
1000ae898:     	cmp	w9, w15
1000ae89c:     	mov	w16, #0x100             ; =256
1000ae8a0:     	cneg	w16, w16, le
1000ae8a4:     	dup.2s	v0, w16
1000ae8a8:     	fmov	s1, w10
1000ae8ac:     	mov.s	v1[1], w8
1000ae8b0:     	mul.2s	v0, v0, v1
1000ae8b4:     	sub	w14, w14, #0x1
1000ae8b8:     	and	x16, x11, #0x3ffff
1000ae8bc:     	lsl	x16, x16, #2
1000ae8c0:     	ldr	d1, [x13, x16]
1000ae8c4:     	add.2s	v1, v1, v0
1000ae8c8:     	str	d1, [x13, x16]
1000ae8cc:     	add	x11, x11, x12
1000ae8d0:     	subs	w14, w14, #0x1
1000ae8d4:     	b.ne	0x1000ae8b8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2bf8>
1000ae8d8:     	and	w12, w9, #0xfc
1000ae8dc:     	orr	w14, w9, #0xffffff00
1000ae8e0:     	cmp	w9, w15
1000ae8e4:     	csel	w9, w12, w14, gt
1000ae8e8:     	and	x11, x11, #0x3ffff
1000ae8ec:     	add	x11, x13, x11, lsl #2
1000ae8f0:     	ldp	w12, w13, [x11]
1000ae8f4:     	madd	w10, w9, w10, w12
1000ae8f8:     	madd	w8, w9, w8, w13
1000ae8fc:     	stp	w10, w8, [x11]
1000ae900:     	mov	x20, x23
1000ae904:     	ldr	x24, [sp, #0x180]
1000ae908:     	ldr	w30, [sp, #0x170]
1000ae90c:     	ldr	w3, [sp, #0xd4]
1000ae910:     	ldr	x7, [sp, #0xa0]
1000ae914:     	b	0x1000adde8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2128>
1000ae918:     	cbz	w12, 0x1000ae9b0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2cf0>
1000ae91c:     	neg	w1, w13
1000ae920:     	lsl	w3, w1, #8
1000ae924:     	mov	w25, #0x100             ; =256
1000ae928:     	sub	w5, w25, w16
1000ae92c:     	mul	w6, w17, w14
1000ae930:     	madd	w13, w5, w13, w6
1000ae934:     	mov	w23, #0x200             ; =512
1000ae938:     	mov	w22, #-0x1              ; =-1
1000ae93c:     	nop
1000ae940:     	cmn	w13, #0x1
1000ae944:     	csel	w5, w14, w1, gt
1000ae948:     	udiv	w5, w22, w5
1000ae94c:     	csel	w6, wzr, w3, gt
1000ae950:     	add	w6, w6, w13
1000ae954:     	umull	x5, w5, w6
1000ae958:     	lsr	x5, x5, #32
1000ae95c:     	csel	w6, w25, w5, gt
1000ae960:     	bic	w7, w5, w13, asr #31
1000ae964:     	sub	w17, w7, w17
1000ae968:     	and	x7, x9, #0x3ffff
1000ae96c:     	add	x7, x15, x7, lsl #2
1000ae970:     	add	w16, w6, w16
1000ae974:     	sub	w6, w23, w16
1000ae978:     	ldp	w20, w21, [x7]
1000ae97c:     	madd	w6, w6, w17, w20
1000ae980:     	madd	w16, w17, w16, w21
1000ae984:     	stp	w6, w16, [x7]
1000ae988:     	sub	x6, x9, x11
1000ae98c:     	tst	w13, #0x80000000
1000ae990:     	csel	w17, w5, w25, eq
1000ae994:     	csel	w16, wzr, w5, eq
1000ae998:     	csneg	w5, w0, w3, ne
1000ae99c:     	csinc	x9, x6, x9, ne
1000ae9a0:     	add	w13, w5, w13
1000ae9a4:     	subs	w12, w12, #0x1
1000ae9a8:     	b.ne	0x1000ae940 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2c80>
1000ae9ac:     	ldur	x15, [x29, #-0xd0]
1000ae9b0:     	and	w8, w8, #0xfc
1000ae9b4:     	sub	w8, w8, w17
1000ae9b8:     	and	w10, w10, #0xfc
1000ae9bc:     	and	x9, x9, #0x3ffff
1000ae9c0:     	add	x9, x15, x9, lsl #2
1000ae9c4:     	add	w10, w16, w10
1000ae9c8:     	b	0x1000aeb48 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2e88>
1000ae9cc:     	sub	w14, w10, w17
1000ae9d0:     	cmp	w8, #0x0
1000ae9d4:     	cneg	w8, w8, mi
1000ae9d8:     	subs	w16, w16, w0
1000ae9dc:     	cneg	w16, w16, mi
1000ae9e0:     	add	w8, w16, w8
1000ae9e4:     	cmp	w14, #0x0
1000ae9e8:     	b.le	0x1000aeb70 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2eb0>
1000ae9ec:     	and	w16, w17, #0xff
1000ae9f0:     	and	w17, w15, #0xff
1000ae9f4:     	ldur	x15, [x29, #-0xd0]
1000ae9f8:     	cmp	w13, #0x0
1000ae9fc:     	b.le	0x1000aec1c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2f5c>
1000aea00:     	cbz	w8, 0x1000aecb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2ff4>
1000aea04:     	lsl	w0, w14, #8
1000aea08:     	lsl	w1, w13, #8
1000aea0c:     	neg	w3, w1
1000aea10:     	madd	w5, w13, w16, w0
1000aea14:     	madd	w6, w17, w14, w1
1000aea18:     	sub	w5, w5, w6
1000aea1c:     	mov	w30, #0x100             ; =256
1000aea20:     	mov	w28, #0x200             ; =512
1000aea24:     	mov	w22, #-0x1              ; =-1
1000aea28:     	sub	w6, w0, w5
1000aea2c:     	add	w7, w5, w1
1000aea30:     	cmn	w5, #0x1
1000aea34:     	csel	w20, w14, w13, gt
1000aea38:     	udiv	w20, w22, w20
1000aea3c:     	csel	w6, w6, w7, gt
1000aea40:     	umull	x6, w20, w6
1000aea44:     	lsr	x6, x6, #32
1000aea48:     	csel	w7, w30, w6, gt
1000aea4c:     	csel	w20, w6, w30, gt
1000aea50:     	csinc	x21, x12, xzr, le
1000aea54:     	csel	w25, wzr, w6, gt
1000aea58:     	sub	w17, w20, w17
1000aea5c:     	and	x20, x11, #0x3ffff
1000aea60:     	add	x20, x15, x20, lsl #2
1000aea64:     	add	w16, w7, w16
1000aea68:     	sub	w7, w28, w16
1000aea6c:     	ldp	w26, w27, [x20]
1000aea70:     	madd	w7, w7, w17, w26
1000aea74:     	csel	w26, w3, w0, gt
1000aea78:     	madd	w16, w17, w16, w27
1000aea7c:     	bic	w17, w6, w5, asr #31
1000aea80:     	stp	w7, w16, [x20]
1000aea84:     	mov	x16, x25
1000aea88:     	add	x11, x11, x21
1000aea8c:     	add	w5, w26, w5
1000aea90:     	subs	w8, w8, #0x1
1000aea94:     	b.ne	0x1000aea28 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2d68>
1000aea98:     	b	0x1000aecb0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2ff0>
1000aea9c:     	ldur	x16, [x29, #-0xd0]
1000aeaa0:     	cbz	w12, 0x1000aeb30 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2e70>
1000aeaa4:     	neg	w1, w13
1000aeaa8:     	mul	w3, w13, w0
1000aeaac:     	msub	w3, w17, w14, w3
1000aeab0:     	mov	w23, #0x100             ; =256
1000aeab4:     	mov	w24, #0x200             ; =512
1000aeab8:     	mov	w22, #-0x1              ; =-1
1000aeabc:     	cmp	w3, #0x0
1000aeac0:     	cneg	w5, w3, mi
1000aeac4:     	cmn	w3, #0x1
1000aeac8:     	csel	w6, w15, w1, gt
1000aeacc:     	udiv	w6, w22, w6
1000aead0:     	umull	x5, w6, w5
1000aead4:     	lsr	x5, x5, #32
1000aead8:     	csel	w6, wzr, w5, gt
1000aeadc:     	bic	w7, w5, w3, asr #31
1000aeae0:     	sub	w17, w7, w17
1000aeae4:     	and	x7, x9, #0x3ffff
1000aeae8:     	add	x7, x16, x7, lsl #2
1000aeaec:     	add	w0, w6, w0
1000aeaf0:     	sub	w6, w24, w0
1000aeaf4:     	ldp	w20, w21, [x7]
1000aeaf8:     	madd	w6, w6, w17, w20
1000aeafc:     	madd	w17, w17, w0, w21
1000aeb00:     	stp	w6, w17, [x7]
1000aeb04:     	sub	x6, x9, #0x1
1000aeb08:     	sub	x9, x9, x11
1000aeb0c:     	tst	w3, #0x80000000
1000aeb10:     	csel	w17, w5, w23, eq
1000aeb14:     	csel	w0, w23, w5, eq
1000aeb18:     	csneg	w5, w13, w14, eq
1000aeb1c:     	csel	x9, x6, x9, eq
1000aeb20:     	add	w3, w3, w5, lsl #8
1000aeb24:     	subs	w12, w12, #0x1
1000aeb28:     	b.ne	0x1000aeabc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2dfc>
1000aeb2c:     	ldur	x16, [x29, #-0xd0]
1000aeb30:     	and	w8, w8, #0xfc
1000aeb34:     	sub	w8, w8, w17
1000aeb38:     	and	w10, w10, #0xfc
1000aeb3c:     	and	x9, x9, #0x3ffff
1000aeb40:     	add	x9, x16, x9, lsl #2
1000aeb44:     	add	w10, w0, w10
1000aeb48:     	mov	w23, #0x200             ; =512
1000aeb4c:     	sub	w11, w23, w10
1000aeb50:     	ldp	w12, w13, [x9]
1000aeb54:     	madd	w11, w11, w8, w12
1000aeb58:     	madd	w8, w10, w8, w13
1000aeb5c:     	stp	w11, w8, [x9]
1000aeb60:     	ldr	x20, [sp, #0x178]
1000aeb64:     	ldr	x19, [sp, #0x168]
1000aeb68:     	mov	x24, x28
1000aeb6c:     	b	0x1000aed9c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30dc>
1000aeb70:     	neg	w16, w14
1000aeb74:     	and	w17, w17, #0xff
1000aeb78:     	and	w0, w15, #0xff
1000aeb7c:     	cmp	w13, #0x0
1000aeb80:     	b.le	0x1000aecd0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3010>
1000aeb84:     	ldur	x15, [x29, #-0xd0]
1000aeb88:     	cbz	w8, 0x1000aed60 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30a0>
1000aeb8c:     	lsl	w1, w16, #8
1000aeb90:     	neg	w3, w13, lsl #8
1000aeb94:     	sub	w5, w1, #0x1
1000aeb98:     	madd	w14, w0, w14, w5
1000aeb9c:     	msub	w14, w13, w17, w14
1000aeba0:     	mov	w30, #0x100             ; =256
1000aeba4:     	mov	w28, #0x200             ; =512
1000aeba8:     	mov	w22, #-0x1              ; =-1
1000aebac:     	sub	w6, w5, w14
1000aebb0:     	cmn	w14, #0x1
1000aebb4:     	csel	w7, w16, w13, gt
1000aebb8:     	udiv	w7, w22, w7
1000aebbc:     	csinv	w6, w6, w14, gt
1000aebc0:     	umull	x6, w7, w6
1000aebc4:     	lsr	x6, x6, #32
1000aebc8:     	csel	w7, wzr, w6, gt
1000aebcc:     	csel	w20, w6, w30, gt
1000aebd0:     	csinv	x21, x12, xzr, le
1000aebd4:     	csel	w25, w30, w6, gt
1000aebd8:     	sub	w0, w20, w0
1000aebdc:     	and	x20, x11, #0x3ffff
1000aebe0:     	add	x20, x15, x20, lsl #2
1000aebe4:     	add	w17, w7, w17
1000aebe8:     	sub	w7, w28, w17
1000aebec:     	ldp	w26, w27, [x20]
1000aebf0:     	madd	w7, w7, w0, w26
1000aebf4:     	csel	w26, w3, w1, gt
1000aebf8:     	madd	w17, w0, w17, w27
1000aebfc:     	bic	w0, w6, w14, asr #31
1000aec00:     	stp	w7, w17, [x20]
1000aec04:     	mov	x17, x25
1000aec08:     	add	x11, x11, x21
1000aec0c:     	add	w14, w26, w14
1000aec10:     	subs	w8, w8, #0x1
1000aec14:     	b.ne	0x1000aebac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2eec>
1000aec18:     	b	0x1000aed5c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x309c>
1000aec1c:     	cbz	w8, 0x1000aecb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2ff4>
1000aec20:     	neg	w0, w13
1000aec24:     	lsl	w1, w14, #8
1000aec28:     	lsl	w3, w0, #8
1000aec2c:     	mov	w25, #0x100             ; =256
1000aec30:     	sub	w5, w25, w16
1000aec34:     	mul	w6, w17, w14
1000aec38:     	madd	w13, w5, w13, w6
1000aec3c:     	mov	w26, #0x200             ; =512
1000aec40:     	mov	w22, #-0x1              ; =-1
1000aec44:     	cmn	w13, #0x1
1000aec48:     	csel	w5, w14, w0, gt
1000aec4c:     	udiv	w5, w22, w5
1000aec50:     	csel	w6, wzr, w3, gt
1000aec54:     	add	w6, w6, w13
1000aec58:     	umull	x5, w5, w6
1000aec5c:     	lsr	x5, x5, #32
1000aec60:     	csel	w6, w25, w5, gt
1000aec64:     	bic	w7, w5, w13, asr #31
1000aec68:     	sub	w17, w7, w17
1000aec6c:     	and	x7, x11, #0x3ffff
1000aec70:     	add	x7, x15, x7, lsl #2
1000aec74:     	add	w16, w6, w16
1000aec78:     	sub	w6, w26, w16
1000aec7c:     	ldp	w20, w21, [x7]
1000aec80:     	madd	w6, w6, w17, w20
1000aec84:     	madd	w16, w17, w16, w21
1000aec88:     	stp	w6, w16, [x7]
1000aec8c:     	sub	x6, x11, x12
1000aec90:     	tst	w13, #0x80000000
1000aec94:     	csel	w17, w5, w25, eq
1000aec98:     	csel	w16, wzr, w5, eq
1000aec9c:     	csneg	w5, w1, w3, ne
1000aeca0:     	csinc	x11, x6, x11, ne
1000aeca4:     	add	w13, w5, w13
1000aeca8:     	subs	w8, w8, #0x1
1000aecac:     	b.ne	0x1000aec44 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x2f84>
1000aecb0:     	ldur	x15, [x29, #-0xd0]
1000aecb4:     	and	w8, w9, #0xfc
1000aecb8:     	sub	w8, w8, w17
1000aecbc:     	and	w9, w10, #0xfc
1000aecc0:     	and	x10, x11, #0x3ffff
1000aecc4:     	add	x10, x15, x10, lsl #2
1000aecc8:     	add	w9, w16, w9
1000aeccc:     	b	0x1000aed78 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30b8>
1000aecd0:     	ldur	x15, [x29, #-0xd0]
1000aecd4:     	cbz	w8, 0x1000aed60 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x30a0>
1000aecd8:     	neg	w1, w13
1000aecdc:     	mul	w3, w13, w17
1000aece0:     	msub	w3, w0, w14, w3
1000aece4:     	cmp	w3, #0x0
1000aece8:     	cneg	w5, w3, mi
1000aecec:     	cmn	w3, #0x1
1000aecf0:     	csel	w6, w16, w1, gt
1000aecf4:     	mov	w7, #-0x1               ; =-1
1000aecf8:     	udiv	w6, w7, w6
1000aecfc:     	umull	x5, w6, w5
1000aed00:     	lsr	x5, x5, #32
1000aed04:     	csel	w6, wzr, w5, gt
1000aed08:     	bic	w7, w5, w3, asr #31
1000aed0c:     	sub	w0, w7, w0
1000aed10:     	and	x7, x11, #0x3ffff
1000aed14:     	add	x7, x15, x7, lsl #2
1000aed18:     	add	w17, w6, w17
1000aed1c:     	sub	w6, w25, w17
1000aed20:     	ldp	w20, w21, [x7]
1000aed24:     	madd	w6, w6, w0, w20
1000aed28:     	madd	w17, w0, w17, w21
1000aed2c:     	stp	w6, w17, [x7]
1000aed30:     	sub	x6, x11, #0x1
1000aed34:     	sub	x11, x11, x12
1000aed38:     	tst	w3, #0x80000000
1000aed3c:     	mov	w17, #0x100             ; =256
1000aed40:     	csel	w0, w5, w17, eq
1000aed44:     	csel	w17, w17, w5, eq
1000aed48:     	csneg	w5, w13, w14, eq
1000aed4c:     	csel	x11, x6, x11, eq
1000aed50:     	add	w3, w3, w5, lsl #8
1000aed54:     	subs	w8, w8, #0x1
1000aed58:     	b.ne	0x1000aece4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3024>
1000aed5c:     	ldur	x15, [x29, #-0xd0]
1000aed60:     	and	w8, w9, #0xfc
1000aed64:     	sub	w8, w8, w0
1000aed68:     	and	w9, w10, #0xfc
1000aed6c:     	and	x10, x11, #0x3ffff
1000aed70:     	add	x10, x15, x10, lsl #2
1000aed74:     	add	w9, w17, w9
1000aed78:     	mov	w11, #0x200             ; =512
1000aed7c:     	sub	w11, w11, w9
1000aed80:     	ldp	w12, w13, [x10]
1000aed84:     	madd	w11, w11, w8, w12
1000aed88:     	madd	w8, w9, w8, w13
1000aed8c:     	stp	w11, w8, [x10]
1000aed90:     	mov	x20, x23
1000aed94:     	mov	w23, #0x200             ; =512
1000aed98:     	ldr	x24, [sp, #0x180]
1000aed9c:     	ldr	w30, [sp, #0x170]
1000aeda0:     	ldr	w3, [sp, #0xd4]
1000aeda4:     	ldr	x7, [sp, #0xa0]
1000aeda8:     	ldr	w27, [sp, #0x12c]
1000aedac:     	ldr	w28, [sp, #0x130]
1000aedb0:     	ldr	x25, [sp, #0x120]
1000aedb4:     	ldr	w1, [sp, #0xec]
1000aedb8:     	ldr	x22, [sp, #0xd8]
1000aedbc:     	ldr	x14, [sp, #0x88]
1000aedc0:     	ldp	x8, x9, [sp, #0xf0]
1000aedc4:     	mov	x16, x9
1000aedc8:     	cmp	x9, x8
1000aedcc:     	b.lo	0x1000ad17c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x14bc>
1000aedd0:     	ldp	w16, w17, [x29, #-0xc0]
1000aedd4:     	stur	d2, [x29, #-0xc0]
1000aedd8:     	mov.s	w8, v2[1]
1000aeddc:     	subs	w13, w8, w17
1000aede0:     	b.eq	0x1000afdc4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4104>
1000aede4:     	mov	w22, #0x200             ; =512
1000aede8:     	str	x7, [sp, #0xa0]
1000aedec:     	str	w30, [sp, #0x170]
1000aedf0:     	mov	x28, x24
1000aedf4:     	mov	x23, x20
1000aedf8:     	fmov	w10, s2
1000aedfc:     	asr	w12, w16, #8
1000aee00:     	asr	w14, w17, #8
1000aee04:     	asr	w0, w10, #8
1000aee08:     	asr	w15, w8, #8
1000aee0c:     	ldur	x11, [x29, #-0xc8]
1000aee10:     	madd	x9, x11, x14, x12
1000aee14:     	subs	w15, w14, w15
1000aee18:     	ccmp	w12, w0, #0x0, eq
1000aee1c:     	b.ne	0x1000af784 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3ac4>
1000aee20:     	and	w8, w10, #0xfc
1000aee24:     	add	w8, w8, w16, uxtb
1000aee28:     	ldur	x10, [x29, #-0xd0]
1000aee2c:     	and	x9, x9, #0x3ffff
1000aee30:     	add	x9, x10, x9, lsl #2
1000aee34:     	mov	w10, #0x200             ; =512
1000aee38:     	sub	w10, w10, w8
1000aee3c:     	ldp	w11, w12, [x9]
1000aee40:     	madd	w10, w10, w13, w11
1000aee44:     	madd	w8, w13, w8, w12
1000aee48:     	str	w10, [x9]
1000aee4c:     	b	0x1000afd94 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x40d4>
1000aee50:     	ldpsw	x17, x15, [x29, #-0xc0]
1000aee54:     	sub	w11, w16, w17
1000aee58:     	sub	w9, w0, w15
1000aee5c:     	fmov	w10, s2
1000aee60:     	add	w8, w13, w10
1000aee64:     	subs	w13, w8, w11
1000aee68:     	mov.s	w8, v2[1]
1000aee6c:     	add	w12, w14, w8
1000aee70:     	sub	w12, w12, w9
1000aee74:     	cneg	w14, w13, mi
1000aee78:     	cmp	w12, #0x0
1000aee7c:     	cneg	w16, w12, mi
1000aee80:     	cmp	w14, w16
1000aee84:     	csel	w14, w14, w16, hi
1000aee88:     	cmp	w14, #0x41
1000aee8c:     	ldr	w3, [sp, #0xd4]
1000aee90:     	b.hs	0x1000aef5c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x329c>
1000aee94:     	stur	d2, [x29, #-0xc0]
1000aee98:     	subs	w13, w8, w15
1000aee9c:     	b.eq	0x1000afdc4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4104>
1000aeea0:     	mov	w25, #0x200             ; =512
1000aeea4:     	mov	x23, x20
1000aeea8:     	asr	w12, w17, #8
1000aeeac:     	asr	w16, w15, #8
1000aeeb0:     	asr	w14, w10, #8
1000aeeb4:     	asr	w0, w8, #8
1000aeeb8:     	ldur	x11, [x29, #-0xc8]
1000aeebc:     	madd	x9, x11, x16, x12
1000aeec0:     	subs	w12, w12, w14
1000aeec4:     	b.ne	0x1000af5e4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3924>
1000aeec8:     	cmp	w16, w0
1000aeecc:     	b.ne	0x1000af5e4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3924>
1000aeed0:     	and	w8, w10, #0xfc
1000aeed4:     	add	w8, w8, w17, uxtb
1000aeed8:     	ldur	x10, [x29, #-0xd0]
1000aeedc:     	and	x9, x9, #0x3ffff
1000aeee0:     	add	x9, x10, x9, lsl #2
1000aeee4:     	mov	w10, #0x200             ; =512
1000aeee8:     	sub	w10, w10, w8
1000aeeec:     	ldp	w11, w12, [x9]
1000aeef0:     	madd	w10, w10, w13, w11
1000aeef4:     	madd	w8, w13, w8, w12
1000aeef8:     	str	w10, [x9]
1000aeefc:     	b	0x1000afb64 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3ea4>
1000aef00:     	lsl	w10, w12, #2
1000aef04:     	lsl	w9, w9, #2
1000aef08:     	orr	x1, x10, x11, lsl #34
1000aef0c:     	mov	x23, x3
1000aef10:     	fmov	x3, d2
1000aef14:     	orr	x8, x9, x8, lsl #34
1000aef18:     	sub	x0, x29, #0xd0
1000aef1c:     	mov	x25, x2
1000aef20:     	mov	x2, x8
1000aef24:     	mov	x26, x4
1000aef28:     	mov	x21, x30
1000aef2c:     	mov	x27, x7
1000aef30:     	bl	0x100112e40 <__RNvMNtCs1usXKMDjFOw_12sofel_raster6directNtB2_6Canvas5cubic>
1000aef34:     	ldr	w1, [sp, #0xec]
1000aef38:     	mov	x7, x27
1000aef3c:     	ldr	w27, [sp, #0x12c]
1000aef40:     	mov	x3, x23
1000aef44:     	mov	w23, #0x200             ; =512
1000aef48:     	mov	x30, x21
1000aef4c:     	mov	x2, x25
1000aef50:     	ldr	x25, [sp, #0x120]
1000aef54:     	mov	x4, x26
1000aef58:     	b	0x1000afdc4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4104>
1000aef5c:     	mov	w8, #0x0                ; =0
1000aef60:     	mov	w10, #0xc0fd            ; =49405
1000aef64:     	movk	w10, #0xfc0f, lsl #16
1000aef68:     	umull	x10, w14, w10
1000aef6c:     	lsr	x10, x10, #38
1000aef70:     	clz	w10, w10
1000aef74:     	mov	w16, #0x21              ; =33
1000aef78:     	sub	w14, w16, w10
1000aef7c:     	lsr	w14, w14, #1
1000aef80:     	sxtw	x13, w13
1000aef84:     	and	w10, w10, #0x3e
1000aef88:     	lsl	x13, x13, x10
1000aef8c:     	sxtw	x12, w12
1000aef90:     	lsl	x12, x12, x10
1000aef94:     	sub	w10, w16, w14
1000aef98:     	sxtw	x11, w11
1000aef9c:     	lsl	x11, x11, x10
1000aefa0:     	sxtw	x9, w9
1000aefa4:     	lsl	x9, x9, x10
1000aefa8:     	add	x10, x11, x13
1000aefac:     	add	x11, x9, x12
1000aefb0:     	lsl	x21, x13, #1
1000aefb4:     	lsl	x13, x12, #1
1000aefb8:     	lsl	x17, x17, #32
1000aefbc:     	lsl	x15, x15, #32
1000aefc0:     	str	w14, [sp, #0xf0]
1000aefc4:     	str	x21, [sp, #0xc8]
1000aefc8:     	str	x13, [sp, #0x110]
1000aefcc:     	b	0x1000af044 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3384>
1000aefd0:     	and	w9, w9, #0xff
1000aefd4:     	ldr	x12, [sp, #0x150]
1000aefd8:     	add	w12, w9, w12, uxtb
1000aefdc:     	ldur	x9, [x29, #-0xd0]
1000aefe0:     	and	x16, x0, #0x3ffff
1000aefe4:     	add	x16, x9, x16, lsl #2
1000aefe8:     	mul	w9, w5, w12
1000aefec:     	mov	w13, #0x200             ; =512
1000aeff0:     	sub	w12, w13, w12
1000aeff4:     	ldr	x13, [sp, #0x110]
1000aeff8:     	mov	x15, x17
1000aeffc:     	ldr	w17, [x16]
1000af000:     	madd	w12, w12, w5, w17
1000af004:     	mov	x17, x15
1000af008:     	str	w12, [x16]
1000af00c:     	ldr	w30, [sp, #0x170]
1000af010:     	mov	w23, #0x200             ; =512
1000af014:     	ldr	w3, [sp, #0xd4]
1000af018:     	ldr	x7, [sp, #0xa0]
1000af01c:     	ldr	w1, [sp, #0xec]
1000af020:     	ldr	x15, [sp, #0x138]
1000af024:     	ldr	w12, [x16, #0x4]
1000af028:     	add	w9, w12, w9
1000af02c:     	str	w9, [x16, #0x4]
1000af030:     	add	w8, w8, #0x1
1000af034:     	add	x10, x10, x21
1000af038:     	add	x11, x11, x13
1000af03c:     	lsr	w9, w8, w14
1000af040:     	cbnz	w9, 0x1000afdc4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4104>
1000af044:     	add	x17, x10, x17
1000af048:     	add	x15, x11, x15
1000af04c:     	lsr	x0, x17, #32
1000af050:     	ldp	w9, w26, [x29, #-0xc0]
1000af054:     	lsr	x16, x15, #32
1000af058:     	stp	w0, w16, [x29, #-0xc0]
1000af05c:     	subs	w5, w16, w26
1000af060:     	b.eq	0x1000af030 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3370>
1000af064:     	str	x15, [sp, #0x138]
1000af068:     	mov	w15, #0x200             ; =512
1000af06c:     	asr	w3, w9, #8
1000af070:     	asr	w12, w26, #8
1000af074:     	str	x0, [sp, #0x150]
1000af078:     	asr	w6, w0, #8
1000af07c:     	asr	w7, w16, #8
1000af080:     	ldur	x1, [x29, #-0xc8]
1000af084:     	madd	x0, x1, x12, x3
1000af088:     	subs	w3, w3, w6
1000af08c:     	b.ne	0x1000af098 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x33d8>
1000af090:     	cmp	w12, w7
1000af094:     	b.eq	0x1000aefd0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3310>
1000af098:     	str	x17, [sp, #0xf8]
1000af09c:     	ldr	x17, [sp, #0x150]
1000af0a0:     	cmp	w17, w9
1000af0a4:     	b.ne	0x1000af150 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3490>
1000af0a8:     	mov	x13, x20
1000af0ac:     	cmp	w16, w26
1000af0b0:     	mov	w14, #0x100             ; =256
1000af0b4:     	csel	w9, w14, wzr, gt
1000af0b8:     	sub	w9, w9, w26, uxtb
1000af0bc:     	ldur	x3, [x29, #-0xd0]
1000af0c0:     	and	x5, x0, #0x3ffff
1000af0c4:     	add	x6, x3, x5, lsl #2
1000af0c8:     	ubfiz	w5, w17, #1, #8
1000af0cc:     	sub	w17, w15, w5
1000af0d0:     	ldp	w20, w21, [x6]
1000af0d4:     	madd	w20, w9, w17, w20
1000af0d8:     	madd	w9, w9, w5, w21
1000af0dc:     	cneg	x1, x1, le
1000af0e0:     	stp	w20, w9, [x6]
1000af0e4:     	subs	w9, w12, w7
1000af0e8:     	cneg	w12, w9, mi
1000af0ec:     	add	x9, x0, x1
1000af0f0:     	cmp	w12, #0x2
1000af0f4:     	b.lo	0x1000af27c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x35bc>
1000af0f8:     	cmp	w16, w26
1000af0fc:     	cneg	w0, w14, le
1000af100:     	dup.2s	v0, w0
1000af104:     	fmov	s1, w17
1000af108:     	mov.s	v1[1], w5
1000af10c:     	mul.2s	v0, v0, v1
1000af110:     	sub	w12, w12, #0x1
1000af114:     	mov	x20, x13
1000af118:     	ldr	w30, [sp, #0x170]
1000af11c:     	ldr	x7, [sp, #0xa0]
1000af120:     	ldr	w14, [sp, #0xf0]
1000af124:     	ldr	x21, [sp, #0xc8]
1000af128:     	ldr	x15, [sp, #0x138]
1000af12c:     	and	x0, x9, #0x3ffff
1000af130:     	lsl	x0, x0, #2
1000af134:     	ldr	d1, [x3, x0]
1000af138:     	add.2s	v1, v1, v0
1000af13c:     	str	d1, [x3, x0]
1000af140:     	add	x9, x9, x1
1000af144:     	subs	w12, w12, #0x1
1000af148:     	b.ne	0x1000af12c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x346c>
1000af14c:     	b	0x1000af294 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x35d4>
1000af150:     	sub	w6, w17, w9
1000af154:     	cmp	w3, #0x0
1000af158:     	cneg	w3, w3, mi
1000af15c:     	subs	w12, w12, w7
1000af160:     	cneg	w12, w12, mi
1000af164:     	add	w3, w12, w3
1000af168:     	cmp	w6, #0x0
1000af16c:     	mov	w17, #0x100             ; =256
1000af170:     	b.le	0x1000af2d4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3614>
1000af174:     	and	w25, w9, #0xff
1000af178:     	and	w26, w26, #0xff
1000af17c:     	ldur	x7, [x29, #-0xd0]
1000af180:     	cmp	w5, #0x0
1000af184:     	b.le	0x1000af3d4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3714>
1000af188:     	cbz	w3, 0x1000af224 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3564>
1000af18c:     	lsl	w28, w6, #8
1000af190:     	lsl	w30, w5, #8
1000af194:     	madd	w12, w5, w25, w28
1000af198:     	madd	w13, w26, w6, w30
1000af19c:     	sub	w12, w12, w13
1000af1a0:     	mov	w23, #-0x1              ; =-1
1000af1a4:     	sub	w13, w28, w12
1000af1a8:     	add	w14, w12, w30
1000af1ac:     	cmn	w12, #0x1
1000af1b0:     	csel	w15, w6, w5, gt
1000af1b4:     	udiv	w15, w23, w15
1000af1b8:     	csel	w13, w13, w14, gt
1000af1bc:     	umull	x13, w15, w13
1000af1c0:     	lsr	x13, x13, #32
1000af1c4:     	csel	w14, w17, w13, gt
1000af1c8:     	csel	w15, w13, w17, gt
1000af1cc:     	csinc	x20, x1, xzr, le
1000af1d0:     	csel	w21, wzr, w13, gt
1000af1d4:     	sub	w15, w15, w26
1000af1d8:     	and	x26, x0, #0x3ffff
1000af1dc:     	add	x27, x7, x26, lsl #2
1000af1e0:     	add	w14, w14, w25
1000af1e4:     	mov	w9, #0x200              ; =512
1000af1e8:     	sub	w25, w9, w14
1000af1ec:     	ldp	w26, w9, [x27]
1000af1f0:     	madd	w25, w25, w15, w26
1000af1f4:     	neg	w17, w30
1000af1f8:     	csel	w17, w17, w28, gt
1000af1fc:     	madd	w9, w15, w14, w9
1000af200:     	bic	w26, w13, w12, asr #31
1000af204:     	stp	w25, w9, [x27]
1000af208:     	mov	x25, x21
1000af20c:     	add	x0, x0, x20
1000af210:     	add	w12, w17, w12
1000af214:     	mov	w17, #0x100             ; =256
1000af218:     	subs	w3, w3, #0x1
1000af21c:     	b.ne	0x1000af1a4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x34e4>
1000af220:     	ldur	x7, [x29, #-0xd0]
1000af224:     	and	w9, w16, #0xff
1000af228:     	sub	w12, w9, w26
1000af22c:     	ldr	x9, [sp, #0x150]
1000af230:     	add	w13, w25, w9, uxtb
1000af234:     	and	x9, x0, #0x3ffff
1000af238:     	add	x16, x7, x9, lsl #2
1000af23c:     	mul	w9, w13, w12
1000af240:     	mov	w14, #0x200             ; =512
1000af244:     	sub	w13, w14, w13
1000af248:     	ldr	w14, [x16]
1000af24c:     	madd	w12, w13, w12, w14
1000af250:     	str	w12, [x16]
1000af254:     	ldr	x20, [sp, #0x178]
1000af258:     	ldr	w30, [sp, #0x170]
1000af25c:     	mov	w23, #0x200             ; =512
1000af260:     	ldr	w3, [sp, #0xd4]
1000af264:     	ldr	x7, [sp, #0xa0]
1000af268:     	ldr	w27, [sp, #0x12c]
1000af26c:     	ldr	w28, [sp, #0x130]
1000af270:     	ldr	x25, [sp, #0x120]
1000af274:     	ldr	w1, [sp, #0xec]
1000af278:     	b	0x1000af5d0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3910>
1000af27c:     	mov	x20, x13
1000af280:     	ldr	w30, [sp, #0x170]
1000af284:     	ldr	x7, [sp, #0xa0]
1000af288:     	ldr	w14, [sp, #0xf0]
1000af28c:     	ldr	x21, [sp, #0xc8]
1000af290:     	ldr	x15, [sp, #0x138]
1000af294:     	cmp	w16, w26
1000af298:     	mov	w12, #-0x100            ; =-256
1000af29c:     	csel	w12, wzr, w12, gt
1000af2a0:     	bfxil	w12, w16, #0, #8
1000af2a4:     	and	x9, x9, #0x3ffff
1000af2a8:     	add	x16, x3, x9, lsl #2
1000af2ac:     	mul	w9, w12, w5
1000af2b0:     	ldr	w0, [x16]
1000af2b4:     	madd	w12, w12, w17, w0
1000af2b8:     	str	w12, [x16]
1000af2bc:     	ldr	w3, [sp, #0xd4]
1000af2c0:     	ldr	w1, [sp, #0xec]
1000af2c4:     	mov	w23, #0x200             ; =512
1000af2c8:     	ldr	x13, [sp, #0x110]
1000af2cc:     	ldr	x17, [sp, #0xf8]
1000af2d0:     	b	0x1000af024 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3364>
1000af2d4:     	neg	w7, w6
1000af2d8:     	cmp	w5, #0x0
1000af2dc:     	b.le	0x1000af4d4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3814>
1000af2e0:     	and	w9, w9, #0xff
1000af2e4:     	and	w26, w26, #0xff
1000af2e8:     	ldur	x25, [x29, #-0xd0]
1000af2ec:     	cbz	w3, 0x1000af380 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x36c0>
1000af2f0:     	lsl	w30, w7, #8
1000af2f4:     	sub	w12, w30, #0x1
1000af2f8:     	madd	w13, w26, w6, w12
1000af2fc:     	msub	w6, w5, w9, w13
1000af300:     	mov	w23, #0x200             ; =512
1000af304:     	mov	w22, #-0x1              ; =-1
1000af308:     	sub	w12, w30, #0x1
1000af30c:     	sub	w13, w12, w6
1000af310:     	cmn	w6, #0x1
1000af314:     	csel	w20, w7, w5, gt
1000af318:     	udiv	w20, w22, w20
1000af31c:     	csinv	w13, w13, w6, gt
1000af320:     	umull	x13, w20, w13
1000af324:     	lsr	x13, x13, #32
1000af328:     	csel	w20, wzr, w13, gt
1000af32c:     	csel	w21, w13, w17, gt
1000af330:     	csinv	x27, x1, xzr, le
1000af334:     	csel	w28, w17, w13, gt
1000af338:     	sub	w21, w21, w26
1000af33c:     	and	x26, x0, #0x3ffff
1000af340:     	add	x12, x25, x26, lsl #2
1000af344:     	add	w9, w20, w9
1000af348:     	sub	w20, w23, w9
1000af34c:     	ldp	w26, w14, [x12]
1000af350:     	madd	w20, w20, w21, w26
1000af354:     	neg	w15, w5, lsl #8
1000af358:     	csel	w15, w15, w30, gt
1000af35c:     	madd	w9, w21, w9, w14
1000af360:     	bic	w26, w13, w6, asr #31
1000af364:     	stp	w20, w9, [x12]
1000af368:     	mov	x9, x28
1000af36c:     	add	x0, x0, x27
1000af370:     	add	w6, w15, w6
1000af374:     	subs	w3, w3, #0x1
1000af378:     	b.ne	0x1000af308 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3648>
1000af37c:     	ldur	x25, [x29, #-0xd0]
1000af380:     	ldr	w30, [sp, #0x170]
1000af384:     	ldr	w3, [sp, #0xd4]
1000af388:     	ldr	x7, [sp, #0xa0]
1000af38c:     	ldr	w1, [sp, #0xec]
1000af390:     	ldr	x17, [sp, #0xf8]
1000af394:     	ldr	x15, [sp, #0x138]
1000af398:     	ldr	x13, [sp, #0x150]
1000af39c:     	and	w12, w16, #0xff
1000af3a0:     	sub	w12, w12, w26
1000af3a4:     	add	w13, w9, w13, uxtb
1000af3a8:     	and	x9, x0, #0x3ffff
1000af3ac:     	add	x16, x25, x9, lsl #2
1000af3b0:     	mul	w9, w13, w12
1000af3b4:     	mov	w23, #0x200             ; =512
1000af3b8:     	sub	w13, w23, w13
1000af3bc:     	ldr	w14, [x16]
1000af3c0:     	madd	w12, w13, w12, w14
1000af3c4:     	str	w12, [x16]
1000af3c8:     	ldr	x20, [sp, #0x178]
1000af3cc:     	ldr	w27, [sp, #0x12c]
1000af3d0:     	b	0x1000af4b8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x37f8>
1000af3d4:     	cbz	w3, 0x1000af468 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x37a8>
1000af3d8:     	neg	w9, w5
1000af3dc:     	lsl	w12, w6, #8
1000af3e0:     	lsl	w28, w9, #8
1000af3e4:     	sub	w13, w17, w25
1000af3e8:     	mul	w14, w26, w6
1000af3ec:     	madd	w5, w13, w5, w14
1000af3f0:     	mov	w23, #0x200             ; =512
1000af3f4:     	mov	w22, #-0x1              ; =-1
1000af3f8:     	cmn	w5, #0x1
1000af3fc:     	csel	w13, w6, w9, gt
1000af400:     	udiv	w13, w22, w13
1000af404:     	csel	w14, wzr, w28, gt
1000af408:     	add	w14, w14, w5
1000af40c:     	umull	x13, w13, w14
1000af410:     	lsr	x13, x13, #32
1000af414:     	csel	w14, w17, w13, gt
1000af418:     	bic	w15, w13, w5, asr #31
1000af41c:     	sub	w15, w15, w26
1000af420:     	and	x20, x0, #0x3ffff
1000af424:     	add	x20, x7, x20, lsl #2
1000af428:     	add	w14, w14, w25
1000af42c:     	sub	w21, w23, w14
1000af430:     	ldp	w25, w26, [x20]
1000af434:     	madd	w21, w21, w15, w25
1000af438:     	madd	w14, w15, w14, w26
1000af43c:     	stp	w21, w14, [x20]
1000af440:     	sub	x14, x0, x1
1000af444:     	tst	w5, #0x80000000
1000af448:     	csel	w26, w13, w17, eq
1000af44c:     	csel	w25, wzr, w13, eq
1000af450:     	csneg	w13, w12, w28, ne
1000af454:     	csinc	x0, x14, x0, ne
1000af458:     	add	w5, w13, w5
1000af45c:     	subs	w3, w3, #0x1
1000af460:     	b.ne	0x1000af3f8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3738>
1000af464:     	ldur	x7, [x29, #-0xd0]
1000af468:     	ldr	w3, [sp, #0xd4]
1000af46c:     	ldr	w1, [sp, #0xec]
1000af470:     	ldr	x17, [sp, #0xf8]
1000af474:     	ldr	x15, [sp, #0x138]
1000af478:     	ldr	x13, [sp, #0x150]
1000af47c:     	and	w9, w16, #0xff
1000af480:     	sub	w12, w9, w26
1000af484:     	add	w13, w25, w13, uxtb
1000af488:     	and	x9, x0, #0x3ffff
1000af48c:     	add	x16, x7, x9, lsl #2
1000af490:     	mul	w9, w13, w12
1000af494:     	mov	w14, #0x200             ; =512
1000af498:     	sub	w13, w14, w13
1000af49c:     	ldr	w14, [x16]
1000af4a0:     	madd	w12, w13, w12, w14
1000af4a4:     	str	w12, [x16]
1000af4a8:     	ldr	x20, [sp, #0x178]
1000af4ac:     	ldr	w30, [sp, #0x170]
1000af4b0:     	mov	w23, #0x200             ; =512
1000af4b4:     	ldr	x7, [sp, #0xa0]
1000af4b8:     	ldr	w28, [sp, #0x130]
1000af4bc:     	ldr	x25, [sp, #0x120]
1000af4c0:     	ldr	x22, [sp, #0xd8]
1000af4c4:     	ldr	w14, [sp, #0xf0]
1000af4c8:     	ldr	x21, [sp, #0xc8]
1000af4cc:     	ldr	x13, [sp, #0x110]
1000af4d0:     	b	0x1000af024 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3364>
1000af4d4:     	mov	x15, x24
1000af4d8:     	mov	x14, x20
1000af4dc:     	and	w28, w9, #0xff
1000af4e0:     	and	w26, w26, #0xff
1000af4e4:     	ldur	x25, [x29, #-0xd0]
1000af4e8:     	cbz	w3, 0x1000af574 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x38b4>
1000af4ec:     	neg	w9, w5
1000af4f0:     	mul	w12, w5, w28
1000af4f4:     	msub	w12, w26, w6, w12
1000af4f8:     	mov	w23, #0x200             ; =512
1000af4fc:     	mov	w22, #-0x1              ; =-1
1000af500:     	cmp	w12, #0x0
1000af504:     	cneg	w20, w12, mi
1000af508:     	cmn	w12, #0x1
1000af50c:     	csel	w21, w7, w9, gt
1000af510:     	udiv	w21, w22, w21
1000af514:     	umull	x20, w21, w20
1000af518:     	lsr	x20, x20, #32
1000af51c:     	csel	w21, wzr, w20, gt
1000af520:     	bic	w27, w20, w12, asr #31
1000af524:     	sub	w26, w27, w26
1000af528:     	and	x27, x0, #0x3ffff
1000af52c:     	add	x27, x25, x27, lsl #2
1000af530:     	add	w21, w21, w28
1000af534:     	sub	w28, w23, w21
1000af538:     	ldp	w30, w13, [x27]
1000af53c:     	madd	w28, w28, w26, w30
1000af540:     	madd	w13, w26, w21, w13
1000af544:     	stp	w28, w13, [x27]
1000af548:     	sub	x13, x0, #0x1
1000af54c:     	sub	x0, x0, x1
1000af550:     	tst	w12, #0x80000000
1000af554:     	csel	w26, w20, w17, eq
1000af558:     	csel	w28, w17, w20, eq
1000af55c:     	csneg	w20, w5, w6, eq
1000af560:     	csel	x0, x13, x0, eq
1000af564:     	add	w12, w12, w20, lsl #8
1000af568:     	subs	w3, w3, #0x1
1000af56c:     	b.ne	0x1000af500 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3840>
1000af570:     	ldur	x25, [x29, #-0xd0]
1000af574:     	and	w9, w16, #0xff
1000af578:     	sub	w12, w9, w26
1000af57c:     	ldr	x9, [sp, #0x150]
1000af580:     	add	w13, w28, w9, uxtb
1000af584:     	and	x9, x0, #0x3ffff
1000af588:     	add	x16, x25, x9, lsl #2
1000af58c:     	mul	w9, w13, w12
1000af590:     	mov	w17, #0x200             ; =512
1000af594:     	sub	w13, w17, w13
1000af598:     	ldr	w17, [x16]
1000af59c:     	madd	w12, w13, w12, w17
1000af5a0:     	str	w12, [x16]
1000af5a4:     	mov	x20, x14
1000af5a8:     	mov	x24, x15
1000af5ac:     	ldr	w30, [sp, #0x170]
1000af5b0:     	mov	w23, #0x200             ; =512
1000af5b4:     	ldr	w3, [sp, #0xd4]
1000af5b8:     	ldr	x7, [sp, #0xa0]
1000af5bc:     	ldr	w27, [sp, #0x12c]
1000af5c0:     	ldr	w28, [sp, #0x130]
1000af5c4:     	ldr	x25, [sp, #0x120]
1000af5c8:     	ldr	w1, [sp, #0xec]
1000af5cc:     	ldr	x22, [sp, #0xd8]
1000af5d0:     	ldr	w14, [sp, #0xf0]
1000af5d4:     	ldr	x21, [sp, #0xc8]
1000af5d8:     	ldr	x13, [sp, #0x110]
1000af5dc:     	ldr	x17, [sp, #0xf8]
1000af5e0:     	b	0x1000af020 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3360>
1000af5e4:     	cmp	w10, w17
1000af5e8:     	b.ne	0x1000af6b4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x39f4>
1000af5ec:     	ldr	q0, [sp, #0x20]
1000af5f0:     	fmov	w10, s0
1000af5f4:     	cmp	w8, w15
1000af5f8:     	mov	w12, #0x100             ; =256
1000af5fc:     	csel	w12, w12, wzr, gt
1000af600:     	sub	w14, w12, w15, uxtb
1000af604:     	ldur	x13, [x29, #-0xd0]
1000af608:     	and	x12, x9, #0x3ffff
1000af60c:     	add	x17, x13, x12, lsl #2
1000af610:     	ubfiz	w10, w10, #3, #6
1000af614:     	sub	w12, w25, w10
1000af618:     	ldp	w1, w3, [x17]
1000af61c:     	madd	w1, w14, w12, w1
1000af620:     	madd	w14, w14, w10, w3
1000af624:     	cneg	x11, x11, le
1000af628:     	stp	w1, w14, [x17]
1000af62c:     	subs	w14, w16, w0
1000af630:     	cneg	w14, w14, mi
1000af634:     	add	x9, x9, x11
1000af638:     	cmp	w14, #0x2
1000af63c:     	b.lo	0x1000af680 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x39c0>
1000af640:     	cmp	w8, w15
1000af644:     	mov	w16, #0x100             ; =256
1000af648:     	cneg	w16, w16, le
1000af64c:     	dup.2s	v0, w16
1000af650:     	fmov	s1, w12
1000af654:     	mov.s	v1[1], w10
1000af658:     	mul.2s	v0, v0, v1
1000af65c:     	sub	w14, w14, #0x1
1000af660:     	and	x16, x9, #0x3ffff
1000af664:     	lsl	x16, x16, #2
1000af668:     	ldr	d1, [x13, x16]
1000af66c:     	add.2s	v1, v1, v0
1000af670:     	str	d1, [x13, x16]
1000af674:     	add	x9, x9, x11
1000af678:     	subs	w14, w14, #0x1
1000af67c:     	b.ne	0x1000af660 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x39a0>
1000af680:     	and	w11, w8, #0xfc
1000af684:     	orr	w14, w8, #0xffffff00
1000af688:     	cmp	w8, w15
1000af68c:     	csel	w8, w11, w14, gt
1000af690:     	and	x9, x9, #0x3ffff
1000af694:     	add	x9, x13, x9, lsl #2
1000af698:     	ldp	w11, w13, [x9]
1000af69c:     	madd	w11, w8, w12, w11
1000af6a0:     	madd	w8, w8, w10, w13
1000af6a4:     	stp	w11, w8, [x9]
1000af6a8:     	mov	x20, x23
1000af6ac:     	ldr	x24, [sp, #0x180]
1000af6b0:     	b	0x1000af850 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3b90>
1000af6b4:     	sub	w14, w10, w17
1000af6b8:     	cmp	w12, #0x0
1000af6bc:     	cneg	w12, w12, mi
1000af6c0:     	subs	w16, w16, w0
1000af6c4:     	cneg	w16, w16, mi
1000af6c8:     	add	w12, w16, w12
1000af6cc:     	cmp	w14, #0x0
1000af6d0:     	b.le	0x1000af874 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3bb4>
1000af6d4:     	and	w16, w17, #0xff
1000af6d8:     	and	w17, w15, #0xff
1000af6dc:     	ldur	x15, [x29, #-0xd0]
1000af6e0:     	cmp	w13, #0x0
1000af6e4:     	b.le	0x1000af9ec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3d2c>
1000af6e8:     	cbz	w12, 0x1000afa84 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3dc4>
1000af6ec:     	lsl	w0, w14, #8
1000af6f0:     	lsl	w1, w13, #8
1000af6f4:     	neg	w3, w1
1000af6f8:     	madd	w5, w13, w16, w0
1000af6fc:     	madd	w6, w17, w14, w1
1000af700:     	sub	w5, w5, w6
1000af704:     	mov	w30, #0x100             ; =256
1000af708:     	mov	w28, #0x200             ; =512
1000af70c:     	mov	w22, #-0x1              ; =-1
1000af710:     	sub	w6, w0, w5
1000af714:     	add	w7, w5, w1
1000af718:     	cmn	w5, #0x1
1000af71c:     	csel	w20, w14, w13, gt
1000af720:     	udiv	w20, w22, w20
1000af724:     	csel	w6, w6, w7, gt
1000af728:     	umull	x6, w20, w6
1000af72c:     	lsr	x6, x6, #32
1000af730:     	csel	w7, w30, w6, gt
1000af734:     	csel	w20, w6, w30, gt
1000af738:     	csinc	x21, x11, xzr, le
1000af73c:     	csel	w25, wzr, w6, gt
1000af740:     	sub	w17, w20, w17
1000af744:     	and	x20, x9, #0x3ffff
1000af748:     	add	x20, x15, x20, lsl #2
1000af74c:     	add	w16, w7, w16
1000af750:     	sub	w7, w28, w16
1000af754:     	ldp	w26, w27, [x20]
1000af758:     	madd	w7, w7, w17, w26
1000af75c:     	csel	w26, w3, w0, gt
1000af760:     	madd	w16, w17, w16, w27
1000af764:     	bic	w17, w6, w5, asr #31
1000af768:     	stp	w7, w16, [x20]
1000af76c:     	mov	x16, x25
1000af770:     	add	x9, x9, x21
1000af774:     	add	w5, w26, w5
1000af778:     	subs	w12, w12, #0x1
1000af77c:     	b.ne	0x1000af710 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3a50>
1000af780:     	b	0x1000afa80 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3dc0>
1000af784:     	cmp	w10, w16
1000af788:     	b.ne	0x1000af920 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3c60>
1000af78c:     	ldr	q0, [sp, #0x20]
1000af790:     	fmov	w10, s0
1000af794:     	cmp	w8, w17
1000af798:     	mov	w12, #0x100             ; =256
1000af79c:     	csel	w12, w12, wzr, gt
1000af7a0:     	sub	w14, w12, w17, uxtb
1000af7a4:     	ldur	x13, [x29, #-0xd0]
1000af7a8:     	and	x12, x9, #0x3ffff
1000af7ac:     	add	x16, x13, x12, lsl #2
1000af7b0:     	ubfiz	w10, w10, #3, #6
1000af7b4:     	sub	w12, w22, w10
1000af7b8:     	ldp	w0, w1, [x16]
1000af7bc:     	madd	w0, w14, w12, w0
1000af7c0:     	madd	w14, w14, w10, w1
1000af7c4:     	cneg	x11, x11, le
1000af7c8:     	stp	w0, w14, [x16]
1000af7cc:     	cmp	w15, #0x0
1000af7d0:     	cneg	w14, w15, mi
1000af7d4:     	add	x9, x9, x11
1000af7d8:     	cmp	w14, #0x2
1000af7dc:     	b.lo	0x1000af820 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3b60>
1000af7e0:     	cmp	w8, w17
1000af7e4:     	mov	w15, #0x100             ; =256
1000af7e8:     	cneg	w15, w15, le
1000af7ec:     	dup.2s	v0, w15
1000af7f0:     	fmov	s1, w12
1000af7f4:     	mov.s	v1[1], w10
1000af7f8:     	mul.2s	v0, v0, v1
1000af7fc:     	sub	w14, w14, #0x1
1000af800:     	and	x15, x9, #0x3ffff
1000af804:     	lsl	x15, x15, #2
1000af808:     	ldr	d1, [x13, x15]
1000af80c:     	add.2s	v1, v1, v0
1000af810:     	str	d1, [x13, x15]
1000af814:     	add	x9, x9, x11
1000af818:     	subs	w14, w14, #0x1
1000af81c:     	b.ne	0x1000af800 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3b40>
1000af820:     	and	w11, w8, #0xfc
1000af824:     	orr	w14, w8, #0xffffff00
1000af828:     	cmp	w8, w17
1000af82c:     	csel	w8, w11, w14, gt
1000af830:     	and	x9, x9, #0x3ffff
1000af834:     	add	x9, x13, x9, lsl #2
1000af838:     	ldp	w11, w13, [x9]
1000af83c:     	madd	w11, w8, w12, w11
1000af840:     	madd	w8, w8, w10, w13
1000af844:     	stp	w11, w8, [x9]
1000af848:     	mov	x20, x23
1000af84c:     	mov	x24, x28
1000af850:     	ldr	w30, [sp, #0x170]
1000af854:     	ldr	w3, [sp, #0xd4]
1000af858:     	ldr	x7, [sp, #0xa0]
1000af85c:     	ldr	w27, [sp, #0x12c]
1000af860:     	ldr	w28, [sp, #0x130]
1000af864:     	ldr	x25, [sp, #0x120]
1000af868:     	ldr	w1, [sp, #0xec]
1000af86c:     	mov	w23, #0x200             ; =512
1000af870:     	b	0x1000afdc0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4100>
1000af874:     	neg	w16, w14
1000af878:     	and	w17, w17, #0xff
1000af87c:     	and	w0, w15, #0xff
1000af880:     	cmp	w13, #0x0
1000af884:     	b.le	0x1000afaa0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3de0>
1000af888:     	ldur	x15, [x29, #-0xd0]
1000af88c:     	cbz	w12, 0x1000afb34 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3e74>
1000af890:     	lsl	w1, w16, #8
1000af894:     	neg	w3, w13, lsl #8
1000af898:     	sub	w5, w1, #0x1
1000af89c:     	madd	w14, w0, w14, w5
1000af8a0:     	msub	w14, w13, w17, w14
1000af8a4:     	mov	w30, #0x100             ; =256
1000af8a8:     	mov	w28, #0x200             ; =512
1000af8ac:     	mov	w22, #-0x1              ; =-1
1000af8b0:     	sub	w6, w5, w14
1000af8b4:     	cmn	w14, #0x1
1000af8b8:     	csel	w7, w16, w13, gt
1000af8bc:     	udiv	w7, w22, w7
1000af8c0:     	csinv	w6, w6, w14, gt
1000af8c4:     	umull	x6, w7, w6
1000af8c8:     	lsr	x6, x6, #32
1000af8cc:     	csel	w7, wzr, w6, gt
1000af8d0:     	csel	w20, w6, w30, gt
1000af8d4:     	csinv	x21, x11, xzr, le
1000af8d8:     	csel	w25, w30, w6, gt
1000af8dc:     	sub	w0, w20, w0
1000af8e0:     	and	x20, x9, #0x3ffff
1000af8e4:     	add	x20, x15, x20, lsl #2
1000af8e8:     	add	w17, w7, w17
1000af8ec:     	sub	w7, w28, w17
1000af8f0:     	ldp	w26, w27, [x20]
1000af8f4:     	madd	w7, w7, w0, w26
1000af8f8:     	csel	w26, w3, w1, gt
1000af8fc:     	madd	w17, w0, w17, w27
1000af900:     	bic	w0, w6, w14, asr #31
1000af904:     	stp	w7, w17, [x20]
1000af908:     	mov	x17, x25
1000af90c:     	add	x9, x9, x21
1000af910:     	add	w14, w26, w14
1000af914:     	subs	w12, w12, #0x1
1000af918:     	b.ne	0x1000af8b0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3bf0>
1000af91c:     	b	0x1000afb30 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3e70>
1000af920:     	sub	w14, w10, w16
1000af924:     	subs	w12, w12, w0
1000af928:     	cneg	w12, w12, mi
1000af92c:     	cmp	w15, #0x0
1000af930:     	cneg	w15, w15, mi
1000af934:     	add	w12, w15, w12
1000af938:     	cmp	w14, #0x0
1000af93c:     	b.le	0x1000afb78 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3eb8>
1000af940:     	and	w16, w16, #0xff
1000af944:     	and	w17, w17, #0xff
1000af948:     	ldur	x15, [x29, #-0xd0]
1000af94c:     	cmp	w13, #0x0
1000af950:     	b.le	0x1000afc20 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3f60>
1000af954:     	cbz	w12, 0x1000afcb8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3ff8>
1000af958:     	lsl	w0, w14, #8
1000af95c:     	lsl	w1, w13, #8
1000af960:     	neg	w3, w1
1000af964:     	madd	w5, w13, w16, w0
1000af968:     	madd	w6, w17, w14, w1
1000af96c:     	sub	w5, w5, w6
1000af970:     	sub	w6, w0, w5
1000af974:     	add	w7, w5, w1
1000af978:     	cmn	w5, #0x1
1000af97c:     	csel	w20, w14, w13, gt
1000af980:     	mov	w21, #-0x1              ; =-1
1000af984:     	udiv	w20, w21, w20
1000af988:     	csel	w6, w6, w7, gt
1000af98c:     	umull	x6, w20, w6
1000af990:     	lsr	x6, x6, #32
1000af994:     	mov	w20, #0x100             ; =256
1000af998:     	csel	w7, w20, w6, gt
1000af99c:     	csel	w20, w6, w20, gt
1000af9a0:     	csinc	x21, x11, xzr, le
1000af9a4:     	csel	w25, wzr, w6, gt
1000af9a8:     	sub	w17, w20, w17
1000af9ac:     	and	x20, x9, #0x3ffff
1000af9b0:     	add	x20, x15, x20, lsl #2
1000af9b4:     	add	w16, w7, w16
1000af9b8:     	sub	w7, w22, w16
1000af9bc:     	ldp	w26, w27, [x20]
1000af9c0:     	madd	w7, w7, w17, w26
1000af9c4:     	csel	w26, w3, w0, gt
1000af9c8:     	madd	w16, w17, w16, w27
1000af9cc:     	bic	w17, w6, w5, asr #31
1000af9d0:     	stp	w7, w16, [x20]
1000af9d4:     	mov	x16, x25
1000af9d8:     	add	x9, x9, x21
1000af9dc:     	add	w5, w26, w5
1000af9e0:     	subs	w12, w12, #0x1
1000af9e4:     	b.ne	0x1000af970 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3cb0>
1000af9e8:     	b	0x1000afcb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3ff4>
1000af9ec:     	cbz	w12, 0x1000afa84 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3dc4>
1000af9f0:     	neg	w0, w13
1000af9f4:     	lsl	w1, w14, #8
1000af9f8:     	lsl	w3, w0, #8
1000af9fc:     	mov	w25, #0x100             ; =256
1000afa00:     	sub	w5, w25, w16
1000afa04:     	mul	w6, w17, w14
1000afa08:     	madd	w13, w5, w13, w6
1000afa0c:     	mov	w26, #0x200             ; =512
1000afa10:     	mov	w22, #-0x1              ; =-1
1000afa14:     	cmn	w13, #0x1
1000afa18:     	csel	w5, w14, w0, gt
1000afa1c:     	udiv	w5, w22, w5
1000afa20:     	csel	w6, wzr, w3, gt
1000afa24:     	add	w6, w6, w13
1000afa28:     	umull	x5, w5, w6
1000afa2c:     	lsr	x5, x5, #32
1000afa30:     	csel	w6, w25, w5, gt
1000afa34:     	bic	w7, w5, w13, asr #31
1000afa38:     	sub	w17, w7, w17
1000afa3c:     	and	x7, x9, #0x3ffff
1000afa40:     	add	x7, x15, x7, lsl #2
1000afa44:     	add	w16, w6, w16
1000afa48:     	sub	w6, w26, w16
1000afa4c:     	ldp	w20, w21, [x7]
1000afa50:     	madd	w6, w6, w17, w20
1000afa54:     	madd	w16, w17, w16, w21
1000afa58:     	stp	w6, w16, [x7]
1000afa5c:     	sub	x6, x9, x11
1000afa60:     	tst	w13, #0x80000000
1000afa64:     	csel	w17, w5, w25, eq
1000afa68:     	csel	w16, wzr, w5, eq
1000afa6c:     	csneg	w5, w1, w3, ne
1000afa70:     	csinc	x9, x6, x9, ne
1000afa74:     	add	w13, w5, w13
1000afa78:     	subs	w12, w12, #0x1
1000afa7c:     	b.ne	0x1000afa14 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3d54>
1000afa80:     	ldur	x15, [x29, #-0xd0]
1000afa84:     	and	w8, w8, #0xfc
1000afa88:     	sub	w8, w8, w17
1000afa8c:     	and	w10, w10, #0xfc
1000afa90:     	and	x9, x9, #0x3ffff
1000afa94:     	add	x9, x15, x9, lsl #2
1000afa98:     	add	w10, w16, w10
1000afa9c:     	b	0x1000afb4c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3e8c>
1000afaa0:     	ldur	x15, [x29, #-0xd0]
1000afaa4:     	cbz	w12, 0x1000afb34 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3e74>
1000afaa8:     	neg	w1, w13
1000afaac:     	mul	w3, w13, w17
1000afab0:     	msub	w3, w0, w14, w3
1000afab4:     	cmp	w3, #0x0
1000afab8:     	cneg	w5, w3, mi
1000afabc:     	nop
1000afac0:     	cmn	w3, #0x1
1000afac4:     	csel	w6, w16, w1, gt
1000afac8:     	mov	w7, #-0x1               ; =-1
1000afacc:     	udiv	w6, w7, w6
1000afad0:     	umull	x5, w6, w5
1000afad4:     	lsr	x5, x5, #32
1000afad8:     	csel	w6, wzr, w5, gt
1000afadc:     	bic	w7, w5, w3, asr #31
1000afae0:     	sub	w0, w7, w0
1000afae4:     	and	x7, x9, #0x3ffff
1000afae8:     	add	x7, x15, x7, lsl #2
1000afaec:     	add	w17, w6, w17
1000afaf0:     	sub	w6, w25, w17
1000afaf4:     	ldp	w20, w21, [x7]
1000afaf8:     	madd	w6, w6, w0, w20
1000afafc:     	madd	w17, w0, w17, w21
1000afb00:     	stp	w6, w17, [x7]
1000afb04:     	sub	x6, x9, #0x1
1000afb08:     	sub	x9, x9, x11
1000afb0c:     	tst	w3, #0x80000000
1000afb10:     	mov	w17, #0x100             ; =256
1000afb14:     	csel	w0, w5, w17, eq
1000afb18:     	csel	w17, w17, w5, eq
1000afb1c:     	csneg	w5, w13, w14, eq
1000afb20:     	csel	x9, x6, x9, eq
1000afb24:     	add	w3, w3, w5, lsl #8
1000afb28:     	subs	w12, w12, #0x1
1000afb2c:     	b.ne	0x1000afab4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3df4>
1000afb30:     	ldur	x15, [x29, #-0xd0]
1000afb34:     	and	w8, w8, #0xfc
1000afb38:     	sub	w8, w8, w0
1000afb3c:     	and	w10, w10, #0xfc
1000afb40:     	and	x9, x9, #0x3ffff
1000afb44:     	add	x9, x15, x9, lsl #2
1000afb48:     	add	w10, w17, w10
1000afb4c:     	mov	w11, #0x200             ; =512
1000afb50:     	sub	w11, w11, w10
1000afb54:     	ldp	w12, w13, [x9]
1000afb58:     	madd	w11, w11, w8, w12
1000afb5c:     	madd	w8, w10, w8, w13
1000afb60:     	str	w11, [x9]
1000afb64:     	str	w8, [x9, #0x4]
1000afb68:     	mov	x20, x23
1000afb6c:     	mov	w23, #0x200             ; =512
1000afb70:     	ldr	x24, [sp, #0x180]
1000afb74:     	b	0x1000afda4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x40e4>
1000afb78:     	neg	w15, w14
1000afb7c:     	and	w0, w16, #0xff
1000afb80:     	and	w17, w17, #0xff
1000afb84:     	cmp	w13, #0x0
1000afb88:     	b.le	0x1000afcd4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4014>
1000afb8c:     	ldur	x16, [x29, #-0xd0]
1000afb90:     	cbz	w12, 0x1000afd64 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x40a4>
1000afb94:     	lsl	w1, w15, #8
1000afb98:     	neg	w3, w13, lsl #8
1000afb9c:     	sub	w5, w1, #0x1
1000afba0:     	madd	w14, w17, w14, w5
1000afba4:     	msub	w14, w13, w0, w14
1000afba8:     	sub	w6, w5, w14
1000afbac:     	cmn	w14, #0x1
1000afbb0:     	csel	w7, w15, w13, gt
1000afbb4:     	mov	w20, #-0x1              ; =-1
1000afbb8:     	udiv	w7, w20, w7
1000afbbc:     	csinv	w6, w6, w14, gt
1000afbc0:     	umull	x6, w7, w6
1000afbc4:     	lsr	x6, x6, #32
1000afbc8:     	csel	w7, wzr, w6, gt
1000afbcc:     	mov	w25, #0x100             ; =256
1000afbd0:     	csel	w20, w6, w25, gt
1000afbd4:     	csinv	x21, x11, xzr, le
1000afbd8:     	csel	w25, w25, w6, gt
1000afbdc:     	sub	w17, w20, w17
1000afbe0:     	and	x20, x9, #0x3ffff
1000afbe4:     	add	x20, x16, x20, lsl #2
1000afbe8:     	add	w0, w7, w0
1000afbec:     	sub	w7, w22, w0
1000afbf0:     	ldp	w26, w27, [x20]
1000afbf4:     	madd	w7, w7, w17, w26
1000afbf8:     	csel	w26, w3, w1, gt
1000afbfc:     	madd	w0, w17, w0, w27
1000afc00:     	bic	w17, w6, w14, asr #31
1000afc04:     	stp	w7, w0, [x20]
1000afc08:     	mov	x0, x25
1000afc0c:     	add	x9, x9, x21
1000afc10:     	add	w14, w26, w14
1000afc14:     	subs	w12, w12, #0x1
1000afc18:     	b.ne	0x1000afba8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3ee8>
1000afc1c:     	b	0x1000afd60 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x40a0>
1000afc20:     	cbz	w12, 0x1000afcb8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3ff8>
1000afc24:     	neg	w0, w13
1000afc28:     	lsl	w1, w14, #8
1000afc2c:     	lsl	w3, w0, #8
1000afc30:     	mov	w5, #0x100              ; =256
1000afc34:     	sub	w5, w5, w16
1000afc38:     	mul	w6, w17, w14
1000afc3c:     	madd	w13, w5, w13, w6
1000afc40:     	cmn	w13, #0x1
1000afc44:     	csel	w5, w14, w0, gt
1000afc48:     	mov	w6, #-0x1               ; =-1
1000afc4c:     	udiv	w5, w6, w5
1000afc50:     	csel	w6, wzr, w3, gt
1000afc54:     	add	w6, w6, w13
1000afc58:     	umull	x5, w5, w6
1000afc5c:     	lsr	x5, x5, #32
1000afc60:     	mov	w25, #0x100             ; =256
1000afc64:     	csel	w6, w25, w5, gt
1000afc68:     	bic	w7, w5, w13, asr #31
1000afc6c:     	sub	w17, w7, w17
1000afc70:     	and	x7, x9, #0x3ffff
1000afc74:     	add	x7, x15, x7, lsl #2
1000afc78:     	add	w16, w6, w16
1000afc7c:     	sub	w6, w22, w16
1000afc80:     	ldp	w20, w21, [x7]
1000afc84:     	madd	w6, w6, w17, w20
1000afc88:     	madd	w16, w17, w16, w21
1000afc8c:     	stp	w6, w16, [x7]
1000afc90:     	sub	x6, x9, x11
1000afc94:     	tst	w13, #0x80000000
1000afc98:     	csel	w17, w5, w25, eq
1000afc9c:     	csel	w16, wzr, w5, eq
1000afca0:     	csneg	w5, w1, w3, ne
1000afca4:     	csinc	x9, x6, x9, ne
1000afca8:     	add	w13, w5, w13
1000afcac:     	subs	w12, w12, #0x1
1000afcb0:     	b.ne	0x1000afc40 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3f80>
1000afcb4:     	ldur	x15, [x29, #-0xd0]
1000afcb8:     	and	w8, w8, #0xfc
1000afcbc:     	sub	w8, w8, w17
1000afcc0:     	and	w10, w10, #0xfc
1000afcc4:     	and	x9, x9, #0x3ffff
1000afcc8:     	add	x9, x15, x9, lsl #2
1000afccc:     	add	w10, w16, w10
1000afcd0:     	b	0x1000afd7c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x40bc>
1000afcd4:     	ldur	x16, [x29, #-0xd0]
1000afcd8:     	cbz	w12, 0x1000afd64 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x40a4>
1000afcdc:     	neg	w1, w13
1000afce0:     	mul	w3, w13, w0
1000afce4:     	msub	w3, w17, w14, w3
1000afce8:     	cmp	w3, #0x0
1000afcec:     	cneg	w5, w3, mi
1000afcf0:     	cmn	w3, #0x1
1000afcf4:     	csel	w6, w15, w1, gt
1000afcf8:     	mov	w7, #-0x1               ; =-1
1000afcfc:     	udiv	w6, w7, w6
1000afd00:     	umull	x5, w6, w5
1000afd04:     	lsr	x5, x5, #32
1000afd08:     	csel	w6, wzr, w5, gt
1000afd0c:     	bic	w7, w5, w3, asr #31
1000afd10:     	sub	w17, w7, w17
1000afd14:     	and	x7, x9, #0x3ffff
1000afd18:     	add	x7, x16, x7, lsl #2
1000afd1c:     	add	w0, w6, w0
1000afd20:     	sub	w6, w22, w0
1000afd24:     	ldp	w20, w21, [x7]
1000afd28:     	madd	w6, w6, w17, w20
1000afd2c:     	madd	w17, w17, w0, w21
1000afd30:     	stp	w6, w17, [x7]
1000afd34:     	sub	x6, x9, #0x1
1000afd38:     	sub	x9, x9, x11
1000afd3c:     	tst	w3, #0x80000000
1000afd40:     	mov	w0, #0x100              ; =256
1000afd44:     	csel	w17, w5, w0, eq
1000afd48:     	csel	w0, w0, w5, eq
1000afd4c:     	csneg	w5, w13, w14, eq
1000afd50:     	csel	x9, x6, x9, eq
1000afd54:     	add	w3, w3, w5, lsl #8
1000afd58:     	subs	w12, w12, #0x1
1000afd5c:     	b.ne	0x1000afce8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4028>
1000afd60:     	ldur	x16, [x29, #-0xd0]
1000afd64:     	and	w8, w8, #0xfc
1000afd68:     	sub	w8, w8, w17
1000afd6c:     	and	w10, w10, #0xfc
1000afd70:     	and	x9, x9, #0x3ffff
1000afd74:     	add	x9, x16, x9, lsl #2
1000afd78:     	add	w10, w0, w10
1000afd7c:     	mov	w11, #0x200             ; =512
1000afd80:     	sub	w11, w11, w10
1000afd84:     	ldp	w12, w13, [x9]
1000afd88:     	madd	w11, w11, w8, w12
1000afd8c:     	madd	w8, w10, w8, w13
1000afd90:     	str	w11, [x9]
1000afd94:     	str	w8, [x9, #0x4]
1000afd98:     	mov	x20, x23
1000afd9c:     	mov	w23, #0x200             ; =512
1000afda0:     	mov	x24, x28
1000afda4:     	ldr	w30, [sp, #0x170]
1000afda8:     	ldr	w3, [sp, #0xd4]
1000afdac:     	ldr	x7, [sp, #0xa0]
1000afdb0:     	ldr	w27, [sp, #0x12c]
1000afdb4:     	ldr	w28, [sp, #0x130]
1000afdb8:     	ldr	x25, [sp, #0x120]
1000afdbc:     	ldr	w1, [sp, #0xec]
1000afdc0:     	ldr	x22, [sp, #0xd8]
1000afdc4:     	ldp	x9, x10, [sp, #0x90]
1000afdc8:     	ldr	x8, [sp, #0x68]
1000afdcc:     	cmp	x10, x8
1000afdd0:     	mov	x8, x10
1000afdd4:     	ldr	x5, [sp, #0x160]
1000afdd8:     	ldr	x17, [sp, #0x140]
1000afddc:     	ldr	w15, [sp, #0x158]
1000afde0:     	b.ne	0x1000ad06c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x13ac>
1000afde4:     	ldr	x0, [x4, #0x120]
1000afde8:     	ldr	w16, [sp, #0x14c]
1000afdec:     	ldr	x6, [sp, #0x188]
1000afdf0:     	ldr	x23, [sp, #0x118]
1000afdf4:     	mov	x21, x16
1000afdf8:     	mov	w8, #0x100000           ; =1048576
1000afdfc:     	ldr	w9, [x0, x8]
1000afe00:     	str	wzr, [x0, x8]
1000afe04:     	ldr	w8, [x0]
1000afe08:     	add	w8, w8, w9
1000afe0c:     	str	w8, [x0]
1000afe10:     	mov	x22, x4
1000afe14:     	ldp	x3, x4, [x4, #0xf8]
1000afe18:     	mov	x1, x23
1000afe1c:     	mov	x2, x25
1000afe20:     	mov	w7, #0x1                ; =1
1000afe24:     	mov	x24, x6
1000afe28:     	mov	x23, x5
1000afe2c:     	tbz	w17, #0x0, 0x1000afee0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4220>
1000afe30:     	bl	0x1001b40c8 <__RNvCs5AkjwWVj6GJ_10sofel_simd16sweep_deltas_4x4>
1000afe34:     	b	0x1000afee4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4224>
1000afe38:     	ldr	x0, [x4, #0x120]
1000afe3c:     	mov	w8, #0x100000           ; =1048576
1000afe40:     	str	wzr, [x0, x8]
1000afe44:     	ldr	x8, [sp, #0x118]
1000afe48:     	lsl	x1, x8, #2
1000afe4c:     	mov	x23, x4
1000afe50:     	mov	x20, x2
1000afe54:     	mov	x19, x5
1000afe58:     	mov	x26, x17
1000afe5c:     	mov	x27, x30
1000afe60:     	mov	x28, x3
1000afe64:     	mov	x21, x15
1000afe68:     	mov	x25, x7
1000afe6c:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000afe70:     	mov	x7, x25
1000afe74:     	mov	x15, x21
1000afe78:     	mov	x3, x28
1000afe7c:     	mov	x30, x27
1000afe80:     	mov	x17, x26
1000afe84:     	mov	x5, x19
1000afe88:     	ldr	x19, [sp, #0x168]
1000afe8c:     	mov	x2, x20
1000afe90:     	ldr	x20, [sp, #0x178]
1000afe94:     	mov	x4, x23
1000afe98:     	ldr	w16, [sp, #0x14c]
1000afe9c:     	ldp	x26, x21, [sp, #0x100]
1000afea0:     	ldr	x6, [sp, #0x188]
1000afea4:     	b	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000afea8:     	stp	x0, x1, [sp, #0x1d0]
1000afeac:     	cbz	x0, 0x1000aff08 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4248>
1000afeb0:     	add	x0, sp, #0x1d0
1000afeb4:     	bl	0x100112de4 <__RINvNtCsaHfKWZq67oM_4core3ptr9drop_glueINtNtB4_6result6ResultINtNtCsknDr5v74dwp_5alloc5boxed3BoxAlj40001_EIBY_SlEEECs1usXKMDjFOw_12sofel_raster>
1000afeb8:     	mov	x4, x26
1000afebc:     	mov	x2, x25
1000afec0:     	mov	x16, x21
1000afec4:     	mov	x5, x23
1000afec8:     	mov	x17, x27
1000afecc:     	mov	x30, x28
1000afed0:     	ldr	w3, [sp, #0xd4]
1000afed4:     	ldr	w15, [sp, #0x158]
1000afed8:     	sub	x7, x19, x22
1000afedc:     	b	0x1000afe9c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x41dc>
1000afee0:     	bl	0x1001b3f3c <__RNvCs5AkjwWVj6GJ_10sofel_simd12sweep_deltas>
1000afee4:     	ldp	x8, x9, [x22, #0xf8]
1000afee8:     	ldr	x10, [sp, #0xe0]
1000afeec:     	cmp	x10, x9
1000afef0:     	csel	x9, xzr, x10, hi
1000afef4:     	csinc	x8, x8, xzr, ls
1000afef8:     	stp	x8, x9, [x20]
1000afefc:     	stp	w21, w19, [x20, #0x10]
1000aff00:     	stp	w23, w24, [x20, #0x18]
1000aff04:     	b	0x1000abffc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x33c>
1000aff08:     	mov	x4, x26
1000aff0c:     	str	x1, [x26, #0x120]
1000aff10:     	mov	x0, x1
1000aff14:     	mov	x2, x25
1000aff18:     	mov	x16, x21
1000aff1c:     	mov	x5, x23
1000aff20:     	mov	x17, x27
1000aff24:     	mov	x30, x28
1000aff28:     	ldr	w3, [sp, #0xd4]
1000aff2c:     	ldr	w15, [sp, #0x158]
1000aff30:     	sub	x7, x19, x22
1000aff34:     	ldp	x26, x21, [sp, #0x100]
1000aff38:     	ldr	w27, [sp, #0x12c]
1000aff3c:     	ldr	w28, [sp, #0x130]
1000aff40:     	ldp	x23, x25, [sp, #0x118]
1000aff44:     	ldr	x6, [sp, #0x188]
1000aff48:     	cbnz	x1, 0x1000acf80 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x12c0>
1000aff4c:     	b	0x1000abe2c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x16c>
1000aff50:     	mov	w27, #0x7fffffff        ; =2147483647
1000aff54:     	b	0x1000abd70 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0xb0>
1000aff58:     	mov	w8, #0x7fffffff         ; =2147483647
1000aff5c:     	str	x8, [sp, #0x1c8]
1000aff60:     	cmp	w3, #0x3e
1000aff64:     	b.hi	0x1000ac5c8 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x908>
1000aff68:     	cmp	x6, x19
1000aff6c:     	mov	w8, #-0x80000000        ; =-2147483648
1000aff70:     	cinv	w8, w8, ge
1000aff74:     	str	w8, [sp, #0x1c4]
1000aff78:     	ldp	x10, x9, [sp, #0x1a8]
1000aff7c:     	cbnz	x24, 0x1000ac5d0 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x910>
1000aff80:     	ldr	q2, [sp, #0x210]
1000aff84:     	ldp	q0, q1, [sp, #0x1d0]
1000aff88:     	stp	q0, q1, [x29, #-0xd0]
1000aff8c:     	ldp	q1, q0, [sp, #0x1f0]
1000aff90:     	stp	q0, q2, [x29, #-0xa0]
1000aff94:     	stur	q1, [x29, #-0xb0]
1000aff98:     	ldur	x22, [x29, #-0x98]
1000aff9c:     	stur	xzr, [x29, #-0x98]
1000affa0:     	cbz	x22, 0x1000b0068 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x43a8>
1000affa4:     	ldp	w20, w21, [x29, #-0x88]
1000affa8:     	ldurb	w19, [x29, #-0xc9]
1000affac:     	cmp	w19, #0x0
1000affb0:     	mov	w8, #0x4                ; =4
1000affb4:     	csinc	w23, w8, wzr, ne
1000affb8:     	ldurb	w8, [x29, #-0xc8]
1000affbc:     	cmp	w8, #0x2
1000affc0:     	b.eq	0x1000b007c <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x43bc>
1000affc4:     	cmp	w8, #0x1
1000affc8:     	b.ne	0x1000b0114 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4454>
1000affcc:     	ldp	x24, x25, [x29, #-0xc0]
1000affd0:     	ldrb	w8, [x22, #0x130]
1000affd4:     	tbz	w8, #0x0, 0x1000b00ec <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x442c>
1000affd8:     	mov	w8, #0x1                ; =1
1000affdc:     	stp	xzr, x8, [x29, #-0x80]
1000affe0:     	stur	xzr, [x29, #-0x70]
1000affe4:     	ldurb	w7, [x29, #-0xca]
1000affe8:     	sub	x8, x29, #0x80
1000affec:     	str	x8, [sp]
1000afff0:     	mov	x0, x22
1000afff4:     	mov	x1, #0x0                ; =0
1000afff8:     	mov	x2, x25
1000afffc:     	mov	x3, x24
1000b0000:     	mov	x4, x23
1000b0004:     	mov	x5, x20
1000b0008:     	mov	x6, x21
1000b000c:     	bl	0x10010eef0 <__RNvMs5_Cs1usXKMDjFOw_12sofel_rasterNtB5_10Rasterizer10sweep_full>
1000b0010:     	ldp	x0, x9, [x22, #0x20]
1000b0014:     	umulh	x8, x24, x25
1000b0018:     	cmp	xzr, x8
1000b001c:     	b.ne	0x1000b03dc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x471c>
1000b0020:     	mul	x8, x24, x25
1000b0024:     	sub	x10, x8, #0x1
1000b0028:     	cmp	x10, x9
1000b002c:     	b.hs	0x1000b0038 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4378>
1000b0030:     	lsl	x1, x8, #3
1000b0034:     	bl	0x100351794 <dyld_stub_binder+0x100351794>
1000b0038:     	ldur	x8, [x29, #-0x80]
1000b003c:     	cbz	x8, 0x1000b0114 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4454>
1000b0040:     	ldur	x0, [x29, #-0x78]
1000b0044:     	adrp	x8, 0x10041d000 <__hb_Null_hb_unicode_funcs_t+0x48>
1000b0048:     	ldrb	w8, [x8, #0x769]
1000b004c:     	cbz	w8, 0x1000b0060 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x43a0>
1000b0050:     	adrp	x8, 0x10041d000 <__hb_Null_hb_unicode_funcs_t+0x48>
1000b0054:     	add	x8, x8, #0x780
1000b0058:     	mov	w9, #0x1                ; =1
1000b005c:     	ldadd	x9, x8, [x8]
1000b0060:     	bl	0x100351878 <dyld_stub_binder+0x100351878>
1000b0064:     	b	0x1000b0114 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4454>
1000b0068:     	mov	w20, #0x0               ; =0
1000b006c:     	mov	w21, #0x0               ; =0
1000b0070:     	mov	x8, #0x0                ; =0
1000b0074:     	mov	w9, #0x1                ; =1
1000b0078:     	b	0x1000b0118 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4458>
1000b007c:     	ldur	x25, [x29, #-0xc0]
1000b0080:     	ldur	x26, [x29, #-0xa8]
1000b0084:     	ldur	w24, [x29, #-0xc4]
1000b0088:     	mov	x0, x22
1000b008c:     	bl	0x10010af44 <__RNvMs5_Cs1usXKMDjFOw_12sofel_rasterNtB5_10Rasterizer19finish_bucket_edges>
1000b0090:     	udiv	x8, x25, x26
1000b0094:     	msub	x9, x8, x26, x25
1000b0098:     	cmp	x9, #0x0
1000b009c:     	cinc	x3, x8, ne
1000b00a0:     	cmp	x26, #0x3
1000b00a4:     	csel	w4, wzr, w19, ls
1000b00a8:     	cmp	w19, #0x0
1000b00ac:     	mov	w8, #0x2                ; =2
1000b00b0:     	csel	x8, x8, xzr, ne
1000b00b4:     	lsl	x8, x20, x8
1000b00b8:     	add	x9, x8, #0x40
1000b00bc:     	lsr	x7, x9, #6
1000b00c0:     	ldurb	w9, [x29, #-0xca]
1000b00c4:     	strb	w9, [sp, #0x18]
1000b00c8:     	add	x6, x8, #0x1
1000b00cc:     	stp	x20, x21, [sp, #0x8]
1000b00d0:     	str	w23, [sp]
1000b00d4:     	mov	x0, x22
1000b00d8:     	mov	x1, x25
1000b00dc:     	mov	x2, x26
1000b00e0:     	mov	x5, x24
1000b00e4:     	bl	0x10010b0d4 <__RNvMs5_Cs1usXKMDjFOw_12sofel_rasterNtB5_10Rasterizer16sweep_multi_band>
1000b00e8:     	b	0x1000b0114 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4454>
1000b00ec:     	cmp	x25, #0x3
1000b00f0:     	csel	w4, wzr, w19, ls
1000b00f4:     	ldurb	w7, [x29, #-0xca]
1000b00f8:     	mov	x0, x22
1000b00fc:     	mov	x1, #0x0                ; =0
1000b0100:     	mov	x2, x24
1000b0104:     	mov	x3, x23
1000b0108:     	mov	x5, x20
1000b010c:     	mov	x6, x21
1000b0110:     	bl	0x10010bc80 <__RINvMs5_Cs1usXKMDjFOw_12sofel_rasterNtB6_10Rasterizer13sweep_touchedKb1_EB6_>
1000b0114:     	ldp	x9, x8, [x22, #0xf8]
1000b0118:     	ldur	d0, [x29, #-0x90]
1000b011c:     	ldr	x10, [sp, #0x178]
1000b0120:     	str	d0, [x10, #0x10]
1000b0124:     	stp	w20, w21, [x10, #0x18]
1000b0128:     	stp	x9, x8, [x10]
1000b012c:     	b	0x1000abffc <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x33c>
1000b0130:     	add	x0, x4, #0xf0
1000b0134:     	mov	x1, #0x0                ; =0
1000b0138:     	str	x2, [sp, #0x58]
1000b013c:     	mov	x2, x13
1000b0140:     	str	w3, [sp, #0xd4]
1000b0144:     	mov	w3, #0x1                ; =1
1000b0148:     	str	x4, [sp, #0x138]
1000b014c:     	mov	w4, #0x1                ; =1
1000b0150:     	mov	x21, x16
1000b0154:     	mov	x26, x19
1000b0158:     	mov	x19, x5
1000b015c:     	str	x6, [sp, #0x188]
1000b0160:     	mov	x23, x17
1000b0164:     	mov	x27, x30
1000b0168:     	mov	x28, x15
1000b016c:     	mov	x22, x7
1000b0170:     	mov	x25, x13
1000b0174:     	bl	0x1002d02e8 <__RINvNvMs5_NtCsknDr5v74dwp_5alloc7raw_vecINtB8_11RawVecInnerpE7reserve21do_reserve_and_handleNtNtBa_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000b0178:     	mov	x13, x25
1000b017c:     	mov	x7, x22
1000b0180:     	mov	x15, x28
1000b0184:     	ldr	w3, [sp, #0xd4]
1000b0188:     	mov	x30, x27
1000b018c:     	mov	x17, x23
1000b0190:     	ldr	x6, [sp, #0x188]
1000b0194:     	mov	x5, x19
1000b0198:     	mov	x19, x26
1000b019c:     	mov	x16, x21
1000b01a0:     	ldr	x2, [sp, #0x58]
1000b01a4:     	ldr	x4, [sp, #0x138]
1000b01a8:     	ldp	x26, x25, [x4, #0xf8]
1000b01ac:     	add	x8, x26, x25
1000b01b0:     	subs	x22, x13, #0x1
1000b01b4:     	b.ne	0x1000abeb4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x1f4>
1000b01b8:     	b	0x1000abf24 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x264>
1000b01bc:     	add	x0, x4, #0xc0
1000b01c0:     	mov	x1, #0x0                ; =0
1000b01c4:     	mov	x2, x23
1000b01c8:     	mov	w3, #0x8                ; =8
1000b01cc:     	mov	x20, x4
1000b01d0:     	mov	w4, #0x8                ; =8
1000b01d4:     	bl	0x1002d02e8 <__RINvNvMs5_NtCsknDr5v74dwp_5alloc7raw_vecINtB8_11RawVecInnerpE7reserve21do_reserve_and_handleNtNtBa_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000b01d8:     	mov	x4, x20
1000b01dc:     	ldr	x27, [x20, #0xd0]
1000b01e0:     	b	0x1000ac230 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x570>
1000b01e4:     	add	x0, x4, #0x48
1000b01e8:     	mov	x1, #0x0                ; =0
1000b01ec:     	str	x2, [sp, #0x58]
1000b01f0:     	mov	x2, x23
1000b01f4:     	str	w3, [sp, #0xd4]
1000b01f8:     	mov	w3, #0x8                ; =8
1000b01fc:     	mov	x27, x4
1000b0200:     	mov	w4, #0x8                ; =8
1000b0204:     	mov	x21, x16
1000b0208:     	mov	x26, x19
1000b020c:     	mov	x19, x5
1000b0210:     	mov	x28, x17
1000b0214:     	mov	x24, x30
1000b0218:     	mov	x25, x12
1000b021c:     	bl	0x1002d02e8 <__RINvNvMs5_NtCsknDr5v74dwp_5alloc7raw_vecINtB8_11RawVecInnerpE7reserve21do_reserve_and_handleNtNtBa_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000b0220:     	mov	x12, x25
1000b0224:     	ldr	x1, [sp, #0x150]
1000b0228:     	ldr	w3, [sp, #0xd4]
1000b022c:     	mov	x30, x24
1000b0230:     	mov	x17, x28
1000b0234:     	mov	x5, x19
1000b0238:     	mov	x19, x26
1000b023c:     	mov	x16, x21
1000b0240:     	ldr	x2, [sp, #0x58]
1000b0244:     	mov	x4, x27
1000b0248:     	ldr	x24, [x27, #0x58]
1000b024c:     	ldr	x27, [x27, #0x50]
1000b0250:     	add	x0, x27, x24, lsl #3
1000b0254:     	cmp	x23, #0x2
1000b0258:     	b.hs	0x1000ac460 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x7a0>
1000b025c:     	b	0x1000ac4c4 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x804>
1000b0260:     	add	x0, x4, #0x60
1000b0264:     	mov	x1, #0x0                ; =0
1000b0268:     	str	x2, [sp, #0x58]
1000b026c:     	mov	x2, x13
1000b0270:     	str	w3, [sp, #0xd4]
1000b0274:     	mov	w3, #0x2                ; =2
1000b0278:     	str	x4, [sp, #0x138]
1000b027c:     	mov	w4, #0x2                ; =2
1000b0280:     	str	w16, [sp, #0x14c]
1000b0284:     	str	x19, [sp, #0x168]
1000b0288:     	mov	x19, x5
1000b028c:     	mov	x23, x17
1000b0290:     	mov	x24, x30
1000b0294:     	mov	x26, x15
1000b0298:     	mov	x27, x11
1000b029c:     	mov	x21, x13
1000b02a0:     	bl	0x1002d02e8 <__RINvNvMs5_NtCsknDr5v74dwp_5alloc7raw_vecINtB8_11RawVecInnerpE7reserve21do_reserve_and_handleNtNtBa_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000b02a4:     	mov	x13, x21
1000b02a8:     	mov	x11, x27
1000b02ac:     	ldr	x1, [sp, #0x150]
1000b02b0:     	mov	x15, x26
1000b02b4:     	ldr	w3, [sp, #0xd4]
1000b02b8:     	mov	x30, x24
1000b02bc:     	mov	x17, x23
1000b02c0:     	mov	x5, x19
1000b02c4:     	ldr	x19, [sp, #0x168]
1000b02c8:     	ldr	w16, [sp, #0x14c]
1000b02cc:     	ldr	x2, [sp, #0x58]
1000b02d0:     	ldr	x4, [sp, #0x138]
1000b02d4:     	ldp	x27, x24, [x4, #0x68]
1000b02d8:     	add	x0, x27, x24, lsl #1
1000b02dc:     	cmp	x21, #0x1
1000b02e0:     	b.ne	0x1000ac098 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x3d8>
1000b02e4:     	b	0x1000ac108 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x448>
1000b02e8:     	add	x0, x4, #0x18
1000b02ec:     	mov	x1, x23
1000b02f0:     	str	x2, [sp, #0x58]
1000b02f4:     	mov	x2, x24
1000b02f8:     	str	w3, [sp, #0xd4]
1000b02fc:     	mov	w3, #0x4                ; =4
1000b0300:     	mov	x27, x4
1000b0304:     	mov	w4, #0x8                ; =8
1000b0308:     	mov	x21, x16
1000b030c:     	mov	x26, x19
1000b0310:     	mov	x19, x5
1000b0314:     	mov	x28, x17
1000b0318:     	mov	x23, x30
1000b031c:     	mov	x25, x12
1000b0320:     	bl	0x1002d02e8 <__RINvNvMs5_NtCsknDr5v74dwp_5alloc7raw_vecINtB8_11RawVecInnerpE7reserve21do_reserve_and_handleNtNtBa_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000b0324:     	mov	x12, x25
1000b0328:     	ldr	x1, [sp, #0x150]
1000b032c:     	ldr	w3, [sp, #0xd4]
1000b0330:     	mov	x30, x23
1000b0334:     	mov	x17, x28
1000b0338:     	mov	x5, x19
1000b033c:     	mov	x19, x26
1000b0340:     	mov	x16, x21
1000b0344:     	ldr	x2, [sp, #0x58]
1000b0348:     	mov	x4, x27
1000b034c:     	ldr	x23, [x27, #0x28]
1000b0350:     	ldr	x27, [x27, #0x20]
1000b0354:     	add	x0, x27, x23, lsl #3
1000b0358:     	cmp	x24, #0x2
1000b035c:     	b.hs	0x1000ac324 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x664>
1000b0360:     	b	0x1000ac388 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x6c8>
1000b0364:     	add	x0, x4, #0x78
1000b0368:     	mov	x1, x23
1000b036c:     	str	x2, [sp, #0x58]
1000b0370:     	mov	x2, x24
1000b0374:     	str	w3, [sp, #0xd4]
1000b0378:     	mov	w3, #0x2                ; =2
1000b037c:     	stp	x11, x4, [sp, #0x130]
1000b0380:     	mov	w4, #0x2                ; =2
1000b0384:     	mov	x21, x16
1000b0388:     	str	x19, [sp, #0x168]
1000b038c:     	mov	x19, x5
1000b0390:     	mov	x23, x17
1000b0394:     	mov	x26, x30
1000b0398:     	mov	x27, x15
1000b039c:     	bl	0x1002d02e8 <__RINvNvMs5_NtCsknDr5v74dwp_5alloc7raw_vecINtB8_11RawVecInnerpE7reserve21do_reserve_and_handleNtNtBa_5alloc6GlobalECs1usXKMDjFOw_12sofel_raster>
1000b03a0:     	ldp	x11, x4, [sp, #0x130]
1000b03a4:     	ldr	x1, [sp, #0x150]
1000b03a8:     	mov	x15, x27
1000b03ac:     	ldr	w3, [sp, #0xd4]
1000b03b0:     	mov	x30, x26
1000b03b4:     	mov	x17, x23
1000b03b8:     	mov	x5, x19
1000b03bc:     	ldr	x19, [sp, #0x168]
1000b03c0:     	mov	x16, x21
1000b03c4:     	ldr	x2, [sp, #0x58]
1000b03c8:     	ldp	x27, x23, [x4, #0x80]
1000b03cc:     	add	x0, x27, x23, lsl #1
1000b03d0:     	cmp	x24, #0x2
1000b03d4:     	b.hs	0x1000ac144 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x484>
1000b03d8:     	b	0x1000ac1ac <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4ec>
1000b03dc:     	cmn	x9, #0x1
1000b03e0:     	b.ne	0x1000b0038 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4378>
1000b03e4:     	mov	x8, #-0x1               ; =-1
1000b03e8:     	b	0x1000b0030 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4370>
1000b03ec:     	mov	x19, x0
1000b03f0:     	ldur	x8, [x29, #-0x80]
1000b03f4:     	cbz	x8, 0x1000b0430 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4770>
1000b03f8:     	ldur	x0, [x29, #-0x78]
1000b03fc:     	adrp	x8, 0x10041d000 <__hb_Null_hb_unicode_funcs_t+0x48>
1000b0400:     	ldrb	w8, [x8, #0x769]
1000b0404:     	cbz	w8, 0x1000b0418 <__RNvCs3rycKCjCbam_18sofel_glyph_render13render_loaded+0x4758>
1000b0408:     	adrp	x8, 0x10041d000 <__hb_Null_hb_unicode_funcs_t+0x48>
1000b040c:     	add	x8, x8, #0x780
1000b0410:     	mov	w9, #0x1                ; =1
1000b0414:     	ldadd	x9, x8, [x8]
1000b0418:     	bl	0x100351878 <dyld_stub_binder+0x100351878>
1000b041c:     	sub	x0, x29, #0xd0
1000b0420:     	bl	0x1001148a4 <__RINvNtCsaHfKWZq67oM_4core3ptr9drop_glueNtCs1usXKMDjFOw_12sofel_raster9DirectPenEBD_>
1000b0424:     	mov	x0, x19
1000b0428:     	bl	0x1003516e0 <dyld_stub_binder+0x1003516e0>
1000b042c:     	mov	x19, x0
1000b0430:     	sub	x0, x29, #0xd0
1000b0434:     	bl	0x1001148a4 <__RINvNtCsaHfKWZq67oM_4core3ptr9drop_glueNtCs1usXKMDjFOw_12sofel_raster9DirectPenEBD_>
1000b0438:     	mov	x0, x19
1000b043c:     	bl	0x1003516e0 <dyld_stub_binder+0x1003516e0>
1000b0440:     	mov	x19, x0
1000b0444:     	add	x0, sp, #0x1d0
1000b0448:     	bl	0x100116524 <__RNvXs7_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtNtCsaHfKWZq67oM_4core3ops4drop4Drop4drop>
1000b044c:     	mov	x0, x19
1000b0450:     	bl	0x1003516e0 <dyld_stub_binder+0x1003516e0>
1000b0454:     	mov	x19, x0
1000b0458:     	add	x0, sp, #0x1d0
1000b045c:     	bl	0x100116524 <__RNvXs7_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtNtCsaHfKWZq67oM_4core3ops4drop4Drop4drop>
1000b0460:     	mov	x0, x19
1000b0464:     	bl	0x1003516e0 <dyld_stub_binder+0x1003516e0>
1000b0468:     	mov	x19, x0
1000b046c:     	add	x0, sp, #0x1d0
1000b0470:     	bl	0x100116524 <__RNvXs7_Cs1usXKMDjFOw_12sofel_rasterNtB5_9DirectPenNtNtNtCsaHfKWZq67oM_4core3ops4drop4Drop4drop>
1000b0474:     	mov	x0, x19
1000b0478:     	bl	0x1003516e0 <dyld_stub_binder+0x1003516e0>
