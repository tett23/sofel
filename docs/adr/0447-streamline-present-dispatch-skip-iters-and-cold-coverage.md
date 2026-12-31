# ADR 0447: 適用経路分岐、スキップ反復子、および冷間カバレッジ探索の軽量化

Status: accepted-pending

## 文脈

[ADR 0438](0438-deduplicate-cold-shaping-and-sanitize-lookups.md) および [ADR 0443](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md) までの統合を終えた `origin/main`（`42f70e5d`、レイアウト部とシェーピング部は `18b77c87` と同一）においても、シェーピング以外の大部分の計測群が対 HarfBuzz（以下 HB）サイクル比 `0.50` 倍以下に収まる一方、シェーピングには改善余地が残っている。
`18b77c87` の `fat` LTO 構成（`SOFEL_PAIRED_MS=250`、負荷 `3.99..6.90`、`adr0447-shape.tsv` の `base` 系列）で全 `shaping` 項目および全 `first shaping` 項目 43 件を対計測したところ、31 件（温状態 18 件、冷状態 13 件）が `0.50` 倍を超えている。

温状態 `shaping` では、`extra/devanagari` が `1.132` 倍（`3,833` 対 `3,387` サイクル、`20,436` 命令）、`extra/arabic` が `1.111` 倍（`3,361` 対 `3,024`、`19,583` 命令）、`extra/amstelvar` が `0.948` 倍、`extra/khmer` が `0.941` 倍、`extra/myanmar` が `0.884` 倍、`extra/hebrew` が `0.875` 倍、`extra/source-serif` が `0.864` 倍、`NotoNastaliqUrdu-Regular` の `fa-words.txt` と `fa-thelittleprince.txt` が `0.839` 倍と `0.831` 倍、`NotoSansDevanagari-Regular` の `hi-words.txt` が `0.829` 倍（`51,569,718` 対 `62,187,796`、`199,258,505` 命令）、`NotoSansDuployan-Regular` が `0.740` 倍（`3,990,854,419` 対 `5,394,823,791`、`21,337,727,877` 命令）、`Mplus1p-Regular` の LTR と TTB が `0.658` 倍と `0.572` 倍、`extra/source-han` TTB が `0.641` 倍、`Amiri-Regular` が `0.550` 倍、`Roboto-Regular` が `0.526` 倍、`Gulzar-Regular` の `fa-thelittleprince.txt` が `0.526` 倍、`SourceSerifVariable-Roman` の標準重みが `0.516` 倍となっている。
冷状態 `first shaping` では、`Amiri-Regular` が `1.470` 倍（`171,087` 対 `116,388`、`815,253` 命令）、`NotoSansDuployan-Regular` が `1.294` 倍（`25,425,789` 対 `19,652,169`、`116,358,007` 命令）、`extra/balinese` が `1.212` 倍、`extra/arabic` が `1.036` 倍、`extra/source-han` TTB が `1.010` 倍、`extra/khmer` が `0.880` 倍、`extra/hebrew` が `0.816` 倍、`Mplus1p-Regular` TTB が `0.754` 倍、`extra/myanmar` が `0.735` 倍、`Gulzar-Regular` が `0.726` 倍、`extra/source-serif` が `0.713` 倍、`Roboto-Regular` が `0.662` 倍、`SourceSerifVariable-Roman` が `0.508` 倍となっている。

本 ADR は、`unsafe` 禁止、`sofel-read` の `#![no_std]` およびゼロ確保制約、再利用バッファのゼロ確保契約（[ADR 0247](0247-eliminate-per-line-shape-buffer-and-font-allocations.md)、[ADR 0418](0418-identify-fonts-by-serial-in-reused-buffers.md)）、ならびに HB との完全一致出力を保ったまま、温冷双方にまたがる四つの共有構造ボトルネックを取り除く方針を定める。

## 調査した事項

以下の行番号は基準コミット `42f70e5d`（`18b77c87` と対象ファイルの行番号は同一）を指す。
`18b77c87` の `fat` LTO バイナリ（`SOFEL_ONLY=1`）に対して macOS `sample` プロファイルおよび `otool -tv` 逆アセンブルを取得し、ホットパスと命令列を突き合わせた結果、次の四つの構造的過剰コストを確認した。

第一に、適用経路入口とキャッシュ無効化の固定費が大きい。
`otool -tv` による `apply_map<false>`（[`apply.rs:7619`](../../crates/sofel-shape/src/layout/apply.rs#L7619)）は、単独で `5,104` バイトのスタックフレームを確保している。
これは `LazyParsedCache` を持つ [`apply_present`](../../crates/sofel-shape/src/layout/apply.rs#L6862) がインライン展開されているためであり、しかも有効ルックアップビットが交差するか否かを確認する前に `ApplyContext::new` と `init_iters` を実行している。
さらに `apply_present` は [`apply_string`](../../crates/sofel-shape/src/layout/apply.rs#L6737) と [`apply_forward`](../../crates/sofel-shape/src/layout/apply.rs#L6620) へ再ディスパッチしてサブテーブル位置の再同期や `words == 1` の `GPOS` 時の `load_column`、ならびに `set_lookup_props` による `MatchFn` ゼロ埋めを繰り返す。
[`set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L869) は 1 対 1 置換でも毎回 `lc.column_word = usize::MAX` へ無効化して [`load_column`](../../crates/sofel-shape/src/layout/apply.rs#L2490) の全列再走査を引き起こしており、[`Digest::full`](../../crates/sofel-shape/src/digest.rs#L21) 比較と [`PairCache::bind`](../../crates/sofel-shape/src/layout/pair_cache.rs#L122) の空スライス比較が `_platform_memcmp` を呼び出している。
この固定費群は `extra/devanagari` で `apply_map` `211` と `apply_forward` `162`（総標本 `1,447`）、`extra/arabic` で `apply_forward` `187` と `apply_map` `97`（総標本 `1,047`）、`extra/source-serif` で `apply_map` `219` と `apply_forward` `191`（総標本 `1,456`）、`Mplus1p` TTB で `apply_map` `262`（総標本 `1,493`）を占めている。

第二に、コンテキスト走査とスキップ反復子の間接呼出が重い。
`NotoSansDuployan`（総標本 `1,491`）では、[`iter_prev`](../../crates/sofel-shape/src/layout/apply.rs#L780) とそのクロージャだけで `276 + 75 = 351` 標本、[`iter_next`](../../crates/sofel-shape/src/layout/apply.rs#L752) と補助処理を含めると自己標本が `414` 標本に達し、呼び出し元の `match_input` や `match_backtrack` と合わせて実行時間の半分近くを占める。
[`match_input`](../../crates/sofel-shape/src/layout/apply.rs#L3702)、[`match_backtrack`](../../crates/sofel-shape/src/layout/apply.rs#L3873)、および [`match_lookahead`](../../crates/sofel-shape/src/layout/apply.rs#L3918) は `lookup_props != 0` のほとんどの場合に [`SkipLinks::back`](../../crates/sofel-shape/src/layout/skip_links.rs#L148) や `SkipLinks::fore` へクロージャを渡した 1 ステップ反復へフォールバックし、[`LazyCoverage`](../../crates/sofel-shape/src/layout/apply.rs#L73) 解決（[`matches_codepoint`](../../crates/sofel-shape/src/layout/apply.rs#L122)、[`with_props0_matcher!`](../../crates/sofel-shape/src/layout/apply.rs#L3646)）や [`around`](../../crates/sofel-shape/src/layout/apply.rs#L1729) の `.flatten()` イテレータを毎回経由する。
また `props == 0 && !lig` 経路の [`match_input_props0_zero_lig`](../../crates/sofel-shape/src/layout/apply.rs#L3345) も 4 重 `Zip` によるイテレータ駆動が `extra/amstelvar`、`extra/source-serif`、`devanagari` で上位に現れている。

第三に、シラブル確定とバッファ構築の小片コストが蓄積している。
`devanagari` 系では [`lookup_would_substitute`](../../crates/sofel-shape/src/layout/would.rs#L227) が `31..32` 標本を占めるが、サブテーブル走査が `sc.digest` による事前枝刈りを持たず 2 グリフ合字専用高速経路も持たない。
[`apply_units`](../../crates/sofel-shape/src/layout/apply.rs#L2165) や配列回転の [`rotate_right`](../../crates/sofel-shape/src/buffer.rs#L485) は短列や `k == 1` でも汎用ループを回り、[`add_utf`](../../crates/sofel-shape/src/buffer.rs#L2439) は ASCII 連続入力でも [`Utf8::next`](../../crates/sofel-shape/src/utf.rs#L41) を 1 バイトずつ呼ぶ（`Mplus1p` TTB で `push_utf8` `227 / 1,493` 標本、`devanagari` で `42 / 1,452` 標本）。

第四に、冷状態では `Coverage::get`、検証メモ、および冷間スクラッチの衝突が目立つ。
`Amiri-Regular first shaping`（総標本 `1,402`）では [`Coverage::get`](../../crates/sofel-read/src/layout/mod.rs#L247) が `296` 標本（`21.1%`）、[`covers`](../../crates/sofel-read/src/layout/sanitize/children.rs#L95) が `111` 標本（`7.9%`）、`apply_cold_gsub_lookup` と `apply_cold_gpos_lookup` が計 `192` 標本を占め、`extra/balinese` 冷状態（総標本 `1,380`）でも `Coverage::get` `216` 標本（`15.7%`）と `covers` `185` 標本（`13.4%`）が最上位である。
`Coverage::get` は要素数 `1` でも二分探索 [`hb_bsearch_records`](../../crates/sofel-read/src/search.rs#L27) の境界計算とチェック付き加算を回し、[`TableMemo`](../../crates/sofel-read/src/layout/sanitize/children.rs#L26) は `MEMO_SLOTS = 256` が複雑な書体で直接写像衝突を起こす。
また [`ColdScratch::push`](../../crates/sofel-shape/src/layout/apply.rs#L7184) は 8 件を超えると即座にインライン配列からのコピー付き確保を実行し、[`ColdUnique::hit_mask`](../../crates/sofel-shape/src/layout/apply.rs#L7067) はグリフループ内で毎回フォーマット分岐する。

## 実装すること

### 1. `apply_present`、`load_column`、`set_glyph_class`、および `Digest` 比較の固定費削減

`crates/sofel-shape/src/layout/apply.rs` と関連ファイルにおいて、温状態適用入口の不要なスタック確保と再走査を取り除く。

- `#[inline(always)]` の `apply_present` でポーズを持たない段階に有効ビット交差がない場合を早期終了して `ApplyContext::new` や `LazyParsedCache` の構築を省き、交差がある場合だけ表種別 `TABLE` と `TRACK_UNSAFE` で特殊化した `#[inline(never)]` の `apply_present_inner` へ委譲する。
- `apply_present_inner` から `apply_string` および `apply_forward` と `apply_backward` へ解決済み `(sub_start, sub_len, use_rules)` を直接引き渡し、`has_eager` 判定と `ensure_lazy_subs_for_apply` の反復を省く。
- `GPOS` の `words == 1` では `collect_present` が既に列 `0` を満たしているため `apply_present_inner` 内の `load_column` 再走査を省略し、`GPOS` では出力初期化も省く。
- `Iter::reset_props` を介して [`set_lookup_props`](../../crates/sofel-shape/src/layout/apply.rs#L553) が `matcher` の `is_some()` 確認付きで再初期化するよう整理し、[`set_glyph_class`](../../crates/sofel-shape/src/layout/apply.rs#L869) では `note_glyph` が `lc.present` を更新した直後に 1 対 1 のインプレース GSUB 置換かつ `lc.column_len == buffer.len` であれば `lc.column_word` を無効化せず `lc.column[cur_idx]` へ `g.word(glyph, cw)` を書き込む。
- [`collect_word0_into`](../../crates/sofel-shape/src/layout/glyph_lookups.rs#L123) で既知ビット判定を先に評価して未登録時の読み込みと `u64::MAX` 比較を減らす。
- [`Digest::is_full`](../../crates/sofel-shape/src/digest.rs#L28) を全 `!= Digest::full()` と `== Digest::full()` 箇所へ適用し、[`PairCache::bind`](../../crates/sofel-shape/src/layout/pair_cache.rs#L122) に空スライス早期判定を入れて `_platform_memcmp` 呼び出しをなくす。

### 2. `SkipLinks` 無クロージャ走査とコンテキスト一致ループの特殊化

`crates/sofel-shape/src/layout/skip_links.rs` と `crates/sofel-shape/src/layout/apply.rs` において、コンテキスト一致とスキップ反復子の間接費を削減する。

- `SkipLinks` にクロージャを受け取らない `back_ignore` と `fore_ignore`（`IgnoreFlags` と一致するマスクの直接判定、必要時は連結更新を含む）を設け、`!has_di` かつ `IgnoreFlags` のみを使う文脈照合（`match_backtrack` と `match_lookahead`、および `first_lig_id == 0` の `match_input`）で `with_props0_matcher!` により照合器を事前解決した直進ループを動かす。
- [`match_input_props0_zero_lig`](../../crates/sofel-shape/src/layout/apply.rs#L3345) の 4 重 `Zip` をスライス長先検査と添字直接走査（ならびに `count == 2` 専用経路）へ置き換える。
- [`around`](../../crates/sofel-shape/src/layout/apply.rs#L1729) の `.flatten()` イテレータを前後走査ヘルパ `scan_next_side` と `scan_prev_side` へ展開する。
- `iter_prev` と `iter_next_slow` でも `props & !IGNORE_FLAGS == 0` のときは `back_ignore` と `fore_ignore` を使い、`#[inline]` のままクロージャ呼び出しを減らす。

### 3. `would_substitute`、`apply_units`、`rotate_right`、および `add_utf` の高速化

`crates/sofel-shape/src/layout/would.rs`、`crates/sofel-shape/src/layout/apply.rs`、`crates/sofel-shape/src/buffer.rs`、および `crates/sofel-shape/src/utf.rs` を改善する。

- [`lookup_would_substitute`](../../crates/sofel-shape/src/layout/would.rs#L227) で `digest.may_have(first)` によるサブテーブル単位の早期スキップを追加し、`glyphs.len() == 2` の標準合字検査からイテレータ抽象を外す。
- [`apply_units`](../../crates/sofel-shape/src/layout/apply.rs#L2165) の共通処理 `apply_one_unit` を切り出してマスク論理積の畳み込みを単純化する。
- [`rotate_right`](../../crates/sofel-shape/src/buffer.rs#L485) に `k == 1` の `copy_within` 回転を追加し、`Utf::add_ascii` を導入して [`add_utf`](../../crates/sofel-shape/src/buffer.rs#L2439) の UTF-8 経路で ASCII 連続チャンクを一括投入してから非 ASCII 境界のみ [`Utf8::next`](../../crates/sofel-shape/src/utf.rs#L41) へ渡す。

### 4. 冷間 `Coverage::get`、`TableMemo`、および `ColdScratch` の効率化

`crates/sofel-read` の `#![no_std]` とゼロ確保制約を保ったまま冷間経路と再構築経路を高速化する。

- [`Coverage::get`](../../crates/sofel-read/src/layout/mod.rs#L247) で `count == 0` 早期終了、`count == 1` 直接比較、および形式 1 と 2 の `u16::try_from` 判定を行い、[`hb_bsearch_records`](../../crates/sofel-read/src/search.rs#L27) および [`hb_bsearch`](../../crates/sofel-read/src/layout/mod.rs#L116) を半開区間 `[lo, hi)` と中央添字 `lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1)` で書いて `Ordering::Less` 時の `checked_sub(1)` を省く。
- [`TableMemo`](../../crates/sofel-read/src/layout/sanitize/children.rs#L26) の `MEMO_SLOTS` を `512` 枠（添字式 `(rel >> 1) ^ (rel >> 10)`）へ拡張し、大規模書体での直接写像衝突を抑える。
- [`ColdUnique::hit_mask`](../../crates/sofel-shape/src/layout/apply.rs#L7067) で形式 1 と 2 の単一要素および二分探索をループ外へ括り出し、[`ColdScratch::push`](../../crates/sofel-shape/src/layout/apply.rs#L7184) の溢れ処理で先頭 8 件を `inline` に残したまま超過分だけを 24 枠先取りした `overflow` へ積む。

### 5. 文書

`apply_present`、`apply_present_inner`、`LazyLayoutCache::column`、`SkipLinks`、コンテキスト一致、`lookup_would_substitute`、`TableMemo` 枠数、および `ColdScratch` に関する実装変更に合わせ、`docs/specifications/shaping.md` を更新する。

## 実装しないこと

- `crates/sofel-read/src/cff/`、`crates/sofel-outline/src/cff.rs`、`crates/sofel-read/src/glyf/`、`crates/sofel-read/src/gvar/`、`crates/sofel-font/src/var/`、および `crates/sofel-subset/` は変更しない。
- `crates/sofel-read/src/` へのヒープ確保、`unsafe` コード、または新規公開 API の追加は行わない（`scripts/public-api.sh` の出力を変えない）。
- 個別フォント名や文字コード表のハードコード、ならびに HB と異なるシェーピング結果や不完全なサニタイズ簡略化は行わない。

## 不変条件

- **I1（カラム有効ビット保存と完全無効化境界）**: `apply_present_inner` による直接ディスパッチおよび `set_glyph_class` の 1 対 1 置換後インプレース列更新は、後続の未適用ルックアップにとって `lc.column[at]` と `lc.present` を全再走査とビット単位で等価に保ち、挿入、削除、合字、または別出力バッファ使用時は従来どおり `column_word` を無効化する。
- **I2（スキップ反復子と文脈一致の厳密等価性）**: `SkipLinks::{back_ignore, fore_ignore}`、`LazyCoverage` 事前解決、および `around` と `match_input_props0_zero_lig` の展開走査は、`IgnoreFlags`、`MarkFilteringSet`、合字コンポーネント、および既定無視可能文字の有無を問わず、旧汎用 `iter_prev` と `iter_next` と同一の位置列と成否を返す。
- **I3（前置判定、バッファ操作、および UTF-8 境界の忠実性）**: `lookup_would_substitute` の `sc.digest` 事前除外、`rotate_right`（`k == 1` 含む）、および `add_utf` の ASCII 高速取り込みは、全角、非 ASCII、サロゲート外文字、および不正 UTF-8 バイト列に対してもクラスター設定と置換可否判定を一切変えない。
- **I4（冷間カバレッジ探索、サニタイズ予算、および `ColdScratch` の保全）**: `Coverage::get`（フォーマット 1 から 4 までの要素数 0、1、重複、および不正降順範囲を含む）、512 枠 `TableMemo` を使う `covers`、および 8 件超溢れを起こす `ColdScratch` は、HB と同一のカバレッジ索引、同一のサニタイズ成否と予算消費、および同一の適用マスクを返す。
- **I5（温状態再利用ゼロ確保契約）**: 本変更のすべての温状態高速パス（`apply_present`、`SkipLinks`、コンテキスト一致、`Digest::is_full`、`PairCache::bind`、`add_utf`、および `rotate_right`）は、十分確保済みのバッファを再利用する 2 回目以降のシェーピングにおいてヒープ確保（`alloc` と `realloc`）を一切発生させない。

次の境界条件表に主要経路の境界動作を整理する。

| 対象 | 境界条件 | 期待される動作 |
| --- | --- | --- |
| `lc.column` 更新 | 1 対 1 置換かつ同一出力バッファ | 対象位置と `present[0]` のみ更新し `column_word` を保持する |
| `lc.column` 更新 | 合字、複数置換、または別出力バッファ遷移 | `column_word = usize::MAX` へ戻し次の `word` 走査時に再構築する |
| `match_*` スキップ | `IgnoreFlags` のみ有効（`!has_di`） | `SkipLinks` の `back_ignore` と `fore_ignore` で直接移動する |
| `match_*` スキップ | `HAS_DEFAULT_IGNORABLES` または `first_lig_id != 0` | 汎用 `iter_prev` と `iter_next` 等へフォールバックする |
| `add_utf` ASCII 経路 | 不正 UTF-8 バイトまたは 2 バイト以上文字 | ASCII 連続部の直後で即座に終了し `Utf8::next` へ引き渡す |
| `Coverage::get` | `count == 0`、`count == 1`、または不正降順範囲 | 範囲外と不正範囲で `None`、一致時のみ開始位置差分を返す |

## 受けいれ条件

- **A1（全数テストとパリティ一致）**: `cargo +1.99 test -p sofel-read -p sofel-shape` が全件通過し、`sofel-bench --once --filter "shaping"` で HB 出力との差分が 0 件であること。
- **A2（制約および静的検査の維持）**: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-shape --all-targets -- -D warnings`、`cargo +1.99 clippy --manifest-path bench/Cargo.toml --all-targets -- -D warnings`、`scripts/check-deps.sh`、`scripts/check-test-names.sh`、`scripts/ci/count-test-skips.sh`（0 件）、`scripts/check-capi.sh`、および `scripts/public-api.sh` の出力不変を満たすこと。
- **A3（`fat` LTO 対計測の改善と無後退）**: `18b77c87` を基準とした `SOFEL_PAIRED_MS=250` 対計測（全 `shaping` および `first shaping` 項目 43 件）において、対象群の対 HB サイクル比と命令数が有意に改善し、他の項目に有意な後退が生じないこと。

## テスト設計

不変条件 `I1..I5` および受けいれ条件 `A1..A3` に対応し、新規統合テストファイルを 3 本追加して ADR 番号付きのテストを実装する。
`crates/sofel-read/tests/adr0447_coverage_sanitize.rs` では、`I4` としてカバレッジ 4 形式（要素数 0、1、境界、および降順不正範囲）と二分探索境界の比較テスト、ならびに 360 個以上の異なる `Coverage` 部分表と 320 入力スロットで共有される反復 `Coverage` を含む GSUB 表が `Accepted` を返し、末尾 1 バイト欠損時に `Discarded` を返すテストを記述する。
`crates/sofel-shape/tests/adr0447_shaping_hotpaths.rs` では、`I1` として 1 対 1 GSUB 置換、合字、および多対一置換が混在する連結や GPOS ping-pong シーケンスでキャッシュ再利用状態と初回状態が同一結果を返すテスト、`I2` として `IgnoreFlags` と `MarkFilteringSet` と既定無視文字を組み合わせた文脈前方一致と後方一致の網羅テスト、`I3` として合字を含む `would_substitute`、各種長さとシフト量の `rotate_right`、ならびに ASCII、多バイト、および不正 UTF-8 混在入力の `add_utf` テスト、さらに `I4` として 8 件超サブテーブルを持つ冷状態フォントでの `ColdScratch` と `ColdUnique` テストを記述する。
`crates/sofel-shape/tests/adr0447_zero_alloc.rs` では、独立バイナリ全体へ作用するカスタム `GlobalAlloc` を用いて、`I5` として 2 回目以降の複雑スクリプトシェーピングがゼロ確保であることを検証するテストを記述する。

## トレードオフ

`apply_present_inner` を `TABLE` ごとに特殊化して `#[inline(never)]` にすると、ごく小規模な 1 ルックアップだけの入力では呼び出し境界 1 回分の固定費が残り、`adr0447-shape.tsv` 上の対計測では `Roboto-Regular shaping en-words.txt` がサイクル `+1.49%`（対 HB 比 `0.526 -> 0.525`）、`SourceSerifVariable-Roman shaping react-dom.txt` がサイクル `+1.13%`（命令 `-0.24%`）、`extra/arabic shaping` がサイクル `+0.48%`（対 HB 比 `1.111 -> 1.122`）とごくわずかに上下する。
しかし `apply_map<false>` の `5,104` バイトにおよぶスタック確保と全枠零埋めを確実に避けられるため、43 項目中 34 項目で `1%` を超えるサイクル削減（`Amiri` 冷状態 `-17.72% / -8.03%` 命令、`extra/amstelvar` `-10.05%`、`extra/source-han TTB` `-9.87% / -8.54%` 命令、`Gulzar fa-words` `-7.25% / -12.86%` 命令）を達成し、`0.50` 倍超の項目数も `31` 件から `30` 件へ減少する。
また `TableMemo` の `MEMO_SLOTS` を `256` から `512` へ増やすと、サニタイズ時のスタック使用量が `2 KiB` から `4 KiB` へ増加する。
これは `Amiri` や `extra/balinese` などの大規模フォントでのみ `slots` が `Option` により遅延確保されるため、小規模テーブルには負担をかけず冷間パース時間を大きく抑えられる。

## 参考文献

- [`apply.rs`](../../crates/sofel-shape/src/layout/apply.rs)
- [`skip_links.rs`](../../crates/sofel-shape/src/layout/skip_links.rs)
- [`glyph_lookups.rs`](../../crates/sofel-shape/src/layout/glyph_lookups.rs)
- [`would.rs`](../../crates/sofel-shape/src/layout/would.rs)
- [`digest.rs`](../../crates/sofel-shape/src/digest.rs)
- [`pair_cache.rs`](../../crates/sofel-shape/src/layout/pair_cache.rs)
- [`buffer.rs`](../../crates/sofel-shape/src/buffer.rs)
- [`utf.rs`](../../crates/sofel-shape/src/utf.rs)
- [`crates/sofel-read/src/layout/mod.rs`](../../crates/sofel-read/src/layout/mod.rs)
- [`crates/sofel-read/src/search.rs`](../../crates/sofel-read/src/search.rs)
- [`crates/sofel-read/src/layout/sanitize/children.rs`](../../crates/sofel-read/src/layout/sanitize/children.rs)
