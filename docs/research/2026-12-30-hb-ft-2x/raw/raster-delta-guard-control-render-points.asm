
.worktrees/hb-ft-2x-ft-batched/target/ft-batched-control/release/sofel-diverse-char-research:	file format mach-o arm64

Disassembly of section __TEXT,__text:

000000010010f500 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points>:
10010f500:     	sub	sp, sp, #0x1e0
10010f504:     	stp	d13, d12, [sp, #0x150]
10010f508:     	stp	d11, d10, [sp, #0x160]
10010f50c:     	stp	d9, d8, [sp, #0x170]
10010f510:     	stp	x28, x27, [sp, #0x180]
10010f514:     	stp	x26, x25, [sp, #0x190]
10010f518:     	stp	x24, x23, [sp, #0x1a0]
10010f51c:     	stp	x22, x21, [sp, #0x1b0]
10010f520:     	stp	x20, x19, [sp, #0x1c0]
10010f524:     	stp	x29, x30, [sp, #0x1d0]
10010f528:     	add	x29, sp, #0x1d0
10010f52c:     	ldr	w19, [x5, #0x8]
10010f530:     	and	x24, x6, #0x100000000000000
10010f534:     	lsr	x9, x24, #55
10010f538:     	lsl	x10, x19, x9
10010f53c:     	cmp	x10, #0x400
10010f540:     	mov	w8, #0x0                ; =0
10010f544:     	ccmp	x19, #0x0, #0x4, ls
10010f548:     	b.eq	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f54c:     	mov	w11, #-0x40000001       ; =-1073741825
10010f550:     	mov	w12, #0x7fffffff        ; =2147483647
10010f554:     	add	w11, w2, w11
10010f558:     	cmp	w11, w12
10010f55c:     	b.lo	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f560:     	ldr	w23, [x5, #0xc]
10010f564:     	cbz	w23, 0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f568:     	add	w10, w10, #0x9
10010f56c:     	and	x25, x10, #0xff8
10010f570:     	lsl	x9, x23, x9
10010f574:     	madd	x15, x25, x9, x25
10010f578:     	cmp	x15, #0x40, lsl #12     ; =0x40000
10010f57c:     	b.hi	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f580:     	ldrb	w9, [x0, #0x130]
10010f584:     	tbnz	w9, #0x0, 0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f588:     	mov	w8, #-0x40000001        ; =-1073741825
10010f58c:     	add	w8, w3, w8
10010f590:     	ldr	x9, [x0, #0x128]
10010f594:     	cmp	x9, #0x2, lsl #12       ; =0x2000
10010f598:     	mov	w9, #0x7fffffff         ; =2147483647
10010f59c:     	ccmp	w8, w9, #0x0, hs
10010f5a0:     	b.hs	0x10010f5d8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd8>
10010f5a4:     	mov	w8, #0x0                ; =0
10010f5a8:     	mov	x0, x8
10010f5ac:     	ldp	x29, x30, [sp, #0x1d0]
10010f5b0:     	ldp	x20, x19, [sp, #0x1c0]
10010f5b4:     	ldp	x22, x21, [sp, #0x1b0]
10010f5b8:     	ldp	x24, x23, [sp, #0x1a0]
10010f5bc:     	ldp	x26, x25, [sp, #0x190]
10010f5c0:     	ldp	x28, x27, [sp, #0x180]
10010f5c4:     	ldp	d9, d8, [sp, #0x170]
10010f5c8:     	ldp	d11, d10, [sp, #0x160]
10010f5cc:     	ldp	d13, d12, [sp, #0x150]
10010f5d0:     	add	sp, sp, #0x1e0
10010f5d4:     	ret
10010f5d8:     	mov	w8, #0x0                ; =0
10010f5dc:     	ldrsw	x9, [x5, #0x4]
10010f5e0:     	mov	w10, #0xffffff          ; =16777215
10010f5e4:     	cmp	w9, w10
10010f5e8:     	b.gt	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f5ec:     	mov	x10, #-0x1000000        ; =-16777216
10010f5f0:     	sub	x9, x9, x23
10010f5f4:     	cmp	x9, x10
10010f5f8:     	b.lt	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f5fc:     	orr	w9, w23, w19
10010f600:     	lsr	w9, w9, #16
10010f604:     	cbnz	w9, 0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f608:     	ldrsw	x9, [x5]
10010f60c:     	mov	w10, #-0x1000000        ; =-16777216
10010f610:     	cmp	w9, w10
10010f614:     	b.lt	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f618:     	mov	w10, #0xffffff          ; =16777215
10010f61c:     	add	x9, x9, x19
10010f620:     	cmp	x9, x10
10010f624:     	b.gt	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f628:     	tbz	w6, #0x0, 0x10010f650 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x150>
10010f62c:     	mov	w8, #0x0                ; =0
10010f630:     	lsr	x9, x6, #12
10010f634:     	and	x9, x9, #0xffff0
10010f638:     	cmp	x9, x19
10010f63c:     	b.lo	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f640:     	lsr	x9, x6, #28
10010f644:     	and	x9, x9, #0xffff0
10010f648:     	cmp	x9, x23
10010f64c:     	b.lo	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
10010f650:     	cmp	x24, #0x0
10010f654:     	mov	w8, #0x4                ; =4
10010f658:     	csinc	w10, w8, wzr, ne
10010f65c:     	ldp	x16, x17, [x1]
10010f660:     	cmp	w4, w10
10010f664:     	cset	w12, ne
10010f668:     	cbz	x17, 0x10010f894 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x394>
10010f66c:     	lsl	w8, w19, #6
10010f670:     	lsl	w9, w23, #6
10010f674:     	cmp	x17, #0x4
10010f678:     	b.hs	0x10010f684 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x184>
10010f67c:     	mov	x10, #0x0               ; =0
10010f680:     	b	0x10010f858 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x358>
10010f684:     	dup.4s	v0, w2
10010f688:     	dup.4s	v1, w3
10010f68c:     	dup.4s	v2, w8
10010f690:     	dup.4s	v3, w9
10010f694:     	cmp	x17, #0x20
10010f698:     	b.hs	0x10010f6a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1a4>
10010f69c:     	mov	x10, #0x0               ; =0
10010f6a0:     	b	0x10010f7f8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f8>
10010f6a4:     	cmp	w4, w10
10010f6a8:     	cset	w12, ne
10010f6ac:     	and	x11, x17, #0x1c
10010f6b0:     	and	x10, x17, #0xffffffffffffffe0
10010f6b4:     	movi.2d	v4, #0000000000000000
10010f6b8:     	movi.2d	v5, #0000000000000000
10010f6bc:     	mov.b	v5[0], w12
10010f6c0:     	add	x12, x16, #0x80
10010f6c4:     	and	x13, x17, #0xffffffffffffffe0
10010f6c8:     	sub	x14, x12, #0x80
10010f6cc:     	ld2.4s	{ v6, v7 }, [x14]
10010f6d0:     	sub	x14, x12, #0x60
10010f6d4:     	ld2.4s	{ v16, v17 }, [x14]
10010f6d8:     	sub	x14, x12, #0x40
10010f6dc:     	ld2.4s	{ v18, v19 }, [x14]
10010f6e0:     	sub	x14, x12, #0x20
10010f6e4:     	ld2.4s	{ v20, v21 }, [x14]
10010f6e8:     	mov	x14, x12
10010f6ec:     	ld2.4s	{ v22, v23 }, [x14], #32
10010f6f0:     	ld2.4s	{ v24, v25 }, [x14]
10010f6f4:     	add	x14, x12, #0x40
10010f6f8:     	ld2.4s	{ v26, v27 }, [x14]
10010f6fc:     	add	x14, x12, #0x60
10010f700:     	ld2.4s	{ v28, v29 }, [x14]
10010f704:     	add.4s	v30, v6, v0
10010f708:     	add.4s	v31, v16, v0
10010f70c:     	add.4s	v8, v18, v0
10010f710:     	add.4s	v9, v20, v0
10010f714:     	add.4s	v10, v24, v0
10010f718:     	add.4s	v11, v22, v0
10010f71c:     	add.4s	v12, v26, v0
10010f720:     	add.4s	v13, v28, v0
10010f724:     	add.4s	v6, v7, v1
10010f728:     	add.4s	v7, v17, v1
10010f72c:     	add.4s	v16, v19, v1
10010f730:     	add.4s	v17, v21, v1
10010f734:     	add.4s	v18, v25, v1
10010f738:     	add.4s	v19, v23, v1
10010f73c:     	add.4s	v20, v27, v1
10010f740:     	add.4s	v21, v29, v1
10010f744:     	cmhi.4s	v22, v9, v2
10010f748:     	cmhi.4s	v23, v8, v2
10010f74c:     	uzp1.8h	v22, v23, v22
10010f750:     	cmhi.4s	v23, v31, v2
10010f754:     	cmhi.4s	v24, v30, v2
10010f758:     	uzp1.8h	v23, v24, v23
10010f75c:     	uzp1.16b	v22, v23, v22
10010f760:     	cmhi.4s	v23, v13, v2
10010f764:     	cmhi.4s	v24, v12, v2
10010f768:     	uzp1.8h	v23, v24, v23
10010f76c:     	cmhi.4s	v24, v11, v2
10010f770:     	cmhi.4s	v25, v10, v2
10010f774:     	uzp1.8h	v24, v24, v25
10010f778:     	uzp1.16b	v23, v24, v23
10010f77c:     	orr.16b	v5, v5, v22
10010f780:     	orr.16b	v4, v4, v23
10010f784:     	cmhi.4s	v17, v17, v3
10010f788:     	cmhi.4s	v16, v16, v3
10010f78c:     	uzp1.8h	v16, v16, v17
10010f790:     	cmhi.4s	v7, v7, v3
10010f794:     	cmhi.4s	v6, v6, v3
10010f798:     	uzp1.8h	v6, v6, v7
10010f79c:     	uzp1.16b	v6, v6, v16
10010f7a0:     	cmhi.4s	v7, v21, v3
10010f7a4:     	cmhi.4s	v16, v20, v3
10010f7a8:     	uzp1.8h	v7, v16, v7
10010f7ac:     	cmhi.4s	v16, v19, v3
10010f7b0:     	cmhi.4s	v17, v18, v3
10010f7b4:     	uzp1.8h	v16, v16, v17
10010f7b8:     	uzp1.16b	v7, v16, v7
10010f7bc:     	orr.16b	v5, v5, v6
10010f7c0:     	orr.16b	v4, v4, v7
10010f7c4:     	add	x12, x12, #0x100
10010f7c8:     	subs	x13, x13, #0x20
10010f7cc:     	b.ne	0x10010f6c8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1c8>
10010f7d0:     	orr.16b	v4, v4, v5
10010f7d4:     	shl.16b	v4, v4, #0x7
10010f7d8:     	cmlt.16b	v4, v4, #0
10010f7dc:     	addp.2d	d4, v4
10010f7e0:     	fmov	x12, d4
10010f7e4:     	cmp	x12, #0x0
10010f7e8:     	cset	w12, ne
10010f7ec:     	cmp	x17, x10
10010f7f0:     	b.eq	0x10010f894 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x394>
10010f7f4:     	cbz	x11, 0x10010f858 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x358>
10010f7f8:     	mov	x13, x10
10010f7fc:     	and	x10, x17, #0xfffffffffffffffc
10010f800:     	movi.2d	v4, #0000000000000000
10010f804:     	mov.h	v4[0], w12
10010f808:     	sub	x11, x13, x10
10010f80c:     	add	x12, x16, x13, lsl #3
10010f810:     	ld2.4s	{ v5, v6 }, [x12], #32
10010f814:     	add.4s	v7, v5, v0
10010f818:     	add.4s	v5, v6, v1
10010f81c:     	cmhi.4s	v6, v7, v2
10010f820:     	xtn.4h	v6, v6
10010f824:     	orr.8b	v4, v4, v6
10010f828:     	cmhi.4s	v5, v5, v3
10010f82c:     	xtn.4h	v5, v5
10010f830:     	orr.8b	v4, v4, v5
10010f834:     	adds	x11, x11, #0x4
10010f838:     	b.ne	0x10010f810 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x310>
10010f83c:     	shl.4h	v0, v4, #0xf
10010f840:     	cmlt.4h	v0, v0, #0
10010f844:     	fmov	x11, d0
10010f848:     	cmp	x11, #0x0
10010f84c:     	cset	w12, ne
10010f850:     	cmp	x17, x10
10010f854:     	b.eq	0x10010f894 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x394>
10010f858:     	sub	x11, x17, x10
10010f85c:     	add	x10, x16, x10, lsl #3
10010f860:     	add	x10, x10, #0x4
10010f864:     	ldp	w13, w14, [x10, #-0x4]
10010f868:     	add	w13, w13, w2
10010f86c:     	cmp	w13, w8
10010f870:     	cset	w13, hi
10010f874:     	orr	w12, w12, w13
10010f878:     	add	w13, w14, w3
10010f87c:     	cmp	w13, w9
10010f880:     	cset	w13, hi
10010f884:     	orr	w12, w12, w13
10010f888:     	add	x10, x10, #0x8
10010f88c:     	subs	x11, x11, #0x1
10010f890:     	b.ne	0x10010f864 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x364>
10010f894:     	tbnz	w12, #0x0, 0x10010f5a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa4>
10010f898:     	ldr	x8, [x0, #0x120]
10010f89c:     	stp	w3, w4, [x29, #-0xb8]
10010f8a0:     	stur	w2, [x29, #-0xc4]
10010f8a4:     	cbnz	x8, 0x10010f900 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x400>
10010f8a8:     	mov	x28, x17
10010f8ac:     	mov	x27, x16
10010f8b0:     	mov	x26, x15
10010f8b4:     	mov	x20, x1
10010f8b8:     	mov	x22, x0
10010f8bc:     	mov	x21, x6
10010f8c0:     	sub	x0, x29, #0xa0
10010f8c4:     	bl	0x10011311c <__RINvXs_NtNtCsknDr5v74dwp_5alloc3vec14spec_from_elemlNtB5_12SpecFromElem9from_elemNtNtB9_5alloc6GlobalECscJWRNQwFoZD_12sofel_raster>
10010f8c8:     	sub	x0, x29, #0xa0
10010f8cc:     	bl	0x10011319c <__RNvMs_NtCsknDr5v74dwp_5alloc3vecINtB4_3VeclE16into_boxed_sliceCscJWRNQwFoZD_12sofel_raster>
10010f8d0:     	mov	x8, x0
10010f8d4:     	cmp	x1, #0x40, lsl #12      ; =0x40000
10010f8d8:     	b.ne	0x100113080 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b80>
10010f8dc:     	mov	x0, x22
10010f8e0:     	str	x8, [x22, #0x120]
10010f8e4:     	mov	x6, x21
10010f8e8:     	ldp	w3, w4, [x29, #-0xb8]
10010f8ec:     	ldur	w2, [x29, #-0xc4]
10010f8f0:     	mov	x1, x20
10010f8f4:     	mov	x15, x26
10010f8f8:     	mov	x16, x27
10010f8fc:     	mov	x17, x28
10010f900:     	stur	x15, [x29, #-0xd0]
10010f904:     	umaddl	x9, w23, w19, x25
10010f908:     	ldr	x10, [x0, #0x100]
10010f90c:     	cmp	x10, x9
10010f910:     	b.hs	0x10010f954 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x454>
10010f914:     	mov	x21, x0
10010f918:     	add	x0, x0, #0xf0
10010f91c:     	mov	x20, x1
10010f920:     	mov	x1, x9
10010f924:     	mov	x22, x6
10010f928:     	mov	x26, x16
10010f92c:     	mov	x27, x17
10010f930:     	bl	0x1001076f8 <__RNvMs1_NtCsknDr5v74dwp_5alloc3vecINtB5_3VechE6resizeCscJWRNQwFoZD_12sofel_raster>
10010f934:     	mov	x17, x27
10010f938:     	mov	x16, x26
10010f93c:     	mov	x1, x20
10010f940:     	ldur	w2, [x29, #-0xc4]
10010f944:     	ldp	w3, w4, [x29, #-0xb8]
10010f948:     	mov	x0, x21
10010f94c:     	mov	x6, x22
10010f950:     	ldr	x8, [x21, #0x120]
10010f954:     	stp	x8, x25, [x29, #-0xa0]
10010f958:     	stur	xzr, [x29, #-0x90]
10010f95c:     	ldr	x10, [x1, #0x28]
10010f960:     	cbz	x10, 0x1001130d4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3bd4>
10010f964:     	stp	x6, x24, [sp, #0x48]
10010f968:     	stp	x23, x19, [sp, #0x58]
10010f96c:     	mov	x9, #0x0                ; =0
10010f970:     	ldp	x11, x8, [x1, #0x18]
10010f974:     	add	x10, x8, x10, lsl #3
10010f978:     	stp	x10, x17, [sp, #0x78]
10010f97c:     	ldr	x10, [x1, #0x10]
10010f980:     	stp	x10, x16, [sp, #0xa8]
10010f984:     	fmov	s0, w2
10010f988:     	mov	x7, x4
10010f98c:     	fmov	s4, w4
10010f990:     	add	x10, x16, #0x14
10010f994:     	stp	x10, x11, [sp, #0x68]
10010f998:     	mov.s	v0[1], w3
10010f99c:     	mov	w28, #0x100             ; =256
10010f9a0:     	mov	w6, #0x200              ; =512
10010f9a4:     	str	q0, [sp, #0x90]
10010f9a8:     	add.2s	v8, v0, v0
10010f9ac:     	mov	w3, #-0x1               ; =-1
10010f9b0:     	str	x25, [sp, #0x88]
10010f9b4:     	ldr	x10, [x8], #0x8
10010f9b8:     	str	x8, [sp, #0xc8]
10010f9bc:     	add	x12, x10, #0x1
10010f9c0:     	cmp	x12, x9
10010f9c4:     	ccmp	x10, x17, #0x2, hs
10010f9c8:     	add	x8, x10, #0x1
10010f9cc:     	str	x8, [sp, #0xc0]
10010f9d0:     	ccmp	x12, x11, #0x2, lo
10010f9d4:     	b.hi	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
10010f9d8:     	add	x8, x10, #0x1
10010f9dc:     	subs	x19, x8, x9
10010f9e0:     	b.eq	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
10010f9e4:     	str	x0, [sp, #0x40]
10010f9e8:     	lsl	x8, x9, #3
10010f9ec:     	ldp	x13, x12, [sp, #0xa8]
10010f9f0:     	add	x4, x12, x8
10010f9f4:     	add	x9, x13, x9
10010f9f8:     	stur	x9, [x29, #-0xd8]
10010f9fc:     	ldrb	w9, [x9]
10010fa00:     	and	w11, w9, #0x3
10010fa04:     	cmp	w11, #0x1
10010fa08:     	add	x9, x12, x8
10010fa0c:     	str	x9, [sp, #0xb8]
10010fa10:     	b.ne	0x10010fa2c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x52c>
10010fa14:     	ldr	d0, [x4]
10010fa18:     	ldr	q1, [sp, #0x90]
10010fa1c:     	add.2s	v0, v0, v1
10010fa20:     	mul.2s	v0, v0, v4[0]
10010fa24:     	mov	w24, #0x1               ; =1
10010fa28:     	b	0x10010fa8c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x58c>
10010fa2c:     	add	x9, x10, #0x1
10010fa30:     	add	x9, x12, x9, lsl #3
10010fa34:     	ldrb	w10, [x13, x10]
10010fa38:     	and	w10, w10, #0x3
10010fa3c:     	cmp	w10, #0x1
10010fa40:     	b.ne	0x10010fa60 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x560>
10010fa44:     	mov	x24, #0x0               ; =0
10010fa48:     	sub	x19, x19, #0x1
10010fa4c:     	ldur	d0, [x9, #-0x8]
10010fa50:     	ldr	q1, [sp, #0x90]
10010fa54:     	add.2s	v0, v0, v1
10010fa58:     	mul.2s	v0, v0, v4[0]
10010fa5c:     	b	0x10010fa8c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x58c>
10010fa60:     	cmp	w10, w11
10010fa64:     	ldr	x0, [sp, #0x40]
10010fa68:     	b.ne	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
10010fa6c:     	mov	x24, #0x0               ; =0
10010fa70:     	ldr	x4, [sp, #0xb8]
10010fa74:     	ldr	d0, [x4]
10010fa78:     	ldur	d1, [x9, #-0x8]
10010fa7c:     	add.2s	v0, v0, v8
10010fa80:     	add.2s	v0, v0, v1
10010fa84:     	mul.2s	v0, v0, v4[0]
10010fa88:     	sshr.2s	v0, v0, #0x1
10010fa8c:     	shl.2s	v5, v0, #0x2
10010fa90:     	stur	d5, [x29, #-0x90]
10010fa94:     	cmp	x24, x19
10010fa98:     	b.hs	0x100111e54 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2954>
10010fa9c:     	ldr	x9, [sp, #0x68]
10010faa0:     	add	x8, x9, x8
10010faa4:     	str	x8, [sp, #0x28]
10010faa8:     	str	q0, [sp, #0x10]
10010faac:     	str	x19, [sp, #0xd0]
10010fab0:     	add	x26, x24, #0x1
10010fab4:     	add	x8, x4, x24, lsl #3
10010fab8:     	ldp	w9, w8, [x8]
10010fabc:     	add	w9, w9, w2
10010fac0:     	mul	w12, w9, w7
10010fac4:     	ldur	w9, [x29, #-0xb8]
10010fac8:     	add	w8, w8, w9
10010facc:     	mul	w8, w8, w7
10010fad0:     	ldur	x9, [x29, #-0xd8]
10010fad4:     	ldrb	w9, [x9, x24]
10010fad8:     	and	w9, w9, #0x3
10010fadc:     	cmp	w9, #0x1
10010fae0:     	b.eq	0x10011086c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x136c>
10010fae4:     	cbnz	w9, 0x100110980 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1480>
10010fae8:     	lsl	w7, w12, #2
10010faec:     	neg	w13, w7
10010faf0:     	lsl	w21, w8, #2
10010faf4:     	neg	w5, w21
10010faf8:     	cmp	x26, x19
10010fafc:     	b.lo	0x10010fb5c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x65c>
10010fb00:     	b	0x100111d64 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2864>
10010fb04:     	and	w8, w12, #0xfc
10010fb08:     	add	w8, w8, w1, uxtb
10010fb0c:     	and	x9, x11, #0x3ffff
10010fb10:     	sub	w10, w6, w8
10010fb14:     	ldur	x12, [x29, #-0xa0]
10010fb18:     	ldr	w13, [x12, x9, lsl #2]
10010fb1c:     	madd	w10, w10, w15, w13
10010fb20:     	str	w10, [x12, x9, lsl #2]
10010fb24:     	add	w9, w11, #0x1
10010fb28:     	and	x9, x9, #0x3ffff
10010fb2c:     	ldr	w10, [x12, x9, lsl #2]
10010fb30:     	madd	w8, w15, w8, w10
10010fb34:     	str	w8, [x12, x9, lsl #2]
10010fb38:     	ldp	w8, w12, [sp, #0xd8]
10010fb3c:     	lsl	w7, w12, #2
10010fb40:     	neg	w13, w7
10010fb44:     	lsl	w21, w8, #2
10010fb48:     	neg	w5, w21
10010fb4c:     	ldr	x26, [sp, #0xe8]
10010fb50:     	cmp	x26, x19
10010fb54:     	ldr	x4, [sp, #0xb8]
10010fb58:     	b.eq	0x100111d64 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2864>
10010fb5c:     	add	x10, x4, x26, lsl #3
10010fb60:     	ldur	x11, [x29, #-0xd8]
10010fb64:     	ldrb	w11, [x11, x26]
10010fb68:     	add	x26, x26, #0x1
10010fb6c:     	ldp	w9, w10, [x10]
10010fb70:     	add	w9, w9, w2
10010fb74:     	ldur	w14, [x29, #-0xb4]
10010fb78:     	mul	w1, w9, w14
10010fb7c:     	ldur	w9, [x29, #-0xb8]
10010fb80:     	add	w9, w10, w9
10010fb84:     	mul	w10, w9, w14
10010fb88:     	ands	w9, w11, #0x3
10010fb8c:     	str	x26, [sp, #0xe8]
10010fb90:     	b.ne	0x100110a70 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1570>
10010fb94:     	stp	w10, w1, [sp, #0xd8]
10010fb98:     	add	w9, w1, w12
10010fb9c:     	add	w10, w10, w8
10010fba0:     	lsl	w12, w9, #1
10010fba4:     	and	w8, w12, #0xfffffffc
10010fba8:     	lsl	w10, w10, #1
10010fbac:     	and	w14, w10, #0xfffffffc
10010fbb0:     	ldpsw	x1, x17, [x29, #-0x90]
10010fbb4:     	sub	w16, w7, w1
10010fbb8:     	sub	w15, w21, w17
10010fbbc:     	add	w11, w8, w13
10010fbc0:     	subs	w7, w11, w16
10010fbc4:     	add	w11, w14, w5
10010fbc8:     	sub	w13, w11, w15
10010fbcc:     	cneg	w11, w7, mi
10010fbd0:     	cmp	w13, #0x0
10010fbd4:     	cneg	w5, w13, mi
10010fbd8:     	cmp	w11, w5
10010fbdc:     	csel	w11, w11, w5, hi
10010fbe0:     	cmp	w11, #0x41
10010fbe4:     	b.hs	0x10010fc9c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x79c>
10010fbe8:     	stp	w8, w14, [x29, #-0x90]
10010fbec:     	subs	w15, w14, w17
10010fbf0:     	b.eq	0x10010fb38 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x638>
10010fbf4:     	asr	w24, w1, #8
10010fbf8:     	asr	w5, w17, #8
10010fbfc:     	asr	w20, w12, #8
10010fc00:     	asr	w7, w10, #8
10010fc04:     	ldur	x13, [x29, #-0x98]
10010fc08:     	mul	x22, x13, x5
10010fc0c:     	add	x11, x22, x24
10010fc10:     	cmp	w24, w20
10010fc14:     	ccmp	w5, w7, #0x0, eq
10010fc18:     	b.eq	0x10010fb04 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x604>
10010fc1c:     	cmp	w8, w1
10010fc20:     	b.ne	0x100110344 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xe44>
10010fc24:     	lsl	w8, w9, #2
10010fc28:     	and	w8, w8, #0x1f8
10010fc2c:     	cmp	w14, w17
10010fc30:     	csel	w9, w28, wzr, gt
10010fc34:     	sub	w9, w9, w17, uxtb
10010fc38:     	and	x16, x11, #0x3ffff
10010fc3c:     	sub	w15, w6, w8
10010fc40:     	ldur	x12, [x29, #-0xa0]
10010fc44:     	ldr	w20, [x12, x16, lsl #2]
10010fc48:     	madd	w20, w9, w15, w20
10010fc4c:     	str	w20, [x12, x16, lsl #2]
10010fc50:     	cneg	x16, x13, le
10010fc54:     	add	w20, w11, #0x1
10010fc58:     	and	x20, x20, #0x3ffff
10010fc5c:     	ldr	w21, [x12, x20, lsl #2]
10010fc60:     	madd	w9, w9, w8, w21
10010fc64:     	str	w9, [x12, x20, lsl #2]
10010fc68:     	subs	w9, w5, w7
10010fc6c:     	cneg	w9, w9, mi
10010fc70:     	add	x11, x11, x16
10010fc74:     	subs	w23, w9, #0x2
10010fc78:     	b.lo	0x10011082c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x132c>
10010fc7c:     	cmp	w14, w17
10010fc80:     	cneg	w7, w28, le
10010fc84:     	mul	w5, w7, w15
10010fc88:     	mul	w7, w7, w8
10010fc8c:     	cmp	w9, #0x11
10010fc90:     	b.hs	0x1001104f4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xff4>
10010fc94:     	mov	w21, #0x1               ; =1
10010fc98:     	b	0x1001107f8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x12f8>
10010fc9c:     	mov	w10, #0x0               ; =0
10010fca0:     	mov	w8, #0xc0fd             ; =49405
10010fca4:     	movk	w8, #0xfc0f, lsl #16
10010fca8:     	umull	x8, w11, w8
10010fcac:     	lsr	x8, x8, #38
10010fcb0:     	clz	w8, w8
10010fcb4:     	mov	w11, #0x21              ; =33
10010fcb8:     	sub	w9, w11, w8
10010fcbc:     	lsr	w4, w9, #1
10010fcc0:     	sxtw	x9, w7
10010fcc4:     	and	w8, w8, #0x3e
10010fcc8:     	lsl	x9, x9, x8
10010fccc:     	sxtw	x12, w13
10010fcd0:     	lsl	x8, x12, x8
10010fcd4:     	sub	w12, w11, w4
10010fcd8:     	sxtw	x13, w16
10010fcdc:     	lsl	x13, x13, x12
10010fce0:     	sxtw	x14, w15
10010fce4:     	lsl	x14, x14, x12
10010fce8:     	add	x12, x13, x9
10010fcec:     	add	x13, x14, x8
10010fcf0:     	lsl	x15, x9, #1
10010fcf4:     	lsl	x11, x8, #1
10010fcf8:     	lsl	x16, x1, #32
10010fcfc:     	lsl	x17, x17, #32
10010fd00:     	str	w4, [sp, #0xe0]
10010fd04:     	stur	x15, [x29, #-0xe0]
10010fd08:     	stur	x11, [x29, #-0xc0]
10010fd0c:     	b	0x10010fd58 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x858>
10010fd10:     	and	w8, w23, #0xff
10010fd14:     	add	w8, w8, w7, uxtb
10010fd18:     	and	x9, x5, #0x3ffff
10010fd1c:     	sub	w14, w6, w8
10010fd20:     	ldur	x1, [x29, #-0xa0]
10010fd24:     	ldr	w7, [x1, x9, lsl #2]
10010fd28:     	madd	w14, w14, w25, w7
10010fd2c:     	str	w14, [x1, x9, lsl #2]
10010fd30:     	add	w9, w5, #0x1
10010fd34:     	and	x9, x9, #0x3ffff
10010fd38:     	ldr	w14, [x1, x9, lsl #2]
10010fd3c:     	madd	w8, w25, w8, w14
10010fd40:     	str	w8, [x1, x9, lsl #2]
10010fd44:     	add	w10, w10, #0x1
10010fd48:     	add	x12, x12, x15
10010fd4c:     	add	x13, x13, x11
10010fd50:     	lsr	w8, w10, w4
10010fd54:     	cbnz	w8, 0x10010fb38 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x638>
10010fd58:     	add	x16, x12, x16
10010fd5c:     	add	x17, x13, x17
10010fd60:     	lsr	x7, x16, #32
10010fd64:     	ldp	w23, w24, [x29, #-0x90]
10010fd68:     	lsr	x1, x17, #32
10010fd6c:     	stp	w7, w1, [x29, #-0x90]
10010fd70:     	subs	w25, w1, w24
10010fd74:     	b.eq	0x10010fd44 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x844>
10010fd78:     	asr	w22, w23, #8
10010fd7c:     	asr	w9, w24, #8
10010fd80:     	asr	w20, w7, #8
10010fd84:     	asr	w27, w1, #8
10010fd88:     	ldur	x30, [x29, #-0x98]
10010fd8c:     	mul	x21, x30, x9
10010fd90:     	add	x5, x21, x22
10010fd94:     	cmp	w22, w20
10010fd98:     	b.ne	0x10010fda4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x8a4>
10010fd9c:     	cmp	w9, w27
10010fda0:     	b.eq	0x10010fd10 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x810>
10010fda4:     	cmp	w7, w23
10010fda8:     	b.ne	0x10010fe58 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x958>
10010fdac:     	ubfiz	w8, w7, #1, #8
10010fdb0:     	cmp	w1, w24
10010fdb4:     	csel	w14, w28, wzr, gt
10010fdb8:     	sub	w14, w14, w24, uxtb
10010fdbc:     	and	x20, x5, #0x3ffff
10010fdc0:     	sub	w11, w6, w8
10010fdc4:     	ldur	x7, [x29, #-0xa0]
10010fdc8:     	ldr	w25, [x7, x20, lsl #2]
10010fdcc:     	madd	w25, w14, w11, w25
10010fdd0:     	str	w25, [x7, x20, lsl #2]
10010fdd4:     	cneg	x26, x30, le
10010fdd8:     	add	w20, w5, #0x1
10010fddc:     	and	x20, x20, #0x3ffff
10010fde0:     	ldr	w25, [x7, x20, lsl #2]
10010fde4:     	madd	w14, w14, w8, w25
10010fde8:     	str	w14, [x7, x20, lsl #2]
10010fdec:     	subs	w9, w9, w27
10010fdf0:     	cneg	w27, w9, mi
10010fdf4:     	add	x5, x5, x26
10010fdf8:     	subs	w20, w27, #0x2
10010fdfc:     	b.lo	0x10010ff24 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa24>
10010fe00:     	cmp	w1, w24
10010fe04:     	cneg	w14, w28, le
10010fe08:     	sub	w0, w6, w8
10010fe0c:     	mul	w9, w14, w11
10010fe10:     	mul	w28, w14, w8
10010fe14:     	cmp	w27, #0x11
10010fe18:     	b.hs	0x100110064 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xb64>
10010fe1c:     	mov	w14, #0x1               ; =1
10010fe20:     	sub	w20, w27, w14
10010fe24:     	and	x11, x5, #0x3ffff
10010fe28:     	ldr	w14, [x7, x11, lsl #2]
10010fe2c:     	add	w14, w14, w9
10010fe30:     	str	w14, [x7, x11, lsl #2]
10010fe34:     	add	w11, w5, #0x1
10010fe38:     	and	x11, x11, #0x3ffff
10010fe3c:     	ldr	w14, [x7, x11, lsl #2]
10010fe40:     	add	w14, w14, w28
10010fe44:     	str	w14, [x7, x11, lsl #2]
10010fe48:     	add	x5, x5, x26
10010fe4c:     	subs	w20, w20, #0x1
10010fe50:     	b.ne	0x10010fe24 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x924>
10010fe54:     	b	0x10010ff28 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa28>
10010fe58:     	sub	w8, w7, w23
10010fe5c:     	subs	w11, w22, w20
10010fe60:     	cneg	w11, w11, mi
10010fe64:     	subs	w9, w9, w27
10010fe68:     	cneg	w9, w9, mi
10010fe6c:     	add	w26, w9, w11
10010fe70:     	cmp	w8, #0x0
10010fe74:     	b.le	0x10010ff64 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa64>
10010fe78:     	and	w9, w23, #0xff
10010fe7c:     	and	w27, w24, #0xff
10010fe80:     	ldur	x24, [x29, #-0xa0]
10010fe84:     	cmp	w25, #0x0
10010fe88:     	b.le	0x100110178 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xc78>
10010fe8c:     	cbz	w26, 0x100110210 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd10>
10010fe90:     	lsl	w21, w8, #8
10010fe94:     	lsl	w22, w25, #8
10010fe98:     	madd	w11, w25, w9, w21
10010fe9c:     	madd	w14, w27, w8, w22
10010fea0:     	sub	w23, w11, w14
10010fea4:     	sub	w11, w21, w23
10010fea8:     	add	w14, w23, w22
10010feac:     	cmn	w23, #0x1
10010feb0:     	csel	w15, w8, w25, gt
10010feb4:     	udiv	w15, w3, w15
10010feb8:     	csel	w11, w11, w14, gt
10010febc:     	umull	x11, w15, w11
10010fec0:     	lsr	x11, x11, #32
10010fec4:     	csel	w14, w28, w11, gt
10010fec8:     	csel	w15, w11, w28, gt
10010fecc:     	sub	w15, w15, w27
10010fed0:     	and	x4, x5, #0x3ffff
10010fed4:     	add	w9, w14, w9
10010fed8:     	sub	w14, w6, w9
10010fedc:     	ldr	w19, [x24, x4, lsl #2]
10010fee0:     	madd	w14, w14, w15, w19
10010fee4:     	str	w14, [x24, x4, lsl #2]
10010fee8:     	add	x14, x5, #0x1
10010feec:     	and	x14, x14, #0x3ffff
10010fef0:     	ldr	w4, [x24, x14, lsl #2]
10010fef4:     	madd	w9, w15, w9, w4
10010fef8:     	str	w9, [x24, x14, lsl #2]
10010fefc:     	add	x14, x5, x30
10010ff00:     	tst	w23, #0x80000000
10010ff04:     	csel	w27, w11, wzr, eq
10010ff08:     	csel	w9, wzr, w11, eq
10010ff0c:     	csneg	w11, w21, w22, ne
10010ff10:     	csinc	x5, x14, x5, ne
10010ff14:     	add	w23, w11, w23
10010ff18:     	subs	w26, w26, #0x1
10010ff1c:     	b.ne	0x10010fea4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x9a4>
10010ff20:     	b	0x10011020c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd0c>
10010ff24:     	sub	w0, w6, w8
10010ff28:     	cmp	w1, w24
10010ff2c:     	mov	w9, #-0x100             ; =-256
10010ff30:     	csel	w9, wzr, w9, gt
10010ff34:     	bfxil	w9, w1, #0, #8
10010ff38:     	and	x11, x5, #0x3ffff
10010ff3c:     	ldr	w14, [x7, x11, lsl #2]
10010ff40:     	madd	w14, w9, w0, w14
10010ff44:     	str	w14, [x7, x11, lsl #2]
10010ff48:     	add	w11, w5, #0x1
10010ff4c:     	and	x11, x11, #0x3ffff
10010ff50:     	ldr	w14, [x7, x11, lsl #2]
10010ff54:     	madd	w8, w9, w8, w14
10010ff58:     	str	w8, [x7, x11, lsl #2]
10010ff5c:     	mov	w28, #0x100             ; =256
10010ff60:     	b	0x100110250 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd50>
10010ff64:     	neg	w9, w8
10010ff68:     	and	w22, w23, #0xff
10010ff6c:     	and	w23, w24, #0xff
10010ff70:     	cmp	w25, #0x0
10010ff74:     	b.le	0x100110258 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd58>
10010ff78:     	ldur	x21, [x29, #-0xa0]
10010ff7c:     	cbz	w26, 0x10011002c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xb2c>
10010ff80:     	lsl	w24, w9, #8
10010ff84:     	mov	w6, #-0x1               ; =-1
10010ff88:     	mov	w3, #0x200              ; =512
10010ff8c:     	neg	w0, w25, lsl #8
10010ff90:     	mov	w4, #0x100              ; =256
10010ff94:     	sub	w28, w24, #0x1
10010ff98:     	madd	w8, w23, w8, w28
10010ff9c:     	msub	w8, w25, w22, w8
10010ffa0:     	sub	w11, w28, w8
10010ffa4:     	cmn	w8, #0x1
10010ffa8:     	csel	w14, w9, w25, gt
10010ffac:     	udiv	w14, w6, w14
10010ffb0:     	csinv	w11, w11, w8, gt
10010ffb4:     	umull	x11, w14, w11
10010ffb8:     	lsr	x11, x11, #32
10010ffbc:     	csel	w14, wzr, w11, gt
10010ffc0:     	csel	w20, w11, w4, gt
10010ffc4:     	add	w14, w14, w22
10010ffc8:     	and	x15, x5, #0x3ffff
10010ffcc:     	csinv	x19, x30, xzr, le
10010ffd0:     	csel	w22, w4, w11, gt
10010ffd4:     	sub	w20, w20, w23
10010ffd8:     	sub	w23, w3, w14
10010ffdc:     	ldr	w27, [x21, x15, lsl #2]
10010ffe0:     	madd	w23, w23, w20, w27
10010ffe4:     	str	w23, [x21, x15, lsl #2]
10010ffe8:     	csel	w15, w0, w24, gt
10010ffec:     	add	w23, w5, #0x1
10010fff0:     	and	x23, x23, #0x3ffff
10010fff4:     	ldr	w27, [x21, x23, lsl #2]
10010fff8:     	madd	w14, w20, w14, w27
10010fffc:     	str	w14, [x21, x23, lsl #2]
100110000:     	bic	w23, w11, w8, asr #31
100110004:     	add	x5, x5, x19
100110008:     	add	w8, w15, w8
10011000c:     	subs	w26, w26, #0x1
100110010:     	b.ne	0x10010ffa0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xaa0>
100110014:     	ldur	x21, [x29, #-0xa0]
100110018:     	mov	w28, #0x100             ; =256
10011001c:     	mov	w6, #0x200              ; =512
100110020:     	mov	w3, #-0x1               ; =-1
100110024:     	ldr	x19, [sp, #0xd0]
100110028:     	ldr	w4, [sp, #0xe0]
10011002c:     	and	w8, w1, #0xff
100110030:     	sub	w8, w8, w23
100110034:     	add	w9, w22, w7, uxtb
100110038:     	and	x11, x5, #0x3ffff
10011003c:     	sub	w14, w6, w9
100110040:     	ldr	w15, [x21, x11, lsl #2]
100110044:     	madd	w14, w14, w8, w15
100110048:     	str	w14, [x21, x11, lsl #2]
10011004c:     	add	w11, w5, #0x1
100110050:     	and	x11, x11, #0x3ffff
100110054:     	ldr	w14, [x21, x11, lsl #2]
100110058:     	madd	w8, w9, w8, w14
10011005c:     	str	w8, [x21, x11, lsl #2]
100110060:     	b	0x10011024c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd4c>
100110064:     	mov	x3, x19
100110068:     	lsr	w25, w24, #8
10011006c:     	mul	w14, w30, w25
100110070:     	add	w14, w14, w23, lsr #8
100110074:     	mov	w11, #0xfffd            ; =65533
100110078:     	movk	w11, #0x3, lsl #16
10011007c:     	sub	w11, w11, w14
100110080:     	and	w11, w11, #0x3ffff
100110084:     	and	w19, w20, #0x3ffff
100110088:     	cmp	w11, w19
10011008c:     	b.lo	0x100110328 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xe28>
100110090:     	cmp	x26, #0x1
100110094:     	mov	x19, x3
100110098:     	b.ne	0x100110338 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xe38>
10011009c:     	mov	w11, #0x3fffe           ; =262142
1001100a0:     	sub	w11, w11, w14
1001100a4:     	and	w14, w20, #0x3ffff
1001100a8:     	and	w11, w11, #0x3ffff
1001100ac:     	cmp	w11, w14
1001100b0:     	mov	w3, #-0x1               ; =-1
1001100b4:     	b.lo	0x10010fe1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x91c>
1001100b8:     	lsr	w11, w20, #18
1001100bc:     	cbnz	w11, 0x10010fe1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x91c>
1001100c0:     	mul	w11, w30, w25
1001100c4:     	add	w11, w11, w23, lsr #8
1001100c8:     	lsl	w11, w11, #2
1001100cc:     	add	w14, w11, #0x4
1001100d0:     	and	x23, x14, #0xffffc
1001100d4:     	add	x25, x7, #0x4
1001100d8:     	ubfiz	x20, x20, #2, #32
1001100dc:     	add	w11, w11, #0x8
1001100e0:     	and	x14, x11, #0xffffc
1001100e4:     	add	x20, x25, x20
1001100e8:     	add	x11, x20, x14
1001100ec:     	add	x25, x7, x23
1001100f0:     	cmp	x25, x11
1001100f4:     	b.hs	0x100110108 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xc08>
1001100f8:     	add	x11, x20, x23
1001100fc:     	add	x14, x7, x14
100110100:     	cmp	x14, x11
100110104:     	b.lo	0x10010fe1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x91c>
100110108:     	sub	w23, w27, #0x1
10011010c:     	and	x30, x23, #0x7ffffff8
100110110:     	add	x5, x5, x30
100110114:     	dup.4s	v0, w9
100110118:     	orr	w14, w30, #0x1
10011011c:     	dup.4s	v1, w28
100110120:     	add	x11, x26, x21
100110124:     	add	x20, x11, x22
100110128:     	and	x21, x23, #0x7ffffff8
10011012c:     	and	x11, x20, #0x3ffff
100110130:     	add	x11, x7, x11, lsl #2
100110134:     	ldp	q2, q3, [x11]
100110138:     	add.4s	v2, v2, v0
10011013c:     	add.4s	v3, v3, v0
100110140:     	stp	q2, q3, [x11]
100110144:     	add	w11, w20, #0x1
100110148:     	and	x11, x11, #0x3ffff
10011014c:     	add	x11, x7, x11, lsl #2
100110150:     	ldp	q2, q3, [x11]
100110154:     	add.4s	v2, v2, v1
100110158:     	add.4s	v3, v3, v1
10011015c:     	stp	q2, q3, [x11]
100110160:     	add	x20, x20, #0x8
100110164:     	subs	x21, x21, #0x8
100110168:     	b.ne	0x10011012c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xc2c>
10011016c:     	cmp	x30, x23
100110170:     	b.ne	0x10010fe20 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x920>
100110174:     	b	0x10010ff28 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa28>
100110178:     	cbz	w26, 0x100110210 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd10>
10011017c:     	neg	w21, w25
100110180:     	lsl	w22, w8, #8
100110184:     	lsl	w23, w21, #8
100110188:     	sub	w11, w28, w9
10011018c:     	mul	w14, w27, w8
100110190:     	madd	w25, w11, w25, w14
100110194:     	cmn	w25, #0x1
100110198:     	csel	w11, w8, w21, gt
10011019c:     	udiv	w11, w3, w11
1001101a0:     	csel	w14, wzr, w23, gt
1001101a4:     	add	w14, w14, w25
1001101a8:     	umull	x11, w11, w14
1001101ac:     	lsr	x11, x11, #32
1001101b0:     	csel	w14, w28, w11, gt
1001101b4:     	bic	w15, w11, w25, asr #31
1001101b8:     	sub	w15, w15, w27
1001101bc:     	and	x4, x5, #0x3ffff
1001101c0:     	add	w9, w14, w9
1001101c4:     	sub	w14, w6, w9
1001101c8:     	ldr	w19, [x24, x4, lsl #2]
1001101cc:     	madd	w14, w14, w15, w19
1001101d0:     	str	w14, [x24, x4, lsl #2]
1001101d4:     	add	x14, x5, #0x1
1001101d8:     	and	x14, x14, #0x3ffff
1001101dc:     	ldr	w4, [x24, x14, lsl #2]
1001101e0:     	madd	w9, w15, w9, w4
1001101e4:     	str	w9, [x24, x14, lsl #2]
1001101e8:     	sub	x14, x5, x30
1001101ec:     	tst	w25, #0x80000000
1001101f0:     	csel	w27, w11, w28, eq
1001101f4:     	csel	w9, wzr, w11, eq
1001101f8:     	csneg	w11, w22, w23, ne
1001101fc:     	csinc	x5, x14, x5, ne
100110200:     	add	w25, w11, w25
100110204:     	subs	w26, w26, #0x1
100110208:     	b.ne	0x100110194 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xc94>
10011020c:     	ldur	x24, [x29, #-0xa0]
100110210:     	and	w8, w1, #0xff
100110214:     	sub	w8, w8, w27
100110218:     	add	w9, w9, w7, uxtb
10011021c:     	and	x11, x5, #0x3ffff
100110220:     	sub	w14, w6, w9
100110224:     	ldr	w15, [x24, x11, lsl #2]
100110228:     	madd	w14, w14, w8, w15
10011022c:     	str	w14, [x24, x11, lsl #2]
100110230:     	add	w11, w5, #0x1
100110234:     	and	x11, x11, #0x3ffff
100110238:     	ldr	w14, [x24, x11, lsl #2]
10011023c:     	madd	w8, w9, w8, w14
100110240:     	str	w8, [x24, x11, lsl #2]
100110244:     	ldr	x19, [sp, #0xd0]
100110248:     	ldr	w4, [sp, #0xe0]
10011024c:     	ldur	x15, [x29, #-0xe0]
100110250:     	ldur	x11, [x29, #-0xc0]
100110254:     	b	0x10010fd44 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x844>
100110258:     	ldur	x21, [x29, #-0xa0]
10011025c:     	cbz	w26, 0x1001102f0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xdf0>
100110260:     	neg	w24, w25
100110264:     	mul	w11, w25, w22
100110268:     	msub	w27, w23, w8, w11
10011026c:     	cmp	w27, #0x0
100110270:     	cneg	w11, w27, mi
100110274:     	cmn	w27, #0x1
100110278:     	csel	w14, w9, w24, gt
10011027c:     	udiv	w14, w3, w14
100110280:     	umull	x11, w14, w11
100110284:     	lsr	x11, x11, #32
100110288:     	csel	w14, wzr, w11, gt
10011028c:     	bic	w20, w11, w27, asr #31
100110290:     	sub	w20, w20, w23
100110294:     	and	x23, x5, #0x3ffff
100110298:     	add	w14, w14, w22
10011029c:     	sub	w22, w6, w14
1001102a0:     	ldr	w28, [x21, x23, lsl #2]
1001102a4:     	madd	w22, w22, w20, w28
1001102a8:     	mov	w28, #0x100             ; =256
1001102ac:     	str	w22, [x21, x23, lsl #2]
1001102b0:     	add	w22, w5, #0x1
1001102b4:     	and	x22, x22, #0x3ffff
1001102b8:     	ldr	w23, [x21, x22, lsl #2]
1001102bc:     	madd	w14, w20, w14, w23
1001102c0:     	str	w14, [x21, x22, lsl #2]
1001102c4:     	sub	x14, x5, #0x1
1001102c8:     	sub	x5, x5, x30
1001102cc:     	tst	w27, #0x80000000
1001102d0:     	csel	w23, w11, w28, eq
1001102d4:     	csel	w22, w28, w11, eq
1001102d8:     	csneg	w11, w25, w8, eq
1001102dc:     	csel	x5, x14, x5, eq
1001102e0:     	add	w27, w27, w11, lsl #8
1001102e4:     	subs	w26, w26, #0x1
1001102e8:     	b.ne	0x10011026c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd6c>
1001102ec:     	ldur	x21, [x29, #-0xa0]
1001102f0:     	and	w8, w1, #0xff
1001102f4:     	sub	w8, w8, w23
1001102f8:     	add	w9, w22, w7, uxtb
1001102fc:     	and	x11, x5, #0x3ffff
100110300:     	sub	w14, w6, w9
100110304:     	ldr	w1, [x21, x11, lsl #2]
100110308:     	madd	w14, w14, w8, w1
10011030c:     	str	w14, [x21, x11, lsl #2]
100110310:     	add	w11, w5, #0x1
100110314:     	and	x11, x11, #0x3ffff
100110318:     	ldr	w14, [x21, x11, lsl #2]
10011031c:     	madd	w8, w9, w8, w14
100110320:     	str	w8, [x21, x11, lsl #2]
100110324:     	b	0x100110250 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xd50>
100110328:     	mov	w14, #0x1               ; =1
10011032c:     	mov	x19, x3
100110330:     	mov	w3, #-0x1               ; =-1
100110334:     	b	0x10010fe20 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x920>
100110338:     	mov	w14, #0x1               ; =1
10011033c:     	mov	w3, #-0x1               ; =-1
100110340:     	b	0x10010fe20 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x920>
100110344:     	sub	w16, w8, w1
100110348:     	subs	w8, w24, w20
10011034c:     	cneg	w8, w8, mi
100110350:     	subs	w9, w5, w7
100110354:     	cneg	w9, w9, mi
100110358:     	add	w14, w9, w8
10011035c:     	cmp	w16, #0x0
100110360:     	b.le	0x100110410 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xf10>
100110364:     	and	w9, w1, #0xff
100110368:     	and	w17, w17, #0xff
10011036c:     	ldur	x8, [x29, #-0xa0]
100110370:     	cmp	w15, #0x0
100110374:     	b.le	0x1001105ac <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x10ac>
100110378:     	cbz	w14, 0x100110644 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1144>
10011037c:     	lsl	w1, w16, #8
100110380:     	lsl	w5, w15, #8
100110384:     	madd	w7, w15, w9, w1
100110388:     	madd	w20, w17, w16, w5
10011038c:     	sub	w7, w7, w20
100110390:     	sub	w20, w1, w7
100110394:     	add	w21, w7, w5
100110398:     	cmn	w7, #0x1
10011039c:     	csel	w22, w16, w15, gt
1001103a0:     	udiv	w22, w3, w22
1001103a4:     	csel	w20, w20, w21, gt
1001103a8:     	umull	x20, w22, w20
1001103ac:     	lsr	x20, x20, #32
1001103b0:     	csel	w21, w28, w20, gt
1001103b4:     	csel	w22, w20, w28, gt
1001103b8:     	sub	w17, w22, w17
1001103bc:     	and	x22, x11, #0x3ffff
1001103c0:     	add	w9, w21, w9
1001103c4:     	sub	w21, w6, w9
1001103c8:     	ldr	w23, [x8, x22, lsl #2]
1001103cc:     	madd	w21, w21, w17, w23
1001103d0:     	str	w21, [x8, x22, lsl #2]
1001103d4:     	add	x21, x11, #0x1
1001103d8:     	and	x21, x21, #0x3ffff
1001103dc:     	ldr	w22, [x8, x21, lsl #2]
1001103e0:     	madd	w9, w17, w9, w22
1001103e4:     	str	w9, [x8, x21, lsl #2]
1001103e8:     	add	x21, x11, x13
1001103ec:     	tst	w7, #0x80000000
1001103f0:     	csel	w17, w20, wzr, eq
1001103f4:     	csel	w9, wzr, w20, eq
1001103f8:     	csneg	w20, w1, w5, ne
1001103fc:     	csinc	x11, x21, x11, ne
100110400:     	add	w7, w20, w7
100110404:     	subs	w14, w14, #0x1
100110408:     	b.ne	0x100110390 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xe90>
10011040c:     	b	0x100110640 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1140>
100110410:     	neg	w8, w16
100110414:     	and	w1, w1, #0xff
100110418:     	and	w17, w17, #0xff
10011041c:     	cmp	w15, #0x0
100110420:     	b.le	0x100110680 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1180>
100110424:     	ldur	x9, [x29, #-0xa0]
100110428:     	cbz	w14, 0x1001104b8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xfb8>
10011042c:     	lsl	w5, w8, #8
100110430:     	neg	w7, w15, lsl #8
100110434:     	sub	w21, w5, #0x1
100110438:     	madd	w16, w17, w16, w21
10011043c:     	msub	w16, w15, w1, w16
100110440:     	sub	w20, w21, w16
100110444:     	cmn	w16, #0x1
100110448:     	csel	w22, w8, w15, gt
10011044c:     	udiv	w22, w3, w22
100110450:     	csinv	w20, w20, w16, gt
100110454:     	umull	x20, w22, w20
100110458:     	lsr	x20, x20, #32
10011045c:     	csel	w22, wzr, w20, gt
100110460:     	csel	w23, w20, w28, gt
100110464:     	add	w22, w22, w1
100110468:     	and	x24, x11, #0x3ffff
10011046c:     	csinv	x25, x13, xzr, le
100110470:     	csel	w1, w28, w20, gt
100110474:     	sub	w17, w23, w17
100110478:     	sub	w23, w6, w22
10011047c:     	ldr	w26, [x9, x24, lsl #2]
100110480:     	madd	w23, w23, w17, w26
100110484:     	str	w23, [x9, x24, lsl #2]
100110488:     	csel	w23, w7, w5, gt
10011048c:     	add	w24, w11, #0x1
100110490:     	and	x24, x24, #0x3ffff
100110494:     	ldr	w26, [x9, x24, lsl #2]
100110498:     	madd	w17, w17, w22, w26
10011049c:     	str	w17, [x9, x24, lsl #2]
1001104a0:     	bic	w17, w20, w16, asr #31
1001104a4:     	add	x11, x11, x25
1001104a8:     	add	w16, w23, w16
1001104ac:     	subs	w14, w14, #0x1
1001104b0:     	b.ne	0x100110440 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xf40>
1001104b4:     	ldur	x9, [x29, #-0xa0]
1001104b8:     	and	w8, w10, #0xfc
1001104bc:     	sub	w8, w8, w17
1001104c0:     	and	w10, w12, #0xfc
1001104c4:     	and	x12, x11, #0x3ffff
1001104c8:     	add	w10, w1, w10
1001104cc:     	sub	w13, w6, w10
1001104d0:     	ldr	w14, [x9, x12, lsl #2]
1001104d4:     	madd	w13, w13, w8, w14
1001104d8:     	str	w13, [x9, x12, lsl #2]
1001104dc:     	add	w11, w11, #0x1
1001104e0:     	and	x11, x11, #0x3ffff
1001104e4:     	ldr	w12, [x9, x11, lsl #2]
1001104e8:     	madd	w8, w10, w8, w12
1001104ec:     	str	w8, [x9, x11, lsl #2]
1001104f0:     	b	0x10010fb38 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x638>
1001104f4:     	lsr	w20, w17, #8
1001104f8:     	mul	w21, w13, w20
1001104fc:     	and	w26, w23, #0x3ffff
100110500:     	add	w25, w21, w1, lsr #8
100110504:     	mov	w3, #0xfffd             ; =65533
100110508:     	movk	w3, #0x3, lsl #16
10011050c:     	sub	w21, w3, w25
100110510:     	and	w27, w21, #0x3ffff
100110514:     	mov	w21, #0x1               ; =1
100110518:     	cmp	w27, w26
10011051c:     	b.lo	0x1001107f4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x12f4>
100110520:     	cmp	x16, #0x1
100110524:     	b.ne	0x1001107f4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x12f4>
100110528:     	mov	w0, #0x3fffe            ; =262142
10011052c:     	sub	w25, w0, w25
100110530:     	and	w26, w23, #0x3ffff
100110534:     	and	w25, w25, #0x3ffff
100110538:     	cmp	w25, w26
10011053c:     	b.lo	0x1001107f0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x12f0>
100110540:     	lsr	w2, w23, #18
100110544:     	cbnz	w2, 0x100110594 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1094>
100110548:     	mul	w13, w13, w20
10011054c:     	add	w13, w13, w1, lsr #8
100110550:     	lsl	w3, w13, #2
100110554:     	add	w13, w3, #0x4
100110558:     	and	x13, x13, #0xffffc
10011055c:     	add	x1, x12, #0x4
100110560:     	ubfiz	x2, x23, #2, #32
100110564:     	add	w3, w3, #0x8
100110568:     	and	x3, x3, #0xffffc
10011056c:     	add	x4, x1, x3
100110570:     	add	x4, x4, x2
100110574:     	add	x20, x12, x13
100110578:     	cmp	x20, x4
10011057c:     	b.hs	0x10011076c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x126c>
100110580:     	add	x13, x1, x13
100110584:     	add	x13, x13, x2
100110588:     	add	x1, x12, x3
10011058c:     	cmp	x1, x13
100110590:     	b.hs	0x10011076c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x126c>
100110594:     	ldur	w2, [x29, #-0xc4]
100110598:     	mov	w28, #0x100             ; =256
10011059c:     	mov	w6, #0x200              ; =512
1001105a0:     	mov	w3, #-0x1               ; =-1
1001105a4:     	ldr	x19, [sp, #0xd0]
1001105a8:     	b	0x1001107f8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x12f8>
1001105ac:     	cbz	w14, 0x100110644 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1144>
1001105b0:     	neg	w1, w15
1001105b4:     	lsl	w5, w16, #8
1001105b8:     	lsl	w7, w1, #8
1001105bc:     	sub	w20, w28, w9
1001105c0:     	mul	w21, w17, w16
1001105c4:     	madd	w15, w20, w15, w21
1001105c8:     	cmn	w15, #0x1
1001105cc:     	csel	w20, w16, w1, gt
1001105d0:     	udiv	w20, w3, w20
1001105d4:     	csel	w21, wzr, w7, gt
1001105d8:     	add	w21, w21, w15
1001105dc:     	umull	x20, w20, w21
1001105e0:     	lsr	x20, x20, #32
1001105e4:     	csel	w21, w28, w20, gt
1001105e8:     	bic	w22, w20, w15, asr #31
1001105ec:     	sub	w17, w22, w17
1001105f0:     	and	x22, x11, #0x3ffff
1001105f4:     	add	w9, w21, w9
1001105f8:     	sub	w21, w6, w9
1001105fc:     	ldr	w23, [x8, x22, lsl #2]
100110600:     	madd	w21, w21, w17, w23
100110604:     	str	w21, [x8, x22, lsl #2]
100110608:     	add	x21, x11, #0x1
10011060c:     	and	x21, x21, #0x3ffff
100110610:     	ldr	w22, [x8, x21, lsl #2]
100110614:     	madd	w9, w17, w9, w22
100110618:     	str	w9, [x8, x21, lsl #2]
10011061c:     	sub	x21, x11, x13
100110620:     	tst	w15, #0x80000000
100110624:     	csel	w17, w20, w28, eq
100110628:     	csel	w9, wzr, w20, eq
10011062c:     	csneg	w20, w5, w7, ne
100110630:     	csinc	x11, x21, x11, ne
100110634:     	add	w15, w20, w15
100110638:     	subs	w14, w14, #0x1
10011063c:     	b.ne	0x1001105c8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x10c8>
100110640:     	ldur	x8, [x29, #-0xa0]
100110644:     	and	w10, w10, #0xfc
100110648:     	sub	w10, w10, w17
10011064c:     	and	w12, w12, #0xfc
100110650:     	and	x13, x11, #0x3ffff
100110654:     	add	w9, w9, w12
100110658:     	sub	w12, w6, w9
10011065c:     	ldr	w14, [x8, x13, lsl #2]
100110660:     	madd	w12, w12, w10, w14
100110664:     	str	w12, [x8, x13, lsl #2]
100110668:     	add	w11, w11, #0x1
10011066c:     	and	x11, x11, #0x3ffff
100110670:     	ldr	w12, [x8, x11, lsl #2]
100110674:     	madd	w9, w9, w10, w12
100110678:     	str	w9, [x8, x11, lsl #2]
10011067c:     	b	0x10010fb38 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x638>
100110680:     	ldur	x9, [x29, #-0xa0]
100110684:     	cbz	w14, 0x10011071c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x121c>
100110688:     	neg	w2, w15
10011068c:     	mul	w3, w15, w1
100110690:     	msub	w3, w17, w16, w3
100110694:     	mov	w19, #0x200             ; =512
100110698:     	mov	w21, #-0x1              ; =-1
10011069c:     	cmp	w3, #0x0
1001106a0:     	cneg	w4, w3, mi
1001106a4:     	cmn	w3, #0x1
1001106a8:     	csel	w5, w8, w2, gt
1001106ac:     	udiv	w5, w21, w5
1001106b0:     	umull	x4, w5, w4
1001106b4:     	lsr	x4, x4, #32
1001106b8:     	csel	w5, wzr, w4, gt
1001106bc:     	bic	w7, w4, w3, asr #31
1001106c0:     	sub	w17, w7, w17
1001106c4:     	and	x7, x11, #0x3ffff
1001106c8:     	add	w1, w5, w1
1001106cc:     	sub	w5, w19, w1
1001106d0:     	ldr	w20, [x9, x7, lsl #2]
1001106d4:     	madd	w5, w5, w17, w20
1001106d8:     	str	w5, [x9, x7, lsl #2]
1001106dc:     	add	w5, w11, #0x1
1001106e0:     	and	x5, x5, #0x3ffff
1001106e4:     	ldr	w7, [x9, x5, lsl #2]
1001106e8:     	madd	w17, w17, w1, w7
1001106ec:     	str	w17, [x9, x5, lsl #2]
1001106f0:     	sub	x5, x11, #0x1
1001106f4:     	sub	x11, x11, x13
1001106f8:     	tst	w3, #0x80000000
1001106fc:     	csel	w17, w4, w28, eq
100110700:     	csel	w1, w28, w4, eq
100110704:     	csneg	w4, w15, w16, eq
100110708:     	csel	x11, x5, x11, eq
10011070c:     	add	w3, w3, w4, lsl #8
100110710:     	subs	w14, w14, #0x1
100110714:     	b.ne	0x10011069c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x119c>
100110718:     	ldur	x9, [x29, #-0xa0]
10011071c:     	and	w8, w10, #0xfc
100110720:     	sub	w8, w8, w17
100110724:     	and	w10, w12, #0xfc
100110728:     	and	x12, x11, #0x3ffff
10011072c:     	add	w10, w1, w10
100110730:     	mov	w13, #0x200             ; =512
100110734:     	sub	w13, w13, w10
100110738:     	ldr	w14, [x9, x12, lsl #2]
10011073c:     	madd	w13, w13, w8, w14
100110740:     	str	w13, [x9, x12, lsl #2]
100110744:     	add	w11, w11, #0x1
100110748:     	and	x11, x11, #0x3ffff
10011074c:     	ldr	w12, [x9, x11, lsl #2]
100110750:     	madd	w8, w10, w8, w12
100110754:     	str	w8, [x9, x11, lsl #2]
100110758:     	mov	w6, #0x200              ; =512
10011075c:     	ldur	w2, [x29, #-0xc4]
100110760:     	mov	w3, #-0x1               ; =-1
100110764:     	ldr	x19, [sp, #0xd0]
100110768:     	b	0x10010fb38 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x638>
10011076c:     	sub	w13, w9, #0x1
100110770:     	and	x1, x13, #0x7ffffff8
100110774:     	add	x11, x11, x1
100110778:     	dup.4s	v0, w5
10011077c:     	orr	w21, w1, #0x1
100110780:     	dup.4s	v1, w7
100110784:     	add	x2, x16, x22
100110788:     	add	x2, x2, x24
10011078c:     	and	x3, x13, #0x7ffffff8
100110790:     	and	x4, x2, #0x3ffff
100110794:     	add	x4, x12, x4, lsl #2
100110798:     	ldp	q2, q3, [x4]
10011079c:     	add.4s	v2, v2, v0
1001107a0:     	add.4s	v3, v3, v0
1001107a4:     	stp	q2, q3, [x4]
1001107a8:     	add	w4, w2, #0x1
1001107ac:     	and	x4, x4, #0x3ffff
1001107b0:     	add	x4, x12, x4, lsl #2
1001107b4:     	ldp	q2, q3, [x4]
1001107b8:     	add.4s	v2, v2, v1
1001107bc:     	add.4s	v3, v3, v1
1001107c0:     	stp	q2, q3, [x4]
1001107c4:     	add	x2, x2, #0x8
1001107c8:     	subs	x3, x3, #0x8
1001107cc:     	b.ne	0x100110790 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1290>
1001107d0:     	cmp	x1, x13
1001107d4:     	ldur	w2, [x29, #-0xc4]
1001107d8:     	mov	w28, #0x100             ; =256
1001107dc:     	mov	w6, #0x200              ; =512
1001107e0:     	mov	w3, #-0x1               ; =-1
1001107e4:     	ldr	x19, [sp, #0xd0]
1001107e8:     	b.ne	0x1001107f8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x12f8>
1001107ec:     	b	0x10011082c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x132c>
1001107f0:     	mov	w6, #0x200              ; =512
1001107f4:     	mov	w3, #-0x1               ; =-1
1001107f8:     	sub	w9, w9, w21
1001107fc:     	and	x13, x11, #0x3ffff
100110800:     	ldr	w1, [x12, x13, lsl #2]
100110804:     	add	w1, w1, w5
100110808:     	str	w1, [x12, x13, lsl #2]
10011080c:     	add	w13, w11, #0x1
100110810:     	and	x13, x13, #0x3ffff
100110814:     	ldr	w1, [x12, x13, lsl #2]
100110818:     	add	w1, w1, w7
10011081c:     	str	w1, [x12, x13, lsl #2]
100110820:     	add	x11, x11, x16
100110824:     	subs	w9, w9, #0x1
100110828:     	b.ne	0x1001107fc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x12fc>
10011082c:     	and	w9, w10, #0xfc
100110830:     	orr	w10, w14, #0xffffff00
100110834:     	cmp	w14, w17
100110838:     	csel	w9, w9, w10, gt
10011083c:     	and	x10, x11, #0x3ffff
100110840:     	ldr	w13, [x12, x10, lsl #2]
100110844:     	mul	w14, w9, w15
100110848:     	add	w13, w13, w14
10011084c:     	str	w13, [x12, x10, lsl #2]
100110850:     	add	w10, w11, #0x1
100110854:     	and	x10, x10, #0x3ffff
100110858:     	mul	w8, w9, w8
10011085c:     	ldr	w9, [x12, x10, lsl #2]
100110860:     	add	w8, w9, w8
100110864:     	str	w8, [x12, x10, lsl #2]
100110868:     	b	0x10010fb38 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x638>
10011086c:     	lsl	w10, w12, #2
100110870:     	ldp	w21, w14, [x29, #-0x90]
100110874:     	lsl	w8, w8, #2
100110878:     	stp	w10, w8, [x29, #-0x90]
10011087c:     	subs	w13, w8, w14
100110880:     	b.eq	0x100111a1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x251c>
100110884:     	mov	x0, x7
100110888:     	asr	w5, w21, #8
10011088c:     	asr	w16, w14, #8
100110890:     	asr	w1, w10, #8
100110894:     	asr	w17, w8, #8
100110898:     	ldur	x11, [x29, #-0x98]
10011089c:     	mul	x7, x11, x16
1001108a0:     	add	x9, x7, x5
1001108a4:     	cmp	w5, w1
1001108a8:     	ccmp	w16, w17, #0x0, eq
1001108ac:     	b.eq	0x100110c40 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1740>
1001108b0:     	cmp	w10, w21
1001108b4:     	b.ne	0x100111458 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1f58>
1001108b8:     	ubfiz	w10, w12, #3, #6
1001108bc:     	nop
1001108c0:     	cmp	w8, w14
1001108c4:     	csel	w12, w28, wzr, gt
1001108c8:     	sub	w1, w12, w14, uxtb
1001108cc:     	and	x15, x9, #0x3ffff
1001108d0:     	sub	w13, w6, w10
1001108d4:     	ldur	x12, [x29, #-0xa0]
1001108d8:     	ldr	w20, [x12, x15, lsl #2]
1001108dc:     	madd	w20, w1, w13, w20
1001108e0:     	str	w20, [x12, x15, lsl #2]
1001108e4:     	cneg	x15, x11, le
1001108e8:     	add	w20, w9, #0x1
1001108ec:     	and	x20, x20, #0x3ffff
1001108f0:     	ldr	w22, [x12, x20, lsl #2]
1001108f4:     	madd	w1, w1, w10, w22
1001108f8:     	str	w1, [x12, x20, lsl #2]
1001108fc:     	subs	w16, w16, w17
100110900:     	cneg	w1, w16, mi
100110904:     	add	x9, x9, x15
100110908:     	subs	w20, w1, #0x2
10011090c:     	b.lo	0x100111530 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2030>
100110910:     	cmp	w8, w14
100110914:     	cneg	w17, w28, le
100110918:     	mul	w16, w17, w13
10011091c:     	mul	w17, w17, w10
100110920:     	cmp	w1, #0x11
100110924:     	b.hs	0x100111674 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2174>
100110928:     	mov	w22, #0x1               ; =1
10011092c:     	ldur	w7, [x29, #-0xb4]
100110930:     	ldur	w2, [x29, #-0xc4]
100110934:     	mov	w28, #0x100             ; =256
100110938:     	mov	w6, #0x200              ; =512
10011093c:     	mov	w3, #-0x1               ; =-1
100110940:     	ldr	x19, [sp, #0xd0]
100110944:     	ldr	x4, [sp, #0xb8]
100110948:     	sub	w11, w1, w22
10011094c:     	and	x1, x9, #0x3ffff
100110950:     	ldr	w5, [x12, x1, lsl #2]
100110954:     	add	w5, w5, w16
100110958:     	str	w5, [x12, x1, lsl #2]
10011095c:     	add	w1, w9, #0x1
100110960:     	and	x1, x1, #0x3ffff
100110964:     	ldr	w5, [x12, x1, lsl #2]
100110968:     	add	w5, w5, w17
10011096c:     	str	w5, [x12, x1, lsl #2]
100110970:     	add	x9, x9, x15
100110974:     	subs	w11, w11, #0x1
100110978:     	b.ne	0x10011094c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x144c>
10011097c:     	b	0x100111534 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2034>
100110980:     	cmp	x26, x19
100110984:     	ldr	x0, [sp, #0x40]
100110988:     	b.hs	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
10011098c:     	ldr	x9, [sp, #0x28]
100110990:     	add	x21, x9, x24, lsl #3
100110994:     	str	q4, [sp]
100110998:     	str	q5, [sp, #0x30]
10011099c:     	ldur	x9, [x29, #-0xd8]
1001109a0:     	add	x9, x9, x24
1001109a4:     	ldrb	w9, [x9, #0x1]
1001109a8:     	and	w9, w9, #0x3
1001109ac:     	cmp	w9, #0x2
1001109b0:     	b.ne	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
1001109b4:     	add	x11, x24, #0x2
1001109b8:     	ldp	w9, w13, [x21, #-0xc]
1001109bc:     	add	w9, w9, w2
1001109c0:     	ldp	w14, w15, [x29, #-0xb8]
1001109c4:     	mul	w10, w9, w15
1001109c8:     	add	w9, w13, w14
1001109cc:     	mul	w9, w9, w15
1001109d0:     	cmp	x11, x19
1001109d4:     	b.hs	0x100111e24 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2924>
1001109d8:     	add	x26, x24, #0x3
1001109dc:     	ldur	x11, [x29, #-0xd8]
1001109e0:     	add	x11, x11, x24
1001109e4:     	ldur	w13, [x21, #-0x4]
1001109e8:     	add	w13, w13, w2
1001109ec:     	mul	w23, w13, w15
1001109f0:     	ldr	w13, [x21], #0x10
1001109f4:     	add	w13, w13, w14
1001109f8:     	mul	w22, w13, w15
1001109fc:     	ldrb	w11, [x11, #0x2]
100110a00:     	and	w11, w11, #0x3
100110a04:     	cmp	w11, #0x2
100110a08:     	b.ne	0x100110bfc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x16fc>
100110a0c:     	lsl	w11, w12, #2
100110a10:     	lsl	w12, w10, #2
100110a14:     	add	w10, w23, w10
100110a18:     	add	w13, w22, w9
100110a1c:     	lsl	w10, w10, #1
100110a20:     	lsl	w13, w13, #1
100110a24:     	and	w3, w10, #0xfffffffc
100110a28:     	and	w10, w13, #0xfffffffc
100110a2c:     	orr	x1, x11, x8, lsl #34
100110a30:     	orr	x2, x12, x9, lsl #34
100110a34:     	lsr	x8, x10, #2
100110a38:     	bfi	x3, x8, #34, #30
100110a3c:     	mov	x20, x0
100110a40:     	sub	x0, x29, #0xa0
100110a44:     	add	x26, x24, #0x3
100110a48:     	bl	0x1001132c0 <__RNvMNtCscJWRNQwFoZD_12sofel_raster6directNtB2_6Canvas5cubic>
100110a4c:     	ldr	q5, [sp, #0x30]
100110a50:     	ldur	w2, [x29, #-0xc4]
100110a54:     	mov	x0, x20
100110a58:     	add	x24, x24, #0x2
100110a5c:     	mov	x8, x22
100110a60:     	mov	x12, x23
100110a64:     	cmp	x26, x19
100110a68:     	b.lo	0x10011099c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x149c>
100110a6c:     	b	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
100110a70:     	cmp	w9, #0x1
100110a74:     	ldr	x0, [sp, #0x40]
100110a78:     	b.ne	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
100110a7c:     	lsl	w11, w1, #2
100110a80:     	lsl	w9, w10, #2
100110a84:     	ldpsw	x16, x15, [x29, #-0x90]
100110a88:     	sub	w12, w7, w16
100110a8c:     	sub	w10, w21, w15
100110a90:     	add	w8, w11, w13
100110a94:     	subs	w14, w8, w12
100110a98:     	add	w8, w9, w5
100110a9c:     	sub	w13, w8, w10
100110aa0:     	cneg	w8, w14, mi
100110aa4:     	cmp	w13, #0x0
100110aa8:     	cneg	w17, w13, mi
100110aac:     	cmp	w8, w17
100110ab0:     	csel	w17, w8, w17, hi
100110ab4:     	cmp	w17, #0x41
100110ab8:     	b.hs	0x100110c7c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x177c>
100110abc:     	stp	w11, w9, [x29, #-0x90]
100110ac0:     	subs	w13, w9, w15
100110ac4:     	b.eq	0x100111668 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2168>
100110ac8:     	mov	x14, x1
100110acc:     	mov	w21, #0x200             ; =512
100110ad0:     	asr	w5, w16, #8
100110ad4:     	asr	w17, w15, #8
100110ad8:     	asr	w8, w11, #8
100110adc:     	asr	w1, w9, #8
100110ae0:     	ldur	x12, [x29, #-0x98]
100110ae4:     	mul	x7, x12, x17
100110ae8:     	add	x10, x7, x5
100110aec:     	cmp	w5, w8
100110af0:     	ccmp	w17, w1, #0x0, eq
100110af4:     	b.eq	0x10011162c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x212c>
100110af8:     	mov	w22, #-0x1              ; =-1
100110afc:     	mov	w19, #0x100             ; =256
100110b00:     	cmp	w11, w16
100110b04:     	b.ne	0x100111858 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2358>
100110b08:     	ubfiz	w8, w14, #3, #6
100110b0c:     	cmp	w9, w15
100110b10:     	csel	w11, w19, wzr, gt
100110b14:     	sub	w2, w11, w15, uxtb
100110b18:     	and	x14, x10, #0x3ffff
100110b1c:     	sub	w13, w21, w8
100110b20:     	ldur	x11, [x29, #-0xa0]
100110b24:     	ldr	w3, [x11, x14, lsl #2]
100110b28:     	madd	w3, w2, w13, w3
100110b2c:     	str	w3, [x11, x14, lsl #2]
100110b30:     	cneg	x14, x12, le
100110b34:     	add	w3, w10, #0x1
100110b38:     	and	x3, x3, #0x3ffff
100110b3c:     	ldr	w4, [x11, x3, lsl #2]
100110b40:     	madd	w2, w2, w8, w4
100110b44:     	str	w2, [x11, x3, lsl #2]
100110b48:     	subs	w17, w17, w1
100110b4c:     	cneg	w2, w17, mi
100110b50:     	add	x10, x10, x14
100110b54:     	subs	w4, w2, #0x2
100110b58:     	b.lo	0x100110bac <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x16ac>
100110b5c:     	cmp	w9, w15
100110b60:     	cneg	w1, w19, le
100110b64:     	mul	w17, w1, w13
100110b68:     	mul	w1, w1, w8
100110b6c:     	cmp	w2, #0x11
100110b70:     	b.hs	0x100111adc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x25dc>
100110b74:     	mov	w3, #0x1                ; =1
100110b78:     	sub	w12, w2, w3
100110b7c:     	and	x16, x10, #0x3ffff
100110b80:     	ldr	w2, [x11, x16, lsl #2]
100110b84:     	add	w2, w2, w17
100110b88:     	str	w2, [x11, x16, lsl #2]
100110b8c:     	add	w16, w10, #0x1
100110b90:     	and	x16, x16, #0x3ffff
100110b94:     	ldr	w2, [x11, x16, lsl #2]
100110b98:     	add	w2, w2, w1
100110b9c:     	str	w2, [x11, x16, lsl #2]
100110ba0:     	add	x10, x10, x14
100110ba4:     	subs	w12, w12, #0x1
100110ba8:     	b.ne	0x100110b7c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x167c>
100110bac:     	and	w12, w9, #0xfc
100110bb0:     	orr	w14, w9, #0xffffff00
100110bb4:     	cmp	w9, w15
100110bb8:     	csel	w9, w12, w14, gt
100110bbc:     	and	x12, x10, #0x3ffff
100110bc0:     	ldr	w14, [x11, x12, lsl #2]
100110bc4:     	mul	w13, w9, w13
100110bc8:     	add	w13, w14, w13
100110bcc:     	str	w13, [x11, x12, lsl #2]
100110bd0:     	add	w10, w10, #0x1
100110bd4:     	and	x10, x10, #0x3ffff
100110bd8:     	mul	w8, w9, w8
100110bdc:     	ldr	w9, [x11, x10, lsl #2]
100110be0:     	add	w8, w9, w8
100110be4:     	str	w8, [x11, x10, lsl #2]
100110be8:     	ldur	w7, [x29, #-0xb4]
100110bec:     	ldur	w2, [x29, #-0xc4]
100110bf0:     	mov	w28, #0x100             ; =256
100110bf4:     	mov	w6, #0x200              ; =512
100110bf8:     	b	0x100111a10 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2510>
100110bfc:     	cmp	w11, #0x1
100110c00:     	b.ne	0x10011306c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b6c>
100110c04:     	lsl	w11, w12, #2
100110c08:     	lsl	w10, w10, #2
100110c0c:     	lsl	w12, w23, #2
100110c10:     	orr	x1, x11, x8, lsl #34
100110c14:     	orr	x2, x10, x9, lsl #34
100110c18:     	orr	x3, x12, x22, lsl #34
100110c1c:     	sub	x0, x29, #0xa0
100110c20:     	bl	0x1001132c0 <__RNvMNtCscJWRNQwFoZD_12sofel_raster6directNtB2_6Canvas5cubic>
100110c24:     	ldr	q5, [sp, #0x30]
100110c28:     	mov	w3, #-0x1               ; =-1
100110c2c:     	mov	w6, #0x200              ; =512
100110c30:     	ldr	q4, [sp]
100110c34:     	ldur	w2, [x29, #-0xc4]
100110c38:     	ldur	w7, [x29, #-0xb4]
100110c3c:     	b	0x100111a18 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2518>
100110c40:     	and	w8, w10, #0xfc
100110c44:     	add	w8, w8, w21, uxtb
100110c48:     	and	x10, x9, #0x3ffff
100110c4c:     	sub	w11, w6, w8
100110c50:     	ldur	x12, [x29, #-0xa0]
100110c54:     	ldr	w14, [x12, x10, lsl #2]
100110c58:     	madd	w11, w11, w13, w14
100110c5c:     	str	w11, [x12, x10, lsl #2]
100110c60:     	add	w9, w9, #0x1
100110c64:     	and	x9, x9, #0x3ffff
100110c68:     	ldr	w10, [x12, x9, lsl #2]
100110c6c:     	madd	w8, w13, w8, w10
100110c70:     	str	w8, [x12, x9, lsl #2]
100110c74:     	mov	x7, x0
100110c78:     	b	0x100111a1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x251c>
100110c7c:     	mov	w8, #0x0                ; =0
100110c80:     	mov	w9, #0xc0fd             ; =49405
100110c84:     	movk	w9, #0xfc0f, lsl #16
100110c88:     	umull	x9, w17, w9
100110c8c:     	lsr	x9, x9, #38
100110c90:     	clz	w11, w9
100110c94:     	mov	w17, #0x21              ; =33
100110c98:     	sub	w9, w17, w11
100110c9c:     	lsr	w4, w9, #1
100110ca0:     	sxtw	x14, w14
100110ca4:     	and	w11, w11, #0x3e
100110ca8:     	lsl	x14, x14, x11
100110cac:     	sxtw	x13, w13
100110cb0:     	lsl	x13, x13, x11
100110cb4:     	sub	w11, w17, w4
100110cb8:     	sxtw	x12, w12
100110cbc:     	lsl	x12, x12, x11
100110cc0:     	sxtw	x10, w10
100110cc4:     	lsl	x11, x10, x11
100110cc8:     	add	x10, x12, x14
100110ccc:     	add	x11, x11, x13
100110cd0:     	lsl	x9, x14, #1
100110cd4:     	lsl	x20, x13, #1
100110cd8:     	mov	x13, x9
100110cdc:     	lsl	x14, x16, #32
100110ce0:     	lsl	x15, x15, #32
100110ce4:     	ldur	w7, [x29, #-0xb4]
100110ce8:     	str	w4, [sp, #0xdc]
100110cec:     	str	x9, [sp, #0xe0]
100110cf0:     	stur	x20, [x29, #-0xc0]
100110cf4:     	b	0x100110d44 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1844>
100110cf8:     	and	w12, w22, #0xff
100110cfc:     	add	w12, w12, w1, uxtb
100110d00:     	and	x16, x17, #0x3ffff
100110d04:     	sub	w1, w6, w12
100110d08:     	ldur	x5, [x29, #-0xa0]
100110d0c:     	ldr	w7, [x5, x16, lsl #2]
100110d10:     	madd	w1, w1, w25, w7
100110d14:     	str	w1, [x5, x16, lsl #2]
100110d18:     	add	w16, w17, #0x1
100110d1c:     	and	x16, x16, #0x3ffff
100110d20:     	ldr	w17, [x5, x16, lsl #2]
100110d24:     	madd	w12, w25, w12, w17
100110d28:     	str	w12, [x5, x16, lsl #2]
100110d2c:     	ldur	w7, [x29, #-0xb4]
100110d30:     	add	w8, w8, #0x1
100110d34:     	add	x10, x10, x13
100110d38:     	add	x11, x11, x20
100110d3c:     	lsr	w9, w8, w4
100110d40:     	cbnz	w9, 0x10011144c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1f4c>
100110d44:     	add	x14, x10, x14
100110d48:     	add	x15, x11, x15
100110d4c:     	lsr	x1, x14, #32
100110d50:     	ldp	w22, w24, [x29, #-0x90]
100110d54:     	lsr	x16, x15, #32
100110d58:     	stp	w1, w16, [x29, #-0x90]
100110d5c:     	subs	w25, w16, w24
100110d60:     	b.eq	0x100110d30 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1830>
100110d64:     	asr	w12, w22, #8
100110d68:     	asr	w23, w24, #8
100110d6c:     	asr	w7, w1, #8
100110d70:     	asr	w27, w16, #8
100110d74:     	ldur	x5, [x29, #-0x98]
100110d78:     	mul	x21, x5, x23
100110d7c:     	add	x17, x21, x12
100110d80:     	cmp	w12, w7
100110d84:     	b.ne	0x100110d90 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1890>
100110d88:     	cmp	w23, w27
100110d8c:     	b.eq	0x100110cf8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x17f8>
100110d90:     	cmp	w1, w22
100110d94:     	b.ne	0x100110e20 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1920>
100110d98:     	ubfiz	w1, w1, #1, #8
100110d9c:     	cmp	w16, w24
100110da0:     	csel	w7, w28, wzr, gt
100110da4:     	sub	w20, w7, w24, uxtb
100110da8:     	and	x25, x17, #0x3ffff
100110dac:     	sub	w9, w6, w1
100110db0:     	ldur	x7, [x29, #-0xa0]
100110db4:     	ldr	w26, [x7, x25, lsl #2]
100110db8:     	madd	w26, w20, w9, w26
100110dbc:     	str	w26, [x7, x25, lsl #2]
100110dc0:     	cneg	x26, x5, le
100110dc4:     	add	w25, w17, #0x1
100110dc8:     	and	x25, x25, #0x3ffff
100110dcc:     	mov	w9, #0x100              ; =256
100110dd0:     	ldr	w28, [x7, x25, lsl #2]
100110dd4:     	madd	w20, w20, w1, w28
100110dd8:     	str	w20, [x7, x25, lsl #2]
100110ddc:     	subs	w20, w23, w27
100110de0:     	cneg	w27, w20, mi
100110de4:     	add	x17, x17, x26
100110de8:     	subs	w20, w27, #0x2
100110dec:     	b.lo	0x100110f48 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1a48>
100110df0:     	cmp	w16, w24
100110df4:     	cneg	w23, w9, le
100110df8:     	sub	w9, w6, w1
100110dfc:     	stur	w9, [x29, #-0xe0]
100110e00:     	sub	w9, w6, w1
100110e04:     	mul	w30, w23, w9
100110e08:     	mul	w28, w23, w1
100110e0c:     	cmp	w27, #0x11
100110e10:     	b.hs	0x100111018 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1b18>
100110e14:     	mov	w5, #0x1                ; =1
100110e18:     	ldur	x20, [x29, #-0xc0]
100110e1c:     	b	0x1001113d8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1ed8>
100110e20:     	sub	w26, w1, w22
100110e24:     	subs	w9, w12, w7
100110e28:     	cneg	w9, w9, mi
100110e2c:     	subs	w12, w23, w27
100110e30:     	cneg	w12, w12, mi
100110e34:     	add	w7, w12, w9
100110e38:     	cmp	w26, #0x0
100110e3c:     	b.le	0x100110f58 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1a58>
100110e40:     	and	w27, w22, #0xff
100110e44:     	and	w28, w24, #0xff
100110e48:     	ldur	x24, [x29, #-0xa0]
100110e4c:     	cmp	w25, #0x0
100110e50:     	b.le	0x1001110dc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1bdc>
100110e54:     	mov	x30, x0
100110e58:     	cbz	w7, 0x100110f04 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1a04>
100110e5c:     	lsl	w12, w26, #8
100110e60:     	lsl	w21, w25, #8
100110e64:     	madd	w9, w25, w27, w12
100110e68:     	madd	w13, w28, w26, w21
100110e6c:     	sub	w22, w9, w13
100110e70:     	mov	w4, #-0x1               ; =-1
100110e74:     	mov	w3, #0x200              ; =512
100110e78:     	mov	w0, #0x100              ; =256
100110e7c:     	sub	w9, w12, w22
100110e80:     	add	w13, w22, w21
100110e84:     	cmn	w22, #0x1
100110e88:     	csel	w20, w26, w25, gt
100110e8c:     	udiv	w20, w4, w20
100110e90:     	csel	w9, w9, w13, gt
100110e94:     	umull	x9, w20, w9
100110e98:     	lsr	x9, x9, #32
100110e9c:     	csel	w13, w0, w9, gt
100110ea0:     	csel	w20, w9, w0, gt
100110ea4:     	sub	w20, w20, w28
100110ea8:     	and	x23, x17, #0x3ffff
100110eac:     	add	w13, w13, w27
100110eb0:     	sub	w27, w3, w13
100110eb4:     	ldr	w28, [x24, x23, lsl #2]
100110eb8:     	madd	w27, w27, w20, w28
100110ebc:     	str	w27, [x24, x23, lsl #2]
100110ec0:     	add	x23, x17, #0x1
100110ec4:     	and	x23, x23, #0x3ffff
100110ec8:     	ldr	w27, [x24, x23, lsl #2]
100110ecc:     	madd	w13, w20, w13, w27
100110ed0:     	str	w13, [x24, x23, lsl #2]
100110ed4:     	add	x13, x17, x5
100110ed8:     	tst	w22, #0x80000000
100110edc:     	csel	w28, w9, wzr, eq
100110ee0:     	csel	w27, wzr, w9, eq
100110ee4:     	csneg	w9, w12, w21, ne
100110ee8:     	csinc	x17, x13, x17, ne
100110eec:     	add	w22, w9, w22
100110ef0:     	subs	w7, w7, #0x1
100110ef4:     	b.ne	0x100110e7c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x197c>
100110ef8:     	ldur	x24, [x29, #-0xa0]
100110efc:     	mov	w6, #0x200              ; =512
100110f00:     	mov	w3, #-0x1               ; =-1
100110f04:     	and	w9, w16, #0xff
100110f08:     	sub	w9, w9, w28
100110f0c:     	add	w12, w27, w1, uxtb
100110f10:     	and	x13, x17, #0x3ffff
100110f14:     	sub	w16, w6, w12
100110f18:     	ldr	w1, [x24, x13, lsl #2]
100110f1c:     	madd	w16, w16, w9, w1
100110f20:     	str	w16, [x24, x13, lsl #2]
100110f24:     	add	w13, w17, #0x1
100110f28:     	and	x13, x13, #0x3ffff
100110f2c:     	ldr	w16, [x24, x13, lsl #2]
100110f30:     	madd	w9, w12, w9, w16
100110f34:     	str	w9, [x24, x13, lsl #2]
100110f38:     	mov	w28, #0x100             ; =256
100110f3c:     	mov	x0, x30
100110f40:     	ldur	w7, [x29, #-0xb4]
100110f44:     	b	0x100111290 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1d90>
100110f48:     	sub	w9, w6, w1
100110f4c:     	stur	w9, [x29, #-0xe0]
100110f50:     	ldur	x20, [x29, #-0xc0]
100110f54:     	b	0x10011140c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1f0c>
100110f58:     	neg	w27, w26
100110f5c:     	cmp	w25, #0x0
100110f60:     	b.le	0x1001111a0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1ca0>
100110f64:     	and	w21, w22, #0xff
100110f68:     	and	w22, w24, #0xff
100110f6c:     	ldur	x12, [x29, #-0xa0]
100110f70:     	cbz	w7, 0x1001112a0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1da0>
100110f74:     	lsl	w23, w27, #8
100110f78:     	sub	w9, w23, #0x1
100110f7c:     	sub	w4, w23, #0x1
100110f80:     	madd	w9, w22, w26, w9
100110f84:     	msub	w26, w25, w21, w9
100110f88:     	sub	w9, w4, w26
100110f8c:     	cmn	w26, #0x1
100110f90:     	csel	w20, w27, w25, gt
100110f94:     	udiv	w20, w3, w20
100110f98:     	csinv	w9, w9, w26, gt
100110f9c:     	umull	x9, w20, w9
100110fa0:     	lsr	x9, x9, #32
100110fa4:     	csel	w20, wzr, w9, gt
100110fa8:     	csel	w30, w9, w28, gt
100110fac:     	add	w20, w20, w21
100110fb0:     	and	x13, x17, #0x3ffff
100110fb4:     	csinv	x24, x5, xzr, le
100110fb8:     	csel	w21, w28, w9, gt
100110fbc:     	sub	w22, w30, w22
100110fc0:     	sub	w30, w6, w20
100110fc4:     	ldr	w28, [x12, x13, lsl #2]
100110fc8:     	madd	w28, w30, w22, w28
100110fcc:     	str	w28, [x12, x13, lsl #2]
100110fd0:     	neg	w13, w25, lsl #8
100110fd4:     	csel	w13, w13, w23, gt
100110fd8:     	add	w28, w17, #0x1
100110fdc:     	and	x28, x28, #0x3ffff
100110fe0:     	ldr	w30, [x12, x28, lsl #2]
100110fe4:     	madd	w20, w22, w20, w30
100110fe8:     	str	w20, [x12, x28, lsl #2]
100110fec:     	mov	w28, #0x100             ; =256
100110ff0:     	bic	w22, w9, w26, asr #31
100110ff4:     	add	x17, x17, x24
100110ff8:     	add	w26, w13, w26
100110ffc:     	subs	w7, w7, #0x1
100111000:     	b.ne	0x100110f88 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1a88>
100111004:     	ldur	x12, [x29, #-0xa0]
100111008:     	ldur	w7, [x29, #-0xb4]
10011100c:     	ldur	x20, [x29, #-0xc0]
100111010:     	ldr	w4, [sp, #0xdc]
100111014:     	b	0x1001112a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1da4>
100111018:     	lsr	w9, w24, #8
10011101c:     	str	w9, [sp, #0xd8]
100111020:     	mul	w23, w5, w9
100111024:     	add	w23, w23, w22, lsr #8
100111028:     	mov	w9, #0xfffd             ; =65533
10011102c:     	movk	w9, #0x3, lsl #16
100111030:     	sub	w9, w9, w23
100111034:     	and	w9, w9, #0x3ffff
100111038:     	and	w25, w20, #0x3ffff
10011103c:     	cmp	w9, w25
100111040:     	b.lo	0x1001113d0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1ed0>
100111044:     	cmp	x26, #0x1
100111048:     	b.ne	0x1001113d0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1ed0>
10011104c:     	mov	w9, #0x3fffe            ; =262142
100111050:     	sub	w9, w9, w23
100111054:     	and	w23, w20, #0x3ffff
100111058:     	and	w9, w9, #0x3ffff
10011105c:     	cmp	w9, w23
100111060:     	b.lo	0x1001113b0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1eb0>
100111064:     	lsr	w9, w20, #18
100111068:     	cbnz	w9, 0x1001113b8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1eb8>
10011106c:     	ldr	w9, [sp, #0xd8]
100111070:     	mul	w9, w5, w9
100111074:     	add	w9, w9, w22, lsr #8
100111078:     	lsl	w9, w9, #2
10011107c:     	add	w2, w9, #0x4
100111080:     	and	x2, x2, #0xffffc
100111084:     	add	x4, x7, #0x4
100111088:     	ubfiz	x5, x20, #2, #32
10011108c:     	add	w9, w9, #0x8
100111090:     	and	x3, x9, #0xffffc
100111094:     	add	x4, x4, x5
100111098:     	add	x9, x4, x3
10011109c:     	add	x5, x7, x2
1001110a0:     	cmp	x5, x9
1001110a4:     	b.hs	0x100111324 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1e24>
1001110a8:     	add	x9, x4, x2
1001110ac:     	add	x2, x7, x3
1001110b0:     	cmp	x2, x9
1001110b4:     	b.hs	0x100111324 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1e24>
1001110b8:     	mov	w5, #0x1                ; =1
1001110bc:     	ldur	w2, [x29, #-0xc4]
1001110c0:     	mov	w6, #0x200              ; =512
1001110c4:     	mov	w3, #-0x1               ; =-1
1001110c8:     	ldr	x19, [sp, #0xd0]
1001110cc:     	ldr	w4, [sp, #0xdc]
1001110d0:     	ldr	x13, [sp, #0xe0]
1001110d4:     	ldur	x20, [x29, #-0xc0]
1001110d8:     	b	0x1001113d8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1ed8>
1001110dc:     	cbz	w7, 0x1001112e0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1de0>
1001110e0:     	mov	x30, x0
1001110e4:     	neg	w12, w25
1001110e8:     	lsl	w21, w26, #8
1001110ec:     	lsl	w22, w12, #8
1001110f0:     	mov	w4, #-0x1               ; =-1
1001110f4:     	mov	w3, #0x200              ; =512
1001110f8:     	mov	w0, #0x100              ; =256
1001110fc:     	sub	w9, w0, w27
100111100:     	mul	w13, w28, w26
100111104:     	madd	w23, w9, w25, w13
100111108:     	cmn	w23, #0x1
10011110c:     	csel	w9, w26, w12, gt
100111110:     	udiv	w9, w4, w9
100111114:     	csel	w13, wzr, w22, gt
100111118:     	add	w13, w13, w23
10011111c:     	umull	x9, w9, w13
100111120:     	lsr	x9, x9, #32
100111124:     	csel	w13, w0, w9, gt
100111128:     	bic	w20, w9, w23, asr #31
10011112c:     	sub	w20, w20, w28
100111130:     	and	x25, x17, #0x3ffff
100111134:     	add	w13, w13, w27
100111138:     	sub	w27, w3, w13
10011113c:     	ldr	w28, [x24, x25, lsl #2]
100111140:     	madd	w27, w27, w20, w28
100111144:     	str	w27, [x24, x25, lsl #2]
100111148:     	add	x25, x17, #0x1
10011114c:     	and	x25, x25, #0x3ffff
100111150:     	ldr	w27, [x24, x25, lsl #2]
100111154:     	madd	w13, w20, w13, w27
100111158:     	str	w13, [x24, x25, lsl #2]
10011115c:     	sub	x13, x17, x5
100111160:     	tst	w23, #0x80000000
100111164:     	csel	w28, w9, w0, eq
100111168:     	csel	w27, wzr, w9, eq
10011116c:     	csneg	w9, w21, w22, ne
100111170:     	csinc	x17, x13, x17, ne
100111174:     	add	w23, w9, w23
100111178:     	subs	w7, w7, #0x1
10011117c:     	b.ne	0x100111108 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1c08>
100111180:     	ldur	x24, [x29, #-0xa0]
100111184:     	mov	w6, #0x200              ; =512
100111188:     	mov	w3, #-0x1               ; =-1
10011118c:     	mov	x0, x30
100111190:     	ldur	w7, [x29, #-0xb4]
100111194:     	ldr	w4, [sp, #0xdc]
100111198:     	ldur	x20, [x29, #-0xc0]
10011119c:     	b	0x1001112e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1de4>
1001111a0:     	and	w2, w22, #0xff
1001111a4:     	and	w3, w24, #0xff
1001111a8:     	ldur	x12, [x29, #-0xa0]
1001111ac:     	cbz	w7, 0x100111244 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1d44>
1001111b0:     	neg	w4, w25
1001111b4:     	mul	w9, w25, w2
1001111b8:     	msub	w21, w3, w26, w9
1001111bc:     	mov	w13, #0x200             ; =512
1001111c0:     	mov	w19, #-0x1              ; =-1
1001111c4:     	cmp	w21, #0x0
1001111c8:     	cneg	w9, w21, mi
1001111cc:     	cmn	w21, #0x1
1001111d0:     	csel	w20, w27, w4, gt
1001111d4:     	udiv	w20, w19, w20
1001111d8:     	umull	x9, w20, w9
1001111dc:     	lsr	x9, x9, #32
1001111e0:     	csel	w20, wzr, w9, gt
1001111e4:     	bic	w22, w9, w21, asr #31
1001111e8:     	sub	w3, w22, w3
1001111ec:     	and	x22, x17, #0x3ffff
1001111f0:     	add	w2, w20, w2
1001111f4:     	sub	w20, w13, w2
1001111f8:     	ldr	w23, [x12, x22, lsl #2]
1001111fc:     	madd	w20, w20, w3, w23
100111200:     	str	w20, [x12, x22, lsl #2]
100111204:     	add	w20, w17, #0x1
100111208:     	and	x20, x20, #0x3ffff
10011120c:     	ldr	w22, [x12, x20, lsl #2]
100111210:     	madd	w2, w3, w2, w22
100111214:     	str	w2, [x12, x20, lsl #2]
100111218:     	sub	x20, x17, #0x1
10011121c:     	sub	x17, x17, x5
100111220:     	tst	w21, #0x80000000
100111224:     	csel	w3, w9, w28, eq
100111228:     	csel	w2, w28, w9, eq
10011122c:     	csneg	w9, w25, w26, eq
100111230:     	csel	x17, x20, x17, eq
100111234:     	add	w21, w21, w9, lsl #8
100111238:     	subs	w7, w7, #0x1
10011123c:     	b.ne	0x1001111c4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1cc4>
100111240:     	ldur	x12, [x29, #-0xa0]
100111244:     	and	w9, w16, #0xff
100111248:     	sub	w9, w9, w3
10011124c:     	add	w16, w2, w1, uxtb
100111250:     	and	x1, x17, #0x3ffff
100111254:     	mov	w13, #0x200             ; =512
100111258:     	sub	w2, w13, w16
10011125c:     	ldr	w3, [x12, x1, lsl #2]
100111260:     	madd	w2, w2, w9, w3
100111264:     	str	w2, [x12, x1, lsl #2]
100111268:     	add	w17, w17, #0x1
10011126c:     	and	x17, x17, #0x3ffff
100111270:     	ldr	w1, [x12, x17, lsl #2]
100111274:     	madd	w9, w16, w9, w1
100111278:     	str	w9, [x12, x17, lsl #2]
10011127c:     	mov	w6, #0x200              ; =512
100111280:     	ldur	w7, [x29, #-0xb4]
100111284:     	ldur	w2, [x29, #-0xc4]
100111288:     	mov	w3, #-0x1               ; =-1
10011128c:     	ldr	x19, [sp, #0xd0]
100111290:     	ldr	w4, [sp, #0xdc]
100111294:     	ldr	x13, [sp, #0xe0]
100111298:     	ldur	x20, [x29, #-0xc0]
10011129c:     	b	0x100110d30 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1830>
1001112a0:     	ldur	w7, [x29, #-0xb4]
1001112a4:     	and	w9, w16, #0xff
1001112a8:     	sub	w9, w9, w22
1001112ac:     	add	w13, w21, w1, uxtb
1001112b0:     	and	x16, x17, #0x3ffff
1001112b4:     	sub	w1, w6, w13
1001112b8:     	ldr	w5, [x12, x16, lsl #2]
1001112bc:     	madd	w1, w1, w9, w5
1001112c0:     	str	w1, [x12, x16, lsl #2]
1001112c4:     	add	w16, w17, #0x1
1001112c8:     	and	x16, x16, #0x3ffff
1001112cc:     	ldr	w17, [x12, x16, lsl #2]
1001112d0:     	madd	w9, w13, w9, w17
1001112d4:     	str	w9, [x12, x16, lsl #2]
1001112d8:     	ldr	x13, [sp, #0xe0]
1001112dc:     	b	0x100110d30 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1830>
1001112e0:     	ldur	w7, [x29, #-0xb4]
1001112e4:     	and	w9, w16, #0xff
1001112e8:     	sub	w9, w9, w28
1001112ec:     	add	w12, w27, w1, uxtb
1001112f0:     	and	x13, x17, #0x3ffff
1001112f4:     	sub	w16, w6, w12
1001112f8:     	ldr	w1, [x24, x13, lsl #2]
1001112fc:     	madd	w16, w16, w9, w1
100111300:     	str	w16, [x24, x13, lsl #2]
100111304:     	add	w13, w17, #0x1
100111308:     	and	x13, x13, #0x3ffff
10011130c:     	ldr	w16, [x24, x13, lsl #2]
100111310:     	madd	w9, w12, w9, w16
100111314:     	str	w9, [x24, x13, lsl #2]
100111318:     	mov	w28, #0x100             ; =256
10011131c:     	ldr	x13, [sp, #0xe0]
100111320:     	b	0x100110d30 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1830>
100111324:     	sub	w2, w27, #0x1
100111328:     	and	x3, x2, #0x7ffffff8
10011132c:     	add	x17, x17, x3
100111330:     	dup.4s	v0, w30
100111334:     	orr	w5, w3, #0x1
100111338:     	dup.4s	v1, w28
10011133c:     	add	x9, x26, x21
100111340:     	add	x12, x9, x12
100111344:     	and	x4, x2, #0x7ffffff8
100111348:     	and	x9, x12, #0x3ffff
10011134c:     	add	x9, x7, x9, lsl #2
100111350:     	ldp	q2, q3, [x9]
100111354:     	add.4s	v2, v2, v0
100111358:     	add.4s	v3, v3, v0
10011135c:     	stp	q2, q3, [x9]
100111360:     	add	w9, w12, #0x1
100111364:     	and	x9, x9, #0x3ffff
100111368:     	add	x9, x7, x9, lsl #2
10011136c:     	ldp	q2, q3, [x9]
100111370:     	add.4s	v2, v2, v1
100111374:     	add.4s	v3, v3, v1
100111378:     	stp	q2, q3, [x9]
10011137c:     	add	x12, x12, #0x8
100111380:     	subs	x4, x4, #0x8
100111384:     	b.ne	0x100111348 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1e48>
100111388:     	cmp	x3, x2
10011138c:     	ldur	w2, [x29, #-0xc4]
100111390:     	mov	w6, #0x200              ; =512
100111394:     	mov	w3, #-0x1               ; =-1
100111398:     	ldr	x19, [sp, #0xd0]
10011139c:     	ldr	w4, [sp, #0xdc]
1001113a0:     	ldr	x13, [sp, #0xe0]
1001113a4:     	ldur	x20, [x29, #-0xc0]
1001113a8:     	b.ne	0x1001113d8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1ed8>
1001113ac:     	b	0x10011140c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1f0c>
1001113b0:     	mov	w6, #0x200              ; =512
1001113b4:     	b	0x1001113d0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1ed0>
1001113b8:     	ldur	w2, [x29, #-0xc4]
1001113bc:     	mov	w6, #0x200              ; =512
1001113c0:     	mov	w3, #-0x1               ; =-1
1001113c4:     	ldr	x19, [sp, #0xd0]
1001113c8:     	ldr	w4, [sp, #0xdc]
1001113cc:     	ldr	x13, [sp, #0xe0]
1001113d0:     	ldur	x20, [x29, #-0xc0]
1001113d4:     	mov	w5, #0x1                ; =1
1001113d8:     	sub	w12, w27, w5
1001113dc:     	and	x9, x17, #0x3ffff
1001113e0:     	ldr	w5, [x7, x9, lsl #2]
1001113e4:     	add	w5, w5, w30
1001113e8:     	str	w5, [x7, x9, lsl #2]
1001113ec:     	add	w9, w17, #0x1
1001113f0:     	and	x9, x9, #0x3ffff
1001113f4:     	ldr	w5, [x7, x9, lsl #2]
1001113f8:     	add	w5, w5, w28
1001113fc:     	str	w5, [x7, x9, lsl #2]
100111400:     	add	x17, x17, x26
100111404:     	subs	w12, w12, #0x1
100111408:     	b.ne	0x1001113dc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1edc>
10011140c:     	cmp	w16, w24
100111410:     	mov	w9, #-0x100             ; =-256
100111414:     	csel	w9, wzr, w9, gt
100111418:     	bfxil	w9, w16, #0, #8
10011141c:     	and	x12, x17, #0x3ffff
100111420:     	ldr	w16, [x7, x12, lsl #2]
100111424:     	ldur	w5, [x29, #-0xe0]
100111428:     	madd	w16, w9, w5, w16
10011142c:     	str	w16, [x7, x12, lsl #2]
100111430:     	add	w12, w17, #0x1
100111434:     	and	x12, x12, #0x3ffff
100111438:     	ldr	w16, [x7, x12, lsl #2]
10011143c:     	madd	w9, w9, w1, w16
100111440:     	str	w9, [x7, x12, lsl #2]
100111444:     	mov	w28, #0x100             ; =256
100111448:     	b	0x100110d2c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x182c>
10011144c:     	ldr	x4, [sp, #0xb8]
100111450:     	ldr	x26, [sp, #0xe8]
100111454:     	b	0x100111a1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x251c>
100111458:     	sub	w15, w10, w21
10011145c:     	subs	w12, w5, w1
100111460:     	cneg	w12, w12, mi
100111464:     	subs	w16, w16, w17
100111468:     	cneg	w16, w16, mi
10011146c:     	add	w12, w16, w12
100111470:     	cmp	w15, #0x0
100111474:     	b.le	0x100111578 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2078>
100111478:     	and	w16, w21, #0xff
10011147c:     	and	w17, w14, #0xff
100111480:     	ldur	x14, [x29, #-0xa0]
100111484:     	lsl	w1, w15, #8
100111488:     	cmp	w13, #0x0
10011148c:     	b.le	0x1001117a0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x22a0>
100111490:     	cbz	w12, 0x100111840 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2340>
100111494:     	lsl	w2, w13, #8
100111498:     	madd	w3, w13, w16, w1
10011149c:     	madd	w4, w17, w15, w2
1001114a0:     	sub	w3, w3, w4
1001114a4:     	mov	w19, #0x100             ; =256
1001114a8:     	mov	w21, #0x200             ; =512
1001114ac:     	mov	w22, #-0x1              ; =-1
1001114b0:     	sub	w4, w1, w3
1001114b4:     	add	w5, w3, w2
1001114b8:     	cmn	w3, #0x1
1001114bc:     	csel	w7, w15, w13, gt
1001114c0:     	udiv	w7, w22, w7
1001114c4:     	csel	w4, w4, w5, gt
1001114c8:     	umull	x4, w7, w4
1001114cc:     	lsr	x4, x4, #32
1001114d0:     	csel	w5, w19, w4, gt
1001114d4:     	csel	w7, w4, w19, gt
1001114d8:     	sub	w17, w7, w17
1001114dc:     	and	x7, x9, #0x3ffff
1001114e0:     	add	w16, w5, w16
1001114e4:     	sub	w5, w21, w16
1001114e8:     	ldr	w20, [x14, x7, lsl #2]
1001114ec:     	madd	w5, w5, w17, w20
1001114f0:     	str	w5, [x14, x7, lsl #2]
1001114f4:     	add	x5, x9, #0x1
1001114f8:     	and	x5, x5, #0x3ffff
1001114fc:     	ldr	w7, [x14, x5, lsl #2]
100111500:     	madd	w16, w17, w16, w7
100111504:     	str	w16, [x14, x5, lsl #2]
100111508:     	add	x5, x9, x11
10011150c:     	tst	w3, #0x80000000
100111510:     	csel	w17, w4, wzr, eq
100111514:     	csel	w16, wzr, w4, eq
100111518:     	csneg	w4, w1, w2, ne
10011151c:     	csinc	x9, x5, x9, ne
100111520:     	add	w3, w4, w3
100111524:     	subs	w12, w12, #0x1
100111528:     	b.ne	0x1001114b0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1fb0>
10011152c:     	b	0x10011183c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x233c>
100111530:     	mov	x7, x0
100111534:     	and	w11, w8, #0xfc
100111538:     	orr	w15, w8, #0xffffff00
10011153c:     	nop
100111540:     	cmp	w8, w14
100111544:     	csel	w8, w11, w15, gt
100111548:     	and	x11, x9, #0x3ffff
10011154c:     	ldr	w14, [x12, x11, lsl #2]
100111550:     	mul	w13, w8, w13
100111554:     	add	w13, w14, w13
100111558:     	str	w13, [x12, x11, lsl #2]
10011155c:     	add	w9, w9, #0x1
100111560:     	and	x9, x9, #0x3ffff
100111564:     	mul	w8, w8, w10
100111568:     	ldr	w10, [x12, x9, lsl #2]
10011156c:     	add	w8, w10, w8
100111570:     	str	w8, [x12, x9, lsl #2]
100111574:     	b	0x100111a1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x251c>
100111578:     	neg	w16, w15
10011157c:     	and	w17, w21, #0xff
100111580:     	and	w1, w14, #0xff
100111584:     	cmp	w13, #0x0
100111588:     	b.le	0x100111924 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2424>
10011158c:     	ldur	x14, [x29, #-0xa0]
100111590:     	cbz	w12, 0x1001119c4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x24c4>
100111594:     	lsl	w2, w16, #8
100111598:     	neg	w3, w13, lsl #8
10011159c:     	sub	w4, w2, #0x1
1001115a0:     	madd	w15, w1, w15, w4
1001115a4:     	msub	w15, w13, w17, w15
1001115a8:     	mov	w19, #0x100             ; =256
1001115ac:     	mov	w24, #0x200             ; =512
1001115b0:     	mov	w25, #-0x1              ; =-1
1001115b4:     	sub	w5, w4, w15
1001115b8:     	cmn	w15, #0x1
1001115bc:     	csel	w7, w16, w13, gt
1001115c0:     	udiv	w7, w25, w7
1001115c4:     	csinv	w5, w5, w15, gt
1001115c8:     	umull	x5, w7, w5
1001115cc:     	lsr	x5, x5, #32
1001115d0:     	csel	w7, wzr, w5, gt
1001115d4:     	csel	w20, w5, w19, gt
1001115d8:     	add	w7, w7, w17
1001115dc:     	and	x21, x9, #0x3ffff
1001115e0:     	csinv	x22, x11, xzr, le
1001115e4:     	csel	w17, w19, w5, gt
1001115e8:     	sub	w1, w20, w1
1001115ec:     	sub	w20, w24, w7
1001115f0:     	ldr	w23, [x14, x21, lsl #2]
1001115f4:     	madd	w20, w20, w1, w23
1001115f8:     	str	w20, [x14, x21, lsl #2]
1001115fc:     	csel	w20, w3, w2, gt
100111600:     	add	w21, w9, #0x1
100111604:     	and	x21, x21, #0x3ffff
100111608:     	ldr	w23, [x14, x21, lsl #2]
10011160c:     	madd	w1, w1, w7, w23
100111610:     	str	w1, [x14, x21, lsl #2]
100111614:     	bic	w1, w5, w15, asr #31
100111618:     	add	x9, x9, x22
10011161c:     	add	w15, w20, w15
100111620:     	subs	w12, w12, #0x1
100111624:     	b.ne	0x1001115b4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x20b4>
100111628:     	b	0x1001119c0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x24c0>
10011162c:     	and	w8, w11, #0xfc
100111630:     	add	w8, w8, w16, uxtb
100111634:     	and	x9, x10, #0x3ffff
100111638:     	mov	w6, #0x200              ; =512
10011163c:     	sub	w11, w6, w8
100111640:     	ldur	x12, [x29, #-0xa0]
100111644:     	ldr	w14, [x12, x9, lsl #2]
100111648:     	madd	w11, w11, w13, w14
10011164c:     	str	w11, [x12, x9, lsl #2]
100111650:     	add	w9, w10, #0x1
100111654:     	and	x9, x9, #0x3ffff
100111658:     	ldr	w10, [x12, x9, lsl #2]
10011165c:     	madd	w8, w13, w8, w10
100111660:     	str	w8, [x12, x9, lsl #2]
100111664:     	ldr	x19, [sp, #0xd0]
100111668:     	ldr	x4, [sp, #0xb8]
10011166c:     	ldur	w7, [x29, #-0xb4]
100111670:     	b	0x100111a1c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x251c>
100111674:     	lsr	w2, w14, #8
100111678:     	mul	w3, w11, w2
10011167c:     	and	w4, w20, #0x3ffff
100111680:     	add	w3, w3, w21, lsr #8
100111684:     	mov	w19, #0xfffd            ; =65533
100111688:     	movk	w19, #0x3, lsl #16
10011168c:     	sub	w22, w19, w3
100111690:     	and	w23, w22, #0x3ffff
100111694:     	mov	w22, #0x1               ; =1
100111698:     	cmp	w23, w4
10011169c:     	b.lo	0x10011092c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x142c>
1001116a0:     	cmp	x15, #0x1
1001116a4:     	b.ne	0x10011092c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x142c>
1001116a8:     	mov	w4, #0x3fffe            ; =262142
1001116ac:     	sub	w3, w4, w3
1001116b0:     	and	w4, w20, #0x3ffff
1001116b4:     	and	w3, w3, #0x3ffff
1001116b8:     	cmp	w3, w4
1001116bc:     	b.lo	0x10011092c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x142c>
1001116c0:     	lsr	w3, w20, #18
1001116c4:     	cbnz	w3, 0x10011092c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x142c>
1001116c8:     	mul	w11, w11, w2
1001116cc:     	add	w11, w11, w21, lsr #8
1001116d0:     	lsl	w4, w11, #2
1001116d4:     	add	w11, w4, #0x4
1001116d8:     	and	x11, x11, #0xffffc
1001116dc:     	add	x2, x12, #0x4
1001116e0:     	ubfiz	x3, x20, #2, #32
1001116e4:     	add	w4, w4, #0x8
1001116e8:     	and	x4, x4, #0xffffc
1001116ec:     	add	x20, x2, x4
1001116f0:     	add	x20, x20, x3
1001116f4:     	add	x21, x12, x11
1001116f8:     	cmp	x21, x20
1001116fc:     	b.hs	0x100111714 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2214>
100111700:     	add	x11, x2, x11
100111704:     	add	x11, x11, x3
100111708:     	add	x2, x12, x4
10011170c:     	cmp	x2, x11
100111710:     	b.lo	0x10011092c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x142c>
100111714:     	sub	w11, w1, #0x1
100111718:     	and	x2, x11, #0x7ffffff8
10011171c:     	add	x9, x9, x2
100111720:     	dup.4s	v0, w16
100111724:     	orr	w22, w2, #0x1
100111728:     	dup.4s	v1, w17
10011172c:     	add	x3, x15, x7
100111730:     	add	x3, x3, x5
100111734:     	and	x4, x11, #0x7ffffff8
100111738:     	and	x5, x3, #0x3ffff
10011173c:     	add	x5, x12, x5, lsl #2
100111740:     	ldp	q2, q3, [x5]
100111744:     	add.4s	v2, v2, v0
100111748:     	add.4s	v3, v3, v0
10011174c:     	stp	q2, q3, [x5]
100111750:     	add	w5, w3, #0x1
100111754:     	and	x5, x5, #0x3ffff
100111758:     	add	x5, x12, x5, lsl #2
10011175c:     	ldp	q2, q3, [x5]
100111760:     	add.4s	v2, v2, v1
100111764:     	add.4s	v3, v3, v1
100111768:     	stp	q2, q3, [x5]
10011176c:     	add	x3, x3, #0x8
100111770:     	subs	x4, x4, #0x8
100111774:     	b.ne	0x100111738 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2238>
100111778:     	cmp	x2, x11
10011177c:     	ldur	w7, [x29, #-0xb4]
100111780:     	ldur	w2, [x29, #-0xc4]
100111784:     	mov	w28, #0x100             ; =256
100111788:     	mov	w6, #0x200              ; =512
10011178c:     	mov	w3, #-0x1               ; =-1
100111790:     	ldr	x19, [sp, #0xd0]
100111794:     	ldr	x4, [sp, #0xb8]
100111798:     	b.ne	0x100110948 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1448>
10011179c:     	b	0x100111534 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2034>
1001117a0:     	cbz	w12, 0x100111840 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2340>
1001117a4:     	neg	w2, w13
1001117a8:     	lsl	w3, w2, #8
1001117ac:     	mov	w19, #0x100             ; =256
1001117b0:     	sub	w4, w19, w16
1001117b4:     	mul	w5, w17, w15
1001117b8:     	madd	w13, w4, w13, w5
1001117bc:     	mov	w21, #0x200             ; =512
1001117c0:     	mov	w22, #-0x1              ; =-1
1001117c4:     	cmn	w13, #0x1
1001117c8:     	csel	w4, w15, w2, gt
1001117cc:     	udiv	w4, w22, w4
1001117d0:     	csel	w5, wzr, w3, gt
1001117d4:     	add	w5, w5, w13
1001117d8:     	umull	x4, w4, w5
1001117dc:     	lsr	x4, x4, #32
1001117e0:     	csel	w5, w19, w4, gt
1001117e4:     	bic	w7, w4, w13, asr #31
1001117e8:     	sub	w17, w7, w17
1001117ec:     	and	x7, x9, #0x3ffff
1001117f0:     	add	w16, w5, w16
1001117f4:     	sub	w5, w21, w16
1001117f8:     	ldr	w20, [x14, x7, lsl #2]
1001117fc:     	madd	w5, w5, w17, w20
100111800:     	str	w5, [x14, x7, lsl #2]
100111804:     	add	x5, x9, #0x1
100111808:     	and	x5, x5, #0x3ffff
10011180c:     	ldr	w7, [x14, x5, lsl #2]
100111810:     	madd	w16, w17, w16, w7
100111814:     	str	w16, [x14, x5, lsl #2]
100111818:     	sub	x5, x9, x11
10011181c:     	tst	w13, #0x80000000
100111820:     	csel	w17, w4, w19, eq
100111824:     	csel	w16, wzr, w4, eq
100111828:     	csneg	w4, w1, w3, ne
10011182c:     	csinc	x9, x5, x9, ne
100111830:     	add	w13, w4, w13
100111834:     	subs	w12, w12, #0x1
100111838:     	b.ne	0x1001117c4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x22c4>
10011183c:     	ldur	x14, [x29, #-0xa0]
100111840:     	and	w8, w8, #0xfc
100111844:     	sub	w8, w8, w17
100111848:     	and	w10, w10, #0xfc
10011184c:     	and	x11, x9, #0x3ffff
100111850:     	add	w10, w16, w10
100111854:     	b	0x1001119d8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x24d8>
100111858:     	sub	w14, w11, w16
10011185c:     	subs	w8, w5, w8
100111860:     	cneg	w8, w8, mi
100111864:     	subs	w17, w17, w1
100111868:     	cneg	w17, w17, mi
10011186c:     	add	w8, w17, w8
100111870:     	cmp	w14, #0x0
100111874:     	b.le	0x100111a2c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x252c>
100111878:     	and	w16, w16, #0xff
10011187c:     	and	w17, w15, #0xff
100111880:     	ldur	x15, [x29, #-0xa0]
100111884:     	cmp	w13, #0x0
100111888:     	b.le	0x100111bec <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x26ec>
10011188c:     	cbz	w8, 0x100111c84 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2784>
100111890:     	lsl	w1, w14, #8
100111894:     	lsl	w2, w13, #8
100111898:     	madd	w3, w13, w16, w1
10011189c:     	madd	w4, w17, w14, w2
1001118a0:     	sub	w3, w3, w4
1001118a4:     	sub	w4, w1, w3
1001118a8:     	add	w5, w3, w2
1001118ac:     	cmn	w3, #0x1
1001118b0:     	csel	w7, w14, w13, gt
1001118b4:     	udiv	w7, w22, w7
1001118b8:     	csel	w4, w4, w5, gt
1001118bc:     	umull	x4, w7, w4
1001118c0:     	lsr	x4, x4, #32
1001118c4:     	csel	w5, w19, w4, gt
1001118c8:     	csel	w7, w4, w19, gt
1001118cc:     	sub	w17, w7, w17
1001118d0:     	and	x7, x10, #0x3ffff
1001118d4:     	add	w16, w5, w16
1001118d8:     	sub	w5, w21, w16
1001118dc:     	ldr	w20, [x15, x7, lsl #2]
1001118e0:     	madd	w5, w5, w17, w20
1001118e4:     	str	w5, [x15, x7, lsl #2]
1001118e8:     	add	x5, x10, #0x1
1001118ec:     	and	x5, x5, #0x3ffff
1001118f0:     	ldr	w7, [x15, x5, lsl #2]
1001118f4:     	madd	w16, w17, w16, w7
1001118f8:     	str	w16, [x15, x5, lsl #2]
1001118fc:     	add	x5, x10, x12
100111900:     	tst	w3, #0x80000000
100111904:     	csel	w17, w4, wzr, eq
100111908:     	csel	w16, wzr, w4, eq
10011190c:     	csneg	w4, w1, w2, ne
100111910:     	csinc	x10, x5, x10, ne
100111914:     	add	w3, w4, w3
100111918:     	subs	w8, w8, #0x1
10011191c:     	b.ne	0x1001118a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x23a4>
100111920:     	b	0x100111c80 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2780>
100111924:     	ldur	x14, [x29, #-0xa0]
100111928:     	cbz	w12, 0x1001119c4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x24c4>
10011192c:     	neg	w2, w13
100111930:     	mul	w3, w13, w17
100111934:     	msub	w3, w1, w15, w3
100111938:     	mov	w19, #0x100             ; =256
10011193c:     	mov	w21, #0x200             ; =512
100111940:     	mov	w22, #-0x1              ; =-1
100111944:     	cmp	w3, #0x0
100111948:     	cneg	w4, w3, mi
10011194c:     	cmn	w3, #0x1
100111950:     	csel	w5, w16, w2, gt
100111954:     	udiv	w5, w22, w5
100111958:     	umull	x4, w5, w4
10011195c:     	lsr	x4, x4, #32
100111960:     	csel	w5, wzr, w4, gt
100111964:     	bic	w7, w4, w3, asr #31
100111968:     	sub	w1, w7, w1
10011196c:     	and	x7, x9, #0x3ffff
100111970:     	add	w17, w5, w17
100111974:     	sub	w5, w21, w17
100111978:     	ldr	w20, [x14, x7, lsl #2]
10011197c:     	madd	w5, w5, w1, w20
100111980:     	str	w5, [x14, x7, lsl #2]
100111984:     	add	w5, w9, #0x1
100111988:     	and	x5, x5, #0x3ffff
10011198c:     	ldr	w7, [x14, x5, lsl #2]
100111990:     	madd	w17, w1, w17, w7
100111994:     	str	w17, [x14, x5, lsl #2]
100111998:     	sub	x5, x9, #0x1
10011199c:     	sub	x9, x9, x11
1001119a0:     	tst	w3, #0x80000000
1001119a4:     	csel	w1, w4, w19, eq
1001119a8:     	csel	w17, w19, w4, eq
1001119ac:     	csneg	w4, w13, w15, eq
1001119b0:     	csel	x9, x5, x9, eq
1001119b4:     	add	w3, w3, w4, lsl #8
1001119b8:     	subs	w12, w12, #0x1
1001119bc:     	b.ne	0x100111944 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2444>
1001119c0:     	ldur	x14, [x29, #-0xa0]
1001119c4:     	and	w8, w8, #0xfc
1001119c8:     	sub	w8, w8, w1
1001119cc:     	and	w10, w10, #0xfc
1001119d0:     	and	x11, x9, #0x3ffff
1001119d4:     	add	w10, w17, w10
1001119d8:     	mov	w12, #0x200             ; =512
1001119dc:     	sub	w12, w12, w10
1001119e0:     	ldr	w13, [x14, x11, lsl #2]
1001119e4:     	madd	w12, w12, w8, w13
1001119e8:     	str	w12, [x14, x11, lsl #2]
1001119ec:     	add	w9, w9, #0x1
1001119f0:     	and	x9, x9, #0x3ffff
1001119f4:     	ldr	w11, [x14, x9, lsl #2]
1001119f8:     	madd	w8, w10, w8, w11
1001119fc:     	str	w8, [x14, x9, lsl #2]
100111a00:     	mov	w6, #0x200              ; =512
100111a04:     	ldur	w7, [x29, #-0xb4]
100111a08:     	ldur	w2, [x29, #-0xc4]
100111a0c:     	mov	w28, #0x100             ; =256
100111a10:     	mov	w3, #-0x1               ; =-1
100111a14:     	ldr	x19, [sp, #0xd0]
100111a18:     	ldr	x4, [sp, #0xb8]
100111a1c:     	mov	x24, x26
100111a20:     	cmp	x26, x19
100111a24:     	b.lo	0x10010fab0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x5b0>
100111a28:     	b	0x1001125d8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x30d8>
100111a2c:     	neg	w17, w14
100111a30:     	and	w16, w16, #0xff
100111a34:     	and	w1, w15, #0xff
100111a38:     	cmp	w13, #0x0
100111a3c:     	b.le	0x100111c90 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2790>
100111a40:     	ldur	x15, [x29, #-0xa0]
100111a44:     	cbz	w8, 0x100111d24 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2824>
100111a48:     	lsl	w2, w17, #8
100111a4c:     	neg	w3, w13, lsl #8
100111a50:     	sub	w4, w2, #0x1
100111a54:     	madd	w14, w1, w14, w4
100111a58:     	msub	w14, w13, w16, w14
100111a5c:     	mov	w24, #0x200             ; =512
100111a60:     	mov	w25, #-0x1              ; =-1
100111a64:     	sub	w5, w4, w14
100111a68:     	cmn	w14, #0x1
100111a6c:     	csel	w7, w17, w13, gt
100111a70:     	udiv	w7, w25, w7
100111a74:     	csinv	w5, w5, w14, gt
100111a78:     	umull	x5, w7, w5
100111a7c:     	lsr	x5, x5, #32
100111a80:     	csel	w7, wzr, w5, gt
100111a84:     	csel	w20, w5, w19, gt
100111a88:     	add	w7, w7, w16
100111a8c:     	and	x21, x10, #0x3ffff
100111a90:     	csinv	x22, x12, xzr, le
100111a94:     	csel	w16, w19, w5, gt
100111a98:     	sub	w1, w20, w1
100111a9c:     	sub	w20, w24, w7
100111aa0:     	ldr	w23, [x15, x21, lsl #2]
100111aa4:     	madd	w20, w20, w1, w23
100111aa8:     	str	w20, [x15, x21, lsl #2]
100111aac:     	csel	w20, w3, w2, gt
100111ab0:     	add	w21, w10, #0x1
100111ab4:     	and	x21, x21, #0x3ffff
100111ab8:     	ldr	w23, [x15, x21, lsl #2]
100111abc:     	madd	w1, w1, w7, w23
100111ac0:     	str	w1, [x15, x21, lsl #2]
100111ac4:     	bic	w1, w5, w14, asr #31
100111ac8:     	add	x10, x10, x22
100111acc:     	add	w14, w20, w14
100111ad0:     	subs	w8, w8, #0x1
100111ad4:     	b.ne	0x100111a64 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2564>
100111ad8:     	b	0x100111d20 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2820>
100111adc:     	lsr	w20, w15, #8
100111ae0:     	mul	w3, w12, w20
100111ae4:     	and	w22, w4, #0x3ffff
100111ae8:     	add	w21, w3, w16, lsr #8
100111aec:     	mov	w3, #0xfffd             ; =65533
100111af0:     	movk	w3, #0x3, lsl #16
100111af4:     	sub	w3, w3, w21
100111af8:     	and	w23, w3, #0x3ffff
100111afc:     	mov	w3, #0x1                ; =1
100111b00:     	cmp	w23, w22
100111b04:     	b.lo	0x100110b78 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1678>
100111b08:     	cmp	x14, #0x1
100111b0c:     	b.ne	0x100110b78 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1678>
100111b10:     	mov	w19, #0x3fffe           ; =262142
100111b14:     	sub	w21, w19, w21
100111b18:     	and	w22, w4, #0x3ffff
100111b1c:     	and	w21, w21, #0x3ffff
100111b20:     	cmp	w21, w22
100111b24:     	b.lo	0x100110b78 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1678>
100111b28:     	lsr	w21, w4, #18
100111b2c:     	cbnz	w21, 0x100110b78 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1678>
100111b30:     	mul	w12, w12, w20
100111b34:     	add	w12, w12, w16, lsr #8
100111b38:     	lsl	w20, w12, #2
100111b3c:     	add	w12, w20, #0x4
100111b40:     	and	x12, x12, #0xffffc
100111b44:     	add	x16, x11, #0x4
100111b48:     	ubfiz	x3, x4, #2, #32
100111b4c:     	add	w4, w20, #0x8
100111b50:     	and	x4, x4, #0xffffc
100111b54:     	add	x20, x16, x4
100111b58:     	add	x20, x20, x3
100111b5c:     	add	x21, x11, x12
100111b60:     	cmp	x21, x20
100111b64:     	b.hs	0x100111b7c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x267c>
100111b68:     	add	x12, x16, x12
100111b6c:     	add	x12, x12, x3
100111b70:     	add	x16, x11, x4
100111b74:     	cmp	x16, x12
100111b78:     	b.lo	0x100110b74 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1674>
100111b7c:     	sub	w12, w2, #0x1
100111b80:     	and	x16, x12, #0x7ffffff8
100111b84:     	add	x10, x10, x16
100111b88:     	dup.4s	v0, w17
100111b8c:     	orr	w3, w16, #0x1
100111b90:     	dup.4s	v1, w1
100111b94:     	add	x4, x14, x7
100111b98:     	add	x4, x4, x5
100111b9c:     	and	x5, x12, #0x7ffffff8
100111ba0:     	and	x7, x4, #0x3ffff
100111ba4:     	add	x7, x11, x7, lsl #2
100111ba8:     	ldp	q2, q3, [x7]
100111bac:     	add.4s	v2, v2, v0
100111bb0:     	add.4s	v3, v3, v0
100111bb4:     	stp	q2, q3, [x7]
100111bb8:     	add	w7, w4, #0x1
100111bbc:     	and	x7, x7, #0x3ffff
100111bc0:     	add	x7, x11, x7, lsl #2
100111bc4:     	ldp	q2, q3, [x7]
100111bc8:     	add.4s	v2, v2, v1
100111bcc:     	add.4s	v3, v3, v1
100111bd0:     	stp	q2, q3, [x7]
100111bd4:     	add	x4, x4, #0x8
100111bd8:     	subs	x5, x5, #0x8
100111bdc:     	b.ne	0x100111ba0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x26a0>
100111be0:     	cmp	x16, x12
100111be4:     	b.ne	0x100110b78 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x1678>
100111be8:     	b	0x100110bac <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x16ac>
100111bec:     	cbz	w8, 0x100111c84 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2784>
100111bf0:     	neg	w1, w13
100111bf4:     	lsl	w2, w14, #8
100111bf8:     	lsl	w3, w1, #8
100111bfc:     	sub	w4, w19, w16
100111c00:     	mul	w5, w17, w14
100111c04:     	madd	w13, w4, w13, w5
100111c08:     	cmn	w13, #0x1
100111c0c:     	csel	w4, w14, w1, gt
100111c10:     	udiv	w4, w22, w4
100111c14:     	csel	w5, wzr, w3, gt
100111c18:     	add	w5, w5, w13
100111c1c:     	umull	x4, w4, w5
100111c20:     	lsr	x4, x4, #32
100111c24:     	csel	w5, w19, w4, gt
100111c28:     	bic	w7, w4, w13, asr #31
100111c2c:     	sub	w17, w7, w17
100111c30:     	and	x7, x10, #0x3ffff
100111c34:     	add	w16, w5, w16
100111c38:     	sub	w5, w21, w16
100111c3c:     	ldr	w20, [x15, x7, lsl #2]
100111c40:     	madd	w5, w5, w17, w20
100111c44:     	str	w5, [x15, x7, lsl #2]
100111c48:     	add	x5, x10, #0x1
100111c4c:     	and	x5, x5, #0x3ffff
100111c50:     	ldr	w7, [x15, x5, lsl #2]
100111c54:     	madd	w16, w17, w16, w7
100111c58:     	str	w16, [x15, x5, lsl #2]
100111c5c:     	sub	x5, x10, x12
100111c60:     	tst	w13, #0x80000000
100111c64:     	csel	w17, w4, w19, eq
100111c68:     	csel	w16, wzr, w4, eq
100111c6c:     	csneg	w4, w2, w3, ne
100111c70:     	csinc	x10, x5, x10, ne
100111c74:     	add	w13, w4, w13
100111c78:     	subs	w8, w8, #0x1
100111c7c:     	b.ne	0x100111c08 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2708>
100111c80:     	ldur	x15, [x29, #-0xa0]
100111c84:     	and	w8, w9, #0xfc
100111c88:     	sub	w8, w8, w17
100111c8c:     	b	0x100111d2c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x282c>
100111c90:     	ldur	x15, [x29, #-0xa0]
100111c94:     	cbz	w8, 0x100111d24 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2824>
100111c98:     	neg	w2, w13
100111c9c:     	mul	w3, w13, w16
100111ca0:     	msub	w3, w1, w14, w3
100111ca4:     	cmp	w3, #0x0
100111ca8:     	cneg	w4, w3, mi
100111cac:     	cmn	w3, #0x1
100111cb0:     	csel	w5, w17, w2, gt
100111cb4:     	udiv	w5, w22, w5
100111cb8:     	umull	x4, w5, w4
100111cbc:     	lsr	x4, x4, #32
100111cc0:     	csel	w5, wzr, w4, gt
100111cc4:     	bic	w7, w4, w3, asr #31
100111cc8:     	sub	w1, w7, w1
100111ccc:     	and	x7, x10, #0x3ffff
100111cd0:     	add	w16, w5, w16
100111cd4:     	sub	w5, w21, w16
100111cd8:     	ldr	w20, [x15, x7, lsl #2]
100111cdc:     	madd	w5, w5, w1, w20
100111ce0:     	str	w5, [x15, x7, lsl #2]
100111ce4:     	add	w5, w10, #0x1
100111ce8:     	and	x5, x5, #0x3ffff
100111cec:     	ldr	w7, [x15, x5, lsl #2]
100111cf0:     	madd	w16, w1, w16, w7
100111cf4:     	str	w16, [x15, x5, lsl #2]
100111cf8:     	sub	x5, x10, #0x1
100111cfc:     	sub	x10, x10, x12
100111d00:     	tst	w3, #0x80000000
100111d04:     	csel	w1, w4, w19, eq
100111d08:     	csel	w16, w19, w4, eq
100111d0c:     	csneg	w4, w13, w14, eq
100111d10:     	csel	x10, x5, x10, eq
100111d14:     	add	w3, w3, w4, lsl #8
100111d18:     	subs	w8, w8, #0x1
100111d1c:     	b.ne	0x100111ca4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x27a4>
100111d20:     	ldur	x15, [x29, #-0xa0]
100111d24:     	and	w8, w9, #0xfc
100111d28:     	sub	w8, w8, w1
100111d2c:     	and	w9, w11, #0xfc
100111d30:     	and	x11, x10, #0x3ffff
100111d34:     	add	w9, w16, w9
100111d38:     	mov	w12, #0x200             ; =512
100111d3c:     	sub	w12, w12, w9
100111d40:     	ldr	w13, [x15, x11, lsl #2]
100111d44:     	madd	w12, w12, w8, w13
100111d48:     	str	w12, [x15, x11, lsl #2]
100111d4c:     	add	w10, w10, #0x1
100111d50:     	and	x10, x10, #0x3ffff
100111d54:     	ldr	w11, [x15, x10, lsl #2]
100111d58:     	madd	w8, w9, w8, w11
100111d5c:     	str	w8, [x15, x10, lsl #2]
100111d60:     	b	0x100111a00 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2500>
100111d64:     	ldpsw	x16, x15, [x29, #-0x90]
100111d68:     	sub	w12, w7, w16
100111d6c:     	sub	w11, w21, w15
100111d70:     	fmov	w10, s5
100111d74:     	add	w8, w13, w10
100111d78:     	subs	w14, w8, w12
100111d7c:     	mov.s	w8, v5[1]
100111d80:     	add	w9, w5, w8
100111d84:     	sub	w13, w9, w11
100111d88:     	cneg	w9, w14, mi
100111d8c:     	cmp	w13, #0x0
100111d90:     	cneg	w17, w13, mi
100111d94:     	cmp	w9, w17
100111d98:     	csel	w9, w9, w17, hi
100111d9c:     	cmp	w9, #0x41
100111da0:     	b.hs	0x100111e74 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2974>
100111da4:     	stur	d5, [x29, #-0x90]
100111da8:     	subs	w13, w8, w15
100111dac:     	ldur	w7, [x29, #-0xb4]
100111db0:     	b.eq	0x100111e54 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2954>
100111db4:     	mov	w3, #0x200              ; =512
100111db8:     	asr	w5, w16, #8
100111dbc:     	asr	w17, w15, #8
100111dc0:     	asr	w12, w10, #8
100111dc4:     	asr	w1, w8, #8
100111dc8:     	ldur	x11, [x29, #-0x98]
100111dcc:     	mul	x7, x11, x17
100111dd0:     	add	x9, x7, x5
100111dd4:     	cmp	w5, w12
100111dd8:     	b.ne	0x100112660 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3160>
100111ddc:     	cmp	w17, w1
100111de0:     	b.ne	0x100112660 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3160>
100111de4:     	and	w8, w10, #0xfc
100111de8:     	add	w8, w8, w16, uxtb
100111dec:     	and	x10, x9, #0x3ffff
100111df0:     	mov	w6, #0x200              ; =512
100111df4:     	sub	w11, w6, w8
100111df8:     	ldur	x12, [x29, #-0xa0]
100111dfc:     	ldr	w14, [x12, x10, lsl #2]
100111e00:     	madd	w11, w11, w13, w14
100111e04:     	str	w11, [x12, x10, lsl #2]
100111e08:     	add	w9, w9, #0x1
100111e0c:     	and	x9, x9, #0x3ffff
100111e10:     	ldr	w10, [x12, x9, lsl #2]
100111e14:     	madd	w8, w13, w8, w10
100111e18:     	str	w8, [x12, x9, lsl #2]
100111e1c:     	mov	w3, #-0x1               ; =-1
100111e20:     	b	0x100111e50 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2950>
100111e24:     	lsl	w11, w12, #2
100111e28:     	lsl	w10, w10, #2
100111e2c:     	orr	x1, x11, x8, lsl #34
100111e30:     	fmov	x3, d5
100111e34:     	orr	x2, x10, x9, lsl #34
100111e38:     	sub	x0, x29, #0xa0
100111e3c:     	bl	0x1001132c0 <__RNvMNtCscJWRNQwFoZD_12sofel_raster6directNtB2_6Canvas5cubic>
100111e40:     	mov	w3, #-0x1               ; =-1
100111e44:     	mov	w6, #0x200              ; =512
100111e48:     	ldr	q4, [sp]
100111e4c:     	ldur	w2, [x29, #-0xc4]
100111e50:     	ldur	w7, [x29, #-0xb4]
100111e54:     	ldp	x9, x8, [sp, #0xc0]
100111e58:     	ldp	x10, x17, [sp, #0x78]
100111e5c:     	cmp	x8, x10
100111e60:     	ldr	x25, [sp, #0x88]
100111e64:     	ldr	x11, [sp, #0x70]
100111e68:     	ldr	x0, [sp, #0x40]
100111e6c:     	b.ne	0x10010f9b4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x4b4>
100111e70:     	b	0x1001130c8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3bc8>
100111e74:     	mov	w8, #0x0                ; =0
100111e78:     	mov	w10, #0xc0fd            ; =49405
100111e7c:     	movk	w10, #0xfc0f, lsl #16
100111e80:     	umull	x9, w9, w10
100111e84:     	lsr	x9, x9, #38
100111e88:     	clz	w10, w9
100111e8c:     	mov	w17, #0x21              ; =33
100111e90:     	sub	w9, w17, w10
100111e94:     	lsr	w4, w9, #1
100111e98:     	sxtw	x14, w14
100111e9c:     	and	w10, w10, #0x3e
100111ea0:     	lsl	x14, x14, x10
100111ea4:     	sxtw	x13, w13
100111ea8:     	lsl	x13, x13, x10
100111eac:     	sub	w10, w17, w4
100111eb0:     	sxtw	x12, w12
100111eb4:     	lsl	x12, x12, x10
100111eb8:     	sxtw	x11, w11
100111ebc:     	lsl	x11, x11, x10
100111ec0:     	add	x10, x12, x14
100111ec4:     	add	x11, x11, x13
100111ec8:     	lsl	x9, x14, #1
100111ecc:     	lsl	x20, x13, #1
100111ed0:     	mov	x13, x9
100111ed4:     	lsl	x14, x16, #32
100111ed8:     	lsl	x15, x15, #32
100111edc:     	ldur	w7, [x29, #-0xb4]
100111ee0:     	stur	w4, [x29, #-0xe0]
100111ee4:     	stur	x9, [x29, #-0xd8]
100111ee8:     	stur	x20, [x29, #-0xc0]
100111eec:     	b	0x100111f3c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2a3c>
100111ef0:     	and	w12, w22, #0xff
100111ef4:     	add	w12, w12, w1, uxtb
100111ef8:     	and	x16, x17, #0x3ffff
100111efc:     	sub	w1, w6, w12
100111f00:     	ldur	x5, [x29, #-0xa0]
100111f04:     	ldr	w7, [x5, x16, lsl #2]
100111f08:     	madd	w1, w1, w25, w7
100111f0c:     	str	w1, [x5, x16, lsl #2]
100111f10:     	add	w16, w17, #0x1
100111f14:     	and	x16, x16, #0x3ffff
100111f18:     	ldr	w17, [x5, x16, lsl #2]
100111f1c:     	madd	w12, w25, w12, w17
100111f20:     	str	w12, [x5, x16, lsl #2]
100111f24:     	ldur	w7, [x29, #-0xb4]
100111f28:     	add	w8, w8, #0x1
100111f2c:     	add	x10, x10, x13
100111f30:     	add	x11, x11, x20
100111f34:     	lsr	w9, w8, w4
100111f38:     	cbnz	w9, 0x100111e54 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2954>
100111f3c:     	add	x14, x10, x14
100111f40:     	add	x15, x11, x15
100111f44:     	lsr	x1, x14, #32
100111f48:     	ldp	w22, w24, [x29, #-0x90]
100111f4c:     	lsr	x16, x15, #32
100111f50:     	stp	w1, w16, [x29, #-0x90]
100111f54:     	subs	w25, w16, w24
100111f58:     	b.eq	0x100111f28 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2a28>
100111f5c:     	asr	w12, w22, #8
100111f60:     	asr	w23, w24, #8
100111f64:     	asr	w7, w1, #8
100111f68:     	asr	w27, w16, #8
100111f6c:     	ldur	x5, [x29, #-0x98]
100111f70:     	mul	x21, x5, x23
100111f74:     	add	x17, x21, x12
100111f78:     	cmp	w12, w7
100111f7c:     	b.ne	0x100111f88 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2a88>
100111f80:     	cmp	w23, w27
100111f84:     	b.eq	0x100111ef0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x29f0>
100111f88:     	cmp	w1, w22
100111f8c:     	b.ne	0x10011200c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2b0c>
100111f90:     	ubfiz	w1, w1, #1, #8
100111f94:     	cmp	w16, w24
100111f98:     	csel	w7, w28, wzr, gt
100111f9c:     	sub	w20, w7, w24, uxtb
100111fa0:     	and	x25, x17, #0x3ffff
100111fa4:     	sub	w0, w6, w1
100111fa8:     	ldur	x7, [x29, #-0xa0]
100111fac:     	ldr	w26, [x7, x25, lsl #2]
100111fb0:     	madd	w26, w20, w0, w26
100111fb4:     	str	w26, [x7, x25, lsl #2]
100111fb8:     	cneg	x26, x5, le
100111fbc:     	add	w25, w17, #0x1
100111fc0:     	and	x25, x25, #0x3ffff
100111fc4:     	mov	w9, #0x100              ; =256
100111fc8:     	ldr	w28, [x7, x25, lsl #2]
100111fcc:     	madd	w20, w20, w1, w28
100111fd0:     	str	w20, [x7, x25, lsl #2]
100111fd4:     	subs	w20, w23, w27
100111fd8:     	cneg	w27, w20, mi
100111fdc:     	add	x17, x17, x26
100111fe0:     	subs	w20, w27, #0x2
100111fe4:     	b.lo	0x10011212c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2c2c>
100111fe8:     	cmp	w16, w24
100111fec:     	cneg	w23, w9, le
100111ff0:     	mul	w30, w23, w0
100111ff4:     	mul	w28, w23, w1
100111ff8:     	cmp	w27, #0x11
100111ffc:     	b.hs	0x1001121f0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2cf0>
100112000:     	mov	w5, #0x1                ; =1
100112004:     	ldur	x20, [x29, #-0xc0]
100112008:     	b	0x100112568 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3068>
10011200c:     	sub	w26, w1, w22
100112010:     	subs	w9, w12, w7
100112014:     	cneg	w9, w9, mi
100112018:     	subs	w12, w23, w27
10011201c:     	cneg	w12, w12, mi
100112020:     	add	w7, w12, w9
100112024:     	cmp	w26, #0x0
100112028:     	b.le	0x100112134 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2c34>
10011202c:     	and	w27, w22, #0xff
100112030:     	and	w28, w24, #0xff
100112034:     	ldur	x24, [x29, #-0xa0]
100112038:     	lsl	w30, w26, #8
10011203c:     	cmp	w25, #0x0
100112040:     	b.le	0x1001122a0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2da0>
100112044:     	cbz	w7, 0x1001120ec <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2bec>
100112048:     	lsl	w12, w25, #8
10011204c:     	madd	w9, w25, w27, w30
100112050:     	madd	w13, w28, w26, w12
100112054:     	sub	w21, w9, w13
100112058:     	mov	w4, #-0x1               ; =-1
10011205c:     	mov	w3, #0x200              ; =512
100112060:     	mov	w0, #0x100              ; =256
100112064:     	sub	w9, w30, w21
100112068:     	add	w13, w21, w12
10011206c:     	cmn	w21, #0x1
100112070:     	csel	w20, w26, w25, gt
100112074:     	udiv	w20, w4, w20
100112078:     	csel	w9, w9, w13, gt
10011207c:     	umull	x9, w20, w9
100112080:     	lsr	x9, x9, #32
100112084:     	csel	w13, w0, w9, gt
100112088:     	csel	w20, w9, w0, gt
10011208c:     	sub	w20, w20, w28
100112090:     	and	x22, x17, #0x3ffff
100112094:     	add	w13, w13, w27
100112098:     	sub	w23, w3, w13
10011209c:     	ldr	w27, [x24, x22, lsl #2]
1001120a0:     	madd	w23, w23, w20, w27
1001120a4:     	str	w23, [x24, x22, lsl #2]
1001120a8:     	add	x22, x17, #0x1
1001120ac:     	and	x22, x22, #0x3ffff
1001120b0:     	ldr	w23, [x24, x22, lsl #2]
1001120b4:     	madd	w13, w20, w13, w23
1001120b8:     	str	w13, [x24, x22, lsl #2]
1001120bc:     	add	x13, x17, x5
1001120c0:     	tst	w21, #0x80000000
1001120c4:     	csel	w28, w9, wzr, eq
1001120c8:     	csel	w27, wzr, w9, eq
1001120cc:     	csneg	w9, w30, w12, ne
1001120d0:     	csinc	x17, x13, x17, ne
1001120d4:     	add	w21, w9, w21
1001120d8:     	subs	w7, w7, #0x1
1001120dc:     	b.ne	0x100112064 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2b64>
1001120e0:     	ldur	x24, [x29, #-0xa0]
1001120e4:     	mov	w6, #0x200              ; =512
1001120e8:     	mov	w3, #-0x1               ; =-1
1001120ec:     	and	w9, w16, #0xff
1001120f0:     	sub	w9, w9, w28
1001120f4:     	add	w12, w27, w1, uxtb
1001120f8:     	and	x13, x17, #0x3ffff
1001120fc:     	sub	w16, w6, w12
100112100:     	ldr	w1, [x24, x13, lsl #2]
100112104:     	madd	w16, w16, w9, w1
100112108:     	str	w16, [x24, x13, lsl #2]
10011210c:     	add	w13, w17, #0x1
100112110:     	and	x13, x13, #0x3ffff
100112114:     	ldr	w16, [x24, x13, lsl #2]
100112118:     	madd	w9, w12, w9, w16
10011211c:     	str	w9, [x24, x13, lsl #2]
100112120:     	mov	w28, #0x100             ; =256
100112124:     	ldur	w7, [x29, #-0xb4]
100112128:     	b	0x100112444 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f44>
10011212c:     	ldur	x20, [x29, #-0xc0]
100112130:     	b	0x10011259c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x309c>
100112134:     	neg	w27, w26
100112138:     	cmp	w25, #0x0
10011213c:     	b.le	0x100112358 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2e58>
100112140:     	and	w21, w22, #0xff
100112144:     	and	w22, w24, #0xff
100112148:     	ldur	x12, [x29, #-0xa0]
10011214c:     	cbz	w7, 0x100112460 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f60>
100112150:     	lsl	w23, w27, #8
100112154:     	neg	w0, w25, lsl #8
100112158:     	sub	w9, w23, #0x1
10011215c:     	sub	w19, w23, #0x1
100112160:     	madd	w9, w22, w26, w9
100112164:     	msub	w26, w25, w21, w9
100112168:     	sub	w9, w19, w26
10011216c:     	cmn	w26, #0x1
100112170:     	csel	w20, w27, w25, gt
100112174:     	udiv	w20, w3, w20
100112178:     	csinv	w9, w9, w26, gt
10011217c:     	umull	x9, w20, w9
100112180:     	lsr	x9, x9, #32
100112184:     	csel	w20, wzr, w9, gt
100112188:     	csel	w30, w9, w28, gt
10011218c:     	add	w20, w20, w21
100112190:     	and	x13, x17, #0x3ffff
100112194:     	csinv	x24, x5, xzr, le
100112198:     	csel	w21, w28, w9, gt
10011219c:     	sub	w22, w30, w22
1001121a0:     	sub	w30, w6, w20
1001121a4:     	ldr	w28, [x12, x13, lsl #2]
1001121a8:     	madd	w28, w30, w22, w28
1001121ac:     	str	w28, [x12, x13, lsl #2]
1001121b0:     	csel	w13, w0, w23, gt
1001121b4:     	add	w28, w17, #0x1
1001121b8:     	and	x28, x28, #0x3ffff
1001121bc:     	ldr	w30, [x12, x28, lsl #2]
1001121c0:     	madd	w20, w22, w20, w30
1001121c4:     	str	w20, [x12, x28, lsl #2]
1001121c8:     	mov	w28, #0x100             ; =256
1001121cc:     	bic	w22, w9, w26, asr #31
1001121d0:     	add	x17, x17, x24
1001121d4:     	add	w26, w13, w26
1001121d8:     	subs	w7, w7, #0x1
1001121dc:     	b.ne	0x100112168 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2c68>
1001121e0:     	ldur	x12, [x29, #-0xa0]
1001121e4:     	ldur	w7, [x29, #-0xb4]
1001121e8:     	ldur	x20, [x29, #-0xc0]
1001121ec:     	b	0x100112464 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f64>
1001121f0:     	lsr	w25, w24, #8
1001121f4:     	mul	w23, w5, w25
1001121f8:     	and	w19, w20, #0x3ffff
1001121fc:     	add	w23, w23, w22, lsr #8
100112200:     	mov	w9, #0xfffd             ; =65533
100112204:     	movk	w9, #0x3, lsl #16
100112208:     	sub	w9, w9, w23
10011220c:     	and	w9, w9, #0x3ffff
100112210:     	cmp	w9, w19
100112214:     	b.lo	0x100112454 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f54>
100112218:     	cmp	x26, #0x1
10011221c:     	b.ne	0x100112454 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f54>
100112220:     	mov	w9, #0x3fffe            ; =262142
100112224:     	sub	w9, w9, w23
100112228:     	and	w23, w20, #0x3ffff
10011222c:     	and	w9, w9, #0x3ffff
100112230:     	cmp	w9, w23
100112234:     	b.lo	0x100112454 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f54>
100112238:     	lsr	w9, w20, #18
10011223c:     	cbnz	w9, 0x100112454 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2f54>
100112240:     	mul	w9, w5, w25
100112244:     	add	w9, w9, w22, lsr #8
100112248:     	lsl	w9, w9, #2
10011224c:     	add	w5, w9, #0x4
100112250:     	and	x5, x5, #0xffffc
100112254:     	add	x22, x7, #0x4
100112258:     	ubfiz	x23, x20, #2, #32
10011225c:     	add	w9, w9, #0x8
100112260:     	and	x20, x9, #0xffffc
100112264:     	add	x22, x22, x23
100112268:     	add	x9, x22, x20
10011226c:     	add	x23, x7, x5
100112270:     	cmp	x23, x9
100112274:     	b.hs	0x1001124e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2fe4>
100112278:     	add	x9, x22, x5
10011227c:     	add	x5, x7, x20
100112280:     	cmp	x5, x9
100112284:     	b.hs	0x1001124e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2fe4>
100112288:     	mov	w5, #0x1                ; =1
10011228c:     	mov	w6, #0x200              ; =512
100112290:     	mov	w3, #-0x1               ; =-1
100112294:     	ldur	w4, [x29, #-0xe0]
100112298:     	ldur	x20, [x29, #-0xc0]
10011229c:     	b	0x100112568 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3068>
1001122a0:     	cbz	w7, 0x1001124a0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2fa0>
1001122a4:     	neg	w12, w25
1001122a8:     	lsl	w21, w12, #8
1001122ac:     	mov	w4, #-0x1               ; =-1
1001122b0:     	mov	w3, #0x200              ; =512
1001122b4:     	mov	w0, #0x100              ; =256
1001122b8:     	sub	w9, w0, w27
1001122bc:     	mul	w13, w28, w26
1001122c0:     	madd	w22, w9, w25, w13
1001122c4:     	cmn	w22, #0x1
1001122c8:     	csel	w9, w26, w12, gt
1001122cc:     	udiv	w9, w4, w9
1001122d0:     	csel	w13, wzr, w21, gt
1001122d4:     	add	w13, w13, w22
1001122d8:     	umull	x9, w9, w13
1001122dc:     	lsr	x9, x9, #32
1001122e0:     	csel	w13, w0, w9, gt
1001122e4:     	bic	w20, w9, w22, asr #31
1001122e8:     	sub	w20, w20, w28
1001122ec:     	and	x23, x17, #0x3ffff
1001122f0:     	add	w13, w13, w27
1001122f4:     	sub	w25, w3, w13
1001122f8:     	ldr	w27, [x24, x23, lsl #2]
1001122fc:     	madd	w25, w25, w20, w27
100112300:     	str	w25, [x24, x23, lsl #2]
100112304:     	add	x23, x17, #0x1
100112308:     	and	x23, x23, #0x3ffff
10011230c:     	ldr	w25, [x24, x23, lsl #2]
100112310:     	madd	w13, w20, w13, w25
100112314:     	str	w13, [x24, x23, lsl #2]
100112318:     	sub	x13, x17, x5
10011231c:     	tst	w22, #0x80000000
100112320:     	csel	w28, w9, w0, eq
100112324:     	csel	w27, wzr, w9, eq
100112328:     	csneg	w9, w30, w21, ne
10011232c:     	csinc	x17, x13, x17, ne
100112330:     	add	w22, w9, w22
100112334:     	subs	w7, w7, #0x1
100112338:     	b.ne	0x1001122c4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2dc4>
10011233c:     	ldur	x24, [x29, #-0xa0]
100112340:     	mov	w6, #0x200              ; =512
100112344:     	mov	w3, #-0x1               ; =-1
100112348:     	ldur	w7, [x29, #-0xb4]
10011234c:     	ldur	w4, [x29, #-0xe0]
100112350:     	ldur	x20, [x29, #-0xc0]
100112354:     	b	0x1001124a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2fa4>
100112358:     	and	w2, w22, #0xff
10011235c:     	and	w3, w24, #0xff
100112360:     	ldur	x12, [x29, #-0xa0]
100112364:     	cbz	w7, 0x1001123fc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2efc>
100112368:     	neg	w4, w25
10011236c:     	mul	w9, w25, w2
100112370:     	msub	w21, w3, w26, w9
100112374:     	mov	w13, #0x200             ; =512
100112378:     	mov	w19, #-0x1              ; =-1
10011237c:     	cmp	w21, #0x0
100112380:     	cneg	w9, w21, mi
100112384:     	cmn	w21, #0x1
100112388:     	csel	w20, w27, w4, gt
10011238c:     	udiv	w20, w19, w20
100112390:     	umull	x9, w20, w9
100112394:     	lsr	x9, x9, #32
100112398:     	csel	w20, wzr, w9, gt
10011239c:     	bic	w22, w9, w21, asr #31
1001123a0:     	sub	w3, w22, w3
1001123a4:     	and	x22, x17, #0x3ffff
1001123a8:     	add	w2, w20, w2
1001123ac:     	sub	w20, w13, w2
1001123b0:     	ldr	w23, [x12, x22, lsl #2]
1001123b4:     	madd	w20, w20, w3, w23
1001123b8:     	str	w20, [x12, x22, lsl #2]
1001123bc:     	add	w20, w17, #0x1
1001123c0:     	and	x20, x20, #0x3ffff
1001123c4:     	ldr	w22, [x12, x20, lsl #2]
1001123c8:     	madd	w2, w3, w2, w22
1001123cc:     	str	w2, [x12, x20, lsl #2]
1001123d0:     	sub	x20, x17, #0x1
1001123d4:     	sub	x17, x17, x5
1001123d8:     	tst	w21, #0x80000000
1001123dc:     	csel	w3, w9, w28, eq
1001123e0:     	csel	w2, w28, w9, eq
1001123e4:     	csneg	w9, w25, w26, eq
1001123e8:     	csel	x17, x20, x17, eq
1001123ec:     	add	w21, w21, w9, lsl #8
1001123f0:     	subs	w7, w7, #0x1
1001123f4:     	b.ne	0x10011237c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2e7c>
1001123f8:     	ldur	x12, [x29, #-0xa0]
1001123fc:     	and	w9, w16, #0xff
100112400:     	sub	w9, w9, w3
100112404:     	add	w16, w2, w1, uxtb
100112408:     	and	x1, x17, #0x3ffff
10011240c:     	mov	w13, #0x200             ; =512
100112410:     	sub	w2, w13, w16
100112414:     	ldr	w3, [x12, x1, lsl #2]
100112418:     	madd	w2, w2, w9, w3
10011241c:     	str	w2, [x12, x1, lsl #2]
100112420:     	add	w17, w17, #0x1
100112424:     	and	x17, x17, #0x3ffff
100112428:     	ldr	w1, [x12, x17, lsl #2]
10011242c:     	madd	w9, w16, w9, w1
100112430:     	str	w9, [x12, x17, lsl #2]
100112434:     	mov	w6, #0x200              ; =512
100112438:     	ldur	w7, [x29, #-0xb4]
10011243c:     	ldur	w2, [x29, #-0xc4]
100112440:     	mov	w3, #-0x1               ; =-1
100112444:     	ldur	w4, [x29, #-0xe0]
100112448:     	ldur	x13, [x29, #-0xd8]
10011244c:     	ldur	x20, [x29, #-0xc0]
100112450:     	b	0x100111f28 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2a28>
100112454:     	ldur	x20, [x29, #-0xc0]
100112458:     	mov	w5, #0x1                ; =1
10011245c:     	b	0x100112568 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3068>
100112460:     	ldur	w7, [x29, #-0xb4]
100112464:     	and	w9, w16, #0xff
100112468:     	sub	w9, w9, w22
10011246c:     	add	w13, w21, w1, uxtb
100112470:     	and	x16, x17, #0x3ffff
100112474:     	sub	w1, w6, w13
100112478:     	ldr	w5, [x12, x16, lsl #2]
10011247c:     	madd	w1, w1, w9, w5
100112480:     	str	w1, [x12, x16, lsl #2]
100112484:     	add	w16, w17, #0x1
100112488:     	and	x16, x16, #0x3ffff
10011248c:     	ldr	w17, [x12, x16, lsl #2]
100112490:     	madd	w9, w13, w9, w17
100112494:     	str	w9, [x12, x16, lsl #2]
100112498:     	ldur	x13, [x29, #-0xd8]
10011249c:     	b	0x100111f28 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2a28>
1001124a0:     	ldur	w7, [x29, #-0xb4]
1001124a4:     	and	w9, w16, #0xff
1001124a8:     	sub	w9, w9, w28
1001124ac:     	add	w12, w27, w1, uxtb
1001124b0:     	and	x13, x17, #0x3ffff
1001124b4:     	sub	w16, w6, w12
1001124b8:     	ldr	w1, [x24, x13, lsl #2]
1001124bc:     	madd	w16, w16, w9, w1
1001124c0:     	str	w16, [x24, x13, lsl #2]
1001124c4:     	add	w13, w17, #0x1
1001124c8:     	and	x13, x13, #0x3ffff
1001124cc:     	ldr	w16, [x24, x13, lsl #2]
1001124d0:     	madd	w9, w12, w9, w16
1001124d4:     	str	w9, [x24, x13, lsl #2]
1001124d8:     	mov	w28, #0x100             ; =256
1001124dc:     	ldur	x13, [x29, #-0xd8]
1001124e0:     	b	0x100111f28 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2a28>
1001124e4:     	sub	w2, w27, #0x1
1001124e8:     	and	x3, x2, #0x7ffffff8
1001124ec:     	add	x17, x17, x3
1001124f0:     	dup.4s	v0, w30
1001124f4:     	orr	w5, w3, #0x1
1001124f8:     	dup.4s	v1, w28
1001124fc:     	add	x9, x26, x21
100112500:     	add	x12, x9, x12
100112504:     	and	x4, x2, #0x7ffffff8
100112508:     	and	x9, x12, #0x3ffff
10011250c:     	add	x9, x7, x9, lsl #2
100112510:     	ldp	q2, q3, [x9]
100112514:     	add.4s	v2, v2, v0
100112518:     	add.4s	v3, v3, v0
10011251c:     	stp	q2, q3, [x9]
100112520:     	add	w9, w12, #0x1
100112524:     	and	x9, x9, #0x3ffff
100112528:     	add	x9, x7, x9, lsl #2
10011252c:     	ldp	q2, q3, [x9]
100112530:     	add.4s	v2, v2, v1
100112534:     	add.4s	v3, v3, v1
100112538:     	stp	q2, q3, [x9]
10011253c:     	add	x12, x12, #0x8
100112540:     	subs	x4, x4, #0x8
100112544:     	b.ne	0x100112508 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3008>
100112548:     	cmp	x3, x2
10011254c:     	ldur	w2, [x29, #-0xc4]
100112550:     	mov	w6, #0x200              ; =512
100112554:     	mov	w3, #-0x1               ; =-1
100112558:     	ldur	w4, [x29, #-0xe0]
10011255c:     	ldur	x13, [x29, #-0xd8]
100112560:     	ldur	x20, [x29, #-0xc0]
100112564:     	b.eq	0x10011259c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x309c>
100112568:     	sub	w12, w27, w5
10011256c:     	and	x9, x17, #0x3ffff
100112570:     	ldr	w5, [x7, x9, lsl #2]
100112574:     	add	w5, w5, w30
100112578:     	str	w5, [x7, x9, lsl #2]
10011257c:     	add	w9, w17, #0x1
100112580:     	and	x9, x9, #0x3ffff
100112584:     	ldr	w5, [x7, x9, lsl #2]
100112588:     	add	w5, w5, w28
10011258c:     	str	w5, [x7, x9, lsl #2]
100112590:     	add	x17, x17, x26
100112594:     	subs	w12, w12, #0x1
100112598:     	b.ne	0x10011256c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x306c>
10011259c:     	cmp	w16, w24
1001125a0:     	mov	w9, #-0x100             ; =-256
1001125a4:     	csel	w9, wzr, w9, gt
1001125a8:     	bfxil	w9, w16, #0, #8
1001125ac:     	and	x12, x17, #0x3ffff
1001125b0:     	ldr	w16, [x7, x12, lsl #2]
1001125b4:     	madd	w16, w9, w0, w16
1001125b8:     	str	w16, [x7, x12, lsl #2]
1001125bc:     	add	w12, w17, #0x1
1001125c0:     	and	x12, x12, #0x3ffff
1001125c4:     	ldr	w16, [x7, x12, lsl #2]
1001125c8:     	madd	w9, w9, w1, w16
1001125cc:     	str	w9, [x7, x12, lsl #2]
1001125d0:     	mov	w28, #0x100             ; =256
1001125d4:     	b	0x100111f24 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2a24>
1001125d8:     	ldp	w5, w14, [x29, #-0x90]
1001125dc:     	stur	d5, [x29, #-0x90]
1001125e0:     	mov.s	w8, v5[1]
1001125e4:     	subs	w13, w8, w14
1001125e8:     	b.eq	0x100111e54 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2954>
1001125ec:     	mov	w25, #-0x1              ; =-1
1001125f0:     	mov	w24, #0x200             ; =512
1001125f4:     	mov	w19, #0x100             ; =256
1001125f8:     	fmov	w10, s5
1001125fc:     	asr	w2, w5, #8
100112600:     	asr	w15, w14, #8
100112604:     	asr	w12, w10, #8
100112608:     	asr	w16, w8, #8
10011260c:     	ldur	x11, [x29, #-0x98]
100112610:     	mul	x3, x11, x15
100112614:     	add	x9, x3, x2
100112618:     	subs	w16, w15, w16
10011261c:     	ccmp	w2, w12, #0x0, eq
100112620:     	b.ne	0x100112800 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3300>
100112624:     	and	w8, w10, #0xfc
100112628:     	add	w8, w8, w5, uxtb
10011262c:     	and	x10, x9, #0x3ffff
100112630:     	mov	w11, #0x200             ; =512
100112634:     	sub	w11, w11, w8
100112638:     	ldur	x12, [x29, #-0xa0]
10011263c:     	ldr	w14, [x12, x10, lsl #2]
100112640:     	madd	w11, w11, w13, w14
100112644:     	str	w11, [x12, x10, lsl #2]
100112648:     	add	w9, w9, #0x1
10011264c:     	and	x9, x9, #0x3ffff
100112650:     	ldr	w10, [x12, x9, lsl #2]
100112654:     	madd	w8, w13, w8, w10
100112658:     	str	w8, [x12, x9, lsl #2]
10011265c:     	b	0x100113054 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b54>
100112660:     	mov	w19, #0x100             ; =256
100112664:     	cmp	w10, w16
100112668:     	b.ne	0x10011272c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x322c>
10011266c:     	ldr	q0, [sp, #0x10]
100112670:     	fmov	w10, s0
100112674:     	ubfiz	w10, w10, #3, #6
100112678:     	cmp	w8, w15
10011267c:     	csel	w12, w19, wzr, gt
100112680:     	sub	w2, w12, w15, uxtb
100112684:     	and	x14, x9, #0x3ffff
100112688:     	sub	w13, w3, w10
10011268c:     	ldur	x12, [x29, #-0xa0]
100112690:     	ldr	w3, [x12, x14, lsl #2]
100112694:     	madd	w3, w2, w13, w3
100112698:     	str	w3, [x12, x14, lsl #2]
10011269c:     	cneg	x14, x11, le
1001126a0:     	add	w3, w9, #0x1
1001126a4:     	and	x3, x3, #0x3ffff
1001126a8:     	ldr	w4, [x12, x3, lsl #2]
1001126ac:     	madd	w2, w2, w10, w4
1001126b0:     	str	w2, [x12, x3, lsl #2]
1001126b4:     	subs	w17, w17, w1
1001126b8:     	cneg	w2, w17, mi
1001126bc:     	add	x9, x9, x14
1001126c0:     	subs	w4, w2, #0x2
1001126c4:     	b.lo	0x100112718 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3218>
1001126c8:     	cmp	w8, w15
1001126cc:     	cneg	w1, w19, le
1001126d0:     	mul	w17, w1, w13
1001126d4:     	mul	w1, w1, w10
1001126d8:     	cmp	w2, #0x11
1001126dc:     	b.hs	0x100112a84 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3584>
1001126e0:     	mov	w3, #0x1                ; =1
1001126e4:     	sub	w11, w2, w3
1001126e8:     	and	x16, x9, #0x3ffff
1001126ec:     	ldr	w2, [x12, x16, lsl #2]
1001126f0:     	add	w2, w2, w17
1001126f4:     	str	w2, [x12, x16, lsl #2]
1001126f8:     	add	w16, w9, #0x1
1001126fc:     	and	x16, x16, #0x3ffff
100112700:     	ldr	w2, [x12, x16, lsl #2]
100112704:     	add	w2, w2, w1
100112708:     	str	w2, [x12, x16, lsl #2]
10011270c:     	add	x9, x9, x14
100112710:     	subs	w11, w11, #0x1
100112714:     	b.ne	0x1001126e8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x31e8>
100112718:     	and	w11, w8, #0xfc
10011271c:     	orr	w14, w8, #0xffffff00
100112720:     	cmp	w8, w15
100112724:     	csel	w8, w11, w14, gt
100112728:     	b	0x1001128c8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x33c8>
10011272c:     	sub	w14, w10, w16
100112730:     	subs	w12, w5, w12
100112734:     	cneg	w12, w12, mi
100112738:     	subs	w17, w17, w1
10011273c:     	cneg	w17, w17, mi
100112740:     	add	w12, w17, w12
100112744:     	cmp	w14, #0x0
100112748:     	b.le	0x100112904 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3404>
10011274c:     	and	w16, w16, #0xff
100112750:     	and	w17, w15, #0xff
100112754:     	ldur	x15, [x29, #-0xa0]
100112758:     	lsl	w1, w14, #8
10011275c:     	cmp	w13, #0x0
100112760:     	b.le	0x100112b90 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3690>
100112764:     	cbz	w12, 0x100112c2c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x372c>
100112768:     	lsl	w2, w13, #8
10011276c:     	madd	w3, w13, w16, w1
100112770:     	madd	w4, w17, w14, w2
100112774:     	sub	w3, w3, w4
100112778:     	mov	w21, #0x200             ; =512
10011277c:     	mov	w22, #-0x1              ; =-1
100112780:     	sub	w4, w1, w3
100112784:     	add	w5, w3, w2
100112788:     	cmn	w3, #0x1
10011278c:     	csel	w7, w14, w13, gt
100112790:     	udiv	w7, w22, w7
100112794:     	csel	w4, w4, w5, gt
100112798:     	umull	x4, w7, w4
10011279c:     	lsr	x4, x4, #32
1001127a0:     	csel	w5, w19, w4, gt
1001127a4:     	csel	w7, w4, w19, gt
1001127a8:     	sub	w17, w7, w17
1001127ac:     	and	x7, x9, #0x3ffff
1001127b0:     	add	w16, w5, w16
1001127b4:     	sub	w5, w21, w16
1001127b8:     	ldr	w20, [x15, x7, lsl #2]
1001127bc:     	madd	w5, w5, w17, w20
1001127c0:     	str	w5, [x15, x7, lsl #2]
1001127c4:     	add	x5, x9, #0x1
1001127c8:     	and	x5, x5, #0x3ffff
1001127cc:     	ldr	w7, [x15, x5, lsl #2]
1001127d0:     	madd	w16, w17, w16, w7
1001127d4:     	str	w16, [x15, x5, lsl #2]
1001127d8:     	add	x5, x9, x11
1001127dc:     	tst	w3, #0x80000000
1001127e0:     	csel	w17, w4, wzr, eq
1001127e4:     	csel	w16, wzr, w4, eq
1001127e8:     	csneg	w4, w1, w2, ne
1001127ec:     	csinc	x9, x5, x9, ne
1001127f0:     	add	w3, w4, w3
1001127f4:     	subs	w12, w12, #0x1
1001127f8:     	b.ne	0x100112780 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3280>
1001127fc:     	b	0x100112c28 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3728>
100112800:     	cmp	w10, w5
100112804:     	b.ne	0x1001129b4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x34b4>
100112808:     	ldr	q0, [sp, #0x10]
10011280c:     	fmov	w10, s0
100112810:     	ubfiz	w10, w10, #3, #6
100112814:     	cmp	w8, w14
100112818:     	csel	w12, w19, wzr, gt
10011281c:     	sub	w17, w12, w14, uxtb
100112820:     	and	x15, x9, #0x3ffff
100112824:     	sub	w13, w24, w10
100112828:     	ldur	x12, [x29, #-0xa0]
10011282c:     	ldr	w1, [x12, x15, lsl #2]
100112830:     	madd	w1, w17, w13, w1
100112834:     	str	w1, [x12, x15, lsl #2]
100112838:     	cneg	x15, x11, le
10011283c:     	add	w1, w9, #0x1
100112840:     	and	x1, x1, #0x3ffff
100112844:     	ldr	w4, [x12, x1, lsl #2]
100112848:     	madd	w17, w17, w10, w4
10011284c:     	str	w17, [x12, x1, lsl #2]
100112850:     	cmp	w16, #0x0
100112854:     	cneg	w1, w16, mi
100112858:     	add	x9, x9, x15
10011285c:     	subs	w7, w1, #0x2
100112860:     	b.lo	0x1001128b4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x33b4>
100112864:     	cmp	w8, w14
100112868:     	cneg	w17, w19, le
10011286c:     	mul	w16, w17, w13
100112870:     	mul	w17, w17, w10
100112874:     	cmp	w1, #0x11
100112878:     	b.hs	0x100112dc0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x38c0>
10011287c:     	mov	w4, #0x1                ; =1
100112880:     	sub	w11, w1, w4
100112884:     	and	x1, x9, #0x3ffff
100112888:     	ldr	w2, [x12, x1, lsl #2]
10011288c:     	add	w2, w2, w16
100112890:     	str	w2, [x12, x1, lsl #2]
100112894:     	add	w1, w9, #0x1
100112898:     	and	x1, x1, #0x3ffff
10011289c:     	ldr	w2, [x12, x1, lsl #2]
1001128a0:     	add	w2, w2, w17
1001128a4:     	str	w2, [x12, x1, lsl #2]
1001128a8:     	add	x9, x9, x15
1001128ac:     	subs	w11, w11, #0x1
1001128b0:     	b.ne	0x100112884 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3384>
1001128b4:     	and	w11, w8, #0xfc
1001128b8:     	orr	w15, w8, #0xffffff00
1001128bc:     	nop
1001128c0:     	cmp	w8, w14
1001128c4:     	csel	w8, w11, w15, gt
1001128c8:     	and	x11, x9, #0x3ffff
1001128cc:     	ldr	w14, [x12, x11, lsl #2]
1001128d0:     	madd	w13, w8, w13, w14
1001128d4:     	str	w13, [x12, x11, lsl #2]
1001128d8:     	add	w9, w9, #0x1
1001128dc:     	and	x9, x9, #0x3ffff
1001128e0:     	ldr	w11, [x12, x9, lsl #2]
1001128e4:     	madd	w8, w8, w10, w11
1001128e8:     	str	w8, [x12, x9, lsl #2]
1001128ec:     	ldur	w7, [x29, #-0xb4]
1001128f0:     	ldur	w2, [x29, #-0xc4]
1001128f4:     	mov	w28, #0x100             ; =256
1001128f8:     	mov	w6, #0x200              ; =512
1001128fc:     	mov	w3, #-0x1               ; =-1
100112900:     	b	0x100111e54 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2954>
100112904:     	neg	w17, w14
100112908:     	and	w16, w16, #0xff
10011290c:     	and	w1, w15, #0xff
100112910:     	cmp	w13, #0x0
100112914:     	b.le	0x100112c38 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3738>
100112918:     	ldur	x15, [x29, #-0xa0]
10011291c:     	cbz	w12, 0x100112cd4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x37d4>
100112920:     	lsl	w2, w17, #8
100112924:     	neg	w3, w13, lsl #8
100112928:     	sub	w4, w2, #0x1
10011292c:     	madd	w14, w1, w14, w4
100112930:     	msub	w14, w13, w16, w14
100112934:     	mov	w24, #0x200             ; =512
100112938:     	mov	w25, #-0x1              ; =-1
10011293c:     	sub	w5, w4, w14
100112940:     	cmn	w14, #0x1
100112944:     	csel	w7, w17, w13, gt
100112948:     	udiv	w7, w25, w7
10011294c:     	csinv	w5, w5, w14, gt
100112950:     	umull	x5, w7, w5
100112954:     	lsr	x5, x5, #32
100112958:     	csel	w7, wzr, w5, gt
10011295c:     	csel	w20, w5, w19, gt
100112960:     	add	w7, w7, w16
100112964:     	and	x21, x9, #0x3ffff
100112968:     	csinv	x22, x11, xzr, le
10011296c:     	csel	w16, w19, w5, gt
100112970:     	sub	w1, w20, w1
100112974:     	sub	w20, w24, w7
100112978:     	ldr	w23, [x15, x21, lsl #2]
10011297c:     	madd	w20, w20, w1, w23
100112980:     	str	w20, [x15, x21, lsl #2]
100112984:     	csel	w20, w3, w2, gt
100112988:     	add	w21, w9, #0x1
10011298c:     	and	x21, x21, #0x3ffff
100112990:     	ldr	w23, [x15, x21, lsl #2]
100112994:     	madd	w1, w1, w7, w23
100112998:     	str	w1, [x15, x21, lsl #2]
10011299c:     	bic	w1, w5, w14, asr #31
1001129a0:     	add	x9, x9, x22
1001129a4:     	add	w14, w20, w14
1001129a8:     	subs	w12, w12, #0x1
1001129ac:     	b.ne	0x10011293c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x343c>
1001129b0:     	b	0x100112cd0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x37d0>
1001129b4:     	sub	w15, w10, w5
1001129b8:     	subs	w12, w2, w12
1001129bc:     	cneg	w12, w12, mi
1001129c0:     	cmp	w16, #0x0
1001129c4:     	cneg	w16, w16, mi
1001129c8:     	add	w12, w16, w12
1001129cc:     	cmp	w15, #0x0
1001129d0:     	b.le	0x100112d14 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3814>
1001129d4:     	and	w16, w5, #0xff
1001129d8:     	and	w17, w14, #0xff
1001129dc:     	ldur	x14, [x29, #-0xa0]
1001129e0:     	cmp	w13, #0x0
1001129e4:     	b.le	0x100112ecc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x39cc>
1001129e8:     	cbz	w12, 0x100112f68 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3a68>
1001129ec:     	lsl	w1, w15, #8
1001129f0:     	lsl	w2, w13, #8
1001129f4:     	madd	w3, w13, w16, w1
1001129f8:     	madd	w4, w17, w15, w2
1001129fc:     	sub	w3, w3, w4
100112a00:     	sub	w4, w1, w3
100112a04:     	add	w5, w3, w2
100112a08:     	cmn	w3, #0x1
100112a0c:     	csel	w7, w15, w13, gt
100112a10:     	udiv	w7, w25, w7
100112a14:     	csel	w4, w4, w5, gt
100112a18:     	umull	x4, w7, w4
100112a1c:     	lsr	x4, x4, #32
100112a20:     	mov	w7, #0x100              ; =256
100112a24:     	csel	w5, w7, w4, gt
100112a28:     	csel	w7, w4, w7, gt
100112a2c:     	sub	w17, w7, w17
100112a30:     	and	x7, x9, #0x3ffff
100112a34:     	add	w16, w5, w16
100112a38:     	sub	w5, w24, w16
100112a3c:     	ldr	w20, [x14, x7, lsl #2]
100112a40:     	madd	w5, w5, w17, w20
100112a44:     	str	w5, [x14, x7, lsl #2]
100112a48:     	add	x5, x9, #0x1
100112a4c:     	and	x5, x5, #0x3ffff
100112a50:     	ldr	w7, [x14, x5, lsl #2]
100112a54:     	madd	w16, w17, w16, w7
100112a58:     	str	w16, [x14, x5, lsl #2]
100112a5c:     	add	x5, x9, x11
100112a60:     	tst	w3, #0x80000000
100112a64:     	csel	w17, w4, wzr, eq
100112a68:     	csel	w16, wzr, w4, eq
100112a6c:     	csneg	w4, w1, w2, ne
100112a70:     	csinc	x9, x5, x9, ne
100112a74:     	add	w3, w4, w3
100112a78:     	subs	w12, w12, #0x1
100112a7c:     	b.ne	0x100112a00 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3500>
100112a80:     	b	0x100112f64 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3a64>
100112a84:     	lsr	w20, w15, #8
100112a88:     	mul	w3, w11, w20
100112a8c:     	and	w22, w4, #0x3ffff
100112a90:     	add	w21, w3, w16, lsr #8
100112a94:     	mov	w3, #0xfffd             ; =65533
100112a98:     	movk	w3, #0x3, lsl #16
100112a9c:     	sub	w3, w3, w21
100112aa0:     	and	w23, w3, #0x3ffff
100112aa4:     	mov	w3, #0x1                ; =1
100112aa8:     	cmp	w23, w22
100112aac:     	b.lo	0x1001126e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x31e4>
100112ab0:     	cmp	x14, #0x1
100112ab4:     	b.ne	0x1001126e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x31e4>
100112ab8:     	mov	w19, #0x3fffe           ; =262142
100112abc:     	sub	w21, w19, w21
100112ac0:     	and	w22, w4, #0x3ffff
100112ac4:     	and	w21, w21, #0x3ffff
100112ac8:     	cmp	w21, w22
100112acc:     	b.lo	0x1001126e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x31e4>
100112ad0:     	lsr	w21, w4, #18
100112ad4:     	cbnz	w21, 0x1001126e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x31e4>
100112ad8:     	mul	w11, w11, w20
100112adc:     	add	w11, w11, w16, lsr #8
100112ae0:     	lsl	w16, w11, #2
100112ae4:     	add	w11, w16, #0x4
100112ae8:     	and	x11, x11, #0xffffc
100112aec:     	add	x3, x12, #0x4
100112af0:     	ubfiz	x4, x4, #2, #32
100112af4:     	add	w16, w16, #0x8
100112af8:     	and	x16, x16, #0xffffc
100112afc:     	add	x3, x3, x4
100112b00:     	add	x4, x3, x16
100112b04:     	add	x20, x12, x11
100112b08:     	cmp	x20, x4
100112b0c:     	b.hs	0x100112b20 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3620>
100112b10:     	add	x11, x3, x11
100112b14:     	add	x16, x12, x16
100112b18:     	cmp	x16, x11
100112b1c:     	b.lo	0x1001126e0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x31e0>
100112b20:     	sub	w11, w2, #0x1
100112b24:     	and	x16, x11, #0x7ffffff8
100112b28:     	add	x9, x9, x16
100112b2c:     	dup.4s	v0, w17
100112b30:     	orr	w3, w16, #0x1
100112b34:     	dup.4s	v1, w1
100112b38:     	add	x4, x14, x7
100112b3c:     	add	x4, x4, x5
100112b40:     	and	x5, x11, #0x7ffffff8
100112b44:     	and	x7, x4, #0x3ffff
100112b48:     	add	x7, x12, x7, lsl #2
100112b4c:     	ldp	q2, q3, [x7]
100112b50:     	add.4s	v2, v2, v0
100112b54:     	add.4s	v3, v3, v0
100112b58:     	stp	q2, q3, [x7]
100112b5c:     	add	w7, w4, #0x1
100112b60:     	and	x7, x7, #0x3ffff
100112b64:     	add	x7, x12, x7, lsl #2
100112b68:     	ldp	q2, q3, [x7]
100112b6c:     	add.4s	v2, v2, v1
100112b70:     	add.4s	v3, v3, v1
100112b74:     	stp	q2, q3, [x7]
100112b78:     	add	x4, x4, #0x8
100112b7c:     	subs	x5, x5, #0x8
100112b80:     	b.ne	0x100112b44 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3644>
100112b84:     	cmp	x16, x11
100112b88:     	b.ne	0x1001126e4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x31e4>
100112b8c:     	b	0x100112718 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3218>
100112b90:     	cbz	w12, 0x100112c2c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x372c>
100112b94:     	neg	w2, w13
100112b98:     	lsl	w3, w2, #8
100112b9c:     	sub	w4, w19, w16
100112ba0:     	mul	w5, w17, w14
100112ba4:     	madd	w13, w4, w13, w5
100112ba8:     	mov	w21, #0x200             ; =512
100112bac:     	mov	w22, #-0x1              ; =-1
100112bb0:     	cmn	w13, #0x1
100112bb4:     	csel	w4, w14, w2, gt
100112bb8:     	udiv	w4, w22, w4
100112bbc:     	csel	w5, wzr, w3, gt
100112bc0:     	add	w5, w5, w13
100112bc4:     	umull	x4, w4, w5
100112bc8:     	lsr	x4, x4, #32
100112bcc:     	csel	w5, w19, w4, gt
100112bd0:     	bic	w7, w4, w13, asr #31
100112bd4:     	sub	w17, w7, w17
100112bd8:     	and	x7, x9, #0x3ffff
100112bdc:     	add	w16, w5, w16
100112be0:     	sub	w5, w21, w16
100112be4:     	ldr	w20, [x15, x7, lsl #2]
100112be8:     	madd	w5, w5, w17, w20
100112bec:     	str	w5, [x15, x7, lsl #2]
100112bf0:     	add	x5, x9, #0x1
100112bf4:     	and	x5, x5, #0x3ffff
100112bf8:     	ldr	w7, [x15, x5, lsl #2]
100112bfc:     	madd	w16, w17, w16, w7
100112c00:     	str	w16, [x15, x5, lsl #2]
100112c04:     	sub	x5, x9, x11
100112c08:     	tst	w13, #0x80000000
100112c0c:     	csel	w17, w4, w19, eq
100112c10:     	csel	w16, wzr, w4, eq
100112c14:     	csneg	w4, w1, w3, ne
100112c18:     	csinc	x9, x5, x9, ne
100112c1c:     	add	w13, w4, w13
100112c20:     	subs	w12, w12, #0x1
100112c24:     	b.ne	0x100112bb0 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x36b0>
100112c28:     	ldur	x15, [x29, #-0xa0]
100112c2c:     	and	w8, w8, #0xfc
100112c30:     	sub	w8, w8, w17
100112c34:     	b	0x100112cdc <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x37dc>
100112c38:     	ldur	x15, [x29, #-0xa0]
100112c3c:     	cbz	w12, 0x100112cd4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x37d4>
100112c40:     	neg	w2, w13
100112c44:     	mul	w3, w13, w16
100112c48:     	msub	w3, w1, w14, w3
100112c4c:     	mov	w21, #0x200             ; =512
100112c50:     	mov	w22, #-0x1              ; =-1
100112c54:     	cmp	w3, #0x0
100112c58:     	cneg	w4, w3, mi
100112c5c:     	cmn	w3, #0x1
100112c60:     	csel	w5, w17, w2, gt
100112c64:     	udiv	w5, w22, w5
100112c68:     	umull	x4, w5, w4
100112c6c:     	lsr	x4, x4, #32
100112c70:     	csel	w5, wzr, w4, gt
100112c74:     	bic	w7, w4, w3, asr #31
100112c78:     	sub	w1, w7, w1
100112c7c:     	and	x7, x9, #0x3ffff
100112c80:     	add	w16, w5, w16
100112c84:     	sub	w5, w21, w16
100112c88:     	ldr	w20, [x15, x7, lsl #2]
100112c8c:     	madd	w5, w5, w1, w20
100112c90:     	str	w5, [x15, x7, lsl #2]
100112c94:     	add	w5, w9, #0x1
100112c98:     	and	x5, x5, #0x3ffff
100112c9c:     	ldr	w7, [x15, x5, lsl #2]
100112ca0:     	madd	w16, w1, w16, w7
100112ca4:     	str	w16, [x15, x5, lsl #2]
100112ca8:     	sub	x5, x9, #0x1
100112cac:     	sub	x9, x9, x11
100112cb0:     	tst	w3, #0x80000000
100112cb4:     	csel	w1, w4, w19, eq
100112cb8:     	csel	w16, w19, w4, eq
100112cbc:     	csneg	w4, w13, w14, eq
100112cc0:     	csel	x9, x5, x9, eq
100112cc4:     	add	w3, w3, w4, lsl #8
100112cc8:     	subs	w12, w12, #0x1
100112ccc:     	b.ne	0x100112c54 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3754>
100112cd0:     	ldur	x15, [x29, #-0xa0]
100112cd4:     	and	w8, w8, #0xfc
100112cd8:     	sub	w8, w8, w1
100112cdc:     	and	w10, w10, #0xfc
100112ce0:     	and	x11, x9, #0x3ffff
100112ce4:     	add	w10, w16, w10
100112ce8:     	mov	w12, #0x200             ; =512
100112cec:     	sub	w12, w12, w10
100112cf0:     	ldr	w13, [x15, x11, lsl #2]
100112cf4:     	madd	w12, w12, w8, w13
100112cf8:     	str	w12, [x15, x11, lsl #2]
100112cfc:     	add	w9, w9, #0x1
100112d00:     	and	x9, x9, #0x3ffff
100112d04:     	ldr	w11, [x15, x9, lsl #2]
100112d08:     	madd	w8, w10, w8, w11
100112d0c:     	str	w8, [x15, x9, lsl #2]
100112d10:     	b	0x100113054 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b54>
100112d14:     	neg	w16, w15
100112d18:     	and	w17, w5, #0xff
100112d1c:     	and	w1, w14, #0xff
100112d20:     	cmp	w13, #0x0
100112d24:     	b.le	0x100112f80 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3a80>
100112d28:     	ldur	x14, [x29, #-0xa0]
100112d2c:     	cbz	w12, 0x100113018 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b18>
100112d30:     	lsl	w2, w16, #8
100112d34:     	neg	w3, w13, lsl #8
100112d38:     	sub	w4, w2, #0x1
100112d3c:     	madd	w15, w1, w15, w4
100112d40:     	msub	w15, w13, w17, w15
100112d44:     	sub	w5, w4, w15
100112d48:     	cmn	w15, #0x1
100112d4c:     	csel	w7, w16, w13, gt
100112d50:     	udiv	w7, w25, w7
100112d54:     	csinv	w5, w5, w15, gt
100112d58:     	umull	x5, w7, w5
100112d5c:     	lsr	x5, x5, #32
100112d60:     	csel	w7, wzr, w5, gt
100112d64:     	mov	w19, #0x100             ; =256
100112d68:     	csel	w20, w5, w19, gt
100112d6c:     	add	w7, w7, w17
100112d70:     	and	x21, x9, #0x3ffff
100112d74:     	csinv	x22, x11, xzr, le
100112d78:     	csel	w17, w19, w5, gt
100112d7c:     	sub	w1, w20, w1
100112d80:     	sub	w20, w24, w7
100112d84:     	ldr	w23, [x14, x21, lsl #2]
100112d88:     	madd	w20, w20, w1, w23
100112d8c:     	str	w20, [x14, x21, lsl #2]
100112d90:     	csel	w20, w3, w2, gt
100112d94:     	add	w21, w9, #0x1
100112d98:     	and	x21, x21, #0x3ffff
100112d9c:     	ldr	w23, [x14, x21, lsl #2]
100112da0:     	madd	w1, w1, w7, w23
100112da4:     	str	w1, [x14, x21, lsl #2]
100112da8:     	bic	w1, w5, w15, asr #31
100112dac:     	add	x9, x9, x22
100112db0:     	add	w15, w20, w15
100112db4:     	subs	w12, w12, #0x1
100112db8:     	b.ne	0x100112d44 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3844>
100112dbc:     	b	0x100113014 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b14>
100112dc0:     	lsr	w20, w14, #8
100112dc4:     	mul	w4, w11, w20
100112dc8:     	and	w22, w7, #0x3ffff
100112dcc:     	add	w21, w4, w5, lsr #8
100112dd0:     	mov	w4, #0xfffd             ; =65533
100112dd4:     	movk	w4, #0x3, lsl #16
100112dd8:     	sub	w4, w4, w21
100112ddc:     	and	w23, w4, #0x3ffff
100112de0:     	mov	w4, #0x1                ; =1
100112de4:     	cmp	w23, w22
100112de8:     	b.lo	0x100112880 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3380>
100112dec:     	cmp	x15, #0x1
100112df0:     	b.ne	0x100112880 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3380>
100112df4:     	mov	w19, #0x3fffe           ; =262142
100112df8:     	sub	w21, w19, w21
100112dfc:     	and	w22, w7, #0x3ffff
100112e00:     	and	w21, w21, #0x3ffff
100112e04:     	cmp	w21, w22
100112e08:     	b.lo	0x100112880 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3380>
100112e0c:     	lsr	w21, w7, #18
100112e10:     	cbnz	w21, 0x100112880 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3380>
100112e14:     	mul	w11, w11, w20
100112e18:     	add	w11, w11, w5, lsr #8
100112e1c:     	lsl	w4, w11, #2
100112e20:     	add	w11, w4, #0x4
100112e24:     	and	x11, x11, #0xffffc
100112e28:     	add	x5, x12, #0x4
100112e2c:     	ubfiz	x7, x7, #2, #32
100112e30:     	add	w4, w4, #0x8
100112e34:     	and	x4, x4, #0xffffc
100112e38:     	add	x5, x5, x7
100112e3c:     	add	x7, x5, x4
100112e40:     	add	x20, x12, x11
100112e44:     	cmp	x20, x7
100112e48:     	b.hs	0x100112e5c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x395c>
100112e4c:     	add	x11, x5, x11
100112e50:     	add	x4, x12, x4
100112e54:     	cmp	x4, x11
100112e58:     	b.lo	0x10011287c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x337c>
100112e5c:     	sub	w11, w1, #0x1
100112e60:     	and	x5, x11, #0x7ffffff8
100112e64:     	add	x9, x9, x5
100112e68:     	dup.4s	v0, w16
100112e6c:     	orr	w4, w5, #0x1
100112e70:     	dup.4s	v1, w17
100112e74:     	add	x3, x15, x3
100112e78:     	add	x2, x3, x2
100112e7c:     	and	x3, x11, #0x7ffffff8
100112e80:     	and	x7, x2, #0x3ffff
100112e84:     	add	x7, x12, x7, lsl #2
100112e88:     	ldp	q2, q3, [x7]
100112e8c:     	add.4s	v2, v2, v0
100112e90:     	add.4s	v3, v3, v0
100112e94:     	stp	q2, q3, [x7]
100112e98:     	add	w7, w2, #0x1
100112e9c:     	and	x7, x7, #0x3ffff
100112ea0:     	add	x7, x12, x7, lsl #2
100112ea4:     	ldp	q2, q3, [x7]
100112ea8:     	add.4s	v2, v2, v1
100112eac:     	add.4s	v3, v3, v1
100112eb0:     	stp	q2, q3, [x7]
100112eb4:     	add	x2, x2, #0x8
100112eb8:     	subs	x3, x3, #0x8
100112ebc:     	b.ne	0x100112e80 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3980>
100112ec0:     	cmp	x5, x11
100112ec4:     	b.ne	0x100112880 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3380>
100112ec8:     	b	0x1001128b4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x33b4>
100112ecc:     	cbz	w12, 0x100112f68 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3a68>
100112ed0:     	neg	w1, w13
100112ed4:     	lsl	w2, w15, #8
100112ed8:     	lsl	w3, w1, #8
100112edc:     	sub	w4, w19, w16
100112ee0:     	mul	w5, w17, w15
100112ee4:     	madd	w13, w4, w13, w5
100112ee8:     	cmn	w13, #0x1
100112eec:     	csel	w4, w15, w1, gt
100112ef0:     	udiv	w4, w25, w4
100112ef4:     	csel	w5, wzr, w3, gt
100112ef8:     	add	w5, w5, w13
100112efc:     	umull	x4, w4, w5
100112f00:     	lsr	x4, x4, #32
100112f04:     	mov	w19, #0x100             ; =256
100112f08:     	csel	w5, w19, w4, gt
100112f0c:     	bic	w7, w4, w13, asr #31
100112f10:     	sub	w17, w7, w17
100112f14:     	and	x7, x9, #0x3ffff
100112f18:     	add	w16, w5, w16
100112f1c:     	sub	w5, w24, w16
100112f20:     	ldr	w20, [x14, x7, lsl #2]
100112f24:     	madd	w5, w5, w17, w20
100112f28:     	str	w5, [x14, x7, lsl #2]
100112f2c:     	add	x5, x9, #0x1
100112f30:     	and	x5, x5, #0x3ffff
100112f34:     	ldr	w7, [x14, x5, lsl #2]
100112f38:     	madd	w16, w17, w16, w7
100112f3c:     	str	w16, [x14, x5, lsl #2]
100112f40:     	sub	x5, x9, x11
100112f44:     	tst	w13, #0x80000000
100112f48:     	csel	w17, w4, w19, eq
100112f4c:     	csel	w16, wzr, w4, eq
100112f50:     	csneg	w4, w2, w3, ne
100112f54:     	csinc	x9, x5, x9, ne
100112f58:     	add	w13, w4, w13
100112f5c:     	subs	w12, w12, #0x1
100112f60:     	b.ne	0x100112ee8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x39e8>
100112f64:     	ldur	x14, [x29, #-0xa0]
100112f68:     	and	w8, w8, #0xfc
100112f6c:     	sub	w8, w8, w17
100112f70:     	and	w10, w10, #0xfc
100112f74:     	and	x11, x9, #0x3ffff
100112f78:     	add	w10, w16, w10
100112f7c:     	b	0x10011302c <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b2c>
100112f80:     	ldur	x14, [x29, #-0xa0]
100112f84:     	cbz	w12, 0x100113018 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b18>
100112f88:     	neg	w2, w13
100112f8c:     	mul	w3, w13, w17
100112f90:     	msub	w3, w1, w15, w3
100112f94:     	cmp	w3, #0x0
100112f98:     	cneg	w4, w3, mi
100112f9c:     	cmn	w3, #0x1
100112fa0:     	csel	w5, w16, w2, gt
100112fa4:     	udiv	w5, w25, w5
100112fa8:     	umull	x4, w5, w4
100112fac:     	lsr	x4, x4, #32
100112fb0:     	csel	w5, wzr, w4, gt
100112fb4:     	bic	w7, w4, w3, asr #31
100112fb8:     	sub	w1, w7, w1
100112fbc:     	and	x7, x9, #0x3ffff
100112fc0:     	add	w17, w5, w17
100112fc4:     	sub	w5, w24, w17
100112fc8:     	ldr	w20, [x14, x7, lsl #2]
100112fcc:     	madd	w5, w5, w1, w20
100112fd0:     	str	w5, [x14, x7, lsl #2]
100112fd4:     	add	w5, w9, #0x1
100112fd8:     	and	x5, x5, #0x3ffff
100112fdc:     	ldr	w7, [x14, x5, lsl #2]
100112fe0:     	madd	w17, w1, w17, w7
100112fe4:     	str	w17, [x14, x5, lsl #2]
100112fe8:     	sub	x5, x9, #0x1
100112fec:     	sub	x9, x9, x11
100112ff0:     	tst	w3, #0x80000000
100112ff4:     	mov	w17, #0x100             ; =256
100112ff8:     	csel	w1, w4, w17, eq
100112ffc:     	csel	w17, w17, w4, eq
100113000:     	csneg	w4, w13, w15, eq
100113004:     	csel	x9, x5, x9, eq
100113008:     	add	w3, w3, w4, lsl #8
10011300c:     	subs	w12, w12, #0x1
100113010:     	b.ne	0x100112f94 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3a94>
100113014:     	ldur	x14, [x29, #-0xa0]
100113018:     	and	w8, w8, #0xfc
10011301c:     	sub	w8, w8, w1
100113020:     	and	w10, w10, #0xfc
100113024:     	and	x11, x9, #0x3ffff
100113028:     	add	w10, w17, w10
10011302c:     	mov	w12, #0x200             ; =512
100113030:     	sub	w12, w12, w10
100113034:     	ldr	w13, [x14, x11, lsl #2]
100113038:     	madd	w12, w12, w8, w13
10011303c:     	str	w12, [x14, x11, lsl #2]
100113040:     	add	w9, w9, #0x1
100113044:     	and	x9, x9, #0x3ffff
100113048:     	ldr	w11, [x14, x9, lsl #2]
10011304c:     	madd	w8, w10, w8, w11
100113050:     	str	w8, [x14, x9, lsl #2]
100113054:     	mov	w6, #0x200              ; =512
100113058:     	ldur	w7, [x29, #-0xb4]
10011305c:     	ldur	w2, [x29, #-0xc4]
100113060:     	mov	w28, #0x100             ; =256
100113064:     	mov	w3, #-0x1               ; =-1
100113068:     	b	0x100111e54 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x2954>
10011306c:     	ldr	x0, [x0, #0x120]
100113070:     	ldur	x8, [x29, #-0xd0]
100113074:     	lsl	x1, x8, #2
100113078:     	bl	0x10035127c <dyld_stub_binder+0x10035127c>
10011307c:     	b	0x10010f5a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa4>
100113080:     	stp	x8, x1, [x29, #-0xb0]
100113084:     	cbz	x8, 0x100113094 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3b94>
100113088:     	sub	x0, x29, #0xb0
10011308c:     	bl	0x100113264 <__RINvNtCsaHfKWZq67oM_4core3ptr9drop_glueINtNtB4_6result6ResultINtNtCsknDr5v74dwp_5alloc5boxed3BoxAlj40000_EIBY_SlEEECscJWRNQwFoZD_12sofel_raster>
100113090:     	b	0x10010f5a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa4>
100113094:     	mov	x0, x22
100113098:     	str	x1, [x22, #0x120]
10011309c:     	mov	x8, x1
1001130a0:     	mov	x6, x21
1001130a4:     	ldp	w3, w4, [x29, #-0xb8]
1001130a8:     	ldur	w2, [x29, #-0xc4]
1001130ac:     	mov	x9, x1
1001130b0:     	mov	x1, x20
1001130b4:     	mov	x15, x26
1001130b8:     	mov	x16, x27
1001130bc:     	mov	x17, x28
1001130c0:     	cbnz	x9, 0x10010f900 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x400>
1001130c4:     	b	0x10010f5a4 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa4>
1001130c8:     	ldr	x8, [x0, #0x120]
1001130cc:     	ldp	x23, x19, [sp, #0x58]
1001130d0:     	ldp	x6, x24, [sp, #0x48]
1001130d4:     	ldp	x3, x4, [x0, #0xf8]
1001130d8:     	tst	x6, #0x1000000000000
1001130dc:     	cset	w7, eq
1001130e0:     	mov	x0, x8
1001130e4:     	cbnz	x24, 0x100113100 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3c00>
1001130e8:     	ldur	x1, [x29, #-0xd0]
1001130ec:     	mov	x2, x25
1001130f0:     	mov	x5, x19
1001130f4:     	mov	x6, x23
1001130f8:     	bl	0x1001b40bc <__RNvCskw1wfp2Nm75_10sofel_simd12sweep_deltas>
1001130fc:     	b	0x100113114 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0x3c14>
100113100:     	ldur	x1, [x29, #-0xd0]
100113104:     	mov	x2, x25
100113108:     	mov	x5, x19
10011310c:     	mov	x6, x23
100113110:     	bl	0x1001b4248 <__RNvCskw1wfp2Nm75_10sofel_simd16sweep_deltas_4x4>
100113114:     	mov	w8, #0x1                ; =1
100113118:     	b	0x10010f5a8 <__RNvMs0_NtCscJWRNQwFoZD_12sofel_raster6directNtB7_10Rasterizer13render_points+0xa8>
