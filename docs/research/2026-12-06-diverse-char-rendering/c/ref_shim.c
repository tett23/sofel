/*
 * Thin C comparison shim for FreeType 2.15.0 and HarfBuzz 15.1.0 (hb-raster),
 * used by the diverse-character research benchmark.
 */

#include <limits.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_IMAGE_H
#include FT_OUTLINE_H

#include <hb.h>
#include <hb-ft.h>
#include <hb-ot.h>
#include <hb-raster.h>

/* ---------------------------------------------------------- FreeType */

static FT_Library ft_lib;

void *rft_open(const unsigned char *data, long len, long index) {
  FT_Face face;
  if (!ft_lib && FT_Init_FreeType(&ft_lib) != 0)
    return NULL;
  if (FT_New_Memory_Face(ft_lib, data, len, index, &face) != 0)
    return NULL;
  return face;
}

void rft_close(void *face) {
  if (face)
    FT_Done_Face((FT_Face)face);
}

int rft_set_ppem(void *face, unsigned ppem) {
  FT_Face f = (FT_Face)face;
  if (FT_Set_Pixel_Sizes(f, 0, ppem) == 0)
    return 0;
  if (f->num_fixed_sizes > 0 && f->available_sizes) {
    int best = 0;
    unsigned best_diff = UINT_MAX;
    for (int i = 0; i < f->num_fixed_sizes; i++) {
      unsigned h = (unsigned)(f->available_sizes[i].y_ppem >> 6);
      unsigned diff = h >= ppem ? h - ppem : ppem - h;
      if (diff < best_diff) {
        best_diff = diff;
        best = i;
      }
    }
    return FT_Select_Size(f, best);
  }
  return -1;
}

unsigned rft_char_index(void *face, unsigned long cp) {
  return FT_Get_Char_Index((FT_Face)face, cp);
}

static long sum_ft_bitmap(const FT_Bitmap *b) {
  long sum = 0;
  if (!b->buffer || b->width == 0 || b->rows == 0)
    return 0;
  unsigned bytes_per_px = b->pixel_mode == FT_PIXEL_MODE_BGRA ? 4u : 1u;
  unsigned row_bytes = b->pixel_mode == FT_PIXEL_MODE_MONO
                           ? (b->width + 7u) / 8u
                           : b->width * bytes_per_px;
  int pitch = b->pitch;
  const unsigned char *base =
      pitch >= 0 ? b->buffer : b->buffer + (long)(b->rows - 1) * (-pitch);
  for (unsigned r = 0; r < b->rows; r++) {
    const unsigned char *row = base + (long)r * pitch;
    for (unsigned c = 0; c < row_bytes; c++)
      sum += row[c];
  }
  return sum;
}

/* mode: 0 = unhinted (NO_HINTING | NO_BITMAP),
 *       1 = native hinted (DEFAULT | NO_BITMAP),
 *       2 = auto hinted (FORCE_AUTOHINT | NO_BITMAP),
 *       3 = color (FT_LOAD_COLOR | FT_LOAD_NO_HINTING | FT_LOAD_NO_SVG) */
long rft_render(void *face, unsigned gid, int mode, unsigned *out_px) {
  FT_Face f = (FT_Face)face;
  FT_Int32 flags;
  if (out_px)
    *out_px = 0;
  switch (mode) {
  case 0:
    flags = FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP;
    break;
  case 1:
    flags = FT_LOAD_DEFAULT | FT_LOAD_NO_BITMAP;
    break;
  case 2:
    flags = FT_LOAD_FORCE_AUTOHINT | FT_LOAD_NO_BITMAP;
    break;
  case 3:
    flags = FT_LOAD_COLOR | FT_LOAD_NO_HINTING | FT_LOAD_NO_SVG;
    break;
  default:
    return -1;
  }
  if (FT_Load_Glyph(f, gid, flags) != 0)
    return -1;
  if (f->glyph->format != FT_GLYPH_FORMAT_BITMAP) {
    if (FT_Render_Glyph(f->glyph, FT_RENDER_MODE_NORMAL) != 0)
      return -1;
  }
  const FT_Bitmap *b = &f->glyph->bitmap;
  if (out_px)
    *out_px = b->width * b->rows;
  return sum_ft_bitmap(b);
}

/* ---------------------------------------------------------- HarfBuzz */

void *rhb_open(const unsigned char *data, unsigned len, unsigned index) {
  hb_blob_t *blob = hb_blob_create_or_fail((const char *)data, len, HB_MEMORY_MODE_READONLY, NULL, NULL);
  if (!blob)
    return NULL;
  hb_face_t *face = hb_face_create(blob, index);
  hb_blob_destroy(blob);
  hb_font_t *font = hb_font_create(face);
  hb_face_destroy(face);
  hb_ot_font_set_funcs(font);
  return font;
}

void rhb_close(void *font) {
  if (font)
    hb_font_destroy((hb_font_t *)font);
}

unsigned rhb_upem(void *font) {
  return hb_face_get_upem(hb_font_get_face((hb_font_t *)font));
}

void rhb_set_ppem(void *font, unsigned ppem) {
  hb_font_t *f = (hb_font_t *)font;
  unsigned upem = hb_face_get_upem(hb_font_get_face(f));
  hb_font_set_scale(f, (int)upem, (int)upem);
  hb_font_set_ppem(f, ppem, ppem);
}

unsigned rhb_nominal_glyph(void *font, unsigned cp) {
  hb_codepoint_t gid = 0;
  if (!hb_font_get_nominal_glyph((hb_font_t *)font, cp, &gid))
    return 0;
  return gid;
}

void *rhb_buffer_new(void) { return hb_buffer_create(); }
void rhb_buffer_free(void *buf) { hb_buffer_destroy((hb_buffer_t *)buf); }

void *rhb_draw_new(void) { return hb_raster_draw_create_or_fail(); }
void rhb_draw_free(void *d) { hb_raster_draw_destroy((hb_raster_draw_t *)d); }

void *rhb_paint_new(void) { return hb_raster_paint_create_or_fail(); }
void rhb_paint_free(void *p) { hb_raster_paint_destroy((hb_raster_paint_t *)p); }

static long sum_hb_image(hb_raster_image_t *img, int is_bgra, unsigned *out_px) {
  if (!img)
    return -1;
  hb_raster_extents_t ext;
  hb_raster_image_get_extents(img, &ext);
  if (out_px)
    *out_px = ext.width * ext.height;
  if (ext.width == 0 || ext.height == 0)
    return 0;
  const uint8_t *buf = hb_raster_image_get_buffer(img);
  if (!buf)
    return 0;
  unsigned row_bytes = ext.width * (is_bgra ? 4u : 1u);
  long sum = 0;
  for (unsigned y = 0; y < ext.height; y++) {
    const uint8_t *row = buf + (size_t)y * ext.stride;
    for (unsigned x = 0; x < row_bytes; x++)
      sum += row[x];
  }
  return sum;
}

long rhb_render_unhinted(void *font, void *draw_ctx, unsigned gid, float scale, unsigned *out_px) {
  hb_raster_draw_t *draw = (hb_raster_draw_t *)draw_ctx;
  hb_raster_draw_set_transform(draw, scale, 0.f, 0.f, scale, 0.f, 0.f);
  if (!hb_raster_draw_glyph_or_fail(draw, (hb_font_t *)font, gid))
    return -1;
  hb_raster_image_t *img = hb_raster_draw_render(draw);
  if (!img)
    return -1;
  long sum = sum_hb_image(img, 0, out_px);
  hb_raster_draw_recycle_image(draw, img);
  return sum;
}

long rhb_shape_and_render(void *font, void *buf_ctx, void *draw_ctx, const char *utf8,
                          unsigned utf8_len, unsigned ppem, float scale, unsigned *out_px) {
  hb_font_t *f = (hb_font_t *)font;
  hb_buffer_t *b = (hb_buffer_t *)buf_ctx;
  hb_raster_draw_t *draw = (hb_raster_draw_t *)draw_ctx;
  hb_buffer_clear_contents(b);
  hb_buffer_add_utf8(b, utf8, (int)utf8_len, 0, (int)utf8_len);
  hb_buffer_guess_segment_properties(b);
  hb_buffer_set_language(b, HB_LANGUAGE_INVALID);
  hb_shape(f, b, NULL, 0);
  (void)ppem;
  unsigned n = 0;
  hb_glyph_info_t *info = hb_buffer_get_glyph_infos(b, &n);
  long total_sum = 0;
  unsigned total_px = 0;
  hb_raster_draw_set_transform(draw, scale, 0.f, 0.f, scale, 0.f, 0.f);
  for (unsigned i = 0; i < n; i++) {
    if (!hb_raster_draw_glyph_or_fail(draw, f, info[i].codepoint))
      continue;
    hb_raster_image_t *img = hb_raster_draw_render(draw);
    if (img) {
      unsigned px = 0;
      long s = sum_hb_image(img, 0, &px);
      if (s >= 0)
        total_sum += s;
      total_px += px;
      hb_raster_draw_recycle_image(draw, img);
    }
  }
  if (out_px)
    *out_px = total_px;
  return total_sum;
}

long rhb_render_color(void *font, void *paint_ctx, unsigned gid, float scale, unsigned *out_px) {
  hb_raster_paint_t *paint = (hb_raster_paint_t *)paint_ctx;
  hb_raster_paint_set_transform(paint, scale, 0.f, 0.f, scale, 0.f, 0.f);
  hb_raster_paint_set_palette(paint, 0);
  hb_raster_paint_set_foreground(paint, HB_COLOR(0, 0, 0, 255));
  if (!hb_raster_paint_glyph_or_fail(paint, (hb_font_t *)font, gid))
    return -1;
  hb_raster_image_t *img = hb_raster_paint_render(paint);
  if (!img)
    return -1;
  long sum = sum_hb_image(img, 1, out_px);
  hb_raster_paint_recycle_image(paint, img);
  return sum;
}

/* ---------------------------------------------------------- String Run & HB+FT */

void *rhb_ft_open(void *ft_face) {
  if (!ft_face)
    return NULL;
  return hb_ft_font_create((FT_Face)ft_face, NULL);
}

void rhb_ft_changed(void *hb_ft_font) {
  if (hb_ft_font)
    hb_ft_font_changed((hb_font_t *)hb_ft_font);
}

void rhb_ft_close(void *hb_ft_font) {
  if (hb_ft_font)
    hb_font_destroy((hb_font_t *)hb_ft_font);
}

typedef struct {
  int left;
  int top;
  unsigned width;
  unsigned rows;
  size_t offset;
  int is_bgra;
} RPlacedSlot;

typedef struct {
  RPlacedSlot *items;
  size_t len;
  size_t cap;
  unsigned char *arena;
  size_t arena_len;
  size_t arena_cap;
  unsigned char *canvas;
  size_t canvas_cap;
} RLineCanvas;

void *rcanvas_new(void) { return calloc(1, sizeof(RLineCanvas)); }

void rcanvas_free(void *ptr) {
  if (!ptr)
    return;
  RLineCanvas *c = (RLineCanvas *)ptr;
  free(c->items);
  free(c->arena);
  free(c->canvas);
  free(c);
}

static inline int64_t round_26_6(int64_t v) {
  int64_t x = v + 32;
  return x >= 0 ? x / 64 : (x - 63) / 64;
}

static inline int64_t ceil_26_6(int64_t v) {
  int64_t x = v + 63;
  return x >= 0 ? x / 64 : (x - 63) / 64;
}

static inline int64_t floor_26_6(int64_t v) {
  return v >= 0 ? v / 64 : (v - 63) / 64;
}

static int rcanvas_push(RLineCanvas *c, int left, int top, unsigned w, unsigned h,
                        int is_bgra, const unsigned char *src, int pitch, int y_flip) {
  if (w == 0 || h == 0 || !src)
    return 1;
  size_t bpp = is_bgra ? 4u : 1u;
  size_t row_bytes = (size_t)w * bpp;
  if (h > 4096 || w > 4096)
    return 0;
  size_t total = row_bytes * (size_t)h;
  if (c->len == c->cap) {
    size_t ncap = c->cap ? c->cap * 2 : 32;
    RPlacedSlot *ni = (RPlacedSlot *)realloc(c->items, ncap * sizeof(RPlacedSlot));
    if (!ni)
      return 0;
    c->items = ni;
    c->cap = ncap;
  }
  if (c->arena_len + total > c->arena_cap) {
    size_t ncap = c->arena_cap ? c->arena_cap * 2 : 16384;
    while (ncap < c->arena_len + total)
      ncap *= 2;
    unsigned char *na = (unsigned char *)realloc(c->arena, ncap);
    if (!na)
      return 0;
    c->arena = na;
    c->arena_cap = ncap;
  }
  size_t off = c->arena_len;
  for (unsigned y = 0; y < h; y++) {
    unsigned sy = y_flip ? (h - 1u - y) : y;
    const unsigned char *srow =
        pitch >= 0 ? (src + (size_t)sy * (size_t)pitch) : (src - (long)sy * (long)pitch);
    memcpy(c->arena + off + (size_t)y * row_bytes, srow, row_bytes);
  }
  c->arena_len += total;
  c->items[c->len++] = (RPlacedSlot){left, top, w, h, off, is_bgra};
  return 1;
}

static long rcanvas_composite(RLineCanvas *c, int64_t pen_x, int any_color,
                              unsigned *out_px) {
  int64_t x_min = 0, x_max = 0, y_min = 0, y_max = 0;
  int has_ink = 0;
  for (size_t i = 0; i < c->len; i++) {
    RPlacedSlot *it = &c->items[i];
    int64_t left = it->left;
    int64_t right = left + (int64_t)it->width;
    int64_t top = it->top;
    int64_t bottom = top - (int64_t)it->rows;
    if (!has_ink) {
      x_min = left;
      x_max = right;
      y_min = bottom;
      y_max = top;
      has_ink = 1;
    } else {
      if (left < x_min) x_min = left;
      if (right > x_max) x_max = right;
      if (bottom < y_min) y_min = bottom;
      if (top > y_max) y_max = top;
    }
  }
  int64_t px_floor = floor_26_6(pen_x);
  int64_t px_ceil = ceil_26_6(pen_x);
  if (px_floor < x_min) x_min = px_floor;
  if (px_ceil > x_max) x_max = px_ceil;
  int64_t cw_i = x_max - x_min;
  int64_t ch_i = has_ink ? (y_max - y_min) : 1;
  if (cw_i < 1) cw_i = 1;
  if (ch_i < 1) ch_i = 1;
  if (cw_i > 16384 || ch_i > 4096 || (uint64_t)cw_i * (uint64_t)ch_i > (16u << 20)) {
    /* Fallback: sum placed buffers safely without allocating giant canvas */
    long sum = 0;
    size_t px = 0;
    for (size_t i = 0; i < c->len; i++) {
      RPlacedSlot *it = &c->items[i];
      size_t n = (size_t)it->width * (size_t)it->rows;
      size_t bytes = n * (it->is_bgra ? 4u : 1u);
      px += n;
      for (size_t k = 0; k < bytes; k++)
        sum += c->arena[it->offset + k];
    }
    if (out_px) *out_px = (unsigned)px;
    return sum;
  }
  size_t cw = (size_t)cw_i;
  size_t ch = (size_t)ch_i;
  size_t bpp = any_color ? 4u : 1u;
  size_t need = cw * ch * bpp;
  if (need > c->canvas_cap) {
    unsigned char *nc = (unsigned char *)realloc(c->canvas, need);
    if (!nc)
      return 0;
    c->canvas = nc;
    c->canvas_cap = need;
  }
  memset(c->canvas, 0, need);
  for (size_t i = 0; i < c->len; i++) {
    RPlacedSlot *it = &c->items[i];
    size_t sx = (size_t)(it->left - x_min);
    size_t sy = (size_t)(y_max - it->top);
    const unsigned char *src = c->arena + it->offset;
    for (unsigned y = 0; y < it->rows; y++) {
      size_t drow = ((sy + y) * cw + sx) * bpp;
      if (!any_color) {
        const unsigned char *sr = src + (size_t)y * it->width;
        unsigned char *dr = c->canvas + drow;
        for (unsigned x = 0; x < it->width; x++) {
          unsigned d = dr[x], s = sr[x];
          unsigned under = (d * (255u - s) + 127u) / 255u;
          unsigned out = s + under;
          dr[x] = (unsigned char)(out > 255u ? 255u : out);
        }
      } else if (it->is_bgra) {
        const unsigned char *sr = src + (size_t)y * it->width * 4u;
        unsigned char *dr = c->canvas + drow;
        for (unsigned x = 0; x < it->width * 4u; x++) {
          unsigned v = (unsigned)dr[x] + (unsigned)sr[x];
          dr[x] = (unsigned char)(v > 255u ? 255u : v);
        }
      } else {
        const unsigned char *sr = src + (size_t)y * it->width;
        unsigned char *dr = c->canvas + drow;
        for (unsigned x = 0; x < it->width; x++) {
          unsigned s = sr[x];
          dr[x * 4 + 3] = (unsigned char)((dr[x * 4 + 3] + s) > 255u ? 255u : (dr[x * 4 + 3] + s));
        }
      }
    }
  }
  long sum = 0;
  for (size_t k = 0; k < need; k++)
    sum += c->canvas[k];
  if (out_px)
    *out_px = (unsigned)(cw * ch);
  return sum;
}

long rhb_ft_render_string(void *hb_ft_font, void *ft_face, void *buf_ctx,
                          void *canvas_ctx, const char *utf8, unsigned utf8_len,
                          int ft_mode, unsigned *out_ok, unsigned *out_fb,
                          unsigned *out_err, unsigned *out_px) {
  hb_font_t *hbf = (hb_font_t *)hb_ft_font;
  FT_Face ft = (FT_Face)ft_face;
  hb_buffer_t *b = (hb_buffer_t *)buf_ctx;
  RLineCanvas *c = (RLineCanvas *)canvas_ctx;
  c->len = 0;
  c->arena_len = 0;

  hb_buffer_clear_contents(b);
  hb_buffer_add_utf8(b, utf8, (int)utf8_len, 0, (int)utf8_len);
  hb_buffer_guess_segment_properties(b);
  hb_shape(hbf, b, NULL, 0);

  unsigned n = 0;
  hb_glyph_info_t *infos = hb_buffer_get_glyph_infos(b, &n);
  hb_glyph_position_t *poss = hb_buffer_get_glyph_positions(b, &n);

  FT_Int32 flags;
  switch (ft_mode) {
  case 0: flags = FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP; break;
  case 1: flags = FT_LOAD_DEFAULT | FT_LOAD_NO_BITMAP; break;
  case 2: flags = FT_LOAD_FORCE_AUTOHINT | FT_LOAD_NO_BITMAP; break;
  case 3: flags = FT_LOAD_COLOR | FT_LOAD_NO_HINTING | FT_LOAD_NO_SVG; break;
  default: flags = FT_LOAD_NO_HINTING | FT_LOAD_NO_BITMAP; break;
  }

  unsigned ok = 0, fb = 0, err = 0;
  int64_t pen_x = 0, pen_y = 0;
  int any_color = 0;
  for (unsigned i = 0; i < n; i++) {
    if (FT_Load_Glyph(ft, infos[i].codepoint, flags) != 0) {
      err++;
      pen_x += poss[i].x_advance;
      pen_y += poss[i].y_advance;
      continue;
    }
    if (ft->glyph->format != FT_GLYPH_FORMAT_BITMAP) {
      if (FT_Render_Glyph(ft->glyph, FT_RENDER_MODE_NORMAL) != 0) {
        err++;
        pen_x += poss[i].x_advance;
        pen_y += poss[i].y_advance;
        continue;
      }
    }
    const FT_Bitmap *bm = &ft->glyph->bitmap;
    if (bm->width > 0 && bm->rows > 0 && bm->buffer) {
      if (ft_mode == 3 && bm->pixel_mode != FT_PIXEL_MODE_BGRA)
        fb++;
      else
        ok++;
      int is_bgra = (bm->pixel_mode == FT_PIXEL_MODE_BGRA) ? 1 : 0;
      if (is_bgra)
        any_color = 1;
      int left = (int)round_26_6(pen_x + poss[i].x_offset) + ft->glyph->bitmap_left;
      int top = (int)round_26_6(pen_y + poss[i].y_offset) + ft->glyph->bitmap_top;
      if (bm->pixel_mode != FT_PIXEL_MODE_MONO) {
        rcanvas_push(c, left, top, bm->width, bm->rows, is_bgra, bm->buffer, bm->pitch, 0);
      }
    } else {
      fb++;
    }
    pen_x += poss[i].x_advance;
    pen_y += poss[i].y_advance;
  }
  if (out_ok) *out_ok = ok;
  if (out_fb) *out_fb = fb;
  if (out_err) *out_err = err;
  return rcanvas_composite(c, pen_x, any_color, out_px);
}

long rhb_render_string(void *hb_font, void *buf_ctx, void *draw_ctx,
                       void *paint_ctx, void *canvas_ctx, const char *utf8,
                       unsigned utf8_len, float scale, int is_color,
                       unsigned *out_ok, unsigned *out_fb, unsigned *out_err,
                       unsigned *out_px) {
  hb_font_t *f = (hb_font_t *)hb_font;
  hb_buffer_t *b = (hb_buffer_t *)buf_ctx;
  hb_raster_draw_t *draw = (hb_raster_draw_t *)draw_ctx;
  hb_raster_paint_t *paint = (hb_raster_paint_t *)paint_ctx;
  RLineCanvas *c = (RLineCanvas *)canvas_ctx;
  c->len = 0;
  c->arena_len = 0;

  hb_buffer_clear_contents(b);
  hb_buffer_add_utf8(b, utf8, (int)utf8_len, 0, (int)utf8_len);
  hb_buffer_guess_segment_properties(b);
  hb_shape(f, b, NULL, 0);

  unsigned n = 0;
  hb_glyph_info_t *infos = hb_buffer_get_glyph_infos(b, &n);
  hb_glyph_position_t *poss = hb_buffer_get_glyph_positions(b, &n);

  if (is_color) {
    hb_raster_paint_set_transform(paint, scale, 0.f, 0.f, scale, 0.f, 0.f);
    hb_raster_paint_set_palette(paint, 0);
    hb_raster_paint_set_foreground(paint, HB_COLOR(0, 0, 0, 255));
  } else {
    hb_raster_draw_set_transform(draw, scale, 0.f, 0.f, scale, 0.f, 0.f);
  }

  unsigned ok = 0, fb = 0, err = 0;
  int64_t pen_x = 0, pen_y = 0;
  int any_color = 0;
  float to_26_6 = scale * 64.0f;
  for (unsigned i = 0; i < n; i++) {
    int64_t xoff = (int64_t)((float)poss[i].x_offset * to_26_6);
    int64_t yoff = (int64_t)((float)poss[i].y_offset * to_26_6);
    int64_t xadv = (int64_t)((float)poss[i].x_advance * to_26_6);
    int64_t yadv = (int64_t)((float)poss[i].y_advance * to_26_6);
    hb_raster_image_t *img = NULL;
    if (is_color) {
      if (hb_raster_paint_glyph_or_fail(paint, f, infos[i].codepoint))
        img = hb_raster_paint_render(paint);
    } else {
      if (hb_raster_draw_glyph_or_fail(draw, f, infos[i].codepoint))
        img = hb_raster_draw_render(draw);
    }
    if (!img) {
      err++;
      pen_x += xadv;
      pen_y += yadv;
      continue;
    }
    hb_raster_extents_t ext;
    hb_raster_image_get_extents(img, &ext);
    const uint8_t *buf = hb_raster_image_get_buffer(img);
    if (ext.width > 0 && ext.height > 0 && buf) {
      ok++;
      if (is_color) any_color = 1;
      int left = (int)round_26_6(pen_x + xoff) + ext.x_origin;
      int top = (int)round_26_6(pen_y + yoff) + ext.y_origin + (int)ext.height;
      rcanvas_push(c, left, top, ext.width, ext.height, is_color, buf, (int)ext.stride, 1);
    } else {
      fb++;
    }
    if (is_color)
      hb_raster_paint_recycle_image(paint, img);
    else
      hb_raster_draw_recycle_image(draw, img);
    pen_x += xadv;
    pen_y += yadv;
  }
  if (out_ok) *out_ok = ok;
  if (out_fb) *out_fb = fb;
  if (out_err) *out_err = err;
  return rcanvas_composite(c, pen_x, any_color, out_px);
}
