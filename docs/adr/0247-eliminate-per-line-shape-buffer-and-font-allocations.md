# ADR 0247: 複数行シェーピングのグループ反復、出力バッファ回収、および AdvanceCache 遅延確保

Status: accepted-pending

## 文脈

1 本の長いテキストを一度にシェーピングする `shape/mplus1p_single/full_planned` では全工程のヒープ確保がわずか 3 回（18 イベント）で済むのに対し、同じ文字数を約 45,000 行および約 30,000 行へ分割してシェーピングする複数行ベンチマークでは、1 行ごとに繰り返される 3 つの確保が数十万回や数十〜百メガバイト規模で積み上がっている（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度5）。

実測データ（`raw/allocations-summary.tsv`）を見ると、`shape/sourceserif/full_planned`（`1,077,000` 文字および約 `29,869` 行相当）で `160,108` 回の確保イベント（`76.36 MB`）、可変重み設定の `full_planned_wght500` で `189,977` サイクル（`107.43 MB`）、`shape/mplus1p_lines/full_planned` で `140,951` イベント（`6.46 MB`）が発生している。
その内訳は次の 3 点に集中している。

1. `Buffer::groups`（[buffer.rs](../../crates/sofel-shape/src/buffer.rs#L1329-L1338)）が `Vec<(usize, usize)>` を毎回ヒープへ確保する。
   これが `form_clusters`（[shape.rs](../../crates/sofel-shape/src/shape.rs#L243)）、`tracking`（`L662`）、`propagate_flags`（`L715`）の 3 箇所すべてで呼ばれ、`sourceserif` では `45.48 MB`（`59.55%`）、`mplus1p_lines` では `56.66%` を占める。
2. `into_glyph_buffer`（[shape.rs](../../crates/sofel-shape/src/shape.rs#L89-L122)）が `shape()` 完了のたびに新しい `infos: Vec<GlyphInfo>` と `positions: Vec<GlyphPosition>` を確保しており、`GlyphBuffer::into_unicode()` でバッファを再利用する定型パターンでも出力配列が再利用されない（`sourceserif` で `29.32 MB`、`mplus1p_lines` で `2.80 MB`）。
3. `shape_with_extents`（[shape.rs](../../crates/sofel-shape/src/shape.rs#L58-L60)）が空行判定の前に `ShapeFont::new` を構築しており、さらに `ShapeFont::new`（[font.rs](../../crates/sofel-shape/src/font.rs#L615-L618)）が非既定可変フォントに対して無条件で `Box::new(AdvanceCache::new(instance))`（`1,040 B`）をヒープ確保しているため、`sourceserif/full_planned_wght500` だけで `+29,869` 回、および `+31.06 MB` が追加されている。

本 ADR は、これら 3 箇所の行単位確保をすべて取り除き、複数行シェーピングの定常確保をゼロにすることを決める。

## 調査した事項

対象実装の正確な動作と変更時の注意点は次のとおりである。

- `crates/sofel-shape/src/buffer.rs`:
  - `Buffer::groups`（`L1329-L1338`）は `self.info` を走査して同じ `cluster` 値を持つ連続区間 `(start, end)` のリストを `Vec<(usize, usize)>` として返す。
  - `GlyphBuffer`（`L1854-L1900`）は `infos: Vec<GlyphInfo>`、`positions: Vec<GlyphPosition>`、`direction: Direction`、`spare: Buffer` を保持している。
    `into_unicode()` を呼んだときに `spare` だけを再利用対象として取り出しているため、`infos` と `positions` のヒープ確保がそのまま捨てられる。
- `crates/sofel-shape/src/shape.rs`:
  - `shape_with_extents`（`L58-L60`）は `buf.info.is_empty()` を確認する前に `let shape_font = ShapeFont::new(font);` を生成している。
  - `into_glyph_buffer`（`L89-L122`）は新しい `Vec` を割り当てて `GlyphInfo`/`GlyphPosition` へ変換する。
  - `form_clusters`（`L243`）、`tracking`（`L662`）、`propagate_flags`（`L715`）がいずれも `let groups = buf.groups(); for (start, end) in groups { ... }` の形式で呼び出している。
    これら 3 関数は各 `[start..end)` 区間内のフラグや位置を書き換えるだけで、`buf.info` 要素の挿入や削除、`cluster` 値自体の結合（異なるグループ間の境界移動）は行わない。
- `crates/sofel-shape/src/font.rs`:
  - `ShapeFont::new`（`L607-L630`）が可変座標付きのとき `Box::new(AdvanceCache::new(instance))`（`AdvanceCache` は `1,024 B` の `[u64; 128]` 等を含む `1,040 B`）を即座に確保する。

## 実装すること

### 1. `Buffer::groups` の非確保反復化

`Buffer::groups` の各呼び出し箇所（`form_clusters`、`tracking`、`propagate_flags`）において、`Vec<(usize, usize)>` を返さずに前方からクラスタ境界 `(start, end)` を直接計算して巡回するメソッド（`for_each_group` またはインデックスカーソルによる `next_group(&self, start: usize) -> Option<(usize, usize)>`）へ置き換える。
反復の中で `buf.info[start..end]` や `buf.pos[start..end]` が書き換えられても、次の区間の探索は直前の `end` から次のクラスタ境界を見るため、要素数が変わらない範囲で `Vec<(usize, usize)>` の事前収集と完全に等価になる。
なお `form_clusters` 等で `self.info[i].cluster` を書き換える操作がないこと（実際に変更するのは `mask` や `glyph_props` 等のみ、あるいは万一 `cluster` が変わりうるなら境界値 `cluster` を先に読んだ上で区間内だけ処理すること）を確認して同一順序で実行する。

### 2. `GlyphBuffer::into_unicode` 経由の出力ベクタ再利用

`Buffer`（[buffer.rs](../../crates/sofel-shape/src/buffer.rs#L1854-L1900)）に再利用用の予備領域 `recycled_infos: Vec<GlyphInfo>` と `recycled_positions: Vec<GlyphPosition>` を持たせる。
`GlyphBuffer::into_unicode(mut self) -> UnicodeBuffer` が呼び出されたとき、現在の `self.infos` と `self.positions` を `clear()` して `spare`（内部の `Buffer`）へ収めてから `UnicodeBuffer` として返す。
次の `shape()` で `into_glyph_buffer` が呼ばれた際には、`spare` から取り出した既存 `Vec` に `clear()` と変換結果の充填を行い、新たな `Vec::with_capacity` を避ける（なお、公開の `GlyphBuffer::into_glyphs` 等や単独利用時も従来通り動作する）。

### 3. 空行ガードと `ShapeFont::advance_cache` の遅延確保

第一に、`shape_with_extents`（および `shape`）の冒頭で入力 `UnicodeBuffer` が空（`buf.info.is_empty()`）であるかを先に判定し、空であれば `ShapeFont::new`（および `Box<AdvanceCache>` 確保）もレイアウト走査も行わず直ちに出力バッファを返却する。

第二に、`ShapeFont` 内の `advance_cache` を作成時に無条件確保せず、可変フォントで実際に水平送り幅のキャッシュ参照が必要になった時点、かつ 1 ライン内の問い合わせ回数またはバッファ長が所定の閾値（例: 同一 `ShapeFont` 上の `base_h_advance` 問い合わせが `16` 回目または `buffer.len() >= 16` のグリフ出現時など、固定サイズゼロクリア費用 `1,024 B` をキャッシュ命中で上回る最小閾値）を超えたときに初めて `AdvanceCache` を構築して利用する。
短い行（空行や数文字〜十数文字の行）ではキャッシュの 1 KB 確保やゼロ埋め自体を省きつつ、長文ラインでは従来どおり `AdvanceCache` による高速化を維持する。

## 実装しないこと

- 長期セッション向けにより上位の API で `ShapeFont` や `AdvanceCache` 自体を引数として受け取る新公開関数の導入（必要であれば別 ADR で検討し、今回は既存の `shape()` / `into_unicode()` 呼び出しのままで確保を消す）。
- 入れ子連鎖文脈や `CoverageArray` の確保（[ADR 0242](0242-include-nested-lookups-in-prepared-chain-rules.md)、[ADR 0243](0243-preindex-context-coverages-and-reuse-match-positions.md) で扱う）。
- `sofel-shape` の `#![no_std]` および `#![forbid(unsafe_code)]` の変更。

## 不変条件

- I1: `for_each_group` / カーソル反復へ置き換えた `form_clusters`、`tracking`、`propagate_flags` は、全クラスタ構成（同一クラスタ連結、単一文字、RTL、LTR、TTB、複雑な合字クラスタ、トラッキング指定あり）において元の `Buffer::groups()` を収集した場合と出力 `Info` / `Pos` / フラグが一致する。
- I2: `GlyphBuffer::into_unicode()` と `shape()` を交互に繰り返すループにおいて、大きな行の後に小さな行や空行をシェーピングしても、前ラインの残存 `GlyphInfo` / `GlyphPosition` が混入せず、常に現在のテキスト分だけの長さと値になる。
- I3: 空テキストの `shape()` は `ShapeFont::new` を通らずに空の `GlyphBuffer`（方向設定と予備容量を保った状態）を返し、ヒープ確保が 0 回である。
- I4: `ShapeFont` の `advance_cache` 遅延化により、可変フォントでも静的フォントでも、すべての行長でグリフ送り幅や位置が変更前と一致する。
- I5: バッファを `UnicodeBuffer` として再利用する複数行シェーピングループでは、最大行長と最大キャッシュ準備に達した後の定常状態において、`groups` および `into_glyph_buffer` 起因のヒープ確保が 0 回になる。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空文字列 `""` を可変フォント（`wght=500`）で `shape()` する | `ShapeFont::new` と `AdvanceCache` 確保を通らず、ヒープ確保 0 回で空結果を返す | I3, I4 |
| 長文行（500 文字）をシェーピング後、`into_unicode()` で戻し短文行（3 文字）を `shape()` する | 前行の 497 グリフが残らず 3 グリフだけを返し、追加確保が 0 回になる | I2, I5 |
| クラスタ値が同じ連続要素や非単調クラスタを含む列を `form_clusters` / `tracking` / `propagate_flags` に通す | 従来の `groups()` 巡回とビット一致し、一時 `Vec` 確保が 0 になる | I1, I5 |
| 10 文字未満の短い可変フォント行を 10,000 行シェーピングする | 行ごとに `1,040 B` の `AdvanceCache` を確保せず、送り幅が変更前と一致する | I4 |
| `sourceserif`（約 3 万行および `1,077,000` 文字、`wght=0` と `wght=500`）を連続シェーピングする | 合計確保量が約 `76〜107 MB` から定常ほぼゼロまで削減され、HarfBuzz 出力と一致する | I1, I2, I3, I4, I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-shape` と `cargo test -p sofel-conformance` が全件通過すること。
- A2: 計数アロケータを用いたテストで、同一 `UnicodeBuffer`/`GlyphBuffer` を再利用して複数行を連続シェーピングした際、ウォームアップ完了後の 2 周目で `groups`、出力配列、`AdvanceCache`（閾値未満行と空行）の確保が 0 回であることを確認すること。
- A3: `scripts/bench-compare.sh --filter SourceSerifVariable-Roman` および `--filter Mplus1p-Regular` で、`ja-runs.txt` や `react-dom.txt` の行単位シェーピング時間が大幅に改善すること。
- A4: `scripts/check-deps.sh` が通ること。

## テスト設計

- `adr0247_i1_cursor_groups_matches_vec_groups`: 単一クラスタ、連続複数クラスタ、非単調クラスタ、トラッキング指定、`propagate_flags` を組み合わせたケースで `Vec` 返却版と同一結果を検証する（`crates/sofel-shape/src/shape.rs` 内ユニットテスト）。
- `adr0247_i2_i5_reused_glyph_buffer_loop_zero_allocs`: 長い行、短い行、空行を混ぜた 20 行を `shape` と `into_unicode` で 2 周させ、1 周目ウォームアップ後の 2 周目に計数アロケータでヒープ確保回数が 0 であること、および各行の個別シェーピング結果との一致を検証する（`crates/sofel-shape/tests/shape.rs`）。
- `adr0247_i3_empty_line_variable_font_skips_advance_cache`: 可変フォント（`wght=500`）で空文字列と短文字列を連続シェーピングし、`AdvanceCache` 分の `1 KB` 確保が起きず、長文では送り幅が一致することを検証する（`crates/sofel-shape/tests/shape.rs`）。

## トレードオフ

`into_glyph_buffer` の再利用領域を `Buffer` 内に保持すると、`UnicodeBuffer` を待機状態にしておく間の常駐メモリが少し増える。
ただし最大行長分の `Vec<GlyphInfo>` と `Vec<GlyphPosition>` を 1 組保持するだけ（通常の 1 行 100 文字で数 KB）であり、現在の約 3 万〜4.5 万回の確保や解放（合計 30 MB 規模）に比べれば無視できる。
また `AdvanceCache` の遅延確保閾値（16 回前後）より長い行では従来通り初回だけ `1,040 B` を確保するが、将来的に `AdvanceCache` 自体のスタック配置や呼び出し側 `ShapePlan` 単位での共有へ拡張する際も本変更はそのまま土台となる。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-shape/src/buffer.rs](../../crates/sofel-shape/src/buffer.rs)
- [crates/sofel-shape/src/shape.rs](../../crates/sofel-shape/src/shape.rs)
- [crates/sofel-shape/src/font.rs](../../crates/sofel-shape/src/font.rs)
- [ADR 0049: HVAR の水平送り幅キャッシュ](0049-hvar-advance-cache.md)
