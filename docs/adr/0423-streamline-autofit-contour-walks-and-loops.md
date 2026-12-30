# ADR 0423: 自動ヒントの輪郭走査と座標変換の重複を省く

Status: accepted-pending

## 文脈

2026-12-30 の Wave 1 統合計測（`origin/main` `866e33f5`）では、自動ヒントの 18 項目のすべてが FreeType の半分以下の CPU サイクル数（FT 比 `0.50` 以下）に届かなかった。
FT 比は `0.57` から `0.89`、幾何平均は `0.75` であり、最大の項目は `Comfortaa-Regular-new: autohint 16px normal` の `0.89` である（先行する試作の記録である [2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md) では最大 `0.90`、幾何平均 `0.75`）。

[ADR 0403](0403-skip-hint-setup-and-flatten-truetype-calls.md) は点や区間のデータ構造を縮小したものの、処理の内部には字形ごとの無駄な初期化、境界検査を伴う添字アクセス、ループ内の分岐、不要な 64 ビット除算が残っている。
この ADR は、`crates/sofel-outline/src/autofit/` の範囲だけを安全（`#![deny(unsafe_code)]` を維持し、`unsafe` コードを追加しない）なコードで整理し、FreeType 2.15.0 と全ビット一致のままこれらの無駄を削ることを決める。

この文書で「区間」は自動ヒントの `Segment`、「辺」は `Edge`、「仮想点」は左右の送りの基準となる `pp1x` と `pp2x` を指す。

## 調査した事項

現在のコード（`866e33f5`）を精査し、次の五つの箇所で出力を変えずに削れる処理を確認した。

- `GlyphHints::reload`（`crates/sofel-outline/src/autofit/hints.rs:432-506`、`668-689`、`730-842`）：毎回 `self.far.clear()` の後に `self.far.resize(n, [0; 2])` で全要素を零初期化する（`hints.rs:438, 470`）。しかし `analyze_contour` が `far[p]` を読むのは `FLAG_WEAK_INTERPOLATION` が立たない点だけであり（`hints.rs:800, 806, 818, 828`）、該当する点の `far[p][0]` と `far[p][1]` は最初の輪郭一周で必ず両方書き込まれる（`hints.rs:777-778, 788-789`）。また `scale_into` は `outline.points` を x 軸と y 軸で 2 回走査して `org` へ書き込み、その後 `cur_x.extend_from_slice(org_x)` と `cur_y.extend_from_slice(org_y)` でさらに 2 回複製している（`hints.rs:463-467`）。さらに `analyze_contour` は `next_of` と `prev_of` による折り返しと `points` への境界検査付き添字を繰り返し、ループ 3 と 4 では既に読んだ `points[p]` を `step_pts` で再度読み直している（`hints.rs:807-808, 829-830`）。
- `autofit::hint`（`crates/sofel-outline/src/autofit/mod.rs:1235-1322`）と `adjustment_type`（`crates/sofel-outline/src/autofit/latin.rs:2159-2164`）：`autofit::hint` は `cur` を `scratch.points` へ書き戻した後に `super::control_box(&scratch.points)` で点列をもう一度先頭から走査している（`mod.rs:1295-1300, 1318`）。また `adjustment_type` は `metrics.reverse_charmap` の空判定を行わずに二分探索に入り、一致した場合もコードポイントから `ADJUSTMENTS`（935 件、`tables.rs:821-1757`）を `adjustment_lookup` で再度二分探索している（`latin.rs:2160-2164`）。`reverse_charmap` は `LatinMetrics` の構築時（`latin.rs:702`）に作られ、以降は変更されない。
- `compute_segments` と `find_segments`（`crates/sofel-outline/src/autofit/latin.rs:822-1073`）：`find_segments` は各輪郭の開始点 `first` を起点としながら `points[point].next()` と `points[point].prev()` による間接参照と境界検査を繰り返し、末尾の `height` 更新ループでは区間ごとに `points` へ 4 回の添字アクセスを行っている（`latin.rs:1059-1072`）。輪郭の点は `first` から `points[first].prev()` まで連続スライスとして並んでいるため、輪郭ごとのスライスを切ることで境界検査と `next` フィールドの読み込みを減らせる。
- `link_segments`（`crates/sofel-outline/src/autofit/latin.rs:1076-1146`）：`Span` の配列を `pos` でソートすると、同点時に `score < seg1.score` によって「元の区間配列で先に出現した区間を優先する」規則が崩れる。例えば `dist <= max_width` のとき異なる `pos` の二区間でも `dist_demerit` が共に 0 となり、重なり長 `len` が等しければ同じ `score` になるためである。一方、並び順を変えなくても `len_score / len` の除算（`latin.rs:1124`）は非負（`units_per_em > 0` かつ `len > 0` のとき）であるため、`dist_demerit >= seg1.score.max(seg2.score)`（`delta > 10000` の `dist_demerit == 32000` を含む）が成り立てば `len_score / len` を計算せずに飛ばせる。また `dist`（`1..=65535`）、`dist << 10`（最大 `67_107_840`）、`delta`（`1..=10000`）、`delta * delta`（最大 `100_000_000`）、`len`（`1..=65535`）はすべて `i32` の範囲に収まる。
- `iup_interp`（`crates/sofel-outline/src/autofit/hints.rs:692-726`）、`align_strong_points`（`hints.rs:542-610`）、`link_edges`（`latin.rs:1231-1308`）：`iup_interp` はループ内で毎回 `if flat` と `scale: Option<i64>` を分岐している。`align_strong_points` は `point.f(dim)` の軸分岐と `edges.len() <= 8` の分岐を点ごとに繰り返し、`edges[min]` と `edges[min - 1]` で境界検査を行う。`link_edges` は同じ辺 `axis.edges[e]` をループ内で複数回再添字し、`axis.segments[seg2].edge()` も二重に読んでいる。なお `link_edges` で変更される別の辺 `e2` は `serif_edge != Some(e)` により常に `e2 != e` が保証されている。

過去に [ADR 0413](0413-rework-autohint-segment-comparison-and-walk.md) は `find_segments` の `next` 読み出しを単純に `point + 1` へ置き換える案 H3a を試して効果が得られず破棄された。
案 H3a は `points` 全体の配列に対する境界検査を残したままであったためであり、今回は輪郭ごとの連続スライスを切り出して境界検査自体を削る点が異なる。

## 実装すること

出力、丸め、同点処理が FreeType 2.15.0 と全ビット一致する範囲で、次の五つの整理を行う。

1. `GlyphHints::reload` の整理（`hints.rs`）
   - `self.contour_y_minima`、`self.contour_y_maxima`、`self.org`、`self.cur` について、既存の長さが必要な点数以上であれば零初期化を伴う `clear` と `resize` を行わず、`truncate` で長さを揃えて再利用する。`self.far` は長さ不足時のみ `resize` し、スライス範囲で使う。
   - `scale_into` を統合し、`outline.points` の 1 回の走査で `org_x`、`cur_x`、`org_y`、`cur_y` へ書き込む。`self.points` には輪郭のループ前に点数分の容量を予約する。
   - `analyze_contour` で輪郭の端と点間の範囲更新をスライス走査に整理し、既に取得した `points[p]` の座標を `step_pts` で再利用する。
2. `autofit::hint` と `adjustment_type` の整理（`mod.rs`、`latin.rs`）
   - `autofit::hint` の `cur` 書戻しループの中で `cbox` を同時に計算し、`super::control_box(&scratch.points)` の再走査をなくす。仮想点の丸め分岐の重複もまとめる。
   - `reverse_character_map` の構築の最後に `codepoint` を `adjustment_lookup(codepoint)` のフラグへ解決し、フラグが 0 の項目を除く。`adjustment_type` は `reverse_charmap` が空か範囲外のとき即 `0` を返し、範囲内のときだけ二分探索を行う。
3. `compute_segments` と `find_segments` の整理（`latin.rs`）
   - 輪郭ごとに連続スライスを切り出し、輪郭内の相対添字で走査して `points[point].next()` による間接参照と境界検査を減らす。
   - 末尾の `height` 更新を輪郭のスライスに対して行い、境界検査を減らす。
4. `link_segments` の整理（`latin.rs`、`hints.rs`）
   - `spans` の並び順は変えない。
   - `Span::overlap_after` を新設して `link_segments_i32` で `self.pos > seg1.pos` の `i16` 比較に使い、`link_segments_i64` は既存の `Span::overlap`（`>=`）を保つ。
   - `dist_demerit` を先に計算し、`len_score >= 0` かつ `i32` に収まる `link_segments_i32` でのみ、`dist_demerit >= seg1.score.max(seg2.score)` のとき（`delta > 10000` のスキップを含む）に `len_score / len` の除算を飛ばして次の `span` へ進む。範囲外は従来の `link_segments_i64` に戻る。
5. `iup_interp`、`align_strong_points`、`link_edges` の整理（`hints.rs`、`latin.rs`）
   - `iup_interp` の `if flat` をループの外へ追い出す。非 `flat` 時は `v1 < u && u < v2` に初めて達するまで除算せず、達した時点で `div_fix` を 1 回だけ計算して残りを専用ループで回す。
   - `align_strong` を `const DIM: usize` で単相化して `point.f(dim)` の分岐を消し、`edges.len() <= 8` の分岐も点ループの外へ出す。重複 `fpos` 時のプローブ順を FreeType と揃えるため二分探索の開始添字は `0` に保ち、線形探索のみ `1` から走査し、`edges.get_mut(min.checked_sub(1)?..=min)` で境界検査をまとめる。
   - `link_edges` で `axis.edges[e]` をローカル変数に保持してループ末に 1 回だけ書き戻し、既に読んだ `serif` と `link` の辺番号も再利用する。

## 実装しないこと

- `Cargo.toml`、`scripts/deps.txt`、`sofel-simd`、`crates/sofel-outline/src/lib.rs` の変更、および `unsafe` コードの追加（`#![deny(unsafe_code)]` を維持し、`unsafe` コードを追加しない）。
- `link_segments` における `spans` の `pos` ソートなど、同点処理の順序を変え得る変更。
- 公開 API や C API のシグネチャとエラー型の変更。
- ベンチマークでの計測（別の作業で行う）。

## 不変条件

- I1: 任意のフォント、字形、ppem、ターゲット、スタイル設定において、`load_auto_hinted` と `load_with_hint(..., HintMode::Auto, ...)` が返す点座標、タグ、輪郭終端、制御箱（`cbox`）、水平アドバンス、およびエラーは変更の前と全ビット一致する。
- I2: `GlyphHints::reload` と `analyze_contour` は、前の字形で使った `far`、`org`、`cur`、`contour_y_minima`、`contour_y_maxima` に任意の値が残っていても、新しい `GlyphHints` で実行した結果と全ビット一致する。
- I3: `find_segments` は、全点が `major_dir` の輪郭、輪郭端を跨ぐ区間、1 点のみの輪郭、および隣接区間と結合や置換を行う輪郭で、変更の前と同一の `Segment` 列を生成する。
- I4: `link_segments` は、異なる `pos` を持ち `score` が同点になる複数の対向区間があるとき、常に元の `segments` 配列で先に出現する区間を選び、`dist_demerit >= 32000` や `max_width == 0` を含むすべての範囲で同一の `link`、`serif`、および `score` を定める。
- I5: `iup_interp`、`align_strong_points`、`link_edges`、`adjustment_type` は、空の入力、`u1 == u2 || v1 == v2` の場合、降順の辺（`top_to_bottom`）、8 本以下の辺と 9 本以上の辺、重複 `fpos` の辺、空および範囲外の `reverse_charmap` に対して変更の前と同じ結果を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の輪郭（0 点）、1 点の輪郭、全点が `near` な輪郭 | パニックせず空または全点弱補間となり、新品の `GlyphHints` と一致する | I1, I2 |
| 長い輪郭の直後に短い輪郭を同じ `GlyphHints` で `reload` する | 残存する `far` の値に影響されず新品の `GlyphHints` と一致する | I2 |
| 輪郭の末尾から先頭へ `major_dir` が跨ぐ輪郭、全点が `major_dir` の輪郭 | 変更の前と同一の `Segment` 列と `height` になる | I3 |
| `dist <= max_width` かつ同一の `len` で `pos` が異なる複数の対向区間 | `segments` 配列で先の区間が選ばれる | I4 |
| `delta > 10000` の遠い対向区間、`max_width == 0`、大きな `units_per_em` | `i32` 経路（除算省略あり）と `i64` 経路のそれぞれで同じ `score` と `link` になる | I4 |
| `iup_interp` の空範囲、`flat`、中間点 0 個、中間点 1 個以上 | `div_fix` の省略有無によらず同一の座標を返す | I5 |
| `align_strong_points` の辺 0 本、1 本、8 本以下、9 本以上、降順の辺 | 単相化と範囲探索整理の前後で同一の座標とフラグになる | I5 |
| `reverse_charmap` が空、最小グリフ未満、最大グリフ超え、重複または GSUB あり | 調整フラグが変更の前と一致する | I5 |

## 受けいれ条件

- A1: 「テスト設計」に挙げる単体テスト、および `sofel-outline` の既存の自動ヒント適合テストが `SOFEL_REQUIRE_TESTDATA=1` で通る。
- A2: `cargo fmt --check`、`cargo clippy -p sofel-outline --all-targets -- -D warnings`、`cargo check -p sofel-outline --target wasm32-unknown-unknown`、`scripts/check-capi.sh`、`scripts/ci/count-test-skips.sh`（出力 `0`）、および `adr-guard` の検査がすべて通る。
- A3: `docs/specifications/rendering.md` の自動ヒントの記述が実装と一致している。
- A4: 統合計測と同じ条件で変更の前後のサイクル数と命令数を計測し、`autohint` 18 項目の改善を確かめる。

## テスト設計

- I1: 既存の `adr0167_i1_alternating_latin_cjk_and_indic_glyphs_match_fresh_caches`、`adr0171_i1_metrics_match_fresh_work_area`、`adr0172_i1_adr0174_i1_property_loads_match_fresh_caches`、`adr0175_i1_i2_huge_group`、`autohint_cache`、`face_auto_hint` に加え、`crates/sofel-outline/src/autofit/tests.rs` に `Comfortaa-Regular-new.ttf` と `Roboto-Regular.ttf` の全設定と多サイズを比較する `adr0423_i1_cbox_and_loaded_outlines_match_control_box` を追加する。
- I2: `crates/sofel-outline/src/autofit/tests.rs` に `adr0423_i2_reload_and_analyze_contour_ignore_stale_buffers` を追加し、0 点、1 点、全点 `near`、および長い輪郭後の短い輪郭（意図的に非零値で汚した `far`、`org`、`cur` の再利用）で新品の `GlyphHints` と一致することを確かめる。
- I3: `crates/sofel-outline/src/autofit/tests.rs` に `adr0423_i3_find_segments_wrap_and_single_point` を追加し、輪郭終端を跨ぐ区間、全点 `major_dir`、1 点輪郭、および隣接区間の置換が発生する輪郭で期待される `Segment` 列と `height` を確かめる。
- I4: `crates/sofel-outline/src/autofit/tests.rs` に `adr0423_i4_link_segments_preserves_tie_order_and_extremes` を追加し、同点時の区間優先順（後ろに小さい `pos` があっても先頭側が勝つ）、`delta > 10000`、`max_width == 0`、大きな `units_per_em` を確かめる。
- I5: `crates/sofel-outline/src/autofit/tests.rs` に `adr0423_i5_iup_align_strong_link_edges_and_adjustment_type` を追加し、`iup_interp` の各分岐、`align_strong_points` の辺 0 本、1 本、8 本以下、9 本以上、および降順、`link_edges` のセリフと通常リンク、`adjustment_type` の空、範囲外、および一致を確かめる。

## トレードオフ

- `reverse_charmap` にコードポイントではなく解決済みの調整フラグを保持するため、メトリクス初期化時に要素数分の `adjustment_lookup` が走る。ただしこの変換はスタイル初期化につき一度だけ実行され、グリフごとのロードでの二次二分探索を省ける。
- `self.far` や `self.org`、`self.cur` の配列容量を縮小せず再利用するため、非常に大きな字形を一度読み込んだ後はその分のメモリ容量を `AutoHintCache` が保持し続ける。これは [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md) と同じ前提である。
- `iup_interp` と `align_strong` の特殊化によりコードサイズはわずかに増える。ベンチマーク環境は aarch64 であり、x86_64 や wasm32 での実行速度は未計測である。

## 参考文献

- [ADR 0403](0403-skip-hint-setup-and-flatten-truetype-calls.md)
- [ADR 0413](0413-rework-autohint-segment-comparison-and-walk.md)
- [ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)
- [2026-12-30 の計測の記録](../audits/2026-12-30-hb-ft-2x-trials.md)
