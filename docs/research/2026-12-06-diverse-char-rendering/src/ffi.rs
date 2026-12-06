#![allow(dead_code)]

use std::os::raw::{c_char, c_float, c_int, c_long, c_uchar, c_uint, c_ulong, c_void};

unsafe extern "C" {
    fn rft_open(data: *const c_uchar, len: c_long, index: c_long) -> *mut c_void;
    fn rft_close(face: *mut c_void);
    fn rft_set_ppem(face: *mut c_void, ppem: c_uint) -> c_int;
    fn rft_char_index(face: *mut c_void, cp: c_ulong) -> c_uint;
    fn rft_render(face: *mut c_void, gid: c_uint, mode: c_int, out_px: *mut c_uint) -> c_long;

    fn rhb_open(data: *const c_uchar, len: c_uint, index: c_uint) -> *mut c_void;
    fn rhb_close(font: *mut c_void);
    fn rhb_upem(font: *mut c_void) -> c_uint;
    fn rhb_set_ppem(font: *mut c_void, ppem: c_uint);
    fn rhb_nominal_glyph(font: *mut c_void, cp: c_uint) -> c_uint;
    fn rhb_buffer_new() -> *mut c_void;
    fn rhb_buffer_free(buf: *mut c_void);
    fn rhb_draw_new() -> *mut c_void;
    fn rhb_draw_free(d: *mut c_void);
    fn rhb_paint_new() -> *mut c_void;
    fn rhb_paint_free(p: *mut c_void);
    fn rhb_render_unhinted(
        font: *mut c_void,
        draw_ctx: *mut c_void,
        gid: c_uint,
        scale: c_float,
        out_px: *mut c_uint,
    ) -> c_long;
    fn rhb_shape_and_render(
        font: *mut c_void,
        buf_ctx: *mut c_void,
        draw_ctx: *mut c_void,
        utf8: *const c_char,
        utf8_len: c_uint,
        ppem: c_uint,
        scale: c_float,
        out_px: *mut c_uint,
    ) -> c_long;
    fn rhb_render_color(
        font: *mut c_void,
        paint_ctx: *mut c_void,
        gid: c_uint,
        scale: c_float,
        out_px: *mut c_uint,
    ) -> c_long;

    fn rhb_ft_open(ft_face: *mut c_void) -> *mut c_void;
    fn rhb_ft_changed(hb_ft_font: *mut c_void);
    fn rhb_ft_close(hb_ft_font: *mut c_void);
    fn rcanvas_new() -> *mut c_void;
    fn rcanvas_free(canvas: *mut c_void);
    fn rhb_ft_render_string(
        hb_ft_font: *mut c_void,
        ft_face: *mut c_void,
        buf_ctx: *mut c_void,
        canvas_ctx: *mut c_void,
        utf8: *const c_char,
        utf8_len: c_uint,
        ft_mode: c_int,
        out_ok: *mut c_uint,
        out_fb: *mut c_uint,
        out_err: *mut c_uint,
        out_px: *mut c_uint,
    ) -> c_long;
    fn rhb_render_string(
        hb_font: *mut c_void,
        buf_ctx: *mut c_void,
        draw_ctx: *mut c_void,
        paint_ctx: *mut c_void,
        canvas_ctx: *mut c_void,
        utf8: *const c_char,
        utf8_len: c_uint,
        scale: c_float,
        is_color: c_int,
        out_ok: *mut c_uint,
        out_fb: *mut c_uint,
        out_err: *mut c_uint,
        out_px: *mut c_uint,
    ) -> c_long;
}

pub struct FtFace(*mut c_void);

impl FtFace {
    pub fn open(data: &[u8], face_index: u32) -> Option<Self> {
        let len = c_long::try_from(data.len()).ok()?;
        let ptr = unsafe { rft_open(data.as_ptr(), len, c_long::from(face_index)) };
        (!ptr.is_null()).then_some(Self(ptr))
    }

    pub fn set_ppem(&self, ppem: u16) -> bool {
        unsafe { rft_set_ppem(self.0, c_uint::from(ppem)) == 0 }
    }

    pub fn char_index(&self, cp: u32) -> u32 {
        unsafe { rft_char_index(self.0, c_ulong::from(cp)) }
    }

    /// mode: 0=unhinted, 1=native hinted, 2=auto hinted, 3=color
    pub fn render(&self, gid: u32, mode: i32) -> Option<(i64, u32)> {
        let mut px = 0u32;
        let sum = unsafe { rft_render(self.0, gid, mode, &mut px) };
        (sum >= 0).then_some((i64::from(sum), px))
    }
}

impl Drop for FtFace {
    fn drop(&mut self) {
        unsafe { rft_close(self.0) };
    }
}

pub struct HbFont {
    ptr: *mut c_void,
    upem: u32,
}

impl HbFont {
    pub fn open(data: &[u8], face_index: u32) -> Option<Self> {
        let len = c_uint::try_from(data.len()).ok()?;
        let ptr = unsafe { rhb_open(data.as_ptr(), len, face_index) };
        if ptr.is_null() {
            return None;
        }
        let upem = unsafe { rhb_upem(ptr) }.max(1);
        Some(Self { ptr, upem })
    }

    pub fn set_ppem(&self, ppem: u16) {
        unsafe { rhb_set_ppem(self.ptr, c_uint::from(ppem)) };
    }

    pub fn nominal_glyph(&self, cp: u32) -> u32 {
        unsafe { rhb_nominal_glyph(self.ptr, cp) }
    }

    pub fn scale_for(&self, ppem: u16) -> f32 {
        f32::from(ppem) / (self.upem as f32)
    }
}

impl Drop for HbFont {
    fn drop(&mut self) {
        unsafe { rhb_close(self.ptr) };
    }
}

pub struct HbBuffer(*mut c_void);

impl HbBuffer {
    pub fn new() -> Self {
        Self(unsafe { rhb_buffer_new() })
    }
}

impl Drop for HbBuffer {
    fn drop(&mut self) {
        unsafe { rhb_buffer_free(self.0) };
    }
}

pub struct HbRasterDraw(*mut c_void);

impl HbRasterDraw {
    pub fn new() -> Self {
        let ptr = unsafe { rhb_draw_new() };
        assert!(!ptr.is_null(), "hb_raster_draw_create_or_fail failed");
        Self(ptr)
    }

    pub fn render_unhinted(&self, font: &HbFont, gid: u32, ppem: u16) -> Option<(i64, u32)> {
        let mut px = 0u32;
        let sum = unsafe { rhb_render_unhinted(font.ptr, self.0, gid, font.scale_for(ppem), &mut px) };
        (sum >= 0).then_some((i64::from(sum), px))
    }

    pub fn shape_and_render(
        &self,
        font: &HbFont,
        buf: &HbBuffer,
        utf8: &[u8],
        ppem: u16,
    ) -> (i64, u32) {
        let mut px = 0u32;
        let sum = unsafe {
            rhb_shape_and_render(
                font.ptr,
                buf.0,
                self.0,
                utf8.as_ptr().cast::<c_char>(),
                c_uint::try_from(utf8.len()).unwrap_or(0),
                c_uint::from(ppem),
                font.scale_for(ppem),
                &mut px,
            )
        };
        (i64::from(sum), px)
    }
}

impl Drop for HbRasterDraw {
    fn drop(&mut self) {
        unsafe { rhb_draw_free(self.0) };
    }
}

pub struct HbRasterPaint(*mut c_void);

impl HbRasterPaint {
    pub fn new() -> Self {
        let ptr = unsafe { rhb_paint_new() };
        assert!(!ptr.is_null(), "hb_raster_paint_create_or_fail failed");
        Self(ptr)
    }

    pub fn render_color(&self, font: &HbFont, gid: u32, ppem: u16) -> Option<(i64, u32)> {
        let mut px = 0u32;
        let sum = unsafe { rhb_render_color(font.ptr, self.0, gid, font.scale_for(ppem), &mut px) };
        (sum >= 0).then_some((i64::from(sum), px))
    }
}

impl Drop for HbRasterPaint {
    fn drop(&mut self) {
        unsafe { rhb_paint_free(self.0) };
    }
}

pub struct LineCanvas(*mut c_void);

impl LineCanvas {
    pub fn new() -> Self {
        let ptr = unsafe { rcanvas_new() };
        assert!(!ptr.is_null(), "rcanvas_new failed");
        Self(ptr)
    }
}

impl Drop for LineCanvas {
    fn drop(&mut self) {
        unsafe { rcanvas_free(self.0) };
    }
}

pub struct HbFtFont(*mut c_void);

impl HbFtFont {
    pub fn from_ft(ft: &FtFace) -> Option<Self> {
        let ptr = unsafe { rhb_ft_open(ft.0) };
        (!ptr.is_null()).then_some(Self(ptr))
    }

    pub fn changed(&self) {
        unsafe { rhb_ft_changed(self.0) };
    }

    pub fn render_string(
        &self,
        ft: &FtFace,
        buf: &HbBuffer,
        canvas: &LineCanvas,
        utf8: &[u8],
        ft_mode: i32,
    ) -> (u64, u32, usize, usize, usize) {
        let mut ok = 0u32;
        let mut fb = 0u32;
        let mut err = 0u32;
        let mut px = 0u32;
        let sum = unsafe {
            rhb_ft_render_string(
                self.0,
                ft.0,
                buf.0,
                canvas.0,
                utf8.as_ptr().cast::<c_char>(),
                c_uint::try_from(utf8.len()).unwrap_or(0),
                ft_mode,
                &mut ok,
                &mut fb,
                &mut err,
                &mut px,
            )
        };
        (
            u64::try_from(sum).unwrap_or(0),
            px,
            ok as usize,
            fb as usize,
            err as usize,
        )
    }
}

impl Drop for HbFtFont {
    fn drop(&mut self) {
        unsafe { rhb_ft_close(self.0) };
    }
}

pub fn hb_render_string(
    font: &HbFont,
    buf: &HbBuffer,
    draw: &HbRasterDraw,
    paint: &HbRasterPaint,
    canvas: &LineCanvas,
    utf8: &[u8],
    ppem: u16,
    is_color: bool,
) -> (u64, u32, usize, usize, usize) {
    let mut ok = 0u32;
    let mut fb = 0u32;
    let mut err = 0u32;
    let mut px = 0u32;
    let sum = unsafe {
        rhb_render_string(
            font.ptr,
            buf.0,
            draw.0,
            paint.0,
            canvas.0,
            utf8.as_ptr().cast::<c_char>(),
            c_uint::try_from(utf8.len()).unwrap_or(0),
            font.scale_for(ppem),
            i32::from(is_color),
            &mut ok,
            &mut fb,
            &mut err,
            &mut px,
        )
    };
    (
        u64::try_from(sum).unwrap_or(0),
        px,
        ok as usize,
        fb as usize,
        err as usize,
    )
}
