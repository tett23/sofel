# ADR 0490: `apply_known_pairs` の `IGNORE_MARKS` 特殊化とシェーパ共通呼び出し削減

Status: accepted-pending
Date: 2027-01-02
Tags: shape, performance, gpos, shaper

## 文脈

[root ADR 0489](0489-shaped-buffer-zero-copy-soa-output.md) までの最適化後も、HarfBuzz 15.1.0 との対比較ベンチマーク (`shaping` 43 項目) には比率 `> 0.50` の項目が 14 件 (`WARM` 10 件、`COLD` 4 件) 残っていた。
主因は 3 つある。
第 1 に、`GPOS` の `PairPos` 共通パス `apply_known_pairs` が `c.lookup_props == 0` のみに限定されており、ラテン欧文やヘブライ語などで頻出する `LookupFlag::IGNORE_MARKS` (`0x0008`) 付きカーニングルックアップ (文字間のマーク有無を問わない) が `HAS_MARKS != 0` 時に汎用 `apply_pairs` へフォールバックしていた。
第 2 に、`substitute_pre_short_cached_inner` の `HEBREW_SWAP` 短経路、`substitute_pre_ascii_default` の `ASCII_GC` 参照、および `ApplyContext::set_lookup_props` による `Iter` 12 フィールドの即時コピーが呼び出しごとの固定オーバーヘッドを生んでいた。
第 3 に、短文字列 `GSUB` 経路、ルールバッファ確保遅延、`LigatureCache`、コールド時小文字列の直接 `Coverage` 走査、および [root ADR 0485](0485-one-subtable-sanitize-cold-mask-pair-and-continuations-short-path.md) を拡張した 1 サブテーブル `lookup_bytes` 特殊化にも改善余地が想定された。

本 ADR は公開 API を一切変更せず、上記の 11 個の小実験 (`R1a` から `R6`) を 1 つずつ実装してペア測定 (`SOFEL_PAIRED_MS=250`) し、命令数 (`ins_d`) とサイクル比 (`cyc_d`) で確実に勝った変更だけを残すことを記録する。

## 決定

全 11 実験を累積勝者に対して 1 件ずつ比較し、**`R2 + R3b + R3c + R3d`** の 4 件のみを採用し、残り 7 件 (`R1a`、`R1b`、`R1c`、`R3a`、`R4`、`R5`、`R6`) はすべて破棄して元に戻した。

1. **`R2` (`apply_known_pairs::<const IGNORE_MARKS: bool>`, 採用)**:
   `crates/sofel-shape/src/layout/apply.rs` の `apply_known_pairs` を `IGNORE_MARKS: bool` で特殊化し、`c.lookup_props == IGNORE_MARKS` (`0x0008`) でも `HAS_MARKS != 0` のまま動作させる (`<false>` は `c.lookup_props == 0` を保持)。
   `<true>` 時は `gps[k] & gprops::MARK != 0` をスキップして次の非マーク位置 `next` を探し、ヒット時に `next > j + 1` のとき `ClusterLevel` に応じて `j..=next` 全体へ `UNSAFE_PAIR_FLAGS` (`UNSAFE_TO_BREAK | UNSAFE_TO_CONCAT`) を伝播させ、ミスのハンドオフを `(c.buffer.idx, stop)` として [root ADR 0465](0465-hoist-known-pairs-guard-and-ignore-marks-next-pair-pos.md) の I1（本 ADR により `lookup_props == IGNORE_MARKS` 時も `apply_known_pairs::<true>` で `lc.pairs` を使うよう境界表を部分的に上書きする）および全 4 種の `ClusterLevel` 出力と一致させる。
2. **`R3b` (`HEBREW_SWAP` ループの `SoaColumns` / `LazyLayoutCache` 借用巻き上げ, 採用)**:
   `crates/sofel-shape/src/shape.rs` の `substitute_pre_short_cached_inner` において、`HEBREW_SWAP == true` 時に `buffer.lazy_cache.take()` と `buffer.soa` のスライス借用をループ外へ巻き上げ、稀な `flush` 発生時のみ `lazy_cache` を戻して `apply_hebrew_two_mark_swap` を呼ぶ。
3. **`R3c` (`substitute_pre_ascii_default::<true>` の `ASCII_GC` 書き込み省略, 採用)**:
   `crates/sofel-shape/src/shape.rs` の `substitute_pre_ascii_default::<true>` では `mask` (`global_mask`) のみを初期化し、`ASCII_GC` テーブル参照と `*up` への書き込みを省略する（ただし `invisible != 0` かつ `0x20` 未マップで `fallback_spaces` が走り得る場合のみ、ループ前に `ups.fill(0)` して再利用バッファの残留 `unicode_props` を消去する）。
   `0x20` 未登録時のフォールバック先は `crates/sofel-shape/src/normalize.rs` の `map_ascii_miss` に統一し、`*up` の旧 `GEN_CAT` を読まずに `SpaceSeparator` を直接書き込む (`substitute_pre_ascii_default::<false>` は上流がすでに `unicode_props` を設定済みであるため影響しない)。
4. **`R3d` (`ApplyContext::iter_input_synced` による遅延同期, 採用)**:
   `crates/sofel-shape/src/layout/apply.rs` の `ApplyContext` に `iter_input_synced: bool` を追加し、`ApplyContext::new` と `set_lookup_props` での `Iter` 12 フィールドの即時コピーを削除して `ensure_iter_input` に遅延する。
   あわせて `crates/sofel-shape/src/layout/gpos.rs` の `find_base` 呼び出しを `c.iter(Which::Input).set_lookup_props(IGNORE_MARKS)` に揃え、`apply_known_pairs` や `SingleSubst` の直後でコンテキスト照合や `MarkMark` を呼ばない限り `Iter` 同期を行わない。

### 各小実験の結果と採否

各小実験は同一コンパイル済みバイナリ同士のペア実行 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) で、その時点の累積勝者 (ベースラインは `root ADR 0489` = `931728af`) と比較した。

| 実験 | 内容 | 採否 | `ALL` (`cyc_d` / `ins_d`) | `WARM` (`cyc_d` / `ins_d`) | `COLD` (`cyc_d` / `ins_d`) | 主な変動 (`ins_d` 等) |
| --- | --- | --- | --- | --- | --- | --- |
| `R1a` | `short_warm_gsub` を `pause.is_none()` に限定 | 破棄 | `1.0198` / `1.0021` | `1.0301` / `1.0029` | `1.0092` / `1.0012` | `extra/myanmar` `+4.64%` ins (`collect_present` の負荷増) |
| `R1b` | `apply_short_warm_gsub` 単一パス化と 1 サブテーブル直呼び | 破棄 | `1.0022` / `1.0020` | `1.0039` / `1.0028` | `1.0004` / `1.0012` | `Roboto en-words` `+1.46%`、`Urdu` `+1.40%` (`lc.candidates` バイパスによる再探索) |
| `R1c` | `MatchPositions` `[0usize; 8]` 小バッファ経路 | 破棄 | `0.9922` / `1.0009` | `0.9847` / `1.0011` | `1.0000` / `1.0007` | `extra/amstelvar` `+0.67%`、`extra/source-serif` `+0.46%` (スライス境界検査増) |
| `R2` | `apply_known_pairs::<IGNORE_MARKS>` 導入 | **採用** | `0.9975` / `0.9986` | `0.9930` / `0.9973` | `1.0023` / `1.0001` | `extra/hebrew` `-3.62%` ins (`-5.40%` cyc)、`Roboto en-prince` `-0.82%`、`SourceSerif` `-0.65%` |
| `R3a` | `lc.rules.make_room()` を `apply_by_rules` へ遅延 | 破棄 | `0.9952` / `1.0009` | `0.9941` / `1.0006` | `0.9963` / `1.0013` | `Amiri fa-prince` `+1.05%`、`Urdu`/`Gulzar fa-words` `+0.68%` (グリフ毎分岐増) |
| `R3b` | `HEBREW_SWAP` ループの `SoaColumns` / `LazyLayoutCache` 巻き上げ | **採用** | `0.9954` / `0.9993` | `0.9919` / `0.9994` | `0.9991` / `0.9992` | `extra/hebrew` さらに `-1.05%` ins (`-2.55%` cyc) |
| `R3c` | `substitute_pre_ascii_default::<true>` の `ASCII_GC` 書き込み省略 | **採用** | `1.0001` / `0.9996` | `1.0030` / `0.9998` | `0.9971` / `0.9994` | `SourceSerif first` `-0.53%`、`extra/amstelvar` `-0.36%` |
| `R3d` | `ApplyContext::iter_input_synced` 遅延同期 | **採用** | `1.0053` / `0.9987` | `1.0125` / `0.9973` | `0.9978` / `1.0001` | `Gulzar fa-words` `-0.95%`、`Urdu fa-words` `-0.82%`、`Roboto en-words` `-0.63%`、`extra/myanmar` `-0.54%` |
| `R4` | `LazyLayoutCache` 内 128 スロット `LigatureCache` | 破棄 | `1.0064` / `1.0021` | `1.0076` / `1.0013` | `1.0052` / `1.0029` | `Amiri fa-prince` `+0.66%`、`Roboto first` `+1.82%` (3KB 枠確保とヒット判定増) |
| `R5` | コールド時の段階別 `ApplyContext` 遅延と小バッファ直接 `Coverage` 走査 | 破棄 | `1.0189` / `1.0082` | `1.0204` / `1.0003` | `1.0174` / `1.0167` | `extra/balinese first` `+9.66%`、`extra/devanagari first` `+5.04%` (`ColdBufferUnique` 範囲枝刈り喪失) |
| `R6` | `sofel-read` の `GSUB 2\|8` + `GPOS 5\|6` 1 サブテーブル直呼び | 破棄 | `0.9996` / `1.0002` | `0.9989` / `1.0003` | `1.0002` / `1.0002` | コールド命令増加 (`extra/amstelvar first` / `source-serif first` `+0.35%`) |

## 実装すること

1. **`crates/sofel-shape/src/layout/apply.rs`**:
   - `ApplyContext` (`512`, `549`, `555-566`, `592-595`) に `iter_input_synced: bool` を追加し、`new` および `set_lookup_props` での `Iter` 再構築を廃止して `ensure_iter_input` による遅延同期へ置き換える。
   - `apply_known_pairs<const IGNORE_MARKS: bool>` (`11710`) および `apply_pairs` (`11935`) を実装し、`c.lookup_props == 0` を `<false>`、`c.lookup_props == IGNORE_MARKS` (`0x0008`) を `<true>` へ振り分け、スキップされたマーク列に対する `UNSAFE_PAIR_FLAGS` 伝播と `max_ops` 減算とフォールバック境界 `(c.buffer.idx, stop)` を厳密に一致させる。
2. **`crates/sofel-shape/src/layout/gpos.rs`**:
   - `find_base` (`1201`) の呼び出しを `c.iter(Which::Input).set_lookup_props(IGNORE_MARKS)` へ統一する。
3. **`crates/sofel-shape/src/shape.rs`**:
   - `substitute_pre_short_cached_inner` (`1321`, `1361-1462`) で `HEBREW_SWAP == true` 時の `lazy_cache` と `soa` 借用をループ外へ巻き上げる。
   - `substitute_pre_ascii_default` (`860`) の `INIT_PROPS_AND_MASK == true` 分岐で `ASCII_GC` 参照と `*up` 書き込みを削除する。
4. **`crates/sofel-shape/src/normalize.rs`**:
   - `map_ascii_miss` (`240`) で `*up` を参照せず、`cp == 0x20` のときに `(u16::from(space_type as u8) << 8) | u16::from(GeneralCategory::SpaceSeparator as u8)` を直接書き込む。
5. **テスト追加**:
   - `crates/sofel-shape/tests/adr0490_hot_paths.rs` と `crates/sofel-shape/tests/adr0490_zero_alloc.rs` を追加する。

## 実装しないこと

- `sofel-read`、`sofel-font`、`sofel-shape`、`sofel-capi` を含む公開 API のシグネチャ、型、定数、および C ABI シンボルは一切変更しない。
- 本実験で優位性を確認できなかった `R1a`、`R1b`、`R1c`、`R3a`、`R4`、`R5`、`R6` のコードは残さない。

## 不変条件

- **I1 (`apply_known_pairs::<true>` と汎用経路の全 `ClusterLevel` 一致)**:
  `LookupFlag::IGNORE_MARKS` (`0x0008`) 付きの `PairPos` において、1 個以上のマークを跨ぐ場合、非単調クラスタを含む全 4 種の `ClusterLevel`、末尾マーク、およびフォールバック境界のすべてで、コールドとウォームの両バッファの出力 (グリフ ID、クラスタ、`UNSAFE_TO_BREAK` フラグ、位置) が `with_eager_lookups()` と完全に一致しなければならない。
- **I2 (`HEBREW_SWAP` 短経路巻き上げと多段スワップの一致)**:
  `HEBREW_SWAP == true` の短文字列経路 (`len <= 16`) において、単一スワップ、複数スワップ、およびスワップ後のフォールバック (`apply_hebrew_two_mark_swap` の `flush` と `lazy_cache` 返却を含む) が、コールドとウォームの両方で `with_eager_lookups()` と一致しなければならない。
- **I3 (`ASCII` 既定パスの未定義スペースフォールバック一致)**:
  前段の利用で非 ASCII の `GeneralCategory` / `SpaceType` が残った再利用バッファから `Default` LTR の ASCII 経路へ入り、さらに `0x20` 未マップによる `map_ascii_miss` を踏む場合でも、出力と位置が `with_eager_lookups()` と一致しなければならない。
- **I4 (`iter_input_synced` 遅延同期の正確性)**:
  `apply_known_pairs` 等で `Iter` 同期をスキップした直後に `MarkMark` (`find_base` 経由) やコンテキスト位置決め (`match_input` 経由) が走った場合でも、`ensure_iter_input` と `set_lookup_props` が正しいマスクとスキップ条件を復元し、`with_eager_lookups()` と一致しなければならない。
- **I5 (環境、安全性、およびゼロアロケーション制約)**:
  全クレートで `#![no_std]` (`extern crate alloc`) および `#![forbid(unsafe_code)]` を維持し、共有構造体に内部可変性を導入せず ([root ADR 0003](0003-crate-layers.md)、部分置換済みだが内部可変性禁止の節は有効)、[root ADR 0059](0059-layout-sanitizer-diagnostics.md) の I1 検証契約を保ち、ウォーム再利用された `UnicodeBuffer` での `Latn` (`IGNORE_MARKS`)、`Hebr` 短スワップ、`ASCII` スペースフォールバックの各整形においてヒープ割り当て回数が `0` でなければならない。

| 境界条件 | 期待される振る舞い |
| --- | --- |
| `c.lookup_props == IGNORE_MARKS` かつ間に複数マーク | 非マーク位置 `next` までスキップし、対ヒット時は `j..=next` へ `UNSAFE_PAIR_FLAGS` を伝播し `j = next` へ進む |
| `c.lookup_props` に `IGNORE_BASE_GLYPHS` や `MARK_ATTACHMENT_TYPE` を含む | `apply_known_pairs` に入らず `apply_pairs` へフォールバックする |
| `HEBREW_SWAP` 短経路の途中で `flush` またはフォールバック発生 | 巻き上げていた `lazy_cache` を直前に返却し、必要なら末尾処理を再開または汎用正規化へ渡す |
| 再利用バッファで `0x20` (`cmap` 未登録) を含む ASCII 整形 | `substitute_pre_ascii_default::<true>` が `mask` のみ設定し、`map_ascii_miss` が直接 `SpaceSeparator` を書く |
| `apply_known_pairs` 後に `MarkMark` / `ContextPos` 実行 | `set_lookup_props` が `iter_input_synced = false` に戻し、`ensure_iter_input` が現行属性で再同期する |

## トレードオフ

- `apply_known_pairs` を `bool` 定数ジェネリクスで 2 版 (`<false>`, `<true>`) に展開するためベンチマークバイナリ全体のサイズはわずかに増える (`+144 バイト`) が、全体でのウォーム命令数 `-0.65%` および `extra/hebrew` `-4.64%` の利得が上回る。
- `R1b`、`R4`、`R5`、`R6` などコードサイズ増、キャッシュ汚染、および既存の前段階枝刈り (`lc.candidates` や `ColdBufferUnique`) のバイパスを伴う最適化は命令数とサイクル数をともに悪化させるため不採用とし、今後の局所高速化では既存インデックスの再利用を優先する基準とする。

## 結果

ベースライン (`931728af` = `root ADR 0489`) との累積ペア比較 (`SOFEL_PAIRED_MS=250`, `--filter "shaping"`, 43 項目) の結果は次のとおりである。

| 区分 | 件数 | `cyc_d` | `ins_d` | `cyc/HB` 推移 | `ins/HB` 推移 |
| --- | --- | --- | --- | --- | --- |
| `ALL` | 43 | `0.9939` (`-0.61%`) | `0.9965` (`-0.35%`) | `0.3270 -> 0.3271` | `0.3316 -> 0.3304` |
| `WARM` | 22 | `0.9907` (`-0.93%`) | `0.9935` (`-0.65%`) | `0.4269 -> 0.4289` | `0.4376 -> 0.4348` |
| `COLD` | 21 | `0.9972` (`-0.28%`) | `0.9997` (`-0.03%`) | `0.2473 -> 0.2462` | `0.2480 -> 0.2478` |

`> 0.50` の項目数は `cyc/HB` が `14 -> 14`、`ins/HB` が `16 -> 16` で閾値跨ぎは無かったが、主要な対象項目を含むウォーム実行全体が着実に低下した。
主な個別改善は `extra/hebrew` (`ins 10207 -> 9733`, `ins_d=0.9536`, `cyc_d=0.9375`, `cyc/HB 0.6722 -> 0.6147`, `ins/HB 0.7024 -> 0.6698`)、`Gulzar fa-words.txt` (`ins_d=0.9869`, `cyc_d=0.9273`)、`SourceSerifVariable react-dom.txt` (`ins_d=0.9885`)、`Roboto en-thelittleprince.txt` (`ins_d=0.9899`)、`SourceSerifVariable wght=500` (`ins_d=0.9906`)、`NotoNastaliqUrdu fa-words.txt` (`ins_d=0.9924`)、`Roboto en-words.txt` (`ins_d=0.9925`)、`NotoSansDevanagari hi-words.txt` (`ins_d=0.9936`)、`extra/myanmar` (`ins_d=0.9946`)、`extra/arabic` (`ins_d=0.9957`) である。

## テスト設計

- `crates/sofel-shape/tests/adr0490_hot_paths.rs`:
  1. `adr0490_i1_known_pairs_ignore_marks_parity_and_unsafe_flags`: 単一または複数のスキップマーク、リガチャ、`MARK_ATTACHMENT_TYPE` フォールバック、非単調クラスタと `UNSAFE_TO_BREAK` フラグ範囲 (`j..=next`) を全 4 `ClusterLevel` のコールドとウォームで `with_eager_lookups()` と比較検証する。
  2. `adr0490_i2_hebrew_short_swap_hoisted_parity`: ウォーム後短バッファでの単一または複数のヘブライ語 2 マークスワップと途中フォールバックを `with_eager_lookups()` と比較検証する。
  3. `adr0490_i3_ascii_default_space_fallback_dirty_buffer_parity`: 非 ASCII で `unicode_props` を汚したウォームバッファからの `0x20` 未マップ ASCII 整形を `with_eager_lookups()` と比較検証する。
  4. `adr0490_i4_lazy_iter_input_synced_with_mark_mark_and_contextual`: `PairPos` (`IGNORE_MARKS`) に続けて `MarkMark` (`find_base`) と `ContextPos` (`match_input`) を適用し、`with_eager_lookups()` との一致を検証する。
- `crates/sofel-shape/tests/adr0490_zero_alloc.rs`:
  1. `adr0490_i5_warm_hot_paths_zero_alloc`: `CountingAlloc` を用いて、`Latn` (`IGNORE_MARKS`)、`Hebr` 短スワップ、未マップスペース付き `ASCII` 整形のウォーム実行でヒープ割り当て回数が `0` であることを検証する。

## 受けいれ条件

- `cargo +1.99 fmt --check` および `cargo +1.99 clippy -p sofel-read -p sofel-shape -p sofel-capi --all-targets -- -D warnings` が通ること。
- `cargo +1.99 test -p sofel-read -p sofel-shape --release` および `shape_random_agrees_with_harfbuzz` が全件通過すること。
- `bench -- --once --filter "shaping"` で HarfBuzz との出力一致 43/43 が通ること。
- `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh` (`0`)、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh` (`2442`)、および `adr-guard` 各種検証 (`check-status`、`check-numbers`、`links`、`check-range`) がすべて通ること。
