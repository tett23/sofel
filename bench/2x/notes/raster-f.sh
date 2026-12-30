cd /private/tmp/claude/sofel-2x/raster
cargo test --release --no-fail-fast -p sofel-conformance --test autohint --test autohint_gsub --test adr0175_autohint_cmap --test adr0180_tt_limits --test freetype --test glyph_render_unchanged --test hint_selection --test hint_slot --test legacy_autohint --test raster --test freetype_color --test freetype_colr_raster 2>&1
