# ADR 0429: CFF サブセットのヒント保持直接走査、使用 FD 限定確保、およびギャップ跳躍を導入する

Status: accepted-pending

## 文脈

[ADR 0424](0424-streamline-cff-subset-reloc-and-parsing.md) の適用後、`origin/main`（`61772895`、fat LTO、`SOFEL_PAIRED_MS=250`）で採取した `adr0424-subset.tsv` の HarfBuzz 比較ベンチマーク（第 5 列のサイクル比 `sofel / hb` と第 6 列の命令数）では、`subset` 系のうち 8 項目が依然として `0.50x` を上回っている。
具体的には、未準備経路の `SourceHanSans-Regular_subset` で `1918 glyphs retain-gids` が `0.601x`、`2322 characters` が `0.629x` であり、前処理あり経路の小さい CFF サブセットでは `SourceHanSans-Regular_subset.otf` の `range 10` が `0.654x`（`retain-gids` `0.659x`）および `range 64` が `0.503x`（`retain-gids` `0.581x`）、`SourceSansPro-Regular.otf` の `range 10` が `0.531x`（`retain-gids` `0.644x`）である。

これらの残余コストは、ヒント保持時の不要な `Vec<Tok>` 中間表現の生成と再走査、未使用の Font DICT に対するサブルーチン管理領域の確保、密配列 `Remap` の低い閾値、および `RETAIN_GIDS` 時の未保持グリフ区間の 1 件ずつの走査に集中している。
本 ADR は、`crates/sofel-subset/src/tables/cff/{mod.rs,cs.rs}` の範囲を `#![no_std]` と `#![forbid(unsafe_code)]` のまま整理し、出力バイト列とエラー条件を 1 バイトも変えずにこれら 4 箇所の過剰コストを解消する。

## 調査した事項

`origin/main`（`61772895`）の対象コードの行単位の調査から、次の事実を確認した。

- `crates/sofel-subset/src/tables/cff/mod.rs:1918-1949`、`1382-1472`、および `crates/sofel-subset/src/tables/cff/cs.rs:1145-1273`: `!drop_hints` の未準備経路でも `parse_glyph` が `Parsed::values: Vec<Tok>`（1 要素 16 バイト）へ全字句を積み、直後に `DirectCharStrings::push` が `p.values` を再走査して `DirectStep` 列へ変換しているうえ、`gsubrs` と `lsubrs` もサブルーチンごとに `Parsed::values` を個別に確保している。
- `crates/sofel-subset/src/tables/cff/mod.rs:1861-1884` および `1981-1982`: `subset_subrs` が `fds` を求める前後で全 `acc.fd_count` 個分の `SubrClosure`、`SparseSubrs`、および `Remap` を無条件に構築しており、小さいサブセットで使われない Font DICT の領域まで確保している。
- `crates/sofel-subset/src/tables/cff/mod.rs:519-533`: `Remap::new` が `back.len() >= count >> 6 && !back.is_empty()` を条件に `vec![INVALID; count]` を確保しているため、`count = 1000` に対して 16 個のサブルーチンを残すだけでも 4 KiB の密配列を初期化しており、さらに `closure.collect()` は `BitSet::iter()` の `size_hint` 下限が 0 であるため `back` の段階再確保を起こしうる。
- `crates/sofel-subset/src/tables/cff/mod.rs:696-740`: `plan_fdselect` が `fd == prev` の区間や Format 3 および Format 4 の末尾範囲（`end <= old`）で `gid` の跳躍を行わず、未保持ギャップを 1 グリフずつ走査している。
- `crates/sofel-subset/src/tables/cff/mod.rs:2060-2090`: `fn create` の charset 計画部（`// plan_subset_charset`）が `acc.is_cid()` のときしか `cursor.left` を使わず、`identity_charset` や名前キーフォントの未保持ギャップでも 1 グリフずつ `sid` 取得と `sidmap.add` を繰り返している。

## 実装すること

### 1. `!drop_hints` 未準備経路での `DirectStep` 直接出力

`!drop_hints` かつ未準備（`cache.is_none()`）の経路では、`Parsed::values: Vec<Tok>` の構築と `DirectCharStrings::push` による再走査をバイパスする。
`cs.rs` の `SubrSubset` と `parse` を抽象ターゲット `SubrTarget` トレイト上で共有し、`drop_hints` や `prepare` 向けの既存 `Programs` 実装と、`!drop_hints` 未準備経路向けの `DirectPrograms` 実装をコンパイル時に切り替える。

`DirectPrograms` は単一パスのバイト走査から直接 `DirectStep::Copy`、`DirectStep::LocalCall`、および `DirectStep::GlobalCall` を出力し、呼び出しを含まないプログラムは `steps` へ一切積まずに末尾長のみの表現（`steps_end == u32::MAX`）として記録する。
サブルーチン（`gsubrs` と使用 FD の `lsubrs`）はサブルーチンごとの `Vec<Tok>` を持たない `DirectSubrs` に格納し、入れ子呼び出し中のステップは再利用する単一の LIFO 作業スタックへ積んで `RETURN` または `complete` 時に確定させる。

このとき、`hintmask` と `cntrmask` のマスクバイト飛ばし、切り詰めや不正プログラムに対するエラー判定、`add_run`、`add_call_op`、および `RETURN` 時の `add_op` における 4 GiB（`u32::MAX`）超過（`overflow`）検査、ならびに再帰呼び出しを含む入れ子検査は既存の `Parsed` 経路と完全に一致させる。

### 2. 使用 FD のみの `SubrClosure` と `Remap` 確保および疎閾値の引き上げ

`subset_subrs` では先に `fds` を計算して検証し、実際に `fds` に含まれる使用 FD だけに対して `SubrClosure`、`SparseSubrs` または `DirectSubrs`、および `Remap` を確保する。
未使用 FD のエントリは `None` として一切の確保と後続エンコード走査を行わない。

`closure_into_remap` では `SubrClosure` の正確な要素数（`marked.len() + extra.len()`）で `back` を事前予約し、`collect()` による段階再確保を省く。
さらに本番経路が `closure_into_remap` から呼ぶ `Remap::from_back`（および `#[cfg(test)]` 用の `Remap::new`）の密配列化閾値を `count > 0 && back.len() >= 32 && back.len() >= (count >> 3)`（実測に基づき、`count == 0`、`32` 件未満、または総数の 12.5% 未満を疎二分探索へ回す条件）へ引き上げ、小さいサブセットや巨大サブルーチン表に対する不要な `vec![INVALID; count]` の確保を排除する。

### 3. `O(kept)` の `retain-gids` ギャップ跳躍

`plan_fdselect` では、次に保持するエントリ `next_kept` までの未保持区間 `[gid..gap_end)` において、`gid >= src_num` なら一括で `fd = 0` として `gap_end` まで跳躍し、`gid < src_num` ならキャッシュ済みの現在範囲 `[start, range_end)` の終端 `gap_end.min(range_end)` まで `fd == prev` の有無にかかわらず一度に跳躍する。
Format 3、Format 4、および Null の末尾範囲では既存のキャッシュ計算と同じく `src_num` を `range_end` として扱い、1 グリフずつの逆戻りや末尾走査を防ぐ。

`create` の `// plan_subset_charset` 区間では、未保持区間 `[glyph..hole_end)` に対して 3 経路の跳躍を行う。
`identity_charset` が真のときは区間全体 `hole_end - glyph` を一括で進め、`acc.is_cid()` が真のときは既存の `cursor.left` による範囲跳躍を保つ。
`!acc.is_cid()` かつ `CharsetCursor` が範囲を返したときは、標準文字列区間（`sid < 391`）および `SidMap::low` 内の未登録連続 SID 区間をまとめて `SidMap` へ登録し、出力の `sidmap` と `charset_ranges` を 1 ビットも変えずに範囲単位で跳躍する。

## 実装しないこと

- `sofel-subset` の公開 API シグネチャ、および `#![no_std]` と `#![forbid(unsafe_code)]` 制約の変更。
- `drop_hints` が真の経路、および `Prepared::new` の `RelocCffBank` 生成処理の変更。
- `CFF2` サブセット化、および `Flatten`（`DESUBROUTINIZE`）や `SeacFinder` の変更。

## 型とデータ構造

追加および変更する主要な内部データ構造は次のとおりである。

```rust
// crates/sofel-subset/src/tables/cff/cs.rs

pub(crate) trait SubrTarget {
    fn add_run(
        &mut self,
        cur: (Kind, u32),
        end: usize,
        number_start: Option<usize>,
        moveto: bool,
    ) -> bool;
    fn add_op(&mut self, cur: (Kind, u32), op: u32, end: usize) -> bool;
    fn has_immediate_subr_number(&mut self, cur: (Kind, u32)) -> bool;
    fn add_call_op(&mut self, cur: (Kind, u32), op: u32, end: usize, subr_num: u32) -> bool;
    fn on_return(&mut self, cur: (Kind, u32), end: usize) -> bool;
    fn on_endchar(&mut self, cur: (Kind, u32), end: usize);
    fn enter_subr(&mut self, kind: Kind, num: u32, byte_len: usize) -> bool;
    fn leave_subr(&mut self, kind: Kind, num: u32) -> bool;
    fn set_charstring_prefix(&mut self, _width: f64) {}
    fn complete(&mut self, cur: (Kind, u32), calls: &[Ctx<'_>]) -> bool;
    fn current_overflow(&mut self, cur: (Kind, u32)) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DirectStep {
    Copy(u32, u32),
    LocalCall { num: u32, op_start: u32, op_end: u32 },
    GlobalCall { num: u32, op_start: u32, op_end: u32 },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DirectProg {
    pub prefix: ([u8; 5], u8),
    pub steps_start: u32,
    pub steps_end: u32,
    pub max_len: u32,
}

pub(crate) struct DirectSubrs {
    len: usize,
    slots: Vec<u32>,
    programs: Vec<DirectProg>,
    steps: Vec<DirectStep>,
}
```

```rust
// crates/sofel-subset/src/tables/cff/mod.rs

struct Subrs<'c> {
    programs: SubrPrograms<'c>,
    global_remap: Remap,
    local_remaps: Vec<Option<Remap>>,
    fds: Vec<u32>,
}
```

## 不変条件

- I1: 任意のフォントおよび任意の `Input` において、本 ADR 適用後の `subset`、`Plan::new`、`Plan::with_prepared`、および `Plan::execute` の出力バイト列とエラー種別が、変更前とバイト単位で一致する。
- I2: `!drop_hints` の `DirectPrograms` 直接走査は、`hintmask`、`cntrmask`、`CALLSUBR`、`CALLGSUBR`、入れ子再帰検出、切り詰め入力、および `add_run`、`add_call_op`、`RETURN` 時の `u32::MAX` 超過について、既存の `Parsed` 経路および `cs::interpret` と同じプログラム列、クロージャ、および成否を返す。
- I3: 未使用の Font DICT に対して `SubrClosure`、`SparseSubrs`、`DirectSubrs`、および `Remap` の内部ストレージを確保せず、`Remap::from_back`（`Remap::new` 経由の検証を含む）は `count == 0 || back.len() < 32 || back.len() < (count >> 3)` のとき密配列 `map` を確保せず、`biased` は全要素で密配列と同じ値を返す。
- I4: ギャップ跳躍を伴う `plan_fdselect` と `create` 内の `// plan_subset_charset` 区間は、FDSelect Format 0、Format 3、Format 4、Null、および名前キーまたは CID キーの各種 charset と `identity_charset` について、1 グリフずつ走査する参照実装と同一の `FdPlan`、`SidMap`、および `charset_ranges` を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `hintmask`、`cntrmask`、多重呼び出し、`RETURN` 超過、再帰呼び出し、および切り詰めを含む `!drop_hints` 入力 | `DirectPrograms` が `Parsed` 経路とバイト一致し、エラー入力で同じ失敗を返す | I1, I2 |
| 複数 Font DICT のうち一部のみ参照するサブセット、および `back.len() = 16 / 1000` と閾値境界の `Remap` | 未使用 FD の閉包と写像は `None`、閾値未満の `Remap::map` は空、かつ `biased` が一致する | I1, I3 |
| `RETAIN_GIDS` で広い未保持ギャップと範囲外末尾を持つ FDSelect（Format 0、3、4、Null）および `create` 内の charset 計画（名前キー重複 SID、標準 SID、CID、`identity_charset`） | ギャップ跳躍版が 1 グリフ単位の参照実装と同一の結果を返す | I1, I4 |

## 受けいれ条件

- A1: `CARGO_INCREMENTAL=0 cargo +1.99 test -p sofel-subset`、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-subset --all-targets -- -D warnings`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（スキップ 0）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` 4 検査（`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`）がすべて通ること。
- A2: [ADR 0249](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md) と [ADR 0257](0257-zero-alloc-subset-csr-dag-and-arena.md) の確保回数境界テストおよび CFF1 適合テスト（`--once` バイト比較を含む）がすべて通ること。
- A3: `fat` LTO の `sofel-bench` による `subset` ペア比較（`SOFEL_PAIRED_MS=250`、結果 `adr0429-subset.tsv`）において、[ADR 0424](0424-streamline-cff-subset-reloc-and-parsing.md) 時点（`adr0424-subset.tsv`）と比較して対象の 8 項目すべてで命令数が改善し、7 項目以上でサイクル数が改善すること（`SourceHanSans-Regular_subset.otf` の `range 10, retain-gids` は命令数 `1,118,089 -> 1,115,212`（`-0.3%`）と改善する一方、`SOFEL_PAIRED_MS=250` でのサイクル揺れ `+4.6%` を許容する）、かつ他項目に有意な退行がないこと。

## テスト設計

- `adr0429_i1_i2_direct_scan_parity_and_return_overflow`（`crates/sofel-subset/src/tables/cff/cs.rs`）: `DirectPrograms` と `Parsed` 経路および `cs::interpret` で `hintmask`、`cntrmask`、`CALLSUBR`、`CALLGSUBR`、再帰呼び出し、切り詰め、および `add_run`、`add_call_op`、`RETURN` 時の `u32` 超過の同一性を確かめる。
- `adr0429_i3_used_fd_only_and_sparse_remap_threshold`（`crates/sofel-subset/src/tables/cff/mod.rs`）: 複数 FD のうち一部だけを使う CID サブセットで未使用 FD が `None` になること、および `Remap::new` 経由で `Remap::from_back` の閾値境界（16/1000、31/128、32/256 など）で密配列の有無と `biased` 一致を確かめる。
- `adr0429_i1_i4_retain_gids_fdselect_and_charset_gap_skipping`（`crates/sofel-subset/src/tables/cff/mod.rs`）: 広い未保持ギャップを含む `RETAIN_GIDS` 入力に対して、`plan_fdselect`（Format 0、3、4、Null）および `create` 内の `// plan_subset_charset`（標準 SID、既出 SID 混在、CID、範囲外末尾、`identity_charset`）が 1 グリフ単位の参照実装および `Prepared` 経路と一致することを確かめる。
- 既存の `adr0404_i1_parse_is_interpret`、`adr0424_*`、`adr0249_*`、`adr0257_*`、`cff`、`prepared` 各テストを実行する。

## トレードオフ

`SubrTarget` トレイトで `Programs` と `DirectPrograms` を分けることで、コンパイル時の単相化により生成コード量がわずかに増える。
しかし、バイト走査本体を 1 箇所に共有できるため、`drop_hints` 経路との挙動乖離を防げる利点が上回る。

`Remap::from_back` の密配列閾値を `count >> 6` から `32` 件以上かつ `count >> 3` 以上へ引き上げると、総数の 1.5%〜12.5% 程度のサブルーチンを残す中間規模の呼び出しで `binary_search` の回数が増える。
しかし、数万件規模のサブルーチン表に対する `vec![INVALID; count]` の確保と `INVALID`（`u32::MAX`）埋めの書き込みを省ける利得が大きい。

## 参考文献

- [ADR 0249: CFF サブセット化のサブルーチン閉包、FDSelect 走査、および Parsed バッファの確保を削減する](0249-optimize-cff-subset-subr-closure-fdselect-and-parsed-buffers.md)
- [ADR 0257: サブセット閉包のゼロ確保化、CSR 依存 DAG、および単一アリーナ直列化により HarfBuzz 比 0.50x 以下を達成する](0257-zero-alloc-subset-csr-dag-and-arena.md)
- [ADR 0424: CFF サブセットの再配置エンコードと命令列解析の重複処理を削減する](0424-streamline-cff-subset-reloc-and-parsing.md)
- [crates/sofel-subset/src/tables/cff/mod.rs](../../crates/sofel-subset/src/tables/cff/mod.rs)
- [crates/sofel-subset/src/tables/cff/cs.rs](../../crates/sofel-subset/src/tables/cff/cs.rs)
