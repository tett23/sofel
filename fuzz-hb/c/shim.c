/*
 * The HarfBuzz side of the differential fuzz targets (root ADR 0205).
 * Only HarfBuzz's public API is called; there is no FreeType.
 */

#include <hb.h>
#include <hb-subset.h>

static hb_face_t *open_face(const unsigned char *data, unsigned len)
{
  hb_blob_t *blob = hb_blob_create_or_fail((const char *)data, len, HB_MEMORY_MODE_READONLY, NULL, NULL);
  hb_face_t *face;
  if (!blob)
    return NULL;
  face = hb_face_create(blob, 0);
  hb_blob_destroy(blob);
  return face;
}

/* hb_subset_or_fail of the font at index 0 of data, with the flags, the
 * glyphs, the characters and, when pin_all_axes is not 0, every axis
 * pinned to its default. Returns the output's blob (for fhb_blob_data
 * and fhb_blob_destroy), or NULL when subsetting fails. */
void *fhb_subset(const unsigned char *data, unsigned len, unsigned flags, int pin_all_axes,
                 const unsigned *glyphs, unsigned num_glyphs, const unsigned *unicodes,
                 unsigned num_unicodes)
{
  hb_face_t *face = open_face(data, len);
  hb_subset_input_t *input;
  hb_set_t *gs, *us;
  hb_face_t *out;
  hb_blob_t *blob;
  unsigned i;
  if (!face)
    return NULL;
  input = hb_subset_input_create_or_fail();
  if (!input) {
    hb_face_destroy(face);
    return NULL;
  }
  gs = hb_subset_input_glyph_set(input);
  us = hb_subset_input_unicode_set(input);
  for (i = 0; i < num_glyphs; i++)
    hb_set_add(gs, glyphs[i]);
  for (i = 0; i < num_unicodes; i++)
    hb_set_add(us, unicodes[i]);
  hb_subset_input_set_flags(input, flags);
  if (pin_all_axes)
    hb_subset_input_pin_all_axes_to_default(input, face);
  out = hb_subset_or_fail(face, input);
  hb_subset_input_destroy(input);
  hb_face_destroy(face);
  if (!out)
    return NULL;
  blob = hb_face_reference_blob(out);
  hb_face_destroy(out);
  return blob;
}

const unsigned char *fhb_blob_data(void *blob, unsigned *len)
{
  return (const unsigned char *)hb_blob_get_data((hb_blob_t *)blob, len);
}

void fhb_blob_destroy(void *blob) { hb_blob_destroy((hb_blob_t *)blob); }

/* bench/c/shim.c's bhb_shape_line on a font made here from the font at
 * index 0 of data: the guessed segment properties, no language (sofel
 * does not read the process locale) and no features. Writes up to cap
 * glyphs: ids, clusters and four positions each (x and y advance, x and
 * y offset). Returns the glyph count, or -1 when the blob cannot be
 * made. */
long fhb_shape(const unsigned char *data, unsigned len, const char *text, unsigned text_len,
               unsigned *glyphs, unsigned *clusters, int *positions, unsigned cap)
{
  hb_face_t *face = open_face(data, len);
  hb_font_t *font;
  hb_buffer_t *buf;
  hb_glyph_info_t *info;
  hb_glyph_position_t *pos;
  unsigned n = 0, i;
  if (!face)
    return -1;
  font = hb_font_create(face);
  hb_face_destroy(face);
  buf = hb_buffer_create();
  hb_buffer_add_utf8(buf, text, (int)text_len, 0, (int)text_len);
  hb_buffer_guess_segment_properties(buf);
  hb_buffer_set_language(buf, HB_LANGUAGE_INVALID);
  hb_shape(font, buf, NULL, 0);
  info = hb_buffer_get_glyph_infos(buf, &n);
  pos = hb_buffer_get_glyph_positions(buf, &n);
  for (i = 0; i < n && i < cap; i++) {
    glyphs[i] = info[i].codepoint;
    clusters[i] = info[i].cluster;
    positions[4 * i] = pos[i].x_advance;
    positions[4 * i + 1] = pos[i].y_advance;
    positions[4 * i + 2] = pos[i].x_offset;
    positions[4 * i + 3] = pos[i].y_offset;
  }
  hb_buffer_destroy(buf);
  hb_font_destroy(font);
  return (long)n;
}
