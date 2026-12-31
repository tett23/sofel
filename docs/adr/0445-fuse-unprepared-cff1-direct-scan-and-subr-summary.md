# ADR 0445: 未準備 CFF1 サブセット化の直接走査融合とサブルーチン要約

Status: accepted-pending

## 文脈

[ADR 0441](0441-accelerate-prepared-cff-charset-and-layout-closure.md) のマージにより、`Prepared` 経路を使う `subset unicode range` 全 60 項目は対 HarfBuzz サイクル比 `0.50x` 未満に収まった。
一方で、基準計測（`041ca53f`、`SOFEL_PAIRED_MS=250`、`fat` LTO、`adr0445-subset.tsv` の `base` 系列）において `subset` 系を確認すると、未準備経路の `SourceHanSans-Regular_subset` における `subset (2322 characters)` が `0.602x`（`20,957,131` サイクル、対 HarfBuzz `34,813,995` サイクル、`53,055,931` 命令）および `subset (1918 glyphs, retain-gids)` が `0.586x`（`21,112,665` サイクル、対 HarfBuzz `36,002,885` サイクル、`53,687,142` 命令）の 2 項目だけが残余目標の `0.50x` を上回っている。

これら 2 項目を `0.50x` 以下へ引き下げるには、サイクル数をおよそ 17% 以上削減する必要がある。
本 ADR は、`crates/sofel-subset` の `#![no_std]` と `#![forbid(unsafe_code)]` 制約を維持し、先行して棄却された [ADR 0437](0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md) のように `Prepared` 経路や `glyf` 経路へ分岐を追加することなく、未準備 `!drop_hints` CFF1 サブセット化のホットパスを改善する方針を定める。

## 調査した事項

`041ca53f` 上の `sofel-bench` バイナリ（`fat` LTO、`SOFEL_ONLY=1`）に対して macOS `sample`（4 秒、1 ms 間隔）を実行し、通常ビルドおよび内部関数を非インライン化した計測用ビルドの双方からホットスポットを特定した（`crates/sofel-subset/` の構成と行番号は基準コミット `70f27e64` 時点でも同一である）。

通常ビルドの `subset (2322 characters)`（`ours` 計 `2,397 + 147 = 2,544` 標本）では、`Plan::build` が `147` 標本（`5.8%`）、`Plan::execute` が `2,361` 標本（`92.8%`）を占め、その内訳は `cff::subset` が `2,194` 標本（`86.2%`）、`cmap::subset` が `108` 標本（`4.2%`）、`gsubgpos` が `33` 標本（`1.3%`）であった。
`subset (1918 glyphs, retain-gids)`（`ours` 計 `3,048` 標本）でも同様に、`cff::subset` が `2,647` 標本（`86.8%`）、`subset_subrs`（定義 [`mod.rs#L1995`](../../crates/sofel-subset/src/tables/cff/mod.rs#L1995)、呼出 [`mod.rs#L2343`](../../crates/sofel-subset/src/tables/cff/mod.rs#L2343)）が約 `75.2%` を占めた。

内部関数を非インライン化して取得した `subset (2322 characters)`（`ours` 計 `2,422` 標本）のプロファイルから、次の 3 点の過剰コストを確認した。

- `SubrSubset<DirectPrograms>::run`（[`cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs)）が単独で `1,529` 標本（`63.1%`）を占めている。
  その内部では `else if class == PATH` 行が `573` 標本（`23.7%`）、数値分岐直後の `end` 計算が `353` 標本（`14.6%`）、`while left >= 2` 判定が `169` 標本（`7.0%`）を占め、数値と `PATH` 演算子と `MOVETO` 演算子が短い間隔で交互に現れるたびに `(1..PATH).contains(&class)` 等の条件分岐が予測を外している。
  さらに `PATH` 演算子および `MOVETO` 演算子のたびに、空である `env.args` へ `env.clear_args()` が 2 回のメモリ書込みを行っている。
- `cs::parse` と `SubrSubset::process_op` 周り（[`cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs)）が `298 + 58` 標本（`14.7%`）を占めている。
  [`DirectPrograms`](../../crates/sofel-subset/src/tables/cff/cs.rs#L1468) は [`SubrTarget::set_charstring_prefix`](../../crates/sofel-subset/src/tables/cff/cs.rs#L1371) の無処理既定実装を使い `env.width` と `env.arg_start` を一切参照しないにもかかわらず、`HINTMASK`（`1,918` グリフ分で `7,457` 回）や `HSTEM` や `VSTEM`（`2,103` 回）のたびに `run` を抜けて `resolve_width_slice` と `fetch_op` と `process_op` を往復している。
  さらに `CALLSUBR` と `CALLGSUBR`（`1,918` グリフ分で `10,684` 回）では直前の数値列をいったん `f64` へ変換して `env.args` へ積み直してから末尾を `pop_int` で整数に戻し、また既解析サブルーチン呼び出し（`10,684` 回中 `6,604` 回）でも `DirectSlot::Parsed` へ到達するたびにサブルーチン本体を末尾まで再解釈している。
- `encode_direct_steps` と `encode_direct_subrs` と `_platform_memmove` 周り（[`mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs)）が約 `264` 標本（`10.9%`）を占めている。
  呼び出しステップの 1 バイト演算子（`10` と `29`）の書出しにも `out.extend_from_slice` 経由の `_platform_memmove` 呼び出しが発生し、`DirectCharStrings::steps` および `DirectSubrs::steps` も容量 `0` から再確保を繰り返している。

## 実装すること

### 1. 未準備 `!drop_hints` 経路向けの分岐レス融合直接走査 `parse_direct`

[`crates/sofel-subset/src/tables/cff/cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs) に、未準備かつヒント保持（`!drop_hints`）の経路専用の融合走査関数 `parse_direct` を導入する。
[`parse_glyph_direct`](../../crates/sofel-subset/src/tables/cff/mod.rs) は `cs::parse` と `SubrSubset<DirectPrograms>` を経由せず `cs::parse_direct` を直接呼び出す。

`parse_direct` は `FAST_CLASS: [u8; 256]` テーブルを使い、数値（`32..=246`、`247..=254`、`28`、`255`）と `PATH` 演算子（`5..=8`、`24..=27`、`30`、`31`）と `MOVETO` 演算子（`4`、`21`、`22`）の連続区間を内側の分岐なしループで一括走査する。
内側ループは `off + 5 <= bytes.len()` と残りスタック余裕 `MAX_ARGS - arg_count - pending` と残り命令数 `left - 1` で境界を抑えたチャンク範囲に対して実行し、チャンク末尾または残り 4 バイト未満は既存の境界チェックと同一規則の安全側ループで処理する。

`parse_direct` では `DirectPrograms` が `f64` 引数値を一切使わない性質を利用し、`env.args: Vec<f64>` への変換と積込みを完全に廃して、`arg_count: usize`（チャンク境界や呼出し前に確定した引数数）と `pending: usize`（連続数値列内の未確定引数数）の整数カウンタ 2 本だけで `arg_count.saturating_add(pending)` による `MAX_ARGS`（`513`）超過とステム本数を追跡する。
`CALLSUBR` と `CALLGSUBR` に遭遇したときだけ直前の即時番号バイト列を直接整数 `i32` に復号し、`HSTEM`（`1`）、`VSTEM`（`3`）、`HSTEMHM`（`18`）、`VSTEMHM`（`23`）、`HINTMASK`（`19`）、`CNTRMASK`（`20`）、`12 xx` エスケープ演算子、および `ENDCHAR`（`14`）はループの外へ抜けずにその場で処理する。

### 2. `DirectSubrs` のサブルーチン要約 `SubrSummary` による既解析サブルーチン高速通過

[`crates/sofel-subset/src/tables/cff/cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs) の `DirectSubrs` に、各サブルーチンと 1 対 1 に対応する要約配列 `summaries: Vec<SubrSummary>` を追加する。
サブルーチンを初めて解析して `RETURN` で確定するとき、実行した命令数 `op_count`、最初の引数消去までに積む最大引数数 `max_pre_clear_args`、入れ子呼び出しの相対最大深さ `max_rel_depth`、および性質フラグ `flags`（`SUMMARY_SKIP_SAFE`、`SUMMARY_CLEARS_ARGS`、`SUMMARY_CALLS_LOCAL`、`SUMMARY_HAS_STEM_OR_HINT`）を計算して記録する。

`SUMMARY_SKIP_SAFE` は、サブルーチンが `RETURN` で終わり、自身および呼び出し先に `HSTEM`（`1`）、`VSTEM`（`3`）、`HSTEMHM`（`18`）、`VSTEMHM`（`23`）、`HINTMASK`（`19`）、`CNTRMASK`（`20`）、および `ENDCHAR`（`14`）を含まず、引数を消去したうえで空の引数スタックで戻り、かつローカルサブルーチンであるかまたはローカルサブルーチンを呼ばないグローバルサブルーチンである場合に限って立てる。
`parse_direct` が `DirectSlot::Parsed` かつ `SUMMARY_SKIP_SAFE` なサブルーチンを呼ぶとき、`left > summary.op_count`、`env.calls.len() + summary.max_rel_depth <= MAX_CALLS`、および `arg_count + summary.max_pre_clear_args <= MAX_ARGS` を満たせば、サブルーチン本体の再走査と `HbIndex` 参照を省いて `left` と `arg_count` だけを更新して即座に次の命令へ進む。
`max_rel_depth`、`max_pre_clear_args`、および `SUMMARY_SKIP_SAFE` を含む性質ビットは入れ子呼び出しの `RETURN` 時に親フレームへ伝播させ、条件を一つでも満たさないサブルーチンは従来どおり本体を走査する。

### 3. 直接ステップ書出しとバッファ確保の整理

[`crates/sofel-subset/src/tables/cff/mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs) の `DirectCharStrings::with_capacity` では `steps` を `count.saturating_mul(4)` で事前予約し、`DirectSubrs::commit_with_summary` でも初回コミット時に `self.steps` を `self.len.min(64).saturating_mul(4)` で事前予約する。
`encode_direct_steps` では `LocalCall` と `GlobalCall` の演算子長が 1 バイトのとき `out.extend_from_slice` の代わりに `out.push` を使い、あわせて `cs::encode_int` と `Remap::biased` に `#[inline]` を付ける。

## 実装しないこと

- `Prepared` 経路（`SubrPrograms::Cached`）、`drop_hints` 経路（`SubrPrograms::Direct`）、`prepare` 経路、`CFF2`、`Flatten`、および `SeacFinder` の処理変更。
- `crates/sofel-outline/`、`crates/sofel-shape/`、`crates/sofel-read/`、`crates/sofel-subset/src/layout/`、および `crates/sofel-subset/src/plan.rs` の変更。
- `sofel-subset` の公開 API シグネチャ、ならびに `#![no_std]` と `#![forbid(unsafe_code)]` 制約の変更。

## 型とデータ構造

[`crates/sofel-subset/src/tables/cff/cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs) に追加するサブルーチン要約と `DirectSubrs` の拡張は次のとおりである。

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SubrSummary {
    pub op_count: u32,
    pub max_pre_clear_args: u16,
    pub max_rel_depth: u8,
    pub flags: u8,
}

pub(crate) struct DirectSubrs {
    len: usize,
    slots: Vec<u32>,
    programs: Vec<DirectProg>,
    summaries: Vec<SubrSummary>,
    steps: Vec<DirectStep>,
}
```

## 不変条件

- I1: `parse_direct` は、数値、座標演算子、ステム演算子（`HSTEM`、`VSTEM`、`HSTEMHM`、`VSTEMHM`）、`HINTMASK`、`CNTRMASK`、`12 xx` 演算子、チャンク境界（`512` バイト超）、ファイル末尾 4 バイト以内境界（切り詰められた `28` と `247..=254` と 4 バイト未満の `255`）、`MAX_ARGS`（`513`）超過、`MAX_OPS`（`200_000`）超過、`MAX_CALLS`（`10`）超過、再帰呼び出し、即時番号欠如、`ENDCHAR` 終端サブルーチン、および 4 GiB（`u32::MAX`）超過を含むすべての入力に対して、既存の `cs::parse` と `SubrSubset<DirectPrograms>` 経路と同一の成否判定、`DirectProg` と `DirectStep` 列、サブルーチン閉包、および CFF1 サブセット出力バイト列を生成する。
- I2: `SubrSummary` と `DirectSlot::Parsed` 高速通過は、ローカルサブルーチンとグローバルサブルーチンの区別、グローバルサブルーチンからローカルサブルーチンを呼ぶ場合、呼び出し元スタックに引数が残る状態での `max_pre_clear_args` による `MAX_ARGS` 超過、入れ子呼び出しによる `MAX_CALLS` 超過、および `MAX_OPS` 超過を含むすべての境界において、本体を再走査した場合と同一の成否判定とサブルーチン閉包を保つ。
- I3: `encode_direct_steps` の 1 バイト演算子直接書込みと `DirectCharStrings` および `DirectSubrs` の事前予約は、既存の `encode_direct_steps` および `encode_direct_subrs` と同一のバイト列を出力する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 即時番号あり、即時番号なし、末尾 4 バイト内の切り詰め数値と `255`、513 引数超、200,000 命令超 | `SubrSubset<DirectPrograms>` と成否および `DirectStep` 列が一致する | I1 |
| ステムやヒントマスク後の既解析純粋サブルーチン、ローカル呼び出しを含むグローバルサブルーチン、引数残留あり呼び出し、深さ 10 境界 | 高速通過の可否が正しく判定され、再走査時と成否および閉包集合が一致する | I2 |
| `LocalCall`、`GlobalCall`、`Copy` を混在させた未準備 CFF1 サブセット（複数 FD 含む） | `Prepared` 経路および従来の直接符号化と SFNT 出力が全バイト一致する | I3 |

## 受けいれ条件

- A1: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-subset --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-subset`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（0 件）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `sofel-bench --once --filter "subset"` の全一致検証が通る。
- A2: `041ca53f`（`70f27e64` と `crates/sofel-subset/` 同一）と実装コミットを `fat` LTO（`SOFEL_PAIRED_MS=250`）で対計測し、`SourceHanSans-Regular_subset` の `subset (2322 characters)` と `subset (1918 glyphs, retain-gids)` の双方が対 HarfBuzz サイクル比 `0.50x` 以下に達する。
- A3: 全 `subset` 項目および全 `subset unicode range` 項目（`Roboto-Regular`、および `Prepared` の `range 10` や `range 64` を含む）において有意な退行が生じない。

## テスト設計

- I1: [`crates/sofel-subset/src/tables/cff/cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs) に `adr0445_i1_parse_direct_matches_reference_and_boundaries` を追加し、正常プログラム、長大チャンク（512 バイト超）、末尾 4 バイト境界の切り詰め数値（`28` と `247`）と短い `255`（4 バイト未満）、513 引数超過（513 と 514）、`MAX_OPS` 超過、再帰呼び出し、即時番号欠如、`ENDCHAR` 終端サブルーチン、`12 xx` 演算子、ヒントマスクとカウンタマスク、および返却後スタック残留のすべてで `parse_direct` が既存の `SubrSubset<DirectPrograms>` 経路と一致することを検証する。
- I2: [`crates/sofel-subset/src/tables/cff/cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs) に `adr0445_i2_subr_summary_skip_and_fallback_parity` を追加し、純粋グローバルサブルーチン `g0` での `SUMMARY_SKIP_SAFE` 判定、ローカルサブルーチンを呼ぶグローバルサブルーチン `g1` の非スキップと別 FD へのローカル閉包伝播、相対深さ 10 の `MAX_CALLS` 境界（根から成功、深さ 1 経由で失敗）、および既解析ローカルサブルーチン（`max_pre_clear_args = 10`）を呼び出し元 504 引数で呼ぶ `MAX_ARGS` 超過境界を検証する。
- I3: [`crates/sofel-subset/src/tables/cff/mod.rs`](../../crates/sofel-subset/src/tables/cff/mod.rs) に `adr0445_i3_unprepared_cff1_subset_matches_prepared_parity` を追加し、複数 FD とサブルーチン呼び出しおよび `RETAIN_GIDS` を含む CFF1 フォントで未準備サブセット出力が `Prepared` 経路と全バイト一致することを検証する。

## トレードオフ

`parse_direct` は既存の `SubrTarget` トレイト経由の汎用ループから未準備 `!drop_hints` 経路を切り出すため、[`cs.rs`](../../crates/sofel-subset/src/tables/cff/cs.rs) のコード量が非テスト約 650 行（テスト込み約 956 行）増える。
しかし、汎用 `SubrSubset<P>` は `drop_hints` と `prepare` 専用として単純さを保ったまま、ホットパスのみから `f64` 引数変換と仮想分岐を取り除けるため保守性と性能の両面で利点が上回る。

`DirectSubrs` はサブルーチン 1 本あたり 8 バイトの `SubrSummary` を追加で確保するが、実フォント（`SourceHanSans-Regular_subset` で約 4,000 本）での追加メモリは約 32 KiB に過ぎず、`subset_subrs` 終了時に即座に解放される。

## 参考文献

- [ADR 0133: CFF サブセットのプログラムを連続配置でまとめる](0133-pack-cff-subset-programs-contiguously.md)
- [ADR 0424: CFF サブセットの再配置エンコードと命令列解析の重複処理を削減する](0424-streamline-cff-subset-reloc-and-parsing.md)
- [ADR 0429: CFF サブセットのヒント保持直接走査、使用 FD 限定確保、およびギャップ跳躍を導入する](0429-streamline-cff-direct-scan-fd-and-gap-skipping.md)
- [ADR 0437: CFF の Font DICT 遅延解析と小規模サブセット向け疎写像の導入](0437-lazy-cff-fd-dicts-and-sparse-subset-maps.md)
- [ADR 0441: Prepared 経路の CFF 文字集合探索、レイアウト閉包、および部分集合変換のオーバーヘッドを削減する](0441-accelerate-prepared-cff-charset-and-layout-closure.md)
- [crates/sofel-subset/src/tables/cff/cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs)
- [crates/sofel-subset/src/tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs)
