# ADR 0424: CFF サブセットの再配置エンコードと命令列解析の重複処理を削減する

Status: accepted-pending

## 文脈

2026-12-30 の `origin/main`（`866e33f5`、fat LTO、`SOFEL_PAIRED_MS=250`）での統合計測では、`subset` は 6 項目中 4 項目が `0.50x` 以下（最大 `0.72x`）、`subset range` は 60 項目中 53 項目が `0.50x` 以下（最大 `0.69x`）であり、計 9 項目が `0.50x` を超えて残っている。
`SourceHanSans-Regular_subset: subset (2322 characters)` の `sample` プロファイルでは、`parse_glyph` が 505、`_platform_memmove` が 99、`RelocCffBank::push` が 58、`encode` が 35、`HbFdSelect::fd` が 24、`SubrSubset::call` が 18 の各ホットスポットを示した。

これらのホットスポットは、[ADR 0249](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md)、[ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md)、および [ADR 0404](0404-rework-subset-serializer-repack-and-table-copies.md) が組んだ基盤の隙間に残る小確保、ゼロ埋め、重複コピー、重複検索、および不要な浮動小数点変換によるものである。
本 ADR は、`crates/sofel-subset/src/tables/cff/` の範囲を `#![no_std]` と `#![forbid(unsafe_code)]` のまま整理し、出力バイト列を 1 バイトも変えずに CFF1 サブセット化を高速化する 5 項目の改善を決める。

## 調査した事項

対象コードの行単位の調査から、次の事実を確認した。

- `crates/sofel-subset/src/tables/cff/mod.rs:1124-1134`: `RelocCffBank::push` が `p.prefix` を符号化するたびに `Vec::with_capacity(5)` を確保し、`cs::encode_num_cs` 経由で `[u8; 5]` 配列へ詰め直している。
- `crates/sofel-subset/src/tables/cff/mod.rs:1273-1294`: `RelocCffBank::encode` が `hinting` が真のとき `out.resize(start.saturating_add(self.max_encoded_len(idx)), 0)` で最大長分をゼロ埋めし、`copy_short` で上書きした後に `out.truncate` で切り詰めている。
- `crates/sofel-subset/src/tables/cff/mod.rs:1535-1587` と `1796-1869`: `cache.is_none()` の未準備経路でも、`charstrings` の元バイト列と `SparseSubrs` のサブルーチンバイト列を `RelocCffBank::ir_bytes` へ複製し、さらに `create` で `ProgramIndex::data` へ再度コピーする二重コピーが起きている。
- `crates/sofel-subset/src/tables/cff/mod.rs:1510-1517` と `1381`: `subset_subrs` が `kept` ごとに `acc.fd(old)` で `fds` を求めて検証しているにもかかわらず、`parse_glyph` 冒頭（`1381`）で同じ `acc.fd(old)` を再度呼んでいる。また、`subset_subrs` の `fds` 構築と `prepare`（`1434-1468`）は範囲キャッシュを持たず各グリフで `acc.fd` を実行している。
- `crates/sofel-subset/src/tables/cff/cs.rs:916-931`: `SparseSubrs::get_mut_or_insert` が `self.items` を容量ゼロから成長させるため、初回挿入後の成長で段階的な再確保が発生する。
- `crates/sofel-subset/src/tables/cff/cs.rs:1020-1042`: `SubrSubset::call` が `has_immediate_subr_number` の確認（`1022`）と `add_call_op` の呼び出し（`1031`）で `self.current()` を 2 回引いている。
- `crates/sofel-subset/src/tables/cff/cs.rs:694-700`: `Tok` が `op: u32`、`start: usize`、`end: usize`、`hinting: bool`、`subr_num: u32` を持ち、64 ビット環境で 32 バイトを占有する。一方、CFF1 命令の `op` は `0..=511` と `INVALID`（`0xFFFF`）のみで `u16` に収まる。
- `crates/sofel-subset/src/tables/cff/cs.rs:1048-1095`: `SubrSubset::run` の末尾（`1085-1089`）は、`MOVETO`（初回幅未処理時）、`HSTEM` 系と `VSTEM` 系、`HINTMASK` 系、`ENDCHAR`、および `hflex` 系 2 バイト演算子など後続の演算子が直後に `clear_args()` で捨てる場面でも、直前の全数値を `f64` に変換して `env.args.push` している。

## 実装すること

### 1. スタック符号化、ゼロ埋め廃止、および未準備経路の二重コピー削減

`cs::num_cs_bytes(v: f64) -> ([u8; 5], usize)` を追加し、`cs::encode_num_cs` と `RelocCffBank::push` で共有する。
`RelocCffBank::push` は `Vec::with_capacity(5)` を廃止し、`[u8; 5]` のスタック配列へ直接符号化する。

`RelocCffBank::encode` の `hinting` が真の経路では、`out.resize(..., 0)` と `out.truncate` を廃止する。
代わりに `out.extend_from_slice` と `cs::encode_int` を用い、出力される実長分だけを書き込む。

`cache.is_none()` の未準備経路では、`RelocCffBank` へのバイト複製を迂回して二重コピーを省く。
サブルーチン（`gsubrs` と `lsubrs`）は `RelocCffBank::from_sparse` を廃止し、`SparseSubrs` 上の `Parsed` を用いて直接エンコードで `ProgramIndex` へ書き込む（`drop_hints` が真のときは反復サブルーチン閉包 `collect_subr_refs_direct` を走らせ、偽のときは `parse_glyph` 中に記録する）。
`charstrings` も元バイト列を `ir_bytes` へ複製せず、`acc.char_string(old)` を参照する軽量表現 `DirectCharStrings` で保持し、出力時に `ProgramIndex::data` へ一度だけ書き込む。

### 2. `fd` 引数渡しと `FDSelect` 範囲キャッシュ

`parse_glyph` の引数に `fd: u32` を加え、関数内の重複 `acc.fd(old)` を削除する。
呼び出し側の `subset_subrs` は既に求めた `fds` の要素を渡し、`prepare` は全グリフを走査しながら求めた `fd` を `parse_glyph` へ渡すとともに `CffCache::fds` へ記録する。

`subset_subrs` の `fds` 構築時と `prepare` 時には、直前の範囲 `(start, end, fd)` を記憶する `FdRangeCache` を用いる。
次の `old` が `start <= old && old < end` を満たす場合は `acc.fd_select.fd_range` の二分探索を省いて `fd` を返し、範囲外に出たときだけ検索を更新する。
末尾範囲や Format 0、Format 3、Format 4、および Null の扱いは `plan_fdselect` と同じ規則に従う。

### 3. `SparseSubrs` の初回予約と `SubrSubset::call` 参照統合

`SparseSubrs::get_mut_or_insert` は、最初のサブルーチン挿入時に `self.items.reserve(self.len.min(64))` を実行し、`Vec` 初期拡張（`RawVecInner::finish_grow`）による段階的な再確保を抑止する。
サブルーチンを 1 個も挿入しない場合は `items` を確保しない。

`SubrSubset::call` は `self.current()` の取得を 1 回に統合する。
取得した `&mut Parsed` に対して `has_immediate_subr_number` の確認と `add_call_op` の呼び出しを連続して行う。

### 4. `Tok` の 16 バイト圧縮と 4 GiB 超過フォールバック

`Tok` のフィールドを `start: u32`、`end: u32`、`subr_num: u32`、`op: u16`、`hinting: bool` に再構成し、構造体サイズを 32 バイトから 16 バイトへ半減させる。

`Parsed` へのトークン記録時に `start`、`end`、または特殊演算子の幅が新しい整数幅を超える場合は、切り詰めによる誤ったスライス参照や演算子化を防ぐ（一般の演算子は `INVALID_U16` に畳み込む）。
具体的には、`Parsed` にオーバーフロー状態を記録して不正トークンを積まず、`SubrSubset` 側（`RETURN` 切り替え前を含む）で `env.set_error()` を設定して既存の解析失敗と同じ安全な経路へフォールバックさせる。

### 5. `SubrSubset::run` の不要 `f64` 変換とスタック積みの削減

`SubrSubset::run` のループ後に `pending == 0` であれば、数値変換のループを省く。

`left >= 2` かつ次に続く命令が引数の値を使わずスタックを空にする命令である場合は、不要な `f64` 変換と `env.args.push` を省く。
具体的には次の 4 種類を安全に簡略化する。

- `MOVETO`（`env.processed_width` が偽かつ `env.seen_moveto` が真のとき）: `env.args.len() + pending` と先頭の幅だけから幅を設定して `env.processed_width = true` とし、引数を空にして `run` ループを継続する。
- `HSTEM`、`VSTEM`、`HSTEMHM`、`VSTEMHM`: `env.args.len() + pending` から幅とステム本数だけを更新し、引数を空にして直後の命令へ渡す。
- `HINTMASK`、`CNTRMASK`（次命令後のマスクバイト数が `bytes` 内に収まるとき）: 同様に幅と `hintmask_size` を更新して引数を空にする。
- `ENDCHAR` と `hflex` 系 2 バイト演算子（`12 34..=37`）: `ENDCHAR` は幅のみを処理し、`hflex` 系は引数変換を行わずに引数を空にする。

`CALLSUBR`、`CALLGSUBR`、`RETURN`、余剰引数を後続へ引き継ぐ命令、`pending == room` の境界、および `left == 1` の境界では、従来の引数変換と `env.args.push` を維持する。

## 実装しないこと

- `sofel-subset` の公開 API シグネチャ、および `#![no_std]` と `#![forbid(unsafe_code)]` 制約の変更。
- [ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) が定めるヒープ確保回数上限の緩和、および HarfBuzz 15.1.0 とのバイト単位出力互換規則の変更。
- CFF2 サブセット化、および `Flatten`（`DESUBROUTINIZE`）や `SeacFinder` のアルゴリズム変更。

## 型とデータ構造

変更および追加する主要な内部データ構造は次のとおりである。

```rust
// crates/sofel-subset/src/tables/cff/cs.rs

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tok {
    pub start: u32,
    pub end: u32,
    pub subr_num: u32,
    pub op: u16,
    pub hinting: bool,
}
```

```rust
// crates/sofel-subset/src/tables/cff/mod.rs

#[derive(Default)]
struct FdRangeCache {
    cached: Option<(u32, u32, u32)>, // (start, end, fd)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DirectStep {
    Copy(u32, u32),
    LocalCall { num: u32, op_start: u32, op_end: u32 },
    GlobalCall { num: u32, op_start: u32, op_end: u32 },
}

#[derive(Clone, Copy, Debug)]
struct DirectProg {
    prefix: ([u8; 5], u8),
    steps_start: u32,
    steps_end: u32,
    max_len: u32,
}

#[derive(Default)]
struct DirectCharStrings {
    programs: Vec<DirectProg>,
    steps: Vec<DirectStep>,
}
```

## 不変条件

- I1: 任意のフォントおよび任意の `Input` において、本 ADR 適用後の `subset`、`Plan::new`、`Prepared::new` を経た `Plan::with_prepared` および `Plan::execute` の出力バイト列とエラー種別が、変更前とバイト単位で一致する。
- I2: `core::mem::size_of::<Tok>() == 16` が成り立ち、`start`、`end`、または特殊演算子の幅が表現範囲を超える場合でも切り詰めを行わず安全に解析失敗またはフォールバックする。
- I3: `FdRangeCache` は、FDSelect Format 0、Format 3、Format 4、および Null のいずれに対しても、単調昇順と非単調アクセスの双方で `acc.fd(old)` と同一の FD 値を返す。
- I4: `RelocCffBank::push` の 5 バイト符号化、`RelocCffBank::encode`（`hinting` 有無）、および未準備経路の直接エンコードの出力は、従来の符号化経路とバイト一致し、`ProgramIndex::data` の予約容量境界と [ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) の確保回数上限を保つ。
- I5: `SubrSubset::run` を用いる `cs::parse` の解析結果（`Parsed`、`SparseSubrs`、`SubrClosure`、およびエラー成否）は、幅設定と `CALLSUBR` および `CALLGSUBR` の引数意味論を含めて `cs::interpret` と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の charstring、`endchar` のみ、初回幅付き `moveto`、`hstem`、`hintmask`、`hflex`、および `CALLSUBR` と `CALLGSUBR` | `cs::parse` が `cs::interpret` と同一の状態およびエラー成否を返す | I1, I5 |
| `Tok` の `start` と `end` が `u32::MAX` に収まる境界と `u32::MAX + 1` で溢れる入力 | 前者は正常に記録し、後者は切り詰めず安全にエラーへフォールバックする | I2 |
| FDSelect Format 3 と 4 の先頭、範囲境界、末尾範囲、Format 0、Null、および逆戻り問い合わせ | `FdRangeCache` がすべての問い合わせで `acc.fd(old)` と同じ FD を返す | I3 |
| `prefix` が 1 バイト、2 バイト、3 バイト、および 5 バイト（16.16）になる幅 | `[u8; 5]` スタック配列符号化が `encode_num_cs` と一致し、`drop_hints` 時に先頭へ出力される | I1, I4 |
| `hinting` 有無、サブルーチン呼び出し有無、および `Prepared` 有無の全組み合わせ | `RelocCffBank::encode` と未準備直接書込みの出力がバイト一致し、確保上限を保つ | I1, I4 |

## 受けいれ条件

- A1: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-subset --all-targets -- -D warnings`、`cargo +1.99 test -p sofel-subset`、`cargo +1.99 check -p sofel-subset --target wasm32-unknown-unknown`、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `sh scripts/ci/count-test-skips.sh`（スキップ 0）がすべて通過すること。
- A2: [ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) および [ADR 0249](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md) の確保回数と容量予約テストがすべて通ること。
- A3: [ADR 0118](0118-profile-roadmap-performance-cases.md) および [ADR 0187](0187-compare-benchmarks-on-ci-arm-runner.md) の計測条件で、変更前（`866e33f5`）と比較して CFF サブセット項目のサイクル数と命令数が改善し、他項目に有意な退行がないこと。

## テスト設計

- `adr0424_i2_tok_size_and_u32_overflow_fallback`（`crates/sofel-subset/src/tables/cff/cs.rs`）: `size_of::<Tok>() == 16` と、64 ビット環境における `u32::MAX` 境界および超過時に `Parsed` がオーバーフローを記録し `SubrSubset` が安全に失敗することを確かめる。
- `adr0424_i3_fd_range_cache_boundaries`（`crates/sofel-subset/src/tables/cff/mod.rs`）: FDSelect Format 3 の範囲境界、末尾範囲、および非単調問い合わせ、Format 0、Format 4、ならびに Null で `FdRangeCache` が `acc.fd` と一致することを確かめる。
- `adr0424_i1_i4_reloc_cff_bank_hinting_and_prefix_5b_parity`（`crates/sofel-subset/src/tables/cff/mod.rs`）: `prefix` が 1/2/3/5 バイトになる幅、hinting 有無、`RelocCffBank::encode`（`plain` 境界と複数呼び出し）、および未準備経路の直接書込みが同一バイト列を出力することを確かめる。
- `adr0424_i5_run_fast_paths_preserve_width_and_subr_args`（`crates/sofel-subset/src/tables/cff/cs.rs`）: 幅付き `moveto`、`hstem`、`hintmask`、`hflex`、`endchar`、`CALLSUBR` と `CALLGSUBR`、および `MAX_ARGS` 境界の各ケースで `cs::parse` と `cs::interpret` の一致を確かめる。
- 既存の `adr0404_i1_parse_is_interpret`、`adr0257_a2_i3_dedicated_counting_allocator_bounds`、`adr0249_a2_i2_i5_counting_allocator_bounds`、`adr0249_i5_program_index_is_reserved_once`、`cff`、`prepared`、および `adr0404` 各テストを実行し、出力バイト一致と確保境界を確かめる。

## トレードオフ

`Tok` の `start` と `end` を `u32` に縮めることで単一プログラム長の上限は 4 GiB 未満となる。
しかし OpenType の `CFF ` テーブル長は SFNT の 32 ビット長で 4 GiB 未満に収まるため、実フォントへの影響はない。

`SparseSubrs::get_mut_or_insert` で初回最大 64 スロット分を予約すると、少数のサブルーチンだけを使うフォントで数キロバイトの未使用領域が残る。
一方で多数サブルーチンを使うフォントでの段階的な再確保を省ける利点が上回る。

未準備経路で `RelocCffBank` へのバイト複製を迂回するため、前処理あり経路と未準備経路で中間表現が分かれる。
この差異は `cff/mod.rs` の内部に閉じ、両経路の出力バイト一致をテストで担保する。

## 参考文献

- [ADR 0249: CFF サブセット化のサブルーチン閉包、FDSelect 走査、および Parsed バッファの確保を削減する](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md)
- [ADR 0257: サブセット閉包のゼロ確保化、CSR 依存 DAG、および単一アリーナ直列化により HarfBuzz 比 0.50x 以下を達成する](0257-zero-alloc-subset-csr-dag-and-arena.md)
- [ADR 0404: サブセットの直列化と repack を共有の配列で行い、表の変わらない部分をまとめて写す](0404-rework-subset-serializer-repack-and-table-copies.md)
- [crates/sofel-subset/src/tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs)
- [crates/sofel-subset/src/tables/cff/cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs)
